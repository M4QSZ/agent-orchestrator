use super::*;
use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};

pub(super) const LABEL: &str = "Persistent · Continuar";
const LIMIT: u8 = 12;
const HARD_LIMIT: u8 = 24;
const WAIT_BACKOFF_SECS: u64 = 45;
const STALL_BACKOFF_SECS: u64 = 30;
const INSTRUCTIONS: &str = "\n\n[Persistent mode] Complete and verify requested work in minimal turns. Pick sensible defaults; stop only on cancellation, required decisions, missing credentials, or real blockers ([WORK_BLOCKED]). Never expand scope/permissions. Wait inside this turn for builds/tests/subagents (delegate_status with wait_secs) instead of ending turns to poll. Emit NO intermediate chat chatter or placeholders; record progress in cockpit_tasks/update_steps and speak ONLY for final verified summary, [WORK_BLOCKED], or direct user redirection. Never emit [CONTINUE_WORK] while waiting.";
const INSTRUCTIONS_CONTINUATION: &str = "\n\n[Persistent mode] Continue silently from the last verified step; wait inside this turn for running builds/tests/subagents; emit chat text ONLY on final verified summary or [WORK_BLOCKED].";

pub(super) struct Progress {
    run: AgentId,
    steps: u8,
    total_steps: u8,
    max_done: usize,
    last: Option<(usize, usize, Option<String>)>,
    stalled: u8,
    pub(super) saw_continue_marker: bool,
}

impl Progress {
    fn new(run: AgentId) -> Self {
        Self {
            run,
            steps: 0,
            total_steps: 0,
            max_done: 0,
            last: None,
            stalled: 0,
            saw_continue_marker: false,
        }
    }

    pub(super) fn matches_run(&self, run: AgentId) -> bool {
        self.run == run
    }
}

pub(in crate::app) fn actionable(plan: &TaskPlan) -> bool {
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

/// Strips ALL standalone `[CONTINUE_WORK]` lines (both intermediate and trailing) so the
/// internal protocol token never leaks into chat UI or accumulates across multi-turn CLI runs.
/// Returns `Some((cleaned, ended_with_marker))` when at least one marker line was removed.
pub(super) fn strip_all_continue_markers(text: &str) -> Option<(String, bool)> {
    if !text.contains("[CONTINUE_WORK]") {
        return None;
    }
    let ended_with_marker = has_continue_marker(text);
    let mut removed = false;
    let mut kept: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim() == "[CONTINUE_WORK]" {
            removed = true;
            continue;
        }
        kept.push(line);
    }
    if !removed {
        return None;
    }
    let cleaned = kept.join("\n").trim_end().to_string();
    Some((cleaned, ended_with_marker))
}

fn is_silent_placeholder_line(line: &str) -> bool {
    matches!(
        line.trim().to_ascii_lowercase().as_str(),
        "blank" | "(blank)" | "[blank]" | "<blank>"
    )
}

fn strip_silent_placeholders_inner(text: &str, only_terminated: bool) -> Option<String> {
    if !text
        .as_bytes()
        .windows(5)
        .any(|w| w.eq_ignore_ascii_case(b"blank"))
    {
        return None;
    }
    let (body, tail) = if only_terminated {
        match text.rfind('\n') {
            Some(pos) => (&text[..=pos], &text[pos + 1..]),
            None => return None,
        }
    } else {
        (text, "")
    };
    let mut in_fence = false;
    let mut removed = false;
    let mut kept: Vec<&str> = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            kept.push(line);
            continue;
        }
        if !in_fence && is_silent_placeholder_line(line) {
            removed = true;
            continue;
        }
        kept.push(line);
    }
    if !removed {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut blank_run = 0usize;
    for line in kept {
        if line.trim().is_empty() {
            if out.is_empty() {
                continue;
            }
            blank_run += 1;
            if blank_run <= 1 {
                out.push('\n');
            }
        } else {
            if !out.is_empty() {
                out.push('\n');
            }
            blank_run = 0;
            out.push_str(line);
        }
    }
    if only_terminated && !out.is_empty() && body.ends_with('\n') {
        out.push('\n');
    }
    if !tail.is_empty() {
        out.push_str(tail);
    }
    Some(out)
}

