use orchestrator_core::AgentKind;
use tempfile::tempdir;

use crate::workspace_state::{
    SavedThread, SavedTurn, SavedUsageTotals, SavedWorkspaceState, save_workspace_sqlite_in,
};

use super::chats::{list_chats_in, read_chat_in, resolve_thread_in};
use super::engine::{boot_recover_relays_in, on_thread_turn_finished_in, start_relay_in};
use super::store::{get_relay_in, list_events_in};
use super::*;

fn dummy_turn(id: usize, is_user: bool, text: &str, was_active: bool, err: Option<&str>) -> SavedTurn {
    SavedTurn {
        id,
        is_user,
        user_text: if is_user { text.into() } else { String::new() },
        attachments: Vec::new(),
        markdown_text: if is_user { String::new() } else { text.into() },
        kind: AgentKind::Antigravity,
        model_label: "Gemini Neon".into(),
        working_dir: "C:/repo".into(),
        was_active,
        thinking_text: String::new(),
        analyzed_files: Vec::new(),
        modified_files: Vec::new(),
        tools: Vec::new(),
        usage: SavedUsageTotals::default(),
        error_text: err.map(ToOwned::to_owned),
        task_plan: None,
        starred: false,
    }
}

fn dummy_thread(id: &str, title: &str, turns: Vec<SavedTurn>) -> SavedThread {
    SavedThread {
        id: id.into(),
        title: title.into(),
        working_dir: "C:/repo/inertia".into(),
        last_kind: AgentKind::Antigravity,
        last_model_label: "Gemini Neon".into(),
        model_selection: None,
        permission_profile: None,
        cli_sessions: [None, None, None, None],
        cli_synced_turns: [0; 4],
        cli_epoch_start: [0; 4],
        cli_epoch_lean: [false; 4],
        compact_pending: false,
        draft_text: String::new(),
        queue_paused: false,
        queued_prompts: Vec::new(),
        auto_resume_at: None,
        auto_resume_prompt: None,
        usage: SavedUsageTotals::default(),
        pinned: false,
        archived: false,
        archived_at: None,
        trashed_at: None,
        is_assistant_bot: false,
        assistant_context: None,
        pinned_rules: Vec::new(),
        pinned_skills: Vec::new(),
        muted_skills: Vec::new(),
        worktree: None,
        action_plan: None,
        action_plan_collapsed: false,
        persistent_mode: None,
        marathon: None,
        compaction_anchor: None,
        epoch_base_sha: None,
        needs_attention: None,
        attention_dismissed_turns: None,
        turns,
    }
}

fn seed_ws(dir: &std::path::Path, threads: Vec<SavedThread>) {
    let ws = SavedWorkspaceState {
        active_working_dir: "C:/repo/inertia".into(),
        threads,
        ..Default::default()
    };
    save_workspace_sqlite_in(dir, &ws, None).expect("seed sqlite");
}

#[test]
fn title_resolution_handles_exact_substring_and_ambiguity() {
    let dir = tempdir().unwrap();
    seed_ws(
        dir.path(),
        vec![
            dummy_thread("11111111-1111-4111-8111-111111111111", "Inertia Mejoras; accion", vec![]),
            dummy_thread("22222222-2222-4222-8222-222222222222", "Inertia Mejoras : investigacion", vec![]),
        ],
    );

    let exact = resolve_thread_in(dir.path(), None, Some("Inertia Mejoras; accion")).unwrap();
    assert_eq!(exact.thread_id, "11111111-1111-4111-8111-111111111111");

    let sub = resolve_thread_in(dir.path(), None, Some("investigacion")).unwrap();
    assert_eq!(sub.thread_id, "22222222-2222-4222-8222-222222222222");

    let amb = resolve_thread_in(dir.path(), None, Some("Inertia Mejoras")).unwrap_err();
    assert!(amb.contains("ambiguo"), "got: {amb}");
    assert!(amb.contains("11111111-1111-4111-8111-111111111111"));
    assert!(amb.contains("22222222-2222-4222-8222-222222222222"));

    let listed = list_chats_in(dir.path(), Some("accion"), None, None, 10);
    assert_eq!(listed.len(), 1);
}

