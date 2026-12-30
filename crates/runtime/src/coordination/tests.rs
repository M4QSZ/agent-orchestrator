//! Pruebas unitarias para sesiones activas, locks por archivo y mensajería inter-hilo.

use orchestrator_core::{AgentEvent, AgentLaunchSpec};

use super::sessions::session_path;
use super::*;

#[test]
fn separate_run_records_and_file_conflicts() {
    let mut spec = AgentLaunchSpec::new(
        orchestrator_core::AgentKind::CodexCli,
        "task",
        std::env::temp_dir(),
    );
    spec.env
        .push(("COCKPIT_THREAD_ID".into(), spec.id.to_string()));
    begin(&spec);
    let p = std::env::temp_dir().join(format!("file-{}.rs", spec.id));
    observe(&AgentEvent::FileTouched {
        agent_id: spec.id,
        path: p.to_string_lossy().into(),
        modified: true,
        snippet: None,
        timestamp: chrono::Utc::now(),
    });
    assert!(conflict(&p, "other").is_some());
    assert!(conflict(&p, &spec.id.to_string()).is_none());
    finish(&spec.id.to_string(), true);
    assert!(conflict(&p, "other").is_none());
    let _ = std::fs::remove_file(session_path(&spec.id.to_string()));
}

#[test]
fn record_file_touch_updates_active_and_modified_lists() {
    let spec = AgentLaunchSpec::new(
        orchestrator_core::AgentKind::Antigravity,
        "task",
        std::env::temp_dir(),
    );
    let id = spec.id.to_string();
    begin(&spec);
    let read_path = std::env::temp_dir().join(format!("read-{}.rs", spec.id));
    let edit_path = std::env::temp_dir().join(format!("edit-{}.rs", spec.id));
    record_file_touch(&id, &read_path, false);
    record_file_touch(&id, &edit_path, true);
    record_file_touch(&id, &edit_path, true);
    let sess = session(&id).expect("session must exist");
    assert_eq!(sess.active_files.len(), 2);
    assert_eq!(sess.modified_files.len(), 1);
    assert!(sess.modified_files[0].contains(&format!("edit-{}", spec.id)));
    let _ = std::fs::remove_file(session_path(&id));
}

#[test]
fn exclusive_file_lock_blocks_other_thread_unless_overridden_or_released() {
    let f = std::env::temp_dir().join(format!("lock-test-{}.rs", std::process::id()));
    let t1 = format!("thread-a-{}", std::process::id());
    let t2 = format!("thread-b-{}", std::process::id());
    assert!(acquire_file_lock(&f, &t1, "run1", "codex", 60, false).is_ok());
    assert!(acquire_file_lock(&f, &t1, "run1", "codex", 60, false).is_ok());
    let blocked = acquire_file_lock(&f, &t2, "run2", "claude", 60, false);
    assert!(blocked.is_err());
    assert_eq!(blocked.unwrap_err().owner_thread, t1);
    assert!(acquire_file_lock(&f, &t2, "run2", "claude", 60, true).is_ok());
    release_file_lock(&f, &t2);
    assert!(acquire_file_lock(&f, &t1, "run1", "codex", 60, false).is_ok());
    release_all_locks_for_thread(&t1);
}

#[test]
fn peer_messages_roundtrip_and_consume() {
    let target = format!("peer-inbox-test-{}", std::process::id());
    let _ = read_peer_messages(&target, true);
    let sent =
        send_peer_message("sender-1", &target, "handoff", "API ready in router.rs").unwrap();
    assert_eq!(sent.to_thread, target);
    let peeked = read_peer_messages(&target, false);
    assert_eq!(peeked.len(), 1);
    assert_eq!(peeked[0].body, "API ready in router.rs");
    let consumed = read_peer_messages(&target, true);
    assert_eq!(consumed.len(), 1);
    assert!(read_peer_messages(&target, false).is_empty());

    mark_steer_seen(&target, "MCP · fs_patch", 1);
    let receipt = take_steer_receipt(&target).expect("must return steer receipt");
    assert_eq!(receipt.via, "MCP · fs_patch");
    assert_eq!(receipt.count, 1);
    assert!(take_steer_receipt(&target).is_none());
}

