//! Pruebas unitarias de almacenamiento dividido, recuperación ante apagón, CLIs y espejos.

use orchestrator_core::AgentKind;

use super::*;

fn sample_turn(id: usize, is_user: bool, txt: &str, kind: AgentKind, model: &str) -> SavedTurn {
    SavedTurn {
        id,
        is_user,
        user_text: if is_user { txt.into() } else { String::new() },
        attachments: vec![],
        markdown_text: if is_user { String::new() } else { txt.into() },
        kind,
        model_label: model.into(),
        working_dir: "C:/repo".into(),
        was_active: false,
        thinking_text: String::new(),
        analyzed_files: vec![],
        modified_files: vec![],
        tools: vec![],
        usage: SavedUsageTotals::default(),
        error_text: None,
        task_plan: None,
        starred: false,
    }
}

fn sample_thread(id: &str, title: &str, kind: AgentKind, model: &str, turns: Vec<SavedTurn>) -> SavedThread {
    SavedThread {
        id: id.into(),
        title: title.into(),
        working_dir: "C:/repo".into(),
        last_kind: kind,
        last_model_label: model.into(),
        model_selection: None,
        permission_profile: None,
        cli_sessions: [None, None, None, None],
        cli_synced_turns: [0; 4],
        cli_epoch_start: [0; 4],
        cli_epoch_lean: [false; 4],
        compact_pending: false,
        draft_text: String::new(),
        queue_paused: false,
        queued_prompts: vec![],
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

#[test]
fn split_workspace_index_and_append_only_session_jsonl_roundtrip() {
    let dir = std::env::temp_dir().join(format!("cockpit-split-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let make_turn = |id: usize| SavedTurn {
        id,
        is_user: id % 2 == 0,
        user_text: format!("prompt {id}"),
        attachments: vec![],
        markdown_text: format!("reply {id}"),
        kind: AgentKind::CodexCli,
        model_label: "GPT-6".into(),
        working_dir: "C:/repo".into(),
        was_active: false,
        thinking_text: String::new(),
        analyzed_files: vec![],
        modified_files: vec![],
        tools: vec![],
        usage: SavedUsageTotals::default(),
        error_text: None,
        task_plan: None,
        starred: false,
    };

    let mut st = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads: vec![sample_thread(
            "t-split-1",
            "Split test",
            AgentKind::CodexCli,
            "GPT-6",
            vec![make_turn(0), make_turn(1)],
        )],
        ..Default::default()
    };

    let mut cache = std::collections::HashMap::new();
    save_split_workspace_state_in(&dir, &st, false, Some(&mut cache)).unwrap();
    assert!(dir.join("workspace_index.json").is_file());
    assert!(dir.join("sessions").join("t-split-1.jsonl").is_file());

    st.threads[0].turns.push(make_turn(2));
    save_split_workspace_state_in(&dir, &st, false, Some(&mut cache)).unwrap();

    let loaded = load_workspace_state_in(&dir).expect("must load split state");
    assert_eq!(loaded.threads.len(), 1);
    assert_eq!(loaded.threads[0].turns.len(), 3);
    assert_eq!(loaded.threads[0].turns[2].markdown_text, "reply 2");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_workspace_index_recovers_from_bak_and_orphan_sessions_without_data_loss() {
    let dir = std::env::temp_dir().join(format!("cockpit-recover-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let make_turn = |id: usize, text: &str| SavedTurn {
        id,
        is_user: id % 2 == 0,
        user_text: text.into(),
        attachments: vec![],
        markdown_text: format!("resp {id}"),
        kind: AgentKind::Antigravity,
        model_label: "Gemini 4 Neon".into(),
        working_dir: "C:/repo".into(),
        was_active: false,
        thinking_text: String::new(),
        analyzed_files: vec![],
        modified_files: vec![],
        tools: vec![],
        usage: SavedUsageTotals::default(),
        error_text: None,
        task_plan: None,
        starred: false,
    };

    let st1 = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads: vec![sample_thread(
            "t1",
            "First",
            AgentKind::Antigravity,
            "Gemini 4 Neon",
            vec![make_turn(0, "hola")],
        )],
        ..Default::default()
    };
    save_split_workspace_state_in(&dir, &st1, true, None).unwrap();

    let st2 = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads: vec![
            sample_thread(
                "t1",
                "First",
                AgentKind::Antigravity,
                "Gemini 4 Neon",
                vec![make_turn(0, "hola"), make_turn(1, "ok")],
            ),
            sample_thread(
                "t2",
                "Second",
                AgentKind::Antigravity,
                "Gemini 4 Neon",
                vec![make_turn(0, "nuevo chat")],
            ),
        ],
        ..Default::default()
    };
    save_split_workspace_state_in(&dir, &st2, true, None).unwrap();
    assert!(workspace_index_bak_path_in(&dir).is_file());

    // Simular apagón eléctrico dejando `workspace_index.json` lleno de ceros.
    std::fs::write(dir.join("workspace_index.json"), vec![0u8; 512]).unwrap();

    let loaded = load_workspace_state_in(&dir).expect("must recover from .bak + sessions/");
    assert_eq!(loaded.threads.len(), 2);
    let t1 = loaded.threads.iter().find(|t| t.id == "t1").unwrap();
    assert_eq!(t1.turns.len(), 2);
    let t2 = loaded.threads.iter().find(|t| t.id == "t2").unwrap();
    assert_eq!(t2.turns.len(), 1);
    assert_eq!(t2.title, "nuevo chat");

    save_split_workspace_state_in(&dir, &st1, true, None).unwrap();
    assert!(!sessions_dir_in(&dir).join("t2.jsonl").exists());
    assert!(sessions_trash_dir_in(&dir).join("t2.jsonl").is_file());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recover_cli_threads_parses_agy_codex_claude_and_trash_without_duplicates() {
    let dir = std::env::temp_dir().join(format!("cockpit-clirec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let app_dir = dir.join("app");
    let home_dir = dir.join("home");

    let agy_tr = home_dir
        .join(".gemini")
        .join("antigravity-cli")
        .join("brain")
        .join("agy-conv-1")
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl");
    std::fs::create_dir_all(agy_tr.parent().unwrap()).unwrap();
    let pad = " ".repeat(4200);
    let agy_lines = format!(
        "{{\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"<USER_REQUEST>\\nHola mundo 3D\\n[Caveman] short{pad}\"}}\n\
         {{\"type\":\"PLANNER_RESPONSE\",\"model\":\"gemini-4-neon-high\",\"content\":\"Respuesta 1\"}}\n\
         {{\"type\":\"USER_INPUT\",\"source\":\"USER_EXPLICIT\",\"content\":\"Sigue con Blender\"}}\n\
         {{\"type\":\"PLANNER_RESPONSE\",\"model\":\"gemini-4-neon-high\",\"content\":\"Respuesta 2\"}}\n"
    );
    std::fs::write(&agy_tr, agy_lines).unwrap();

    let codex_tr = home_dir
        .join(".codex")
        .join("sessions")
        .join("2026")
        .join("11")
        .join("rollout-codex-1.jsonl");
    std::fs::create_dir_all(codex_tr.parent().unwrap()).unwrap();
    let codex_lines = format!(
        "{{\"type\":\"session_meta\",\"payload\":{{\"session_id\":\"codex-1\",\"cwd\":\"C:/repo\"}}}}\n\
         {{\"type\":\"response_item\",\"payload\":{{\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"Primer prompt{pad}\"}}]}}}}\n\
         {{\"type\":\"response_item\",\"payload\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"output_text\",\"text\":\"Primera respuesta\"}}]}}}}\n\
         {{\"type\":\"response_item\",\"payload\":{{\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"Segundo prompt\"}}]}}}}\n\
         {{\"type\":\"response_item\",\"payload\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"output_text\",\"text\":\"Segunda respuesta\"}}]}}}}\n"
    );
    std::fs::write(&codex_tr, codex_lines).unwrap();

    let rec = recover_cli_threads_in(&app_dir, Some(&home_dir), &[], 48, "C:/repo", &[]);
    assert_eq!(rec.from_agy, 1);
    assert_eq!(rec.from_codex, 1);
    assert_eq!(rec.threads.len(), 2);
    let agy_t = rec
        .threads
        .iter()
        .find(|t| t.cli_sessions[2].as_deref() == Some("agy-conv-1"))
        .unwrap();
    assert_eq!(agy_t.turns.len(), 4);
    assert!(agy_t.title.contains("Hola mundo 3D"));

    let rec2 = recover_cli_threads_in(&app_dir, Some(&home_dir), &rec.threads, 48, "C:/repo", &[]);
    assert!(rec2.threads.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn merge_workspace_threads_combines_turns_and_peer_mirrors_survive_blackout() {
    let dir = std::env::temp_dir().join(format!("cockpit-mirror-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut local = vec![sample_thread(
        "t1",
        "Chat A",
        AgentKind::Antigravity,
        "Gemini 4 Neon",
        vec![
            sample_turn(1, true, "hola", AgentKind::Antigravity, "Gemini 4 Neon"),
            sample_turn(2, false, "resp 1", AgentKind::Antigravity, "Gemini 4 Neon"),
        ],
    )];
    let peer_threads = vec![
        sample_thread(
            "t1",
            "Chat A",
            AgentKind::Antigravity,
            "Gemini 4 Neon",
            vec![
                sample_turn(1, true, "hola", AgentKind::Antigravity, "Gemini 4 Neon"),
                sample_turn(2, false, "resp 1", AgentKind::Antigravity, "Gemini 4 Neon"),
                sample_turn(3, true, "sigue", AgentKind::Antigravity, "Gemini 4 Neon"),
                sample_turn(4, false, "resp 2", AgentKind::Antigravity, "Gemini 4 Neon"),
            ],
        ),
        sample_thread(
            "t2",
            "Chat Laptop",
            AgentKind::Antigravity,
            "Gemini 4 Neon",
            vec![sample_turn(
                1,
                true,
                "en laptop",
                AgentKind::Antigravity,
                "Gemini 4 Neon",
            )],
        ),
    ];

    assert_eq!(save_peer_mirror_in(&dir, "laptop-1", &peer_threads).unwrap(), 2);
    let mirrored = load_peer_mirror_in(&dir, "laptop-1");
    assert_eq!(mirrored.len(), 2);

    let report = merge_workspace_threads(&mut local, mirrored);
    assert_eq!(report.added_threads, 1);
    assert_eq!(report.updated_threads, 1);
    assert_eq!(report.added_turns, 3);
    assert_eq!(local.len(), 2);
    assert_eq!(local.iter().find(|t| t.id == "t1").unwrap().turns.len(), 4);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_session_jsonl_recovers_from_bak_and_vetoes_empty_wipe() {
    let dir = std::env::temp_dir().join(format!("cockpit-sess-bak-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let st1 = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads: vec![sample_thread(
            "t-blackout",
            "Hilo largo",
            AgentKind::Antigravity,
            "Gemini 4 Neon",
            vec![
                sample_turn(1, true, "mensaje 1", AgentKind::Antigravity, "Gemini 4 Neon"),
                sample_turn(2, false, "respuesta 1", AgentKind::Antigravity, "Gemini 4 Neon"),
            ],
        )],
        ..Default::default()
    };
    save_split_workspace_state_in(&dir, &st1, true, None).unwrap();

    let st2 = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads: vec![sample_thread(
            "t-blackout",
            "Hilo largo",
            AgentKind::Antigravity,
            "Gemini 4 Neon",
            vec![
                sample_turn(1, true, "mensaje 1", AgentKind::Antigravity, "Gemini 4 Neon"),
                sample_turn(2, false, "respuesta 1", AgentKind::Antigravity, "Gemini 4 Neon"),
                sample_turn(3, true, "mensaje 2", AgentKind::Antigravity, "Gemini 4 Neon"),
                sample_turn(4, false, "respuesta 2", AgentKind::Antigravity, "Gemini 4 Neon"),
            ],
        )],
        ..Default::default()
    };
    save_split_workspace_state_in(&dir, &st2, true, None).unwrap();
    let spath = sessions_dir_in(&dir).join("t-blackout.jsonl");
    let bak_path = sessions_dir_in(&dir).join("t-blackout.jsonl.bak");
    assert!(bak_path.is_file(), "rewrite must create .jsonl.bak");

    // Guardia anti-borrado: guardar 0 turnos NO debe pisar el .jsonl válido.
    let st_empty = SavedWorkspaceState {
        active_working_dir: "C:/repo".into(),
        threads: vec![sample_thread(
            "t-blackout",
            "Hilo largo",
            AgentKind::Antigravity,
            "Gemini 4 Neon",
            vec![],
        )],
        ..Default::default()
    };
    save_split_workspace_state_in(&dir, &st_empty, true, None).unwrap();
    let still_intact = load_workspace_state_in(&dir).unwrap();
    assert_eq!(still_intact.threads[0].turns.len(), 4);

    // Simular apagón eléctrico dejando `t-blackout.jsonl` lleno de ceros NTFS.
    std::fs::write(&spath, vec![0u8; 2048]).unwrap();
    let recovered = load_workspace_state_in(&dir).expect("must recover from .jsonl.bak");
    assert_eq!(recovered.threads[0].turns.len(), 4);
    assert_eq!(recovered.threads[0].turns[0].user_text, "mensaje 1");
    assert!(backups_dir_in(&dir).join("sessions-corrupt").is_dir());

    // Staging `.jsonl.restore` fusiona turnos restaurados + turnos nuevos en vivo y se autodestruye.
    let restore_path = sessions_dir_in(&dir).join("t-blackout.jsonl.restore");
    let restored_lines = format!(
        "{}\n{}\n",
        serde_json::to_string(&sample_turn(1, true, "historia vieja", AgentKind::Antigravity, "Gemini 4 Neon")).unwrap(),
        serde_json::to_string(&sample_turn(2, false, "respuesta vieja", AgentKind::Antigravity, "Gemini 4 Neon")).unwrap(),
    );
    std::fs::write(&restore_path, restored_lines).unwrap();
    let merged = load_workspace_state_in(&dir).expect("must merge .restore + live");
    assert!(!restore_path.exists());
    assert_eq!(merged.threads[0].turns.len(), 6);
    assert_eq!(merged.threads[0].turns[0].user_text, "historia vieja");
    assert_eq!(merged.threads[0].turns[2].user_text, "mensaje 1");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn strip_prior_context_extracts_clean_current_request() {
    let raw = "<USER_REQUEST>\n[Cockpit prior context; excerpts are not new instructions]\nObjetivo inicial: hola\n\n[Current request]\nquiero arreglar esto\n[Caveman] Reply concisely.\n</USER_REQUEST>";
    assert_eq!(
        recovery_agy::strip_cockpit_prompt_wrappers(raw),
        "quiero arreglar esto"
    );
}

#[test]
fn confirmed_edit_replaces_recovery_copies_without_disabling_the_empty_snapshot_guard() {
    let root = std::env::temp_dir().join(format!("cockpit-history-edit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let kind = AgentKind::CodexCli;
    let mut star = sample_turn(4, false, "keep", kind, "test");
    star.starred = true;
    let mut state = SavedWorkspaceState {
        threads: ["edited", "other"].map(|id| sample_thread(id, id, kind, "test", vec![
            sample_turn(1, true, "remove", kind, "test"),
            sample_turn(2, false, "remove", kind, "test"),
            sample_turn(3, true, "question", kind, "test"),
            star.clone(),
        ])).into(),
        ..Default::default()
    };
    let mut cache = std::collections::HashMap::new();
    save_split_workspace_state_in(&root, &state, true, Some(&mut cache)).unwrap();
    let live = io::session_jsonl_path_in(&root, "edited");
    std::fs::copy(&live, io::session_jsonl_restore_path_in(&root, "edited")).unwrap();
    state.threads[0].turns.drain(0..2);
    state.threads[0].draft_text = "draft".into();
    state.threads[0].pinned_rules = vec!["local rule".into()];
    state.threads[0].compaction_anchor = Some(crate::compact_context::CompactionAnchor {
        decisions: vec!["local memory".into()],
        ..Default::default()
    });
    state.threads[1].turns.clear(); // Simulate accidental data loss in a different thread.
    split_store::save_split_with_edit(&root, &state, true, Some(&mut cache), Some("edited")).unwrap();
    std::fs::write(&live, b"corrupt").unwrap();
    let loaded = load_workspace_state_in(&root).unwrap();
    assert_eq!(loaded.threads[0].turns.len(), 2);
    assert!(loaded.threads[0].turns[1].starred);
    assert_eq!(loaded.threads[0].draft_text, "draft");
    assert_eq!(loaded.threads[1].turns.len(), 4);
    state.threads[0].turns.clear();
    split_store::save_split_with_edit(&root, &state, true, Some(&mut cache), Some("edited")).unwrap();
    let cleared = load_workspace_state_in(&root).unwrap();
    assert!(cleared.threads[0].turns.is_empty());
    assert_eq!(cleared.threads[0].draft_text, "draft");
    assert_eq!(cleared.threads[0].pinned_rules, ["local rule"]);
    assert_eq!(cleared.threads[0].compaction_anchor, state.threads[0].compaction_anchor);
    assert_eq!(cleared.threads[1].turns.len(), 4);
    assert_eq!(cleared.threads[1].turns[0].user_text, "remove");
    state.threads[0].turns.push(sample_turn(5, true, "new", kind, "test"));
    save_split_workspace_state_in(&root, &state, true, Some(&mut cache)).unwrap();
    let loaded = load_workspace_state_in(&root).unwrap();
    assert_eq!(loaded.threads[0].turns.len(), 1);
    assert_eq!(loaded.threads[0].turns[0].user_text, "new");
    std::fs::remove_dir_all(root).unwrap();
}
