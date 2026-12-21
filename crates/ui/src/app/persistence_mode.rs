use super::*;
use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};

pub(super) const LABEL: &str = "Persistent · Continuar";
const LIMIT: u8 = 6;
const WAIT_BACKOFF_SECS: u64 = 45;
const STALL_BACKOFF_SECS: u64 = 30;
const INSTRUCTIONS: &str = "\n\n[Persistent mode] Complete the user's requested work and verify it in as few turns as possible. Choose reasonable defaults for routine decisions, avoid optional questions and keep going while authorized work remains. Keep the task plan current, mark real blockers as blocked, and stop on cancellation, a required decision, consent or missing credentials. Never expand scope or permissions. Do NOT end a turn just to wait or poll running builds, tests, or subagents — wait inside the same turn (e.g., delegate_status with wait_secs or command completion) so no extra LLM turns are wasted. Output discipline: while executing a plan autonomously, emit NO intermediate chat messages (no status narration, no 'esperando'/'en cola', no per-milestone chatter, and never emit placeholder text like 'blank', '(blank)', or '.'); record all live progress and milestone evidence strictly in the task plan (cockpit_tasks/update_steps). Emit visible chat text ONLY when: (1) all planned tasks are completed and verified (single final summary), (2) a real blocker stops work (end with [WORK_BLOCKED]), or (3) the user directly asks or redirects you. Never emit [CONTINUE_WORK] when pausing for a background task or tool wakeup; only emit [CONTINUE_WORK] on its own last line if the CLI session must actually exit with concrete unblocked work remaining and no active task plan.";
const INSTRUCTIONS_CONTINUATION: &str = "\n\n[Persistent mode] Resume silently from the last verified step; wait for builds/tests/subagents inside this turn. Record progress only in the task plan; emit visible chat text ONLY when all tasks are done (final summary) or on a real blocker ([WORK_BLOCKED]); never emit placeholder text like 'blank'.";