#[test]
fn live_corrections_preserve_the_full_message_and_only_restore_the_matching_legacy_preview() {
    let prefix = "ñ".repeat(2_000);
    let full = format!("{prefix}FIN\n\n[Adjuntos en vivo: `ficticio.png`]");
    send_peer_message("user", "chat-a", "steer", &full).unwrap();
    send_peer_message("chat-b", "chat-a", "note", &full).unwrap();
    let mut inbox = read_peer_messages("chat-a", true);
    assert_eq!(inbox[0].body, full);
    assert_eq!(inbox[1].body, prefix);
    assert!(!inbox[1].restore_steer_body("chat-a", &full));
    inbox[0].body = prefix.clone();
    assert!(!inbox[0].restore_steer_body("chat-b", &full));
    assert!(!inbox[0].restore_steer_body("chat-a", &format!("{prefix}OTRO")));
    assert_eq!(inbox[0].body, prefix);
    assert!(inbox[0].restore_steer_body("chat-a", &full));
    assert_eq!(inbox[0].body, full);
}

#[test]
fn subagent_session_strips_delegation_wrapper_and_captures_live_chat_stream() {
    let wrapped = "[Solo lectura · proyecto activo] Si no se indica un formato, responde breve. Para archivos usa read_file o call_mcp_tool(ServerName:\"cockpit\", ToolName:\"cockpit_execute\", Arguments:{tool:\"fs_fast_context\"|\"fs_read_range\"|\"fs_search\"|\"fs_tree\", args:{...}}). No ejecutes comandos. Si te bloquea un error o falta de acceso, empieza la respuesta final con [COCKPIT_BLOCKED] y explica la causa.\n\nRevisa el módulo de physics y lista bugs.";
    assert_eq!(
        clean_subagent_prompt(wrapped),
        "Revisa el módulo de physics y lista bugs."
    );
    assert_eq!(
        clean_subagent_title(wrapped),
        "Revisa el módulo de physics y lista bugs."
    );

    let spec = AgentLaunchSpec::new(
        orchestrator_core::AgentKind::Antigravity,
        wrapped,
        std::env::temp_dir(),
    );
    let id = spec.id.to_string();
    begin(&spec);
    observe(&AgentEvent::ThinkingDelta {
        agent_id: spec.id,
        thought: "Revisando normals.rs...".into(),
        timestamp: chrono::Utc::now(),
    });
    observe(&AgentEvent::MarkdownDelta {
        agent_id: spec.id,
        markdown: "## Hallazgos\n- Bug en `normals.rs`".into(),
        timestamp: chrono::Utc::now(),
    });
    let live = session(&id).expect("live session");
    assert_eq!(live.prompt_text, "Revisa el módulo de physics y lista bugs.");
    assert_eq!(live.thinking_text, "Revisando normals.rs...");
    assert_eq!(live.response_text, "## Hallazgos\n- Bug en `normals.rs`");
    finish_with_preview(&id, true, Some("## Hallazgos\n- Bug en `normals.rs`\n- Fix aplicado".into()));
    let done = session(&id).expect("finished session");
    assert!(done.response_text.contains("Fix aplicado"));
    let _ = std::fs::remove_file(session_path(&id));
}

#[test]
fn subagent_steer_roundtrip_tracks_user_and_coordinator_and_seen_receipts() {
    let run_id = format!("sub-steer-test-{}", std::process::id());
    let inbox_key = subagent_steer_inbox_key(&run_id);
    let _ = read_peer_messages(&inbox_key, true);

    let s1 = send_subagent_steer(&run_id, "user", "No toques animations.rs").unwrap();
    let s2 = send_subagent_steer(&run_id, "coordinator", "Céntrate solo en el header").unwrap();
    assert_eq!(s1.from, "user");
    assert_eq!(s2.from, "coordinator");
    assert!(s1.seen_at.is_none());

    let pending = read_peer_messages(&inbox_key, false);
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].from_thread, "user");
    assert_eq!(pending[1].from_thread, "coordinator");

    let log_before = read_subagent_steers(&run_id);
    assert!(log_before.iter().any(|s| s.id == s1.id && s.seen_at.is_none()));
    assert!(log_before.iter().any(|s| s.id == s2.id && s.seen_at.is_none()));

    mark_subagent_steers_seen(&run_id, "MCP · fs_read_range");
    let log_after = read_subagent_steers(&run_id);
    assert!(log_after.iter().all(|s| s.seen_at.is_some()));
    assert!(
        log_after
            .iter()
            .any(|s| s.seen_via.as_deref() == Some("MCP · fs_read_range"))
    );

    let _ = read_peer_messages(&inbox_key, true);
    let _ = take_steer_receipt(&inbox_key);
    let _ = std::fs::remove_file(
        crate::skills::app_data_dir()
            .join("peer_inbox")
            .join(format!("subagent_{run_id}.steers.json")),
    );
}

