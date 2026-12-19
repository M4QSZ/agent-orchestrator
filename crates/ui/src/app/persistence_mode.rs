use super::*;
use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};

pub(super) const LABEL: &str = "Persistent · Continuar";
const LIMIT: u8 = 8;
const WAIT_BACKOFF_SECS: u64 = 20;
const STALL_BACKOFF_SECS: u64 = 30;
const INSTRUCTIONS: &str = "\n\n[Persistent mode] Complete the user's requested work and verify it in as few turns as possible. Choose reasonable defaults for routine decisions, avoid optional questions and keep going while authorized work remains. Keep the task plan current, mark real blockers as blocked, and stop on cancellation, a required decision, consent or missing credentials. Never expand scope or permissions. Do NOT end a turn just to wait or poll running builds, tests, or subagents — wait inside the same turn (e.g., delegate_status with wait_secs or command completion) so no extra LLM turns are wasted. Only if you genuinely must end a turn with concrete unblocked work remaining, put [CONTINUE_WORK] on its own last line. For a real blocker end with [WORK_BLOCKED].";

pub(super) struct Progress {
    run: AgentId,
    steps: u8,
    last: Option<(usize, usize, Option<String>)>,
    stalled: u8,
}

fn actionable(plan: &TaskPlan) -> bool {
    let unresolved = plan.unresolved_blockers();
    fn ready(nodes: &[TaskNode], blocked: &[(String, Vec<String>)]) -> bool {
        nodes.iter().any(|node| {
            !matches!(node.status, TaskStatus::Completed | TaskStatus::Blocked)
                && !blocked.iter().any(|(id, _)| id == &node.id)
                && (node.children.is_empty() || ready(&node.children, blocked))
        })
    }
    ready(&plan.tasks, &unresolved)
}

fn has_continue_marker(text: &str) -> bool {
    text.trim_end()
        .lines()
        .last()
        .is_some_and(|s| s.trim() == "[CONTINUE_WORK]")
}

fn strip_continue_marker(text: &str) -> Option<String> {
    if !has_continue_marker(text) {
        return None;
    }
    let trimmed = text.trim_end();
    let without_marker = trimmed
        .strip_suffix("[CONTINUE_WORK]")
        .unwrap_or(trimmed)
        .trim_end();
    Some(without_marker.to_string())
}