/// Strips standalone silent-turn placeholder lines (`blank`, `(blank)`, `[blank]`, `<blank>`)
/// emitted by some models when instructed to stay silent between tool calls.
pub(in crate::app) fn strip_silent_placeholder_lines(text: &str) -> Option<String> {
    strip_silent_placeholders_inner(text, false)
}

/// Streaming-safe variant: only strips placeholder lines already terminated by `\n`,
/// avoiding partial-token false positives (e.g. `"blank"` + `"et"`).
pub(in crate::app) fn strip_completed_silent_placeholder_lines(text: &str) -> Option<String> {
    strip_silent_placeholders_inner(text, true)
}

fn looks_like_wait_only(text: &str, has_file_changes: bool) -> bool {
    let cleaned = strip_all_continue_markers(text).map(|(c, _)| c);
    let full = cleaned.as_deref().unwrap_or(text).trim();
    if full.is_empty() {
        return false;
    }
    // Check the trailing paragraph when files were edited earlier in the same turn,
    // or the full body when no files changed.
    let body = if has_file_changes {
        full.rsplit("\n\n").next().unwrap_or(full).trim()
    } else {
        full
    };
    if body.is_empty() || body.chars().count() > 360 {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    [
        "esperando ",
        "en espera",
        "en cola",
        "en ejecución",
        "en ejecucion",
        "compilando ",
        "re-compilando",
        "recompilando",
        "terminando ",
        "compilación en curso",
        "compilacion en curso",
        "ejecutando --verify",
        "ejecutando --build",
        "ejecutando captura",
        "ejecutando target/",
        "waiting for",
        "still running",
        "still compiling",
        "running tests",
        "in queue",
        "queued ",
        "polling ",
        "checking status",
        "corriendo verificación",
        "corriendo verificacion",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

impl Progress {
    fn next_step(
        &mut self,
        text: &str,
        explicit_marker: bool,
        plan: Option<&TaskPlan>,
        has_file_changes: bool,
        has_tool_activity: bool,
    ) -> Option<u64> {
        let text = text.trim_end();
        let plan_actionable = plan.is_some_and(actionable);
        let explicit = explicit_marker || has_continue_marker(text);
        if (text.is_empty() && !explicit && !plan_actionable)
            || text.ends_with("[WORK_BLOCKED]")
            || self.steps >= LIMIT
            || self.total_steps >= HARD_LIMIT
        {
            return None;
        }
        if !plan.map(actionable).unwrap_or(explicit) {
            return None;
        }
        let fingerprint = plan
            .map(|p| {
                let (done, total) = p.leaf_counts();
                (done, total, p.active_task_id())
            })
            .unwrap_or_default();
        let done_increased =
            self.last.is_some() && plan.is_some() && fingerprint.0 > self.max_done;
        let wait_only = looks_like_wait_only(text, has_file_changes);
        let made_work_progress = has_file_changes || has_tool_activity || done_increased;
        let no_progress = self.last.as_ref() == Some(&fingerprint) && !made_work_progress;
        self.stalled = if done_increased {
            0
        } else if no_progress || wait_only {
            self.stalled + 1
        } else {
            0
        };
        if done_increased {
            self.max_done = fingerprint.0;
        } else {
            self.max_done = self.max_done.max(fingerprint.0);
            self.steps += 1;
        }
        self.total_steps += 1;
        self.last = Some(fingerprint);
        if self.stalled >= 2 {
            return None;
        }
        let delay = if done_increased {
            0
        } else if no_progress {
            STALL_BACKOFF_SECS
        } else if wait_only {
            WAIT_BACKOFF_SECS
        } else {
            0
        };
        Some(delay)
    }
}

/// Builds the space + persistent mode prompt block without repeating the full `INSTRUCTIONS`
/// block on resumed CLI sessions (where Turn 1 already holds `INSTRUCTIONS` in the KV cache).
pub(super) fn format_local_space_context(
    space_rules: &str,
    persistent_enabled: bool,
    marathon_active: bool,
    read_once: bool,
    is_fresh_turn: bool,
    continuing: bool,
) -> String {
    let mut context = String::new();
    if is_fresh_turn && !space_rules.trim().is_empty() {
        context.push_str("\n\n[Space instructions]\n");
        context.push_str(space_rules.trim());
    }
    if !read_once && persistent_enabled && !marathon_active {
        if is_fresh_turn {
            context.push_str(INSTRUCTIONS);
        } else if continuing {
            context.push_str(INSTRUCTIONS_CONTINUATION);
        }
    }
    context
}

impl AgentCockpitApp {
    pub(in crate::app) fn is_thread_persistent(&self, th: &ChatThread) -> bool {
        let Some(space) = self.spaces.get(self.spaces.owner(&th.working_dir)) else {
            return false;
        };
        if !space.mode.is_programming() {
            return false;
        }
        th.persistent_mode.unwrap_or(space.persistent)
    }

    pub(in crate::app) fn current_persistent_mode(&self) -> bool {
        self.active_thread_ref()
            .map(|th| self.is_thread_persistent(th))
            .unwrap_or_else(|| {
                let cur = self.spaces.current();
                cur.mode.is_programming() && cur.persistent
            })
    }

    pub(in crate::app) fn toggle_current_persistent_mode(&mut self, cx: &mut Context<Self>) {
        let next = !self.current_persistent_mode();
        if let Some(th) = self.active_thread_mut() {
            th.persistent_mode = Some(next);
        } else {
            self.spaces.current_mut().persistent = next;
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(super) fn local_space_context(
        &mut self,
        id: ThreadId,
        run: AgentId,
        remote: bool,
        continuing: bool,
        read_once: bool,
        is_fresh_turn: bool,
    ) -> String {
        let previous = self.persistent_runs.remove(&id);
        let Some(th) = self.threads.iter().find(|t| t.id == id) else {
            return String::new();
        };
        if remote || th.is_assistant_bot {
            return String::new();
        }
        let persistent_enabled = self.is_thread_persistent(th);
        let marathon_active = th.marathon.as_ref().is_some_and(|m| m.active);
        let Some(space) = self.spaces.get(self.spaces.owner(&th.working_dir)) else {
            return String::new();
        };
        let context = format_local_space_context(
            &space.rules,
            persistent_enabled,
            marathon_active,
            read_once,
            is_fresh_turn,
            continuing,
        );
        if !read_once && persistent_enabled && !marathon_active {
            let mut state = previous
                .filter(|_| continuing)
                .unwrap_or_else(|| Progress::new(run));
            state.run = run;
            state.saw_continue_marker = false;
            self.persistent_runs.insert(id, state);
        }
        context
    }

    pub(super) fn advance_persistent(&mut self, id: ThreadId, run: AgentId, ix: usize) -> Option<u64> {
        // Always strip ALL internal `[CONTINUE_WORK]` lines so they never clutter the chat UI.
        let (raw_text, ended_with_marker) = {
            let th = self.threads.iter_mut().find(|t| t.id == id)?;
            let turn = th.turns.get_mut(ix)?;
            let raw = turn.markdown_text.clone();
            let mut ended = false;
            if let Some((cleaned, was_trailing)) = strip_all_continue_markers(&raw) {
                ended = was_trailing;
                turn.markdown_text = cleaned;
                turn.frozen_markdown = None;
                turn.markdown_state = None;
            }
            (raw, ended)
        };

        let progress = self.persistent_runs.get_mut(&id).filter(|p| p.run == run)?;
        let explicit_marker = ended_with_marker || std::mem::take(&mut progress.saw_continue_marker);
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
                .is_some_and(|s| {
                    s.mode.is_programming() && th.persistent_mode.unwrap_or(s.persistent)
                })
        {
            return None;
        }
        let turn = th.turns.get(ix)?;
        let active_plan = turn.task_plan.as_ref().or(th.action_plan.as_ref());
        let has_tool_activity = turn.tools.iter().any(|(k, _)| k != STEER_TOOL_KEY);
        let delay_secs = progress.next_step(
            &raw_text,
            explicit_marker,
            active_plan,
            !turn.modified_files.is_empty(),
            has_tool_activity,
        )?;
        let model = self.thread_model(id);
        let effort = routing::thread_effort(th);
        let prompt_text = if delay_secs > 0 {
            "Continue from the last verified step and finish pending tasks (wait for active builds/tests/subagents inside this turn)."
        } else {
            "Continue from the last verified step, finish remaining work within scope, verify results and update the task plan."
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
#[path = "persistence_mode_tests.rs"]
mod tests;