#[test]
fn cancel_delegated_sessions_marks_interrupted_and_blocks_success_overwrite() {
    use orchestrator_core::{AgentId, AgentKind, AgentLaunchSpec};

    let tid_a = format!("thread-cancel-a-{}", AgentId::new());
    let tid_b = format!("thread-cancel-b-{}", AgentId::new());
    let parent_run = AgentId::new().to_string();

    let mut sub_match = AgentLaunchSpec::new(AgentKind::CodexCli, "worker a", PathBuf::from("."));
    sub_match.env.push(("COCKPIT_THREAD_ID".into(), tid_a.clone()));
    sub_match.env.push(("COCKPIT_PARENT_RUN".into(), parent_run.clone()));

    let mut sub_other = AgentLaunchSpec::new(AgentKind::CodexCli, "worker b", PathBuf::from("."));
    sub_other.env.push(("COCKPIT_THREAD_ID".into(), tid_b.clone()));
    sub_other.env.push(("COCKPIT_PARENT_RUN".into(), AgentId::new().to_string()));

    let sub_match_id = sub_match.id.to_string();
    let sub_other_id = sub_other.id.to_string();

    // Use pid=0 so the test does not attempt to signal any OS process.
    begin_with_pid(&sub_match, 0);
    begin_with_pid(&sub_other, 0);

    let cancelled = cancel_delegated_sessions_for_thread(
        Some(&tid_a),
        Some(&parent_run),
        "Detenido al parar el agente principal",
    );
    assert_eq!(cancelled, vec![sub_match_id.clone()]);
    assert!(is_cancel_requested(&sub_match_id));
    assert!(!is_cancel_requested(&sub_other_id));

    let s_match = session(&sub_match_id).expect("matched subagent session");
    assert_eq!(s_match.status, "Interrumpido");
    let s_other = session(&sub_other_id).expect("other subagent session");
    assert_eq!(s_other.status, "Trabajando");

    // Owning worker finalizing with success=true must stay Interrumpido and clear the marker.
    finish_with_preview(&sub_match_id, true, Some("late output".into()));
    assert!(!is_cancel_requested(&sub_match_id));
    let s_after = session(&sub_match_id).expect("subagent session after finalize");
    assert_eq!(s_after.status, "Interrumpido");

    finish(&sub_other_id, true);
    let _ = std::fs::remove_file(sessions::session_path(&sub_match_id));
    let _ = std::fs::remove_file(sessions::session_path(&sub_other_id));
}

#[test]
fn purge_session_artifacts_removes_finished_subagent_files_and_keeps_running() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("active_sessions");
    let inbox = dir.path().join("peer_inbox");
    let bg = dir.path().join("bg_delegates");
    std::fs::create_dir_all(&active).unwrap();
    std::fs::create_dir_all(&inbox).unwrap();
    std::fs::create_dir_all(&bg).unwrap();

    let done_sess = ActiveSession {
        run_id: "sub-done-1".into(),
        thread_id: "t1".into(),
        parent_run: Some("parent-1".into()),
        title: "Done".into(),
        working_dir: PathBuf::from("."),
        engine: "Codex".into(),
        model: "gpt-6".into(),
        pid: 0,
        started_at: 1,
        heartbeat_at: 2,
        active_files: vec![],
        modified_files: vec![],
        activity: vec![],
        status: "Listo".into(),
        input_tokens: 0,
        output_tokens: 0,
        result_preview: None,
        prompt_text: String::new(),
        thinking_text: String::new(),
        response_text: String::new(),
    };
    let mut live_sess = done_sess.clone();
    live_sess.run_id = "sub-live-1".into();
    live_sess.status = "Trabajando".into();

    std::fs::write(
        active.join("sub-done-1.json"),
        serde_json::to_vec(&done_sess).unwrap(),
    )
    .unwrap();
    std::fs::write(
        active.join("sub-live-1.json"),
        serde_json::to_vec(&live_sess).unwrap(),
    )
    .unwrap();
    std::fs::write(inbox.join("subagent_sub-done-1.steers.json"), "[]").unwrap();
    std::fs::write(
        bg.join("bg-111.json"),
        r#"{"task_id":"bg-111","run_id":"sub-done-1","status":"completed"}"#,
    )
    .unwrap();
    std::fs::write(
        bg.join("bg-222.json"),
        r#"{"task_id":"bg-222","run_id":"sub-live-1","status":"running"}"#,
    )
    .unwrap();

    let removed = purge_session_artifacts_in(
        dir.path(),
        &["sub-done-1".to_string(), "sub-live-1".to_string()],
    );
    assert_eq!(removed, 2, "must remove finished active_session and bg_delegate");
    assert!(!active.join("sub-done-1.json").exists());
    assert!(!inbox.join("subagent_sub-done-1.steers.json").exists());
    assert!(!bg.join("bg-111.json").exists());
    assert!(active.join("sub-live-1.json").exists());
    assert!(bg.join("bg-222.json").exists());
}