fn looks_like_wait_only(text: &str, has_file_changes: bool) -> bool {
    if has_file_changes {
        return false;
    }
    let cleaned = strip_continue_marker(text);
    let body = cleaned.as_deref().unwrap_or(text).trim();
    if body.is_empty() || body.chars().count() > 320 {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    [
        "esperando ",
        "en espera",
        "compilando ",
        "terminando cargo",
        "waiting for",
        "still running",
        "still compiling",
        "polling ",
        "checking status",
        "corriendo verificación",
        "corriendo verificacion",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

impl Progress {
    fn next_step(&mut self, text: &str, plan: Option<&TaskPlan>, has_file_changes: bool) -> Option<u64> {
        let text = text.trim_end();
        if text.is_empty() || text.ends_with("[WORK_BLOCKED]") || self.steps >= LIMIT {
            return None;
        }
        let explicit = has_continue_marker(text);
        if !plan.map(actionable).unwrap_or(explicit) {
            return None;
        }
        let fingerprint = plan
            .map(|p| {
                let (done, total) = p.leaf_counts();
                (done, total, p.active_task_id())
            })
            .unwrap_or_default();
        let wait_only = looks_like_wait_only(text, has_file_changes);
        let no_progress = self.last.as_ref() == Some(&fingerprint) && !has_file_changes;
        self.stalled = if no_progress || wait_only {
            self.stalled + 1
        } else {
            0
        };
        self.last = Some(fingerprint);
        self.steps += 1;
        if self.stalled >= 2 {
            return None;
        }
        let delay = if no_progress {
            STALL_BACKOFF_SECS
        } else if wait_only {
            WAIT_BACKOFF_SECS
        } else {
            0
        };
        Some(delay)
    }
}

impl AgentCockpitApp {
    pub(super) fn local_space_context(
        &mut self,
        id: ThreadId,
        run: AgentId,
        remote: bool,
        continuing: bool,
        read_once: bool,
    ) -> String {
        let previous = self.persistent_runs.remove(&id);
        let Some(th) = self.threads.iter().find(|t| t.id == id) else {
            return String::new();
        };
        if remote || th.is_assistant_bot {
            return String::new();
        }
        let Some(space) = self.spaces.get(self.spaces.owner(&th.working_dir)) else {
            return String::new();
        };
        let mut context = String::new();
        if !space.rules.trim().is_empty() {
            context.push_str("\n\n[Space instructions]\n");
            context.push_str(space.rules.trim());
        }
        if !read_once && space.persistent && !th.marathon.as_ref().is_some_and(|m| m.active) {
            context.push_str(INSTRUCTIONS);
            let mut state = previous.filter(|_| continuing).unwrap_or(Progress {
                run,
                steps: 0,
                last: None,
                stalled: 0,
            });
            state.run = run;
            self.persistent_runs.insert(id, state);
        }
        context
    }

    pub(super) fn advance_persistent(&mut self, id: ThreadId, run: AgentId, ix: usize) -> Option<u64> {
        // Always strip the internal trailing `[CONTINUE_WORK]` marker so it never clutters the chat UI.
        let raw_text = {
            let th = self.threads.iter_mut().find(|t| t.id == id)?;
            let turn = th.turns.get_mut(ix)?;
            let raw = turn.markdown_text.clone();
            if let Some(cleaned) = strip_continue_marker(&raw) {
                turn.markdown_text = cleaned;
                turn.frozen_markdown = None;
                turn.markdown_state = None;
            }
            raw
        };

        let progress = self.persistent_runs.get_mut(&id).filter(|p| p.run == run)?;
        let th = self.threads.iter().find(|t| t.id == id)?;
        if th.is_trashed()
            || th.archived
            || th.queue_paused
            || !th.queued_prompts.is_empty()
            || th.marathon.as_ref().is_some_and(|m| m.active)
            || th.interrupting
            || !self
                .spaces
                .get(self.spaces.owner(&th.working_dir))
                .is_some_and(|s| s.persistent)
        {
            return None;
        }
        let turn = th.turns.get(ix)?;
        let delay_secs = progress.next_step(
            &raw_text,
            turn.task_plan.as_ref(),
            !turn.modified_files.is_empty(),
        )?;
        let model = self.thread_model(id);
        let effort = routing::thread_effort(th);
        let prompt_text = if delay_secs > 0 {
            "Continue the current request from the last verified step. Wait for any running builds, tests, or subagents inside this turn (e.g., delegate_status with wait_secs) instead of ending early with [CONTINUE_WORK]. Finish pending work within the original scope, verify results and update the plan. Stop if complete or blocked."
        } else {
            "Continue the current request from the last verified step. Finish pending work within the original scope, verify results and update the plan. Stop if complete or blocked."
        };
        let th = self.threads.iter_mut().find(|t| t.id == id).unwrap();
        if delay_secs > 0 {
            if let Some(turn) = th.turns.get_mut(ix) {
                turn.status_reason = Some(format!("Persistent · Esperando {delay_secs}s…"));
            }
        }
        th.queued_prompts.push(QueuedPrompt {
            text: prompt_text.into(),
            attachments: Vec::new(),
            model_kind: model.kind,
            model_id: model.id.to_string(),
            model_label: model.label.to_string(),
            effort,
            routing_reason: Some(LABEL.into()),
        });
        Some(delay_secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistent_continuation_requires_progress_and_stops_at_blockers() {
        let mut progress = Progress {
            run: AgentId::new(),
            steps: 0,
            last: None,
            stalled: 0,
        };
        let mut plan: TaskPlan = serde_json::from_str(
            r#"{"tasks":[{"id":"1","title":"Check","status":"in_progress"}]}"#,
        )
        .unwrap();
        assert_eq!(progress.next_step("Finished", None, false), None);
        assert_eq!(
            progress.next_step("Missing credentials [WORK_BLOCKED]", Some(&plan), false),
            None
        );
        assert_eq!(progress.next_step("Checking", Some(&plan), false), Some(0));
        assert_eq!(
            progress.next_step("Checking", Some(&plan), false),
            Some(STALL_BACKOFF_SECS)
        );
        assert_eq!(progress.next_step("Checking", Some(&plan), false), None);
        plan.tasks[0].status = TaskStatus::Blocked;
        assert!(!actionable(&plan));
        plan.tasks[0].status = TaskStatus::Completed;
        assert!(!actionable(&plan));
        progress.steps = LIMIT;
        assert_eq!(progress.next_step("[CONTINUE_WORK]", None, false), None);
    }

    #[test]
    fn wait_only_turns_backoff_and_stop_looping() {
        let mut progress = Progress {
            run: AgentId::new(),
            steps: 0,
            last: None,
            stalled: 0,
        };
        let msg = "Esperando cierre de rapier_bridge (rapier3d/rapier2d).\n[CONTINUE_WORK]";
        assert_eq!(
            strip_continue_marker(msg).as_deref(),
            Some("Esperando cierre de rapier_bridge (rapier3d/rapier2d).")
        );
        assert_eq!(
            progress.next_step(msg, None, false),
            Some(WAIT_BACKOFF_SECS)
        );
        // Second consecutive wait-only turn stops instead of spinning.
        assert_eq!(progress.next_step(msg, None, false), None);
    }
}
