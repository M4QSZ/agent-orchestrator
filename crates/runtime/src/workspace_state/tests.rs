//! Pruebas unitarias de persistencia atómica, compactación, logs y detección de rate-limits.
// cockpit-size: Integration tests for SavedWorkspaceState round-trips, recovery, and rate-limit parsing share fixture helpers.

use chrono::{TimeZone, Utc};
use orchestrator_core::AgentKind;

use super::cleanup::cap_log_file;
use super::*;

#[test]
fn computes_exact_resume_timestamps_with_one_minute_margin() {
    let now = Utc.with_ymd_and_hms(2026, 11, 17, 15, 0, 0).unwrap();
    let (ts, _) = parse_rate_limit_resume_utc_at(
        "Rate limit reached on OTPM. Please try again in 23.22s.",
        &[],
        now,
    )
    .unwrap();
    assert_eq!(ts, now.timestamp() + 24 + RATE_LIMIT_RESUME_MARGIN_SECS);

    let (ts2, _) = parse_rate_limit_resume_utc_at(
        "Rate limit exceeded, resets_at: \"2026-11-17T16:10:00Z\"",
        &[],
        now,
    )
    .unwrap();
    let exp = Utc
        .with_ymd_and_hms(2026, 11, 17, 16, 10, 0)
        .unwrap()
        .timestamp()
        + RATE_LIMIT_RESUME_MARGIN_SECS;
    assert_eq!(ts2, exp);

    assert!(parse_rate_limit_resume_utc_at(
        "Request too large on ITPM: please reduce your message size",
        &[],
        now
    )
    .is_none());
    assert!(parse_rate_limit_resume_utc_at(
        "API Error 403 network_edge_blocked",
        &[],
        now
    )
    .is_none());
    for error in [
        "HTTP 429: insufficient_quota; try again in 3s",
        "403 Forbidden; try again in 3s",
        "unsupported region; too many requests",
    ] {
        assert!(
            parse_rate_limit_resume_utc_at(error, &[], now).is_none(),
            "{error}"
        );
    }
}

