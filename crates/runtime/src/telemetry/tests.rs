//! Pruebas unitarias de telemetría, micro-skills, estilo destilado y análisis conductual.

use super::store::{append_jsonl, load_jsonl};
use super::summary::zero_use_tools;
use super::*;

#[test]
fn pruning_counts_only_tool_runs_and_keeps_core_and_called_tools() {
    let events = [
        TelemetryEvent::DiffFeedback {
            ts_utc: 1,
            model_key: "model".into(),
            accepted: true,
            hunks: 1,
        },
        TelemetryEvent::ToolRun {
            ts_utc: 2,
            tool: "called".into(),
            model_key: "model".into(),
            ok: false,
            latency_ms: 0,
        },
        TelemetryEvent::ToolRun {
            ts_utc: 3,
            tool: "called".into(),
            model_key: "model".into(),
            ok: true,
            latency_ms: 0,
        },
    ];
    let all = ["core", "called", "unused"];
    assert!(zero_use_tools(&events, &all, &["core"], 3).is_empty());
    assert_eq!(zero_use_tools(&events, &all, &["core"], 2), ["unused"]);
    assert_eq!(zero_use_tools(&events[..2], &all, &["core"], 1), ["unused"]);
}

#[test]
fn micro_skills_persist_hits_and_show_three_commands_in_two_lines() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert_eq!(load_micro_skills_brief(root), None);

    let command = "cargo build";
    for _ in 0..4 {
        record_micro_skill(root, "build", command);
    }
    for _ in 0..3 {
        record_micro_skill(root, "test", "cargo test\n cargo check");
    }
    record_micro_skill(root, "test", command);
    record_micro_skill(root, "test", command);
    for index in 0..8 {
        record_micro_skill(root, "check", &format!("cargo check -p pkg{index}"));
    }

    let store = MicroSkillsStore::load(&root.join(".cockpit/micro_skills.json"));
    assert_eq!(store.commands.len(), 8);
    assert_eq!(store.commands[0].hits, 4);
    assert!(store.commands[0].last_ok_utc > 0);
    assert_eq!(store.commands[1].command, "cargo test\n cargo check");
    assert_eq!(store.commands[2].kind, "test");
    assert_eq!(store.commands[2].command, command);
    assert_eq!(store.commands[2].hits, 2);
    assert_eq!(
        load_micro_skills_brief(root).as_deref(),
        Some(
            "[Micro-skills verificados]\nbuild: cargo build | test: cargo test\\n cargo check | test: cargo build"
        )
    );
}

#[test]
fn summarizes_diff_acceptance_tool_health_anomalies_and_evals() {
    let now = 1_800_000_000i64;
    let events = vec![
        TelemetryEvent::DiffFeedback {
            ts_utc: now - 100,
            model_key: "Codex · GPT-6.2 Sol".into(),
            accepted: true,
            hunks: 4,
        },
        TelemetryEvent::DiffFeedback {
            ts_utc: now - 90,
            model_key: "AGY · Gemini 4 Neon".into(),
            accepted: false,
            hunks: 1,
        },
        TelemetryEvent::ToolRun {
            ts_utc: now - 80,
            tool: "run_command".into(),
            model_key: "Codex · GPT-6.2 Sol".into(),
            ok: false,
            latency_ms: 4200,
        },
        TelemetryEvent::ToolRun {
            ts_utc: now - 70,
            tool: "run_command".into(),
            model_key: "Codex · GPT-6.2 Sol".into(),
            ok: false,
            latency_ms: 3800,
        },
        TelemetryEvent::ToolRun {
            ts_utc: now - 60,
            tool: "edit_file".into(),
            model_key: "Codex · GPT-6.2 Sol".into(),
            ok: true,
            latency_ms: 120,
        },
        TelemetryEvent::BurnAnomaly {
            ts_utc: now - 50,
            model_key: "AGY · Gemini 4 Argon".into(),
            tokens: 180_000,
            tool_calls: 22,
            modified_files: 0,
            reason: "bucle".into(),
        },
        TelemetryEvent::QuotaFailover {
            ts_utc: now - 40,
            from_engine: "agy".into(),
            to_model: "gpt-6.2-sol".into(),
            reason: "AI credits low".into(),
        },
    ];
    let evals = vec![EvalCase {
        ts_utc: now - 30,
        project: "agent-orchestrator".into(),
        model_key: "AGY · Gemini 4 Neon".into(),
        category: "undo".into(),
        prompt_preview: "fix table".into(),
        error_summary: "user discarded hunk".into(),
    }];

    let s = summarize(&events, &evals, Some(now - 3600));
    assert_eq!(s.diff_accepted, 4);
    assert_eq!(s.diff_rejected, 1);
    assert!((s.diff_acceptance_pct.unwrap() - 80.0).abs() < 0.1);
    assert_eq!(s.total_tool_calls, 3);
    assert_eq!(s.failed_tool_calls, 2);
    assert_eq!(s.top_problem_tools[0].tool, "run_command");
    assert_eq!(s.burn_anomalies, 1);
    assert_eq!(s.quota_failovers, 1);
    assert_eq!(s.eval_cases_count, 1);
    assert!(detect_turn_anomaly(150_000, 40_000, 5, 1).is_some());
    assert!(detect_turn_anomaly(45_000, 40_000, 20, 0).is_some());
    assert!(detect_turn_anomaly(30_000, 40_000, 4, 2).is_none());

    let dir = tempfile::tempdir().expect("tempdir");
    let md = distill_style_profile(dir.path(), &events, &evals).expect("distill");
    assert!(md.contains("Historical diff acceptance: 80%"), "md={md}");
    assert!(md.contains("user discarded hunk"), "md={md}");
    assert!(dir.path().join(".cockpit/rules/style.md").is_file());
}

