use super::*;

#[test]
fn persistent_continuation_requires_progress_and_stops_at_blockers() {
    let mut progress = Progress::new(AgentId::new());
    let mut plan: TaskPlan = serde_json::from_str(
        r#"{"tasks":[{"id":"1","title":"Check","status":"in_progress"}]}"#,
    )
    .unwrap();
    assert_eq!(progress.next_step("Finished", false, None, false, false), None);
    assert_eq!(
        progress.next_step(
            "Missing credentials [WORK_BLOCKED]",
            false,
            Some(&plan),
            false,
            false
        ),
        None
    );
    assert_eq!(
        progress.next_step("Checking", false, Some(&plan), false, false),
        Some(0)
    );
    assert_eq!(
        progress.next_step("Checking", false, Some(&plan), false, false),
        Some(STALL_BACKOFF_SECS)
    );
    assert_eq!(
        progress.next_step("Checking", false, Some(&plan), false, false),
        None
    );
    plan.tasks[0].status = TaskStatus::Blocked;
    assert!(!actionable(&plan));
    plan.tasks[0].status = TaskStatus::Completed;
    assert!(!actionable(&plan));
    progress.steps = LIMIT;
    assert_eq!(
        progress.next_step("[CONTINUE_WORK]", true, None, false, false),
        None
    );
}

#[test]
fn wait_only_turns_backoff_and_stop_looping() {
    let mut progress = Progress::new(AgentId::new());
    let msg = "Esperando cierre de rapier_bridge (rapier3d/rapier2d).\n[CONTINUE_WORK]";
    assert_eq!(
        strip_all_continue_markers(msg),
        Some((
            "Esperando cierre de rapier_bridge (rapier3d/rapier2d).".to_string(),
            true
        ))
    );
    assert_eq!(
        progress.next_step(msg, true, None, false, false),
        Some(WAIT_BACKOFF_SECS)
    );
    // Second consecutive wait-only turn stops instead of spinning.
    assert_eq!(progress.next_step(msg, true, None, false, false), None);
}

#[test]
fn silent_exit0_tool_turns_continue_with_actionable_plan_and_credit_done_progress() {
    let mut progress = Progress::new(AgentId::new());
    let mut plan: TaskPlan = serde_json::from_str(
        r#"{"tasks":[
            {"id":"1","title":"Inspect","status":"in_progress"},
            {"id":"2","title":"Edit","status":"pending"},
            {"id":"3","title":"Verify","status":"pending"}
        ]}"#,
    )
    .unwrap();

    // Silent tool-only step (empty markdown, no file edits yet, tools executed) continues immediately.
    assert_eq!(progress.next_step("", false, Some(&plan), false, true), Some(0));
    assert_eq!(progress.stalled, 0);
    // Another tool-only step on the same active task does not falsely stall.
    assert_eq!(progress.next_step("", false, Some(&plan), false, true), Some(0));
    assert_eq!(progress.stalled, 0);

    // An idle step with no tools/files stalls once (backoff).
    assert_eq!(
        progress.next_step("", false, Some(&plan), false, false),
        Some(STALL_BACKOFF_SECS)
    );
    assert_eq!(progress.stalled, 1);

    // Completing a task resets `stalled = 0` and credits progress without burning `steps`.
    let steps_before = progress.steps;
    plan.tasks[0].status = TaskStatus::Completed;
    plan.tasks[1].status = TaskStatus::InProgress;
    assert_eq!(progress.next_step("", false, Some(&plan), false, true), Some(0));
    assert_eq!(progress.stalled, 0);
    assert_eq!(progress.steps, steps_before);

    // Raised LIMIT = 12 permits > 6 tool-only steps before stopping.
    let mut fresh = Progress::new(AgentId::new());
    for step in 0..LIMIT {
        assert_eq!(
            fresh.next_step("", false, Some(&plan), false, true),
            Some(0),
            "step {step} should continue under LIMIT={LIMIT}"
        );
    }
    assert_eq!(fresh.next_step("", false, Some(&plan), false, true), None);

    // Empty text WITHOUT an actionable plan or explicit marker must NOT continue.
    plan.tasks[1].status = TaskStatus::Completed;
    plan.tasks[2].status = TaskStatus::Completed;
    assert_eq!(progress.next_step("", false, Some(&plan), true, true), None);
    assert_eq!(progress.next_step("", false, None, true, true), None);
}

#[test]
fn local_space_context_does_not_repeat_full_instructions_on_resumed_turns() {
    // Fresh Turn 1 emits full INSTRUCTIONS.
    let fresh_user = format_local_space_context("", true, false, false, true, false);
    assert!(fresh_user.contains(INSTRUCTIONS));

    // Fresh post-compaction continuation also emits full INSTRUCTIONS.
    let fresh_cont = format_local_space_context("", true, false, false, true, true);
    assert!(fresh_cont.contains(INSTRUCTIONS));

    // Resumed auto-continuation emits only short INSTRUCTIONS_CONTINUATION.
    let resumed_cont = format_local_space_context("", true, false, false, false, true);
    assert!(!resumed_cont.contains(INSTRUCTIONS));
    assert!(resumed_cont.contains(INSTRUCTIONS_CONTINUATION));

    // Resumed normal user turn omits persistent instructions completely (Turn 1 already has them).
    let resumed_user = format_local_space_context("", true, false, false, false, false);
    assert!(resumed_user.is_empty());

    // Space rules appear on fresh Turn 1 and are omitted on resumed turns to preserve KV-cache.
    let fresh_with_rules =
        format_local_space_context("Keep diffs minimal.", true, false, false, true, false);
    assert!(fresh_with_rules.contains("Keep diffs minimal."));
    assert!(fresh_with_rules.contains(INSTRUCTIONS));
    let resumed_with_rules =
        format_local_space_context("Keep diffs minimal.", true, false, false, false, false);
    assert!(resumed_with_rules.is_empty());
    assert!(!resumed_with_rules.contains("[Persistent mode]"));

    // Opt-in disabled emits no persistent instructions on Turn 1 either.
    let opt_in_off = format_local_space_context("", false, false, false, true, false);
    assert!(opt_in_off.is_empty());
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
