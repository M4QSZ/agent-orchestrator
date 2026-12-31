//! Pruebas unitarias de delegación de subagentes, reportes y resolución de alias.

use super::*;
use orchestrator_core::AgentKind;

#[test]
fn coordinator_policy_covers_discovery_direct_calls_batches_and_hooks() {
    let catalog = |depth| tool_definitions_for_depth_full(false, depth).into_iter()
        .map(|t| t["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let plain = catalog(0);
    assert!(plain.iter().any(|name| name == "cockpit_tasks"));
    for name in ["cockpit_delegate_agent", "cockpit_offload", "cockpit_open_chat",
        "cockpit_message_peer", "cockpit_ask_oracle", "cockpit_gemini_plan",
        "cockpit_retrace", "cockpit_benchmark_models"] {
        assert!(!plain.iter().any(|n| n == name));
        let blocked = dispatch_tool_with_depth(name, &json!({"action":"dispatch"}), false, 0);
        assert!(blocked["content"][0]["text"].as_str().unwrap().contains("Coordinator disabled"));
    }
    let search = handle_tool_search(&json!({"query":"cockpit_delegate_agent"}), false, 0);
    assert!(!search["content"][0]["text"].as_str().unwrap().contains("cockpit_delegate_agent"));
    let batch = handle_batch(&json!({"steps":[{"tool":"cockpit_delegate_agent","args":{}}]}), false, 0);
    assert_eq!(batch["isError"], true);
    assert!(batch["content"][0]["text"].as_str().unwrap().contains("Coordinator disabled"));
    TEST_COORDINATOR.with(|flag| {
        flag.set(true);
        assert!(catalog(0).iter().any(|n| n == "cockpit_delegate_agent"));
        assert!(!catalog(1).iter().any(|n| coordinator_tool(n)));
        assert_eq!(call_tool_from_hook("cockpit_delegate_agent", &json!({}))["isError"], true);
        with_remote_run_for_test(true, || assert!(!coordination_allowed(0)));
        flag.set(false);
    });
}

#[test]
fn all_four_engines_keep_the_explicit_model_and_same_project_scope() {
    for (engine, kind) in [("claude", AgentKind::ClaudeCode), ("codex", AgentKind::CodexCli),
        ("agy", AgentKind::Antigravity), ("opencode", AgentKind::OpenCode)] {
        assert_eq!(parse_delegate_target(engine, Some("example-model")).unwrap(), (kind, "example-model".into()));
    }
    let dir = tempfile::tempdir().unwrap();
    let other_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("child")).unwrap();
    assert_eq!(delegate_project(dir.path(), Some(".")).unwrap(), dir.path());
    assert_eq!(
        delegate_project(dir.path(), Some("child")).unwrap().canonicalize().unwrap(),
        dir.path().join("child").canonicalize().unwrap()
    );
    assert!(delegate_project(dir.path(), Some("..")).is_err());
    assert!(delegate_project(dir.path(), Some(&other_dir.path().to_string_lossy())).is_err());

    assert_eq!(parse_delegate_target("gpt", None).unwrap().0, AgentKind::CodexCli);
    assert_eq!(parse_delegate_target("gemini", None).unwrap().0, AgentKind::Antigravity);
    assert_eq!(normalize_antigravity_delegate_model("gemini-4-hydrogen", &[]), "gemini-4-hydrogen-medium");
    assert_eq!(normalize_antigravity_delegate_model("gemini-4-hydrogen-high", &[]), "gemini-4-hydrogen-high");
    assert_eq!(normalize_antigravity_delegate_model("example-model", &[]), "example-model");

    // Short model aliases resolve cleanly with engine inference and explicit engine override.
    assert_eq!(resolve_delegate_model_alias("auto", "hydrogen"), ("antigravity".into(), "gemini-4-hydrogen-medium".into()));
    assert_eq!(resolve_delegate_model_alias("auto", "hydrogen-low"), ("antigravity".into(), "gemini-4-hydrogen-low".into()));
    assert_eq!(resolve_delegate_model_alias("auto", "neon"), ("antigravity".into(), "gemini-4-neon-medium".into()));
    assert_eq!(resolve_delegate_model_alias("auto", "opus"), ("claude".into(), "claude-opus-5-5".into()));
    assert_eq!(resolve_delegate_model_alias("antigravity", "opus"), ("antigravity".into(), "claude-opus-5-5-medium".into()));
    assert_eq!(resolve_delegate_model_alias("auto", "sol"), ("codex".into(), "gpt-6.2-sol".into()));

    // Capture paths (`media_0.jpg`) are always prioritized and never truncated behind 8 other files.
    let mut many_files: Vec<String> = (0..10).map(|i| format!("src/file_{i}.rs")).collect();
    many_files.push("C:/Users/demo/AppData/Local/Temp/media_0.jpg".into());
    let cap_report = format_delegated_report(
        "[Subagente: Antigravity (gemini-4-hydrogen-medium) · modo: solo lectura · 10ms]",
        true,
        &agent_runner::DelegatedResult {
            output: "Capturado".into(),
            exit_code: Some(0),
            analyzed_files: many_files,
            ..Default::default()
        },
    );
    assert!(cap_report.contains("C:/Users/demo/AppData/Local/Temp/media_0.jpg"));
    assert!(cap_report.contains("(+2)"));

    // Background delegate jobs persist and are queryable through `cockpit_tasks`.
    let test_id = format!("bg-test{}", std::process::id());
    save_bg_delegate_job(&BackgroundDelegateJob {
        task_id: test_id.clone(),
        status: "completed".into(),
        engine: "Antigravity".into(),
        model: "gemini-4-hydrogen-medium".into(),
        mode: "edición".into(),
        working_dir: ".".into(),
        task_preview: "Render test".into(),
        started_at_utc: 1,
        finished_at_utc: Some(2),
        elapsed_ms: Some(1200),
        timeout_secs: 300,
        ok: Some(true),
        report: Some("OK media_0.jpg".into()),
        modified_files: Vec::new(),
        analyzed_files: vec!["C:/tmp/media_0.jpg".into()],
        tool_steps: Vec::new(),
        input_tokens: 100,
        output_tokens: 20,
        owner_pid: Some(std::process::id()),
        run_id: Some(format!("run-test-{}", std::process::id())),
    });
    let got = handle_cockpit_tasks(&json!({"action": "get", "id": test_id}), 0);
    let txt = got["content"][0]["text"].as_str().unwrap();
    assert!(txt.contains("OK media_0.jpg"));

    // Polling two bg delegates back-to-back must NOT trip LoopGuard (period-2 false positive fix).
    let _guard = compact_status_tests::loop_guard_test_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    reset_session_loop_guard();
    for _ in 0..3 {
        let p1 = call_tool("cockpit_tasks", &json!({"action": "delegate_status", "id": test_id}), false);
        assert_ne!(p1.get("isError").and_then(Value::as_bool), Some(true), "p1={p1}");
        let p2 = call_tool("cockpit_tasks", &json!({"action": "delegate_status", "id": "bg-other"}), false);
        assert!(!p2["content"][0]["text"].as_str().unwrap().contains("LoopGuard TRIPPED"));
    }
    let multi = call_tool(
        "cockpit_tasks",
        &json!({"action": "delegate_status", "ids": [test_id, "bg-missing"]}),
        false,
    );
    let multi_txt = multi["content"][0]["text"].as_str().unwrap();
    assert!(multi_txt.contains("OK media_0.jpg") && multi_txt.contains("not_found"));

    // Coordinator can live-steer a running background delegate via `cockpit_tasks(action: "delegate_steer")`.
    let running_id = format!("bg-runsteer{}", std::process::id());
    let running_run_id = format!("run-steer-{}", std::process::id());
    let running_inbox = crate::coordination::subagent_steer_inbox_key(&running_run_id);
    let _ = crate::coordination::read_peer_messages(&running_inbox, true);
    save_bg_delegate_job(&BackgroundDelegateJob {
        task_id: running_id.clone(),
        status: "running".into(),
        engine: "Antigravity".into(),
        model: "gemini-4-neon-medium".into(),
        mode: "solo lectura".into(),
        working_dir: ".".into(),
        task_preview: "Inspect header".into(),
        started_at_utc: chrono::Utc::now().timestamp(),
        finished_at_utc: None,
        elapsed_ms: None,
        timeout_secs: 300,
        ok: None,
        report: None,
        modified_files: Vec::new(),
        analyzed_files: Vec::new(),
        tool_steps: Vec::new(),
        input_tokens: 0,
        output_tokens: 0,
        owner_pid: Some(std::process::id()),
        run_id: Some(running_run_id.clone()),
    });
    let steered = handle_cockpit_tasks(
        &json!({
            "action": "delegate_steer",
            "id": running_id,
            "message": "Revisa también los tooltips del header"
        }),
        0,
    );
    assert_ne!(steered.get("isError").and_then(Value::as_bool), Some(true), "steered={steered}");
    assert!(steered["content"][0]["text"].as_str().unwrap().contains(&running_run_id));
    let nested_steer = handle_cockpit_tasks(
        &json!({
            "action": "delegate_steer",
            "id": running_id,
            "message": "No permitido"
        }),
        1,
    );
    assert_eq!(nested_steer.get("isError").and_then(Value::as_bool), Some(true));
    let queued = crate::coordination::read_peer_messages(&running_inbox, true);
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].from_thread, "coordinator");
    assert_eq!(queued[0].body, "Revisa también los tooltips del header");
    let _ = std::fs::remove_file(bg_delegate_path(&running_id));
    let _ = std::fs::remove_file(
        crate::skills::app_data_dir()
            .join("peer_inbox")
            .join(format!("subagent_{running_run_id}.steers.json")),
    );

    // Steering an already-interrupted delegate acknowledges gracefully instead of returning an error.
    let stopped_id = format!("bg-stoppedsteer{}", std::process::id());
    save_bg_delegate_job(&BackgroundDelegateJob {
        task_id: stopped_id.clone(),
        status: "interrupted".into(),
        engine: "Codex".into(),
        model: "gpt-6.3-astra".into(),
        mode: "auto".into(),
        working_dir: ".".into(),
        task_preview: "Stopped task".into(),
        started_at_utc: chrono::Utc::now().timestamp(),
        finished_at_utc: Some(chrono::Utc::now().timestamp()),
        elapsed_ms: Some(1200),
        timeout_secs: 300,
        ok: Some(false),
        report: None,
        modified_files: Vec::new(),
        analyzed_files: Vec::new(),
        tool_steps: Vec::new(),
        input_tokens: 0,
        output_tokens: 0,
        owner_pid: None,
        run_id: Some("run-stopped-steer".into()),
    });
    let stopped_steer = handle_cockpit_tasks(
        &json!({
            "action": "delegate_steer",
            "id": stopped_id,
            "message": "STOP NOW"
        }),
        0,
    );
    assert_ne!(stopped_steer.get("isError").and_then(Value::as_bool), Some(true), "stopped_steer={stopped_steer}");
    let stopped_txt = stopped_steer["content"][0]["text"].as_str().unwrap();
    assert!(stopped_txt.contains("\"already_stopped\":true"), "stopped_txt={stopped_txt}");
    let _ = std::fs::remove_file(bg_delegate_path(&stopped_id));

    // Alternating successful external-bridge live audits (e.g. Roblox ui_audit <-> perf_check
    // across external execute_luau edits) must NOT false-positive LoopGuard period-2.
    reset_session_loop_guard();
    let ok_out = json!({ "content": [{ "type": "text", "text": "audit ok" }] });
    let ui_args = json!({ "action": "ui_audit", "datamodel_type": "Client" });
    let perf_args = json!({ "action": "perf_check", "datamodel_type": "Client" });
    for _ in 0..4 {
        let a = apply_loop_guard("cockpit_roblox_audit", &ui_args, ok_out.clone());
        let b = apply_loop_guard("cockpit_roblox_audit", &perf_args, ok_out.clone());
        assert_ne!(a.get("isError").and_then(Value::as_bool), Some(true));
        assert_ne!(b.get("isError").and_then(Value::as_bool), Some(true));
    }
    // Consecutive errors on external-bridge probes MUST still trigger LoopGuard (not bypassed).
    let err_out = err_text("Studio disconnected".into());
    let _ = apply_loop_guard("cockpit_roblox_audit", &ui_args, err_out.clone());
    let _ = apply_loop_guard("cockpit_roblox_audit", &ui_args, err_out.clone());
    let degraded = apply_loop_guard("cockpit_roblox_audit", &ui_args, err_out.clone());
    assert!(
        degraded["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("[LoopGuard DEGRADED]"),
        "degraded={degraded}"
    );
    let tripped = apply_loop_guard("cockpit_roblox_audit", &perf_args, err_out);
    assert!(
        tripped["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("[LoopGuard TRIPPED]"),
        "tripped={tripped}"
    );

    // Legitimate repeated build/test waves (`cockpit_resources` -> `pc_run_command_queued(submit)`)
    // across native file edits must NOT false-positive LoopGuard period-3 when succeeding.
    reset_session_loop_guard();
    let res_args = json!({});
    let q1 = json!({"action": "submit", "command": "cargo test -p cluster"});
    let q2 = json!({"action": "submit", "command": "cargo test -p cockpit"});
    for _ in 0..3 {
        let r0 = apply_loop_guard("cockpit_resources", &res_args, ok_out.clone());
        let r1 = apply_loop_guard("pc_run_command_queued", &q1, ok_out.clone());
        let r2 = apply_loop_guard("pc_run_command_queued", &q2, ok_out.clone());
        for r in [r0, r1, r2] {
            assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "r={r}");
            assert!(!r["content"][0]["text"].as_str().unwrap().contains("LoopGuard TRIPPED"));
        }
    }
    reset_session_loop_guard();

    // Dead owner_pid on a persisted "running" job reconciles cleanly to "interrupted".
    let mut orphan = BackgroundDelegateJob {
        task_id: format!("bg-orphan{}", std::process::id()),
        status: "running".into(),
        engine: "Codex CLI".into(),
        model: "gpt-6.2-sol".into(),
        mode: "edición".into(),
        working_dir: ".".into(),
        task_preview: "Interrupted task".into(),
        started_at_utc: 1,
        finished_at_utc: None,
        elapsed_ms: None,
        timeout_secs: 300,
        ok: None,
        report: None,
        modified_files: Vec::new(),
        analyzed_files: Vec::new(),
        tool_steps: Vec::new(),
        input_tokens: 0,
        output_tokens: 0,
        owner_pid: Some(u32::MAX - 7),
        run_id: None,
    };
    assert!(reconcile_orphaned_bg_job(&mut orphan));
    assert_eq!(orphan.status, "interrupted");
    assert_eq!(orphan.ok, Some(false));
    assert!(orphan.report.as_deref().unwrap_or("").contains("Interrumpido"));
    reset_session_loop_guard();
    let _ = std::fs::remove_file(bg_delegate_path(&test_id));

    let report = format_delegated_report(
        "[Subagente: Antigravity (gemini-4-hydrogen-medium) · modo: edición · 1 editados · 10ms · tok: 1 in / 2 out]",
        false,
        &agent_runner::DelegatedResult {
            output: "Listo".into(),
            exit_code: Some(0),
            modified_files: vec!["crates/ui/src/app.rs".into()],
            analyzed_files: vec!["crates/runtime/src/mcp_server.rs".into()],
            tool_steps: vec!["Editando · crates/ui/src/app.rs".into()],
            diff_summary: Some(" crates/ui/src/app.rs | 4 ++--".into()),
            ..Default::default()
        },
    );
    assert!(report.contains("modo: edición"));
    assert!(report.contains("Archivos modificados (1): crates/ui/src/app.rs"));
    assert!(report.contains("Resumen diff:"));
    assert!(report.contains("Archivos revisados (1): crates/runtime/src/mcp_server.rs"));
    assert!(report.contains("Acciones (1): Editando"));
}