pub(super) struct Progress {
    run: AgentId,
    steps: u8,
    last: Option<(usize, usize, Option<String>)>,
    stalled: u8,
    pub(super) saw_continue_marker: bool,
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
    ) -> Option<u64> {
        let text = text.trim_end();
        if (text.is_empty() && !explicit_marker)
            || text.ends_with("[WORK_BLOCKED]")
            || self.steps >= LIMIT
        {
            return None;
        }
        let explicit = explicit_marker || has_continue_marker(text);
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
        let mut context = String::new();
        if (is_fresh_turn || !continuing) && !space.rules.trim().is_empty() {
            context.push_str("\n\n[Space instructions]\n");
            context.push_str(space.rules.trim());
        }
        if !read_once && persistent_enabled && !marathon_active {
            if !is_fresh_turn && continuing {
                context.push_str(INSTRUCTIONS_CONTINUATION);
            } else {
                context.push_str(INSTRUCTIONS);
            }
            let mut state = previous.filter(|_| continuing).unwrap_or(Progress {
                run,
                steps: 0,
                last: None,
                stalled: 0,
                saw_continue_marker: false,
            });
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
            || !th.persistent_mode.unwrap_or_else(|| {
                self.spaces
                    .get(self.spaces.owner(&th.working_dir))
                    .is_some_and(|s| s.persistent)
            })
        {
            return None;
        }
        let turn = th.turns.get(ix)?;
        let delay_secs = progress.next_step(
            &raw_text,
            explicit_marker,
            turn.task_plan.as_ref(),
            !turn.modified_files.is_empty(),
        )?;
        let model = self.thread_model(id);
        let effort = routing::thread_effort(th);
        let prompt_text = if delay_secs > 0 {
            "Continue silently from the last verified step. Wait for any running builds, tests, or subagents inside this turn (e.g., delegate_status with wait_secs) instead of ending early. Record progress only in the task plan; emit chat text only when all tasks are done (final summary) or on [WORK_BLOCKED]; never emit placeholder text like 'blank'."
        } else {
            "Continue silently from the last verified step. Finish pending work within scope, verify results and update the task plan. Emit chat text only when all tasks are done (final summary) or on [WORK_BLOCKED]; never emit placeholder text like 'blank'."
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
            saw_continue_marker: false,
        };
        let mut plan: TaskPlan = serde_json::from_str(
            r#"{"tasks":[{"id":"1","title":"Check","status":"in_progress"}]}"#,
        )
        .unwrap();
        assert_eq!(progress.next_step("Finished", false, None, false), None);
        assert_eq!(
            progress.next_step("Missing credentials [WORK_BLOCKED]", false, Some(&plan), false),
            None
        );
        assert_eq!(progress.next_step("Checking", false, Some(&plan), false), Some(0));
        assert_eq!(
            progress.next_step("Checking", false, Some(&plan), false),
            Some(STALL_BACKOFF_SECS)
        );
        assert_eq!(progress.next_step("Checking", false, Some(&plan), false), None);
        plan.tasks[0].status = TaskStatus::Blocked;
        assert!(!actionable(&plan));
        plan.tasks[0].status = TaskStatus::Completed;
        assert!(!actionable(&plan));
        progress.steps = LIMIT;
        assert_eq!(progress.next_step("[CONTINUE_WORK]", true, None, false), None);
    }

    #[test]
    fn wait_only_turns_backoff_and_stop_looping() {
        let mut progress = Progress {
            run: AgentId::new(),
            steps: 0,
            last: None,
            stalled: 0,
            saw_continue_marker: false,
        };
        let msg = "Esperando cierre de rapier_bridge (rapier3d/rapier2d).\n[CONTINUE_WORK]";
        assert_eq!(
            strip_all_continue_markers(msg),
            Some(("Esperando cierre de rapier_bridge (rapier3d/rapier2d).".to_string(), true))
        );
        assert_eq!(
            progress.next_step(msg, true, None, false),
            Some(WAIT_BACKOFF_SECS)
        );
        // Second consecutive wait-only turn stops instead of spinning.
        assert_eq!(progress.next_step(msg, true, None, false), None);
    }

    #[test]
    fn strips_intermediate_and_trailing_continue_markers() {
        let multi = "Fase 1 lista.\n[CONTINUE_WORK]\nCorregidos 2 detalles; terminando la compilación.\n[CONTINUE_WORK]\nEjecutando --verify.\n[CONTINUE_WORK]";
        let (cleaned, trailing) = strip_all_continue_markers(multi).expect("should strip");
        assert!(trailing);
        assert!(!cleaned.contains("[CONTINUE_WORK]"));
        assert_eq!(
            cleaned,
            "Fase 1 lista.\nCorregidos 2 detalles; terminando la compilación.\nEjecutando --verify."
        );
        assert!(looks_like_wait_only(multi, true));
    }

    #[test]
    fn wait_only_detects_queue_and_recompile_chatter() {
        assert!(looks_like_wait_only(
            "En cola: target/b2-repeat-tests.log.",
            false
        ));
        assert!(looks_like_wait_only(
            "Bloque 2 re-compilando con inertia-ir actualizado.",
            true
        ));
        assert!(looks_like_wait_only(
            "qa_sculpt_repeat.py multiproc en ejecución.",
            false
        ));
        assert!(!looks_like_wait_only(
            "Bloque 2 OK · 8/8 Rust · E2E 4.01x.",
            true
        ));
        assert!(INSTRUCTIONS_CONTINUATION.len() < INSTRUCTIONS.len() / 2);
    }

    #[test]
    fn strips_silent_blank_placeholders_without_breaking_code_or_prose() {
        let noisy = "\n\n\n\n\n\n\nblank\n\n\nblank\n\n\n(blank)\n\nPlan N13–N19 completado.\n\n- Leave it blank.";
        assert_eq!(
            strip_silent_placeholder_lines(noisy).as_deref(),
            Some("Plan N13–N19 completado.\n\n- Leave it blank.")
        );
        assert_eq!(
            strip_silent_placeholder_lines("\nblank\n\nblank").as_deref(),
            Some("")
        );
        let fenced = "```\nblank\n```\nblank\nListo.";
        assert_eq!(
            strip_silent_placeholder_lines(fenced).as_deref(),
            Some("```\nblank\n```\nListo.")
        );
        // Streaming-safe variant does not touch an unterminated trailing token.
        assert_eq!(strip_completed_silent_placeholder_lines("blank"), None);
        assert_eq!(
            strip_completed_silent_placeholder_lines("\nblank\nPlan").as_deref(),
            Some("Plan")
        );
    }
}
