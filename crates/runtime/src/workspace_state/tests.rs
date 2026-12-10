//! Pruebas unitarias de persistencia atómica, compactación, logs y detección de rate-limits.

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
    assert_eq!(ts, now.timestamp() + 24 + 60);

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
        + 60;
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
        open_projects: vec!["C:\\RepoA".into(), "C:\\RepoB".into()],
        project_sections: Vec::new(),
        active_working_dir: "C:\\RepoB".into(),
        active_thread_id: Some("00000000-0000-0000-0000-000000000001".into()),
        collapsed_folders: vec!["C:\\RepoA".into()],
        new_chat_draft: "borrador".into(),
        selected_model_ix: 2,
        auto_mode: false,
        coordinator_mode: false,
        auto_include_go: false,
        simple_mode: false,
        simple_fast_mode: false,
        theme_preset: "tokyo-night".into(),
        theme_monochrome_accent: true,
        theme_high_contrast: true,
        theme_glass: true,
        theme_glass_opacity_pct: 78,
        ui_language: "en".into(),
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
            is_assistant_bot: false,
            pinned_rules: vec!["Usar materiales realistas, nunca low poly".into()],
            worktree: None,
            action_plan: None,
            action_plan_collapsed: false,
            marathon: None,
            compaction_anchor: None,
            epoch_base_sha: None,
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
            is_assistant_bot: false,
            pinned_rules: Vec::new(),
            worktree: None,
            action_plan: None,
            action_plan_collapsed: false,
            marathon: None,
            compaction_anchor: None,
            epoch_base_sha: None,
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

    let mut custom = SavedWorkspaceState::default();
    custom.simple_mode = true;
    custom.simple_fast_mode = true;
    let encoded = serde_json::to_string(&custom).unwrap();
    let decoded: SavedWorkspaceState = serde_json::from_str(&encoded).unwrap();
    assert!(decoded.simple_mode);
    assert!(decoded.simple_fast_mode);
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