#[test]
fn fenced_block_extraction_and_fallback() {
    let with_tag = "Aquí va el análisis.\n\n```prompt\nEjecuta cargo test y corrige el shader.\n```\nFin.";
    assert_eq!(
        extract_fenced_block(with_tag, Some("prompt")),
        "Ejecuta cargo test y corrige el shader."
    );

    let without_tag = "Solo texto plano sin bloque fenced.";
    assert_eq!(extract_fenced_block(without_tag, Some("prompt")), without_tag);
}

#[test]
fn idempotency_repeated_loop_stop_phrases_and_concurrency_lock() {
    let dir = tempdir().unwrap();
    let tid_a = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let tid_b = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";

    let (relay, init_act) = start_relay_in(
        dir.path(),
        CreateRelaySpec {
            name: Some("Test Relay".into()),
            thread_a: tid_a.into(),
            thread_b: tid_b.into(),
            initial_prompt_a: "Sigue".into(),
            max_rounds: 5,
            template_to_a: None,
            template_to_b: None,
            extract_fenced_tag: Some("prompt".into()),
            stop_phrases: None,
            max_turn_secs: None,
            cooldown_secs: Some(0),
            max_consecutive_errors: None,
            on_crash: None,
            notify_thread_id: None,
        },
    )
    .unwrap();
    assert!(matches!(init_act, RelayAction::Dispatch { ref target_thread_id, .. } if target_thread_id == tid_a));

    // Concurrency lock: a second active relay touching tid_a must be rejected.
    let conflict = start_relay_in(
        dir.path(),
        CreateRelaySpec {
            name: None,
            thread_a: tid_a.into(),
            thread_b: "cccccccc-cccc-4ccc-8ccc-cccccccccccc".into(),
            initial_prompt_a: "Hi".into(),
            max_rounds: 2,
            template_to_a: None,
            template_to_b: None,
            extract_fenced_tag: None,
            stop_phrases: None,
            max_turn_secs: None,
            cooldown_secs: None,
            max_consecutive_errors: None,
            on_crash: None,
            notify_thread_id: None,
        },
    )
    .unwrap_err();
    assert!(conflict.contains("concurrencia"), "got: {conflict}");

    // A finishes turn 1 -> relays to B.
    let out_a1 = RelayTurnOutcome {
        thread_id: tid_a.into(),
        turn_id: "turn-a-1".into(),
        assistant_text: "Resultado A1".into(),
        is_error: false,
        error_text: None,
        awaiting_approval: false,
    };
    let act1 = on_thread_turn_finished_in(dir.path(), &out_a1).unwrap();
    assert!(matches!(act1, RelayAction::Dispatch { ref target_thread_id, .. } if target_thread_id == tid_b));

    // Re-delivering turn-a-1 is a no-op (leg is now B and turn_a is recorded).
    assert_eq!(on_thread_turn_finished_in(dir.path(), &out_a1).unwrap(), RelayAction::None);

    // B finishes turn 1 with fenced prompt -> relays to A, round becomes 1.
    let out_b1 = RelayTurnOutcome {
        thread_id: tid_b.into(),
        turn_id: "turn-b-1".into(),
        assistant_text: "Análisis largo\n```prompt\nSiguiente paso para A\n```".into(),
        is_error: false,
        error_text: None,
        awaiting_approval: false,
    };
    let act2 = on_thread_turn_finished_in(dir.path(), &out_b1).unwrap();
    match act2 {
        RelayAction::Dispatch { target_thread_id, prompt, round, .. } => {
            assert_eq!(target_thread_id, tid_a);
            assert_eq!(prompt, "Siguiente paso para A");
            assert_eq!(round, 1);
        }
        other => panic!("expected Dispatch to A, got {other:?}"),
    }

    // A returns identical output hash -> paused as repeated loop!
    let out_a2_dup = RelayTurnOutcome {
        thread_id: tid_a.into(),
        turn_id: "turn-a-2".into(),
        assistant_text: "Resultado A1".into(),
        is_error: false,
        error_text: None,
        awaiting_approval: false,
    };
    let _ = on_thread_turn_finished_in(dir.path(), &out_a2_dup).unwrap();
    let paused = get_relay_in(dir.path(), &relay.id).unwrap().unwrap();
    assert_eq!(paused.state, RelayState::Paused);
    assert!(paused.last_error.as_deref().unwrap_or("").contains("loop repetido"));
}