#[test]
fn saves_and_restores_projects_drafts_and_queue_atomically() {
    let dir = std::env::temp_dir().join(format!("cockpit-ws-{}", std::process::id()));
    let ws_path = dir.join("workspace_state.json");
    let draft_path = dir.join("composer_draft.txt");

    save_composer_draft_to(&draft_path, "Texto escrito justo antes de apagar");
    assert_eq!(
        load_composer_draft_from(&draft_path),
        "Texto escrito justo antes de apagar"
    );

    let st = SavedWorkspaceState {
        spaces: Default::default(),
        open_projects: vec!["C:\\RepoA".into(), "C:\\RepoB".into()],
        project_sections: Vec::new(),
        active_working_dir: "C:\\RepoB".into(),
        active_thread_id: Some("00000000-0000-0000-0000-000000000001".into()),
        collapsed_folders: vec!["C:\\RepoA".into()],
        new_chat_draft: "borrador".into(),
        selected_model_ix: 2,
        new_chat_model: None,
        auto_mode: false,
        coordinator_mode: false,
        auto_include_go: false,
        simple_mode: false,
        simple_fast_mode: false,
        enter_starts_new_line: false,
        skip_list_delete_prompt: false,
        theme_preset: "tokyo-night".into(),
        theme_monochrome_accent: true,
        theme_high_contrast: true,
        theme_glass: true,
        theme_glass_opacity_pct: 78,
        theme_warm_filter: true,
        theme_warm_filter_pct: 60,
        theme_gpu_blur: false,
        theme_wallpaper_path: None,
        sound_enabled: true,
        sound_pack: "subtle".into(),
        sound_volume_pct: 55,
        sound_only_unfocused: false,
        sound_micro_ui: true,
        sound_nav_ui: true,
        sound_pet_sfx: true,
        ui_language: "en".into(),
        todos: Vec::new(),
        trashed_projects: Vec::new(),
        sidebar_width: None,
        sidebar_open: None,
        recents_collapsed: false,
        sidebar_more_open: false,
        sidebar_archived_open: false,
        right_panel_open: false,
        right_panel_width: None,
        window_bounds: None,
        account_choice: [Some("account-2".into()), None, None, None],
        threads: vec![SavedThread {
            id: "00000000-0000-0000-0000-000000000001".into(),
            title: "Refactor UI".into(),
            working_dir: "C:\\RepoB".into(),
            last_kind: AgentKind::ClaudeCode,
            last_model_label: "Haiku 5.5".into(),
            model_selection: Some(SavedModelSelection {
                kind: AgentKind::CodexCli,
                id: "gpt-6.1-sol".into(),
                label: "GPT-6.1 Sol".into(),
                automatic: false,
                coordinator: true,
                effort: Some("high".into()),
                speed_tier: None,
            }),
            permission_profile: Some(orchestrator_core::PermissionProfile::FullAutoBypass),
            cli_sessions: [Some("ses-1".into()), None, None, None],
            cli_synced_turns: [2, 0, 0, 0],
            cli_epoch_start: [1, 0, 0, 0],
            cli_epoch_lean: [true, false, false, false],
            compact_pending: true,
            draft_text: "siguiente paso".into(),
            queue_paused: true,
            queued_prompts: vec![SavedQueuedPrompt {
                text: "Luego corre cargo test".into(),
                attachments: Vec::new(),
                model_kind: AgentKind::OpenCode,
                model_id: "opencode/deepseek-v4.1-flash-free".into(),
                model_label: "DeepSeek V4.1 Flash Free".into(),
                effort: Some("low".into()),
                routing_reason: Some("Auto".into()),
            }],
            auto_resume_at: None,
            auto_resume_prompt: None,
            usage: SavedUsageTotals::default(),
            pinned: true,
            archived: false,
            archived_at: None,
            trashed_at: None,
            is_assistant_bot: false,
            assistant_context: None,
            pinned_rules: vec!["Usar materiales realistas, nunca low poly".into()],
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
            turns: [
                "Rate limit reached on OTPM; try again in 23s",
                "HTTP 403: network_edge_blocked · unsupported region",
            ]
            .into_iter()
            .enumerate()
            .map(|(id, error)| SavedTurn {
                id,
                is_user: false,
                user_text: String::new(),
                attachments: Vec::new(),
                markdown_text: String::new(),
                kind: AgentKind::ClaudeCode,
                model_label: "Haiku 5.5".into(),
                working_dir: "C:\\RepoB".into(),
                was_active: false,
                thinking_text: String::new(),
                analyzed_files: Vec::new(),
                modified_files: Vec::new(),
                tools: Vec::new(),
                usage: SavedUsageTotals::default(),
                error_text: Some(error.into()),
                task_plan: None,
                starred: false,
            })
            .collect(),
        }],
    };
    save_workspace_state_to(&ws_path, &st).unwrap();
    let back = load_workspace_state_from(&ws_path).unwrap();
    assert_eq!(back.open_projects.len(), 2);
    assert_eq!(back.account_choice, st.account_choice);
    assert_eq!(back.threads[0].queued_prompts.len(), 1);
    let selected = back.threads[0].model_selection.as_ref().unwrap();
    assert_eq!(selected.id, "gpt-6.1-sol");
    assert!(selected.coordinator);
    assert_eq!(selected.effort.as_deref(), Some("high"));
    assert_eq!(
        back.threads[0].permission_profile,
        Some(orchestrator_core::PermissionProfile::FullAutoBypass)
    );
    assert_eq!(
        back.threads[0].queued_prompts[0].effort.as_deref(),
        Some("low")
    );
    assert_eq!(
        back.threads[0].queued_prompts[0].routing_reason.as_deref(),
        Some("Auto")
    );
    assert_eq!(back.threads[0].draft_text, "siguiente paso");
    assert_eq!(back.threads[0].cli_epoch_start, [1, 0, 0, 0]);
    assert_eq!(back.threads[0].cli_epoch_lean, [true, false, false, false]);
    assert!(back.threads[0].compact_pending);
    assert_eq!(
        back.threads[0].pinned_rules,
        vec!["Usar materiales realistas, nunca low poly".to_string()]
    );
    use crate::diagnostics::{FailureKind, classify_failure};
    for (turn, expected) in back.threads[0]
        .turns
        .iter()
        .zip([FailureKind::Quota, FailureKind::Region])
    {
        let error = turn.error_text.as_deref().unwrap();
        assert_eq!(classify_failure(error), expected);
        assert_eq!(turn.error_text, st.threads[0].turns[turn.id].error_text);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn compact_state_trims_old_turns_and_preserves_recent_four() {
    let long_thinking = "x".repeat(5_000);
    let long_snippet = "y".repeat(2_000);
    let many_tools: Vec<(String, String)> = (0..35)
        .map(|i| (format!("tool-{i}"), "ok".to_string()))
        .collect();
    let make_turn = |id: usize| SavedTurn {
        id,
        is_user: false,
        user_text: String::new(),
        attachments: Vec::new(),
        markdown_text: format!("answer {id}"),
        kind: AgentKind::ClaudeCode,
        model_label: "GPT".into(),
        working_dir: "C:\\Repo".into(),
        was_active: false,
        thinking_text: long_thinking.clone(),
        analyzed_files: Vec::new(),
        modified_files: vec![SavedModifiedFile {
            path: "src/lib.rs".into(),
            snippet: Some(long_snippet.clone()),
        }],
        tools: many_tools.clone(),
        usage: SavedUsageTotals::default(),
        error_text: None,
        task_plan: None,
        starred: false,
    };
    let mut st = SavedWorkspaceState {
        threads: vec![SavedThread {
            id: "t1".into(),
            title: "Perf".into(),
            working_dir: "C:\\Repo".into(),
            last_kind: AgentKind::ClaudeCode,
            last_model_label: "GPT".into(),
            model_selection: None,
            permission_profile: None,
            cli_sessions: Default::default(),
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
            turns: (0..6).map(make_turn).collect(),
        }],
        ..Default::default()
    };
    compact_state_for_disk(&mut st);
    for old in &st.threads[0].turns[..2] {
        assert!(old.thinking_text.chars().count() <= 2_001);
        assert!(old.modified_files[0].snippet.as_ref().unwrap().chars().count() <= 601);
        assert_eq!(old.tools.len(), 20);
        assert!(old.markdown_text.starts_with("answer "));
    }
    for recent in &st.threads[0].turns[2..] {
        assert_eq!(recent.thinking_text.len(), 5_000);
        assert_eq!(
            recent.modified_files[0].snippet.as_ref().unwrap().len(),
            2_000
        );
        assert_eq!(recent.tools.len(), 35);
    }
}

#[test]
fn cap_log_file_truncates_oversized_log_keeping_tail() {
    let dir = std::env::temp_dir().join(format!("cockpit-caplog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("test.log");
    let content = format!("{}TAIL_MARKER", "a".repeat(2048));
    std::fs::write(&log, &content).unwrap();
    assert!(cap_log_file(&log, 1024, 256));
    let after = std::fs::read_to_string(&log).unwrap();
    assert_eq!(after.len(), 256);
    assert!(after.ends_with("TAIL_MARKER"));
    assert!(!cap_log_file(&log, 1024, 256));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn simple_mode_defaults_false_and_round_trips() {
    let legacy_json = r#"{"open_projects":[],"active_working_dir":"C:/work","threads":[]}"#;
    let legacy: SavedWorkspaceState = serde_json::from_str(legacy_json).unwrap();
    assert!(!legacy.simple_mode);
    assert!(!legacy.simple_fast_mode);
    assert!(!legacy.enter_starts_new_line);
    assert!(!legacy.skip_list_delete_prompt);

    let mut custom = SavedWorkspaceState::default();
    custom.simple_mode = true;
    custom.simple_fast_mode = true;
    custom.enter_starts_new_line = true;
    custom.skip_list_delete_prompt = true;
    let encoded = serde_json::to_string(&custom).unwrap();
    let decoded: SavedWorkspaceState = serde_json::from_str(&encoded).unwrap();
    assert!(decoded.simple_mode);
    assert!(decoded.simple_fast_mode);
    assert!(decoded.enter_starts_new_line);
    assert!(decoded.skip_list_delete_prompt);
}

#[test]
fn account_choice_defaults_for_legacy_json_and_round_trips() {
    let legacy_json = r#"{"open_projects":[],"active_working_dir":"C:/work","threads":[]}"#;
    let legacy: SavedWorkspaceState = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(legacy.account_choice, [None, None, None, None]);

    let mut st = SavedWorkspaceState::default();
    st.account_choice = [
        Some("work-claude".into()),
        Some("account-2".into()),
        None,
        None,
    ];
    let encoded = serde_json::to_string(&st).unwrap();
    let decoded: SavedWorkspaceState = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.account_choice, st.account_choice);
}

#[test]
fn project_sections_and_assistant_bot_roundtrip() {
    let mut st = SavedWorkspaceState::default();
    st.project_sections.push(ProjectSection {
        id: "sec-work".into(),
        name: "Clientes".into(),
        projects: vec!["/Users/demo/client-a".into(), "/Users/demo/client-b".into()],
        collapsed: true,
    });
    let encoded = serde_json::to_string(&st).unwrap();
    let decoded: SavedWorkspaceState = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.project_sections.len(), 1);
    assert_eq!(decoded.project_sections[0].name, "Clientes");
    assert_eq!(decoded.project_sections[0].projects.len(), 2);
    assert!(decoded.project_sections[0].collapsed);
}

#[test]
fn purge_expired_archived_60d_and_trash_15d() {
    let now = 1_800_000_000_i64;
    let day = 86_400_i64;
    let mk = |id: &str, archived: bool, archived_at: Option<i64>, trashed_at: Option<i64>| -> SavedThread {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "title": id,
            "working_dir": "/repo",
            "last_kind": "ClaudeCode",
            "last_model_label": "Claude",
            "archived": archived,
            "archived_at": archived_at,
            "trashed_at": trashed_at,
        }))
        .unwrap()
    };
    let mut st = SavedWorkspaceState {
        threads: vec![
            mk("active", false, None, None),
            mk("arch-keep", true, Some(now - 59 * day), None),
            mk("arch-old", true, Some(now - 61 * day), None),
            mk("trash-keep", false, None, Some(now - 14 * day)),
            mk("trash-old", false, None, Some(now - 16 * day)),
        ],
        trashed_projects: vec![
            TrashedProject {
                path: "/p/keep".into(),
                name: "keep".into(),
                section_id: None,
                trashed_at: now - 10 * day,
            },
            TrashedProject {
                path: "/p/old".into(),
                name: "old".into(),
                section_id: None,
                trashed_at: now - 16 * day,
            },
        ],
        todos: vec![TodoItem {
            id: "todo-1".into(),
            title: "Buy materials".into(),
            project_dir: Some("/house".into()),
            thread_id: Some("active".into()),
            completed: false,
            created_at: now,
            completed_at: None,
        }],
        ..Default::default()
    };
    let (pa, pt, pp) = purge_expired_workspace_items(&mut st, now);
    assert_eq!((pa, pt, pp), (1, 1, 1));
    let ids: Vec<&str> = st.threads.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["active", "arch-keep", "trash-keep"]);
    assert_eq!(st.trashed_projects.len(), 1);
    assert_eq!(st.trashed_projects[0].name, "keep");
    assert_eq!(retention_days_remaining(now - 10 * day, TRASH_RETENTION_DAYS, now), 5);
    assert_eq!(retention_days_remaining(now - 59 * day, ARCHIVE_RETENTION_DAYS, now), 1);
}