#[test]
fn behavioral_fingerprint_analyzer_detects_blind_patch_and_open_cot_split() {
    let sig = classify_failure_signature(
        &["fs_patch".into(), "cargo_check".into()],
        1,
        false,
        false,
        false,
        false,
    );
    assert_eq!(sig.as_deref(), Some("blind_patch_no_read"));

    let traces = vec![
        TrajectoryTrace {
            ts_utc: 1,
            engine: "opencode".into(),
            model: "deepseek-v4.1-flash-free".into(),
            task_class: "CodeEdit".into(),
            read_only: false,
            tool_sequence: vec!["fs_patch".into()],
            tool_failures: 1,
            thinking_chars: 1800,
            thinking_aborted: false,
            loop_aborted: false,
            modified_files_count: 0,
            input_tokens: 4000,
            output_tokens: 500,
            latency_ms: 8000,
            cost_usd: Some(0.0),
            success: false,
            failure_signature: Some("blind_patch_no_read".into()),
        },
        TrajectoryTrace {
            ts_utc: 2,
            engine: "opencode".into(),
            model: "deepseek-v4.1-flash-free".into(),
            task_class: "CodeEdit".into(),
            read_only: false,
            tool_sequence: vec!["fs_patch".into()],
            tool_failures: 1,
            thinking_chars: 1200,
            thinking_aborted: false,
            loop_aborted: false,
            modified_files_count: 0,
            input_tokens: 4200,
            output_tokens: 450,
            latency_ms: 7500,
            cost_usd: Some(0.0),
            success: false,
            failure_signature: Some("blind_patch_no_read".into()),
        },
        TrajectoryTrace {
            ts_utc: 3,
            engine: "opencode".into(),
            model: "deepseek-v4.1-flash-free".into(),
            task_class: "CodeEdit".into(),
            read_only: false,
            tool_sequence: vec!["fs_read_range".into(), "fs_patch".into()],
            tool_failures: 0,
            thinking_chars: 900,
            thinking_aborted: false,
            loop_aborted: false,
            modified_files_count: 1,
            input_tokens: 5000,
            output_tokens: 600,
            latency_ms: 9000,
            cost_usd: Some(0.0),
            success: true,
            failure_signature: None,
        },
        TrajectoryTrace {
            ts_utc: 4,
            engine: "codex".into(),
            model: "gpt-6.2-sol".into(),
            task_class: "CodeEdit".into(),
            read_only: false,
            tool_sequence: vec![
                "fs_fast_context".into(),
                "fs_read_range".into(),
                "fs_patch".into(),
            ],
            tool_failures: 0,
            thinking_chars: 0,
            thinking_aborted: false,
            loop_aborted: false,
            modified_files_count: 2,
            input_tokens: 12000,
            output_tokens: 1100,
            latency_ms: 15000,
            cost_usd: None,
            success: true,
            failure_signature: None,
        },
    ];
    let rep = analyze_behavioral_fingerprints(&traces);
    assert_eq!(rep.total_traces, 4);
    assert_eq!(rep.open_cot_traces, 3);
    assert_eq!(rep.black_box_traces, 1);
    assert_eq!(
        rep.failure_signature_counts.get("blind_patch_no_read"),
        Some(&2)
    );
    assert!(
        rep.behavioral_hints
            .iter()
            .any(|h| h.contains("blind_patch_no_read"))
    );
}