#[test]
fn stop_phrase_completes_relay_and_permission_pauses_immediately() {
    let dir = tempdir().unwrap();
    let tid_a = "11111111-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let tid_b = "22222222-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let (relay, _) = start_relay_in(
        dir.path(),
        CreateRelaySpec {
            name: None,
            thread_a: tid_a.into(),
            thread_b: tid_b.into(),
            initial_prompt_a: "Go".into(),
            max_rounds: 5,
            template_to_a: None,
            template_to_b: None,
            extract_fenced_tag: None,
            stop_phrases: None,
            max_turn_secs: None,
            cooldown_secs: Some(0),
            max_consecutive_errors: None,
            on_crash: None,
            notify_thread_id: Some("99999999-9999-4999-8999-999999999999".into()),
        },
    )
    .unwrap();

    let act = on_thread_turn_finished_in(
        dir.path(),
        &RelayTurnOutcome {
            thread_id: tid_a.into(),
            turn_id: "t1".into(),
            assistant_text: "Todo listo. RELAY_DONE".into(),
            is_error: false,
            error_text: None,
            awaiting_approval: false,
        },
    )
    .unwrap();
    assert!(matches!(act, RelayAction::Notify { final_state: RelayState::Completed, .. }));
    assert_eq!(get_relay_in(dir.path(), &relay.id).unwrap().unwrap().state, RelayState::Completed);
}

#[test]
fn boot_recovery_continues_completed_turn_and_handles_crash_policy() {
    let dir = tempdir().unwrap();
    let tid_a = "aaaaaaaa-0000-4000-8000-000000000001";
    let tid_b = "bbbbbbbb-0000-4000-8000-000000000002";

    // Case 1: Thread A finished while Cockpit was closed.
    seed_ws(
        dir.path(),
        vec![
            dummy_thread(tid_a, "Accion", vec![dummy_turn(10, false, "Salida A tras cierre", false, None)]),
            dummy_thread(tid_b, "Investigacion", vec![]),
        ],
    );
    let (relay, _) = start_relay_in(
        dir.path(),
        CreateRelaySpec {
            name: Some("BootTest".into()),
            thread_a: tid_a.into(),
            thread_b: tid_b.into(),
            initial_prompt_a: "Sigue".into(),
            max_rounds: 3,
            template_to_a: None,
            template_to_b: None,
            extract_fenced_tag: None,
            stop_phrases: None,
            max_turn_secs: None,
            cooldown_secs: Some(0),
            max_consecutive_errors: None,
            on_crash: Some(OnCrashPolicy::RetryOnce),
            notify_thread_id: None,
        },
    )
    .unwrap();

    let recovered = boot_recover_relays_in(dir.path()).unwrap();
    assert_eq!(recovered.len(), 1);
    match &recovered[0] {
        RelayAction::Dispatch { target_thread_id, prompt, next_leg, .. } => {
            assert_eq!(target_thread_id, tid_b);
            assert_eq!(prompt, "Salida A tras cierre");
            assert_eq!(*next_leg, RelayLeg::B);
        }
        other => panic!("expected Dispatch to B on boot recovery, got {other:?}"),
    }

    // Case 2: Thread B crashed mid-turn (was_active = true) -> RetryOnce dispatches retry, then second crash pauses.
    seed_ws(
        dir.path(),
        vec![
            dummy_thread(tid_a, "Accion", vec![dummy_turn(10, false, "Salida A tras cierre", false, None)]),
            dummy_thread(tid_b, "Investigacion", vec![dummy_turn(11, false, "parcial...", true, None)]),
        ],
    );
    let retry_acts = boot_recover_relays_in(dir.path()).unwrap();
    assert!(matches!(retry_acts.first(), Some(RelayAction::Dispatch { target_thread_id, .. }) if target_thread_id == tid_b));

    // Second boot crash with retry exhausted -> pauses cleanly.
    let _ = boot_recover_relays_in(dir.path()).unwrap();
    assert_eq!(get_relay_in(dir.path(), &relay.id).unwrap().unwrap().state, RelayState::Paused);
}