#[test]
fn sqlite_wal_incremental_save_reload_and_pagination() {
    let dir = tempfile::tempdir().unwrap();
    let mk_turn = |id: usize, txt: &str| SavedTurn {
        id,
        is_user: id % 2 == 1,
        user_text: txt.into(),
        attachments: vec![],
        markdown_text: format!("resp {txt}"),
        kind: orchestrator_core::AgentKind::Antigravity,
        model_label: "Neon".into(),
        working_dir: "/proj".into(),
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
    let mut thread: SavedThread = serde_json::from_value(serde_json::json!({
        "id": "t-wal-1",
        "title": "WAL Thread",
        "working_dir": "/proj",
        "last_kind": "Antigravity",
        "last_model_label": "Neon"
    }))
    .unwrap();
    thread.turns = vec![mk_turn(1, "one"), mk_turn(2, "two"), mk_turn(3, "three")];
    let mut state = SavedWorkspaceState {
        active_working_dir: "/proj".into(),
        threads: vec![thread],
        ..Default::default()
    };
    save_workspace_sqlite_in(dir.path(), &state, None).unwrap();
    let loaded = load_workspace_sqlite_in(dir.path()).expect("sqlite reload");
    assert_eq!(loaded.threads.len(), 1);
    assert_eq!(loaded.threads[0].turns.len(), 3);

    // Append-only update + pagination
    state.threads[0].turns.push(mk_turn(4, "four"));
    state.threads[0].turns.push(mk_turn(5, "five"));
    save_workspace_sqlite_in(dir.path(), &state, None).unwrap();
    let (page, total) = load_thread_turns_page_sqlite_in(dir.path(), "t-wal-1", 1, 2).unwrap();
    assert_eq!(total, 5);
    assert_eq!(page.len(), 2);
    assert_eq!(page[0].id, 2);
    assert_eq!(page[1].id, 3);

    // History edit shrinks turns cleanly without reviving deleted turns
    state.threads[0].turns.truncate(1);
    save_workspace_sqlite_in(dir.path(), &state, Some("t-wal-1")).unwrap();
    let reloaded = load_workspace_sqlite_in(dir.path()).unwrap();
    assert_eq!(reloaded.threads[0].turns.len(), 1);
    assert_eq!(reloaded.threads[0].turns[0].id, 1);
}

#[test]
fn cleanup_refs_sqlite_extracts_ids_and_attachments_without_full_reload() {
    let dir = tempfile::tempdir().unwrap();
    let mut thread: SavedThread = serde_json::from_value(serde_json::json!({
        "id": "t-clean-1",
        "title": "Cleanup Thread",
        "working_dir": "/proj",
        "last_kind": "Antigravity",
        "last_model_label": "Neon",
        "queued_prompts": [{
            "text": "queued",
            "model_kind": "Antigravity",
            "attachments": [{"path": "C:/data/Queued_Shot.PNG", "name": "Queued_Shot.PNG", "is_image": true, "size_bytes": 128, "compressed": false}]
        }]
    }))
    .unwrap();
    let turn = SavedTurn {
        id: 1,
        is_user: true,
        user_text: "hello".into(),
        attachments: vec![SavedAttachment {
            path: "/tmp/Turn_File.pdf".into(),
            name: "Turn_File.pdf".into(),
            is_image: false,
            size_bytes: 256,
            compressed: false,
        }],
        markdown_text: "x".repeat(4096),
        kind: orchestrator_core::AgentKind::Antigravity,
        model_label: "Neon".into(),
        working_dir: "/proj".into(),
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
    thread.turns.push(turn);
    let state = SavedWorkspaceState {
        active_working_dir: "/proj".into(),
        threads: vec![thread],
        ..Default::default()
    };
    save_workspace_sqlite_in(dir.path(), &state, None).unwrap();

    let refs = super::sqlite_store::load_cleanup_refs_sqlite_in(dir.path())
        .expect("cleanup refs from sqlite");
    assert!(refs.thread_ids.contains("t-clean-1"));
    assert!(refs.queued_attachment_names.contains("queued_shot.png"));
    assert!(refs.turn_attachment_names.contains("turn_file.pdf"));
}

#[test]
fn compressed_index_backup_recovers_when_primary_and_bak_missing() {
    let dir = tempfile::tempdir().unwrap();
    let state: SavedWorkspaceState = serde_json::from_value(serde_json::json!({
        "active_working_dir": "/proj",
        "threads": [{
            "id": "t-gz-1",
            "title": "GZ Backup Thread",
            "working_dir": "/proj",
            "last_kind": "Antigravity",
            "last_model_label": "Neon"
        }]
    }))
    .unwrap();
    let index_bytes = serde_json::to_vec(&state).unwrap();
    std::fs::write(dir.path().join("workspace_index.json"), &index_bytes).unwrap();
    super::backups::rotate_index_backups_cached(
        dir.path(),
        br#"{"active_working_dir":"/proj","threads":[]}"#,
        0,
        true,
        None,
    );
    let bdir = backups_dir_in(dir.path());
    let has_gz = std::fs::read_dir(&bdir)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".json.gz"));
    assert!(has_gz, "rotated index backup must be gzip-compressed");

    // Simulate loss of primary index and .bak
    let _ = std::fs::remove_file(dir.path().join("workspace_index.json"));
    let _ = std::fs::remove_file(workspace_index_bak_path_in(dir.path()));
    let recovered = load_workspace_state_in(dir.path()).expect("recover from .json.gz backup");
    assert_eq!(recovered.threads.len(), 1);
    assert_eq!(recovered.threads[0].id, "t-gz-1");
}