#[test]
fn auto_worktree_triggers_only_for_parallel_write_subagents_on_same_repo() {
    let repo = std::path::Path::new("C:/repos/demo");
    let sibling = crate::coordination::ActiveSession {
        run_id: "sub-1".into(),
        thread_id: "t-1".into(),
        parent_run: Some("parent-0".into()),
        title: "Edit backend".into(),
        working_dir: std::path::PathBuf::from("C:/repos/demo/crates/runtime"),
        engine: "codex".into(),
        model: "gpt-6.2-sol".into(),
        pid: 1234,
        started_at: 1,
        heartbeat_at: 1,
        active_files: Vec::new(),
        modified_files: Vec::new(),
        activity: Vec::new(),
        status: "running".into(),
        input_tokens: 0,
        output_tokens: 0,
        result_preview: None,
        prompt_text: String::new(),
        thinking_text: String::new(),
        response_text: String::new(),
    };

    // Idle repo -> no auto-isolation overhead
    assert!(!should_auto_isolate_worktree(false, None, Some(repo), Some("parent-0"), &[]));
    // Sibling write subagent active in same repo -> auto-isolates!
    assert!(should_auto_isolate_worktree(
        false,
        None,
        Some(repo),
        Some("parent-0"),
        std::slice::from_ref(&sibling),
    ));
    // Read-only subagent -> never isolates
    assert!(!should_auto_isolate_worktree(
        true,
        None,
        Some(repo),
        Some("parent-0"),
        std::slice::from_ref(&sibling),
    ));
    // Explicit isolate_worktree=false overrides auto
    assert!(!should_auto_isolate_worktree(
        false,
        Some(false),
        Some(repo),
        Some("parent-0"),
        std::slice::from_ref(&sibling),
    ));
    // Explicit isolate_worktree=true always isolates when writable
    assert!(should_auto_isolate_worktree(false, Some(true), Some(repo), Some("parent-0"), &[]));
}