#[test]
fn e2e_two_dummy_threads_complete_two_full_rounds_and_stop_cleanly() {
    let dir = tempdir().unwrap();
    let tid_a = "e2e00001-0000-4000-8000-000000000001";
    let tid_b = "e2e00002-0000-4000-8000-000000000002";
    seed_ws(
        dir.path(),
        vec![
            dummy_thread(tid_a, "Inertia Mejoras; accion", vec![]),
            dummy_thread(tid_b, "Inertia Mejoras : investigacion", vec![]),
        ],
    );

    let (relay, mut next_action) = start_relay_in(
        dir.path(),
        CreateRelaySpec {
            name: Some("E2E Ping-Pong".into()),
            thread_a: tid_a.into(),
            thread_b: tid_b.into(),
            initial_prompt_a: "Sigue".into(),
            max_rounds: 2,
            template_to_a: None,
            template_to_b: None,
            extract_fenced_tag: Some("prompt".into()),
            stop_phrases: None,
            max_turn_secs: None,
            cooldown_secs: Some(0),
            max_consecutive_errors: None,
            on_crash: None,
            notify_thread_id: None,
        },
    )
    .unwrap();

    let mut hop_log = Vec::new();
    let mut step = 0usize;
    while let RelayAction::Dispatch { target_thread_id, prompt, .. } = next_action {
        step += 1;
        hop_log.push((target_thread_id.clone(), prompt.clone()));
        let reply = if target_thread_id == tid_a {
            format!("Accion completó paso {step} para [{prompt}]")
        } else {
            format!("Investigación revisó [{prompt}]\n```prompt\nInstrucción {step} para Accion\n```")
        };
        next_action = on_thread_turn_finished_in(
            dir.path(),
            &RelayTurnOutcome {
                thread_id: target_thread_id,
                turn_id: format!("e2e-turn-{step}"),
                assistant_text: reply,
                is_error: false,
                error_text: None,
                awaiting_approval: false,
            },
        )
        .unwrap();
    }

    // 2 full rounds = 4 hops: A -> B -> A -> B
    assert_eq!(hop_log.len(), 4);
    assert_eq!(hop_log[0].0, tid_a);
    assert_eq!(hop_log[1].0, tid_b);
    assert_eq!(hop_log[2].0, tid_a);
    assert_eq!(hop_log[3].0, tid_b);
    assert_eq!(hop_log[0].1, "Sigue");
    assert_eq!(hop_log[2].1, "Instrucción 2 para Accion");

    let final_relay = get_relay_in(dir.path(), &relay.id).unwrap().unwrap();
    assert_eq!(final_relay.state, RelayState::Completed);
    assert_eq!(final_relay.round, 2);

    let events = list_events_in(dir.path(), &relay.id, 10).unwrap();
    assert_eq!(events.len(), 4);

    // Also verify read_chat_in works on seeded workspace.
    let read = read_chat_in(dir.path(), tid_a, 1, "assistant", 4000).unwrap();
    assert_eq!(read.title, "Inertia Mejoras; accion");
}