#[test]
fn gzip_session_backups_roundtrip_and_prune_extra_caches() {
    let dir = tempfile::tempdir().unwrap();
    let sdir = sessions_dir_in(dir.path());
    let trash = sessions_trash_dir_in(dir.path());
    std::fs::create_dir_all(&sdir).unwrap();
    std::fs::create_dir_all(&trash).unwrap();

    let big_turn = SavedTurn {
        id: 1,
        is_user: false,
        user_text: String::new(),
        attachments: vec![],
        markdown_text: "Repeated markdown response line for lossless gzip test.\n".repeat(30),
        kind: orchestrator_core::AgentKind::Antigravity,
        model_label: "Neon".into(),
        working_dir: "/proj".into(),
        was_active: false,
        thinking_text: String::new(),
        analyzed_files: vec![],
        modified_files: vec![],
        tools: vec![],
        usage: Default::default(),
        error_text: None,
        task_plan: None,
        starred: false,
    };
    let raw_jsonl = super::backups::serialize_turns_jsonl(&[big_turn.clone()]);
    let bak = super::io::session_jsonl_bak_path_in(dir.path(), "t-comp");
    std::fs::write(&bak, &raw_jsonl).unwrap();
    assert!(bak.metadata().unwrap().len() > 1000);

    // Legacy uncompressed `.jsonl.bak` compresses in place and stays transparently readable.
    assert_eq!(super::storage_opt::compress_legacy_session_backups_in(dir.path()), 1);
    let gz_len = bak.metadata().unwrap().len();
    assert!(gz_len < raw_jsonl.len() as u64 / 3, "backup should shrink via gzip");
    let loaded = super::backups::read_session_jsonl(&bak);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].markdown_text, big_turn.markdown_text);

    // `bg_delegates/` hard-cap trims excess files beyond 32.
    let bg = dir.path().join("bg_delegates");
    std::fs::create_dir_all(&bg).unwrap();
    for i in 0..40 {
        std::fs::write(bg.join(format!("bg-{i:02}.json")), "{}").unwrap();
    }
    let pruned = super::storage_opt::prune_extra_caches_in(dir.path(), false);
    assert!(pruned >= 8, "bg_delegates must be hard-capped to 32 newest");
    let remaining = std::fs::read_dir(&bg).unwrap().flatten().count();
    assert_eq!(remaining, 32);
}
