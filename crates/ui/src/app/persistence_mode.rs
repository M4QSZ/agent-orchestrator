use super::*;
use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};

pub(super) const LABEL: &str = "Persistent · Continuar";
const LIMIT: u8 = 12;
const INSTRUCTIONS: &str = "\n\n[Persistent mode] Complete the user's requested work and verify it. Choose reasonable defaults for routine decisions, avoid optional questions and keep going while authorized work remains. Keep the task plan current, mark real blockers as blocked, and stop on cancellation, a required decision, consent or missing credentials. Never expand scope or permissions. If you must end a turn with actionable work remaining, put [CONTINUE_WORK] on its own last line. For a real blocker end with [WORK_BLOCKED].";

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

impl Progress {
    fn next(&mut self, text: &str, plan: Option<&TaskPlan>) -> bool {
        let text = text.trim_end();
        if text.is_empty() || text.ends_with("[WORK_BLOCKED]") || self.steps >= LIMIT {
            return false;
        }
        let explicit = text
            .lines()
            .last()
            .is_some_and(|s| s.trim() == "[CONTINUE_WORK]");
        if !plan.map(actionable).unwrap_or(explicit) {
            return false;
        }
        let fingerprint = plan
            .map(|p| {
                let (done, total) = p.leaf_counts();
                (done, total, p.active_task_id())
            })
            .unwrap_or_default();
        self.stalled = if self.last.as_ref() == Some(&fingerprint) {
            self.stalled + 1
        } else {
            0
        };
        self.last = Some(fingerprint);
        self.steps += 1;
        self.stalled < 2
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

    pub(super) fn advance_persistent(&mut self, id: ThreadId, run: AgentId, ix: usize) {
        let Some(progress) = self.persistent_runs.get_mut(&id).filter(|p| p.run == run) else {
            return;
        };
        let Some(th) = self.threads.iter().find(|t| t.id == id) else {
            return;
        };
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
            return;
        }
        let Some(turn) = th.turns.get(ix) else { return };
        if !progress.next(&turn.markdown_text, turn.task_plan.as_ref()) {
            return;
        }
        let model = self.thread_model(id);
        let effort = routing::thread_effort(th);
        let th = self.threads.iter_mut().find(|t| t.id == id).unwrap();
        th.queued_prompts.push(QueuedPrompt {
            text: "Continue the current request from the last verified step. Finish pending work within the original scope, verify results and update the plan. Stop if complete or blocked.".into(),
            attachments: Vec::new(), model_kind: model.kind, model_id: model.id.to_string(),
            model_label: model.label.to_string(), effort, routing_reason: Some(LABEL.into()),
        });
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
        assert!(!progress.next("Finished", None));
        assert!(!progress.next("Missing credentials [WORK_BLOCKED]", Some(&plan)));
        assert!(progress.next("Checking", Some(&plan)));
        assert!(progress.next("Checking", Some(&plan)));
        assert!(!progress.next("Checking", Some(&plan)));
        plan.tasks[0].status = TaskStatus::Blocked;
        assert!(!actionable(&plan));
        plan.tasks[0].status = TaskStatus::Completed;
        assert!(!actionable(&plan));
        progress.steps = LIMIT;
        assert!(!progress.next("[CONTINUE_WORK]", None));
    }
}
