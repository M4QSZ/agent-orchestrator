//! Pruebas unitarias de costos API, resúmenes por periodo y verificación pre-flight.

use orchestrator_core::AgentKind;

use super::*;

#[test]
fn estimates_api_cost_and_summarizes_usage_periods_and_savings() {
    let c = estimate_api_cost_usd("AGY · Gemini 4 Neon", 1_000_000, 100_000, 500_000);
    assert!((c - 4.575).abs() < 0.001, "expected 4.575 got {c}");

    let c_codex = estimate_api_cost_usd("Codex · GPT-6.2 Sol", 1_000_000, 100_000, 500_000);
    assert!((c_codex - 2.10).abs() < 0.001, "expected 2.10 got {c_codex}");

    assert_eq!(
        classify_task_category("prueba hunyuan 3d en blender", None, &[]),
        "3d_blender"
    );
    assert_eq!(
        classify_task_category("arregla RemoteEvent", Some("my-roblox-place"), &[]),
        "roblox"
    );

    let now = 1_800_000_000i64;
    let events = vec![
        UsageEvent {
            ts_utc: now - 600,
            model_key: "AGY · Gemini 4 Neon".into(),
            input: 400_000,
            output: 100_000,
            cache: 100_000,
            thinking: 0,
            api_cost_usd: 2.5,
            is_free: false,
            project: Some("agent-orchestrator".into()),
            latency_ms: 4_200,
            succeeded: true,
            undone: false,
            steered: false,
            task_category: Some("coding".into()),
        },
        UsageEvent {
            ts_utc: now - 40_000,
            model_key: "Claude · Opus 5.5".into(),
            input: 1_000_000,
            output: 200_000,
            cache: 200_000,
            thinking: 0,
            api_cost_usd: 7.5,
            is_free: false,
            project: Some("agent-orchestrator".into()),
            latency_ms: 18_500,
            succeeded: true,
            undone: false,
            steered: true,
            task_category: Some("debug".into()),
        },
        UsageEvent {
            ts_utc: now - 10 * 86_400,
            model_key: "OpenCode · DeepSeek V4.1 Flash Free".into(),
            input: 100_000,
            output: 20_000,
            cache: 0,
            thinking: 0,
            api_cost_usd: 0.036,
            is_free: true,
            project: Some("demo-studio".into()),
            latency_ms: 1_800,
            succeeded: true,
            undone: true,
            steered: false,
            task_category: Some("video".into()),
        },
    ];
    let empty = std::collections::HashMap::new();
    let hr = summarize_usage_period(&events, &empty, UsagePeriod::Hour, now, 40.0);
    assert_eq!(hr.turns, 1);
    assert!((hr.api_equivalent_usd - 2.5).abs() < 0.001);
    assert!(hr.saved_usd > 2.0);

    let day = summarize_usage_period(&events, &empty, UsagePeriod::Day, now, 40.0);
    assert_eq!(day.turns, 2);
    assert!((day.api_equivalent_usd - 10.0).abs() < 0.001);

    let month = summarize_usage_period(&events, &empty, UsagePeriod::Month, now, 40.0);
    assert_eq!(month.turns, 3);
    assert_eq!(month.free_turns, 1);
    assert!(month.cache_saved_usd > 0.0);
    assert!(!month.improvement_tips.is_empty());

    let mut hist = std::collections::HashMap::new();
    hist.insert(
        "AGY · Gemini 4 Neon".to_string(),
        PersistedModelUsage {
            input: 1_000_000,
            output: 100_000,
            cache: 10_000_000,
            thinking: 0,
            cost: 0.0,
            has_cost: false,
            turns: 20,
        },
    );
    let all = summarize_usage_period(&events, &hist, UsagePeriod::All, now, 40.0);
    assert!(all.turns >= 22);
    assert!(all.cache_saved_usd > 25.0);
    assert!(!all.cache_drop_alert);

    let bad_claude = AccountTelemetry {
        logged_in: true,
        note: Some("Failed to authenticate: OAuth session expired".into()),
        ..Default::default()
    };
    let pf = preflight_engine_health(AgentKind::ClaudeCode, Some(&bad_claude));
    assert!(!pf.healthy);
    assert!(pf.reason.unwrap_or_default().contains("expired"));

    let codex_5h_full = AccountTelemetry {
        logged_in: true,
        windows: vec![
            PlanQuotaWindow {
                label: "5h".into(),
                used_percent: 100.0,
                reset_label: Some("en 2h".into()),
                reset_at_epoch: None,
                window_minutes: Some(300),
            },
            PlanQuotaWindow {
                label: "7d".into(),
                used_percent: 25.0,
                reset_label: None,
                reset_at_epoch: None,
                window_minutes: Some(10_080),
            },
        ],
        ..Default::default()
    };
    assert!(!preflight_engine_health(AgentKind::CodexCli, Some(&codex_5h_full)).healthy);

    let agy_partial = AccountTelemetry {
        logged_in: true,
        windows: vec![
            PlanQuotaWindow {
                label: "Gemini Pro".into(),
                used_percent: 100.0,
                reset_label: None,
                reset_at_epoch: None,
                window_minutes: None,
            },
            PlanQuotaWindow {
                label: "Gemini Flash".into(),
                used_percent: 15.0,
                reset_label: None,
                reset_at_epoch: None,
                window_minutes: None,
            },
        ],
        ..Default::default()
    };
    assert!(preflight_engine_health(AgentKind::Antigravity, Some(&agy_partial)).healthy);
}