#[test]
fn extract_delegate_task_accepts_brief_and_common_aliases() {
    assert_eq!(extract_delegate_task(&json!({"task": "Port module"})), Some("Port module"));
    assert_eq!(extract_delegate_task(&json!({"brief": "Goal: Port module"})), Some("Goal: Port module"));
    assert_eq!(extract_delegate_task(&json!({"prompt": "Check tests"})), Some("Check tests"));
    assert_eq!(extract_delegate_task(&json!({"instructions": "Run audit"})), Some("Run audit"));
    assert_eq!(extract_delegate_task(&json!({"description": "Fix bug"})), Some("Fix bug"));
    // Explicit `task` wins over `brief`
    assert_eq!(
        extract_delegate_task(&json!({"task": "Primary", "brief": "Fallback"})),
        Some("Primary")
    );
    // Blank strings are ignored and fall through to next alias
    assert_eq!(
        extract_delegate_task(&json!({"task": "   ", "brief": "Use brief"})),
        Some("Use brief")
    );
    assert_eq!(extract_delegate_task(&json!({"brief": "  "})), None);
    assert_eq!(extract_delegate_task(&json!({})), None);
}

#[test]
fn pc_run_command_queued_infers_action_when_omitted() {
    assert_eq!(
        infer_queued_command_action(&json!({"command": "cargo test"})),
        Some("submit")
    );
    assert_eq!(
        infer_queued_command_action(&json!({"id": "job-42"})),
        Some("status")
    );
    assert_eq!(infer_queued_command_action(&json!({})), Some("list"));
    assert_eq!(
        infer_queued_command_action(&json!({"action": "cancel", "id": "job-42"})),
        Some("cancel")
    );
    // Blank action falls through to inference; explicit action wins over command.
    assert_eq!(
        infer_queued_command_action(&json!({"action": "  ", "command": "cargo check"})),
        Some("submit")
    );
    assert_eq!(
        infer_queued_command_action(&json!({"action": "cancel", "command": "cargo check"})),
        Some("cancel")
    );
}