#[test]
fn summarizes_token_savings_by_source() {
    let events = vec![
        TelemetryEvent::TokenSaving {
            ts_utc: 100,
            source: "cli_filter".into(),
            raw_bytes: 12_000,
            kept_bytes: 2_000,
            est_tokens_saved: 2_500,
            detail: "cargo test".into(),
        },
        TelemetryEvent::TokenSaving {
            ts_utc: 101,
            source: "read_dedup".into(),
            raw_bytes: 8_000,
            kept_bytes: 120,
            est_tokens_saved: 1_970,
            detail: "app.rs".into(),
        },
    ];
    let sum = summarize(&events, &[], None);
    assert_eq!(sum.total_tokens_saved, 4_470);
    assert_eq!(sum.total_bytes_saved, 17_880);
    assert_eq!(sum.savings_by_source[0].0, "cli_filter");
}

#[test]
fn append_and_load_jsonl_handles_atomic_writes_and_recovers_concatenated_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("telemetry.jsonl");
    let e1 = TelemetryEvent::ToolRun {
        ts_utc: 10,
        tool: "fs_read_range".into(),
        model_key: "test".into(),
        ok: true,
        latency_ms: 5,
    };
    let e2 = TelemetryEvent::TokenSaving {
        ts_utc: 11,
        source: "cli_shim".into(),
        raw_bytes: 6_000,
        kept_bytes: 1_200,
        est_tokens_saved: 1_200,
        detail: "cargo test".into(),
    };
    let glued = format!(
        "{}{}\n",
        serde_json::to_string(&e1).unwrap(),
        serde_json::to_string(&e2).unwrap()
    );
    std::fs::write(&path, glued).unwrap();
    append_jsonl(&path, &e1);

    let loaded: Vec<TelemetryEvent> = load_jsonl(&path);
    assert_eq!(
        loaded.len(),
        3,
        "must recover both glued records plus appended record"
    );
}

#[test]
fn summarizes_long_run_silent_failures_crashes_and_ui_jank() {
    let now = 1_800_000_000i64;
    let events = vec![
        TelemetryEvent::TurnTiming {
            ts_utc: now - 60,
            engine: "Antigravity".into(),
            model_key: "AGY · Gemini 4 Neon".into(),
            ttft_ms: 850,
            total_ms: 4200,
            tokens_per_sec: 48.0,
            cache_hit_ratio_pct: 62.0,
        },
        TelemetryEvent::TurnTiming {
            ts_utc: now - 50,
            engine: "Codex".into(),
            model_key: "Codex · GPT-6.2 Sol".into(),
            ttft_ms: 1150,
            total_ms: 5100,
            tokens_per_sec: 55.0,
            cache_hit_ratio_pct: 70.0,
        },
        TelemetryEvent::LongRun {
            ts_utc: now - 40,
            action: "verify_fail".into(),
            iteration: 2,
            max_iterations: 6,
            ok: false,
            detail: "exit 101".into(),
        },
        TelemetryEvent::LongRun {
            ts_utc: now - 35,
            action: "watchdog".into(),
            iteration: 3,
            max_iterations: 6,
            ok: false,
            detail: "silence 180s".into(),
        },
        TelemetryEvent::SilentFailure {
            ts_utc: now - 30,
            component: "empty_response".into(),
            engine: "Antigravity".into(),
            detail: "exit 0 with empty markdown".into(),
        },
        TelemetryEvent::SessionCrash {
            ts_utc: now - 20,
            os: "windows".into(),
            component: "ui_panic".into(),
            exit_code: 101,
            recoverable: false,
        },
        TelemetryEvent::UiJank {
            ts_utc: now - 10,
            slow_frames: 5,
            max_frame_ms: 42,
            redraws_10s: 420,
        },
    ];
    let s = summarize(&events, &[], Some(now - 3600));
    assert_eq!(s.avg_ttft_ms, Some(1000));
    assert_eq!(s.long_run_events, 2);
    assert_eq!(s.long_run_watchdogs, 1);
    assert_eq!(s.long_run_verify_fails, 1);
    assert_eq!(s.silent_failures, 1);
    assert_eq!(s.session_crashes, 1);
    assert_eq!(s.ui_jank_frames, 5);
    assert_eq!(s.max_ui_frame_ms, 42);
    assert!(
        s.product_insights.iter().any(|i| i.contains("silencioso")),
        "insights={:?}",
        s.product_insights
    );
    assert!(
        s.product_insights.iter().any(|i| i.contains("frames >16 ms")),
        "insights={:?}",
        s.product_insights
    );
}