#[test]
fn subagent_effort_policy_auto_inherit_fixed_and_explicit_override() {
    let routine_code = "Add a helper function and unit test for parsing flags";
    let routine_class = router::classify_prompt(routine_code, false);
    let routine_intent = router::classify_delegate_intent(routine_code, false);
    let expected_routine =
        router::recommend_delegate_effort(routine_code, false, routine_intent, routine_class);

    // "auto" ignores COCKPIT_PIN_EFFORT=xhigh even when pin_model == model.
    assert_eq!(
        resolve_subagent_effort(
            None,
            "auto",
            Some("gpt-6.2-sol"),
            "gpt-6.2-sol",
            Some("xhigh"),
            routine_code,
            false,
            routine_intent,
            routine_class,
        )
        .as_deref(),
        Some(expected_routine)
    );

    // "auto" gives complex architecture / hard code tasks high effort (never capped).
    let arch_task =
        "Refactor and implement distributed backend architecture to fix concurrency race condition";
    let arch_intent = router::classify_delegate_intent(arch_task, false);
    assert_eq!(
        resolve_subagent_effort(
            None,
            "auto",
            Some("gpt-6.2-sol"),
            "gpt-6.2-sol",
            Some("xhigh"),
            arch_task,
            false,
            arch_intent,
            router::TaskClass::DeepArchitecture,
        )
        .as_deref(),
        Some("high")
    );

    // "auto" gives read-only info search low effort even with coordinator pinned to xhigh.
    let search_task = "Find where cockpit_settings is handled";
    assert_eq!(
        resolve_subagent_effort(
            None,
            "auto",
            Some("gpt-6.2-sol"),
            "gpt-6.2-sol",
            Some("xhigh"),
            search_task,
            true,
            router::DelegateIntent::InfoSearch,
            router::TaskClass::Simple,
        )
        .as_deref(),
        Some("low")
    );

    // "inherit" inherits COCKPIT_PIN_EFFORT when pin_model == model.
    assert_eq!(
        resolve_subagent_effort(
            None,
            "inherit",
            Some("gpt-6.2-sol"),
            "gpt-6.2-sol",
            Some("xhigh"),
            routine_code,
            false,
            routine_intent,
            routine_class,
        )
        .as_deref(),
        Some("xhigh")
    );

    // "inherit" falls back to recommend_delegate_effort when pin_model != model.
    assert_eq!(
        resolve_subagent_effort(
            None,
            "inherit",
            Some("claude-opus-5-5"),
            "gpt-6.2-sol",
            Some("xhigh"),
            routine_code,
            false,
            routine_intent,
            routine_class,
        )
        .as_deref(),
        Some(expected_routine)
    );

    // Fixed policy uses that fixed effort.
    assert_eq!(
        resolve_subagent_effort(
            None,
            "high",
            Some("gpt-6.2-sol"),
            "gpt-6.2-sol",
            Some("xhigh"),
            routine_code,
            false,
            routine_intent,
            routine_class,
        )
        .as_deref(),
        Some("high")
    );

    // Explicit effort arg overrides both "auto" and "inherit".
    for policy in ["auto", "inherit", "low"] {
        assert_eq!(
            resolve_subagent_effort(
                Some("max"),
                policy,
                Some("gpt-6.2-sol"),
                "gpt-6.2-sol",
                Some("xhigh"),
                routine_code,
                false,
                routine_intent,
                routine_class,
            )
            .as_deref(),
            Some("max")
        );
    }
}

#[test]
fn format_delegated_report_caps_long_body_with_spill_and_preserves_metadata() {
    let header = "[Subagente: Codex CLI (gpt-6.2-sol) · modo: edición · 10ms]";

    // Short body (<= 2_800 chars) is kept verbatim without spilling.
    let short_body = "Resumen corto de cambios.".to_string();
    let short_report = format_delegated_report(
        header,
        false,
        &agent_runner::DelegatedResult {
            output: short_body.clone(),
            exit_code: Some(0),
            ..Default::default()
        },
    );
    assert!(short_report.contains(&short_body));
    assert!(!short_report.contains("@spill:"));

    // Long body (> 2_800 chars, including UTF-8) spills full text and keeps head+tail + metadata.
    let long_body = format!(
        "INICIO_DEL_REPORTE\n{}\nFIN_DEL_REPORTE",
        "ábcdefghij".repeat(450)
    );
    let long_report = format_delegated_report(
        header,
        false,
        &agent_runner::DelegatedResult {
            output: long_body.clone(),
            exit_code: Some(0),
            runtime_warnings: vec!["[WARN] cuota baja".into()],
            modified_files: vec!["crates/runtime/src/mcp_server/protocol.rs".into()],
            diff_summary: Some(" protocol.rs | 4 ++--".into()),
            analyzed_files: vec![
                "src/a.rs".into(),
                "C:/tmp/capture_media_0.jpg".into(),
            ],
            ..Default::default()
        },
    );
    assert!(long_report.contains("[WARN] cuota baja"));
    assert!(long_report.contains("INICIO_DEL_REPORTE"));
    assert!(long_report.contains("FIN_DEL_REPORTE"));
    assert!(long_report.contains("Archivos modificados (1): crates/runtime/src/mcp_server/protocol.rs"));
    assert!(long_report.contains("Resumen diff:\n protocol.rs | 4 ++--"));
    assert!(long_report.contains("C:/tmp/capture_media_0.jpg"));

    let spill_pos = long_report.find("@spill:").expect("expected @spill:<id> pointer");
    let ticket: String = long_report[spill_pos..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | ':' | '-' | '_'))
        .collect();
    let spill_path = crate::cli_filter::resolve_spill_path(&ticket)
        .expect("spill ticket should resolve to saved file");
    let saved = std::fs::read_to_string(&spill_path).unwrap();
    assert_eq!(saved, long_body);
    assert!(long_report.chars().count() < long_body.chars().count());
}
