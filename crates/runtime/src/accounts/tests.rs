//! Pruebas unitarias de perfiles multi-cuenta y parsers de cuotas (Codex, Claude, AGY, Copilot, OpenCode).

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use orchestrator_core::AgentKind;

use super::agy::parse_agy_quota;
use super::codex::read_codex_auth_meta;
use super::*;

#[test]
fn env_selects_profile_dir_only_for_supported_kinds() {
    let claude = env_for(AgentKind::ClaudeCode, Some("account-2"));
    assert_eq!(claude[0].0, "CLAUDE_CONFIG_DIR");
    assert!(claude[0].1.ends_with("account-2"));
    let codex = env_for(AgentKind::CodexCli, Some("account-1"));
    assert_eq!(codex[0].0, "CODEX_HOME");
    assert!(env_for(AgentKind::Antigravity, Some("x")).is_empty());
    assert!(env_for(AgentKind::OpenCode, Some("x")).is_empty());
    assert!(env_for(AgentKind::ClaudeCode, None).is_empty());
}

#[test]
fn parses_codex_rate_limits_from_session_jsonl() {
    let root = std::env::temp_dir().join(format!("codexq-{}", std::process::id()));
    let sess = root.join("sessions").join("2026");
    std::fs::create_dir_all(&sess).unwrap();
    std::fs::write(
        sess.join("rollout.jsonl"),
        "{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"plan_type\":\"plus\",\"primary\":{\"used_percent\":12.5,\"window_minutes\":300,\"resets_at\":1794700949},\"secondary\":{\"used_percent\":98.0,\"window_minutes\":10080,\"resets_at\":1794939974}}}}\n",
    )
    .unwrap();
    let (plan, wins, _) = read_codex_quota_from_dir(&root);
    assert_eq!(plan.as_deref(), Some("ChatGPT Plus"));
    assert_eq!(wins.len(), 2);
    assert_eq!(wins[0].label, "Ventana 5h");
    assert_eq!(wins[1].label, "Límite 7d");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn decodes_codex_jwt_email_and_opencode_providers() {
    let root = std::env::temp_dir().join(format!("ocmeta-{}", std::process::id()));
    let share = root.join(".local").join("share").join("opencode");
    std::fs::create_dir_all(&share).unwrap();
    std::fs::write(
        share.join("account.json"),
        r#"{"accounts":{"a1":{"serviceID":"opencode-go"},"a2":{"serviceID":"groq"}}}"#,
    )
    .unwrap();
    let provs = crate::models::read_opencode_providers(Some(&root), None);
    assert_eq!(provs, vec!["groq", "opencode-go"]);

    let payload = URL_SAFE_NO_PAD.encode(
        br#"{"email":"user@example.com","https://api.openai.com/auth":{"chatgpt_plan_type":"plus"}}"#,
    );
    let codex_dir = root.join("codex");
    std::fs::create_dir_all(&codex_dir).unwrap();
    std::fs::write(
        codex_dir.join("auth.json"),
        format!(r#"{{"tokens":{{"id_token":"hdr.{payload}.sig"}}}}"#),
    )
    .unwrap();
    let (email, plan) = read_codex_auth_meta(&codex_dir);
    assert_eq!(email.as_deref(), Some("user@example.com"));
    assert_eq!(plan.as_deref(), Some("ChatGPT Plus"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn applies_claude_specialized_windows_only_to_matching_families() {
    let win = |label: &str, used_percent: f32| PlanQuotaWindow {
        label: label.to_string(),
        used_percent,
        reset_label: None,
        reset_at_epoch: None,
        window_minutes: None,
    };
    let windows = vec![
        win("Ventana 5h", 20.0),
        win("Límite 7d", 35.0),
        win("Sonnet 7d", 100.0),
        win("Opus 7d", 75.0),
    ];
    let labels = |model: &str| {
        claude_quota_windows_for_model(&windows, model)
            .map(|window| window.label.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(labels("sonnet"), ["Ventana 5h", "Límite 7d", "Sonnet 7d"]);
    assert_eq!(
        labels("claude-opus-5-5"),
        ["Ventana 5h", "Límite 7d", "Opus 7d"]
    );
    assert_eq!(labels("haiku"), ["Ventana 5h", "Límite 7d"]);
}

#[test]
fn reads_antigravity_remaining_and_resets_by_model_group() {
    let windows = parse_agy_quota(concat!(
        "Gemini Models\tWeekly Limit Remaining\t69%\t2026-11-25T21:23:00Z\n",
        "Gemini Models\tFive Hour Limit Remaining\t0%\t2026-11-19T02:23:00Z\n",
        "Claude and GPT models\tFive Hour Limit Remaining\t7%\t2026-11-19T05:44:24Z\n",
        "Gemini 4 Argon\tGemini 4 Argon Weekly Limit\t78%\t2026-11-25T21:13:19Z\n",
        "Invalid\tWindow\t110%\t2026-11-25T21:13:19Z\n",
    ));
    assert_eq!(windows.len(), 4);
    assert!(windows.iter().all(|window| window.reset_label.is_some()));
    assert_eq!(
        agy_quota_windows_for_model(&windows, "gemini-4-hydrogen-medium")
            .map(|window| window.used_percent)
            .collect::<Vec<_>>(),
        [31.0, 100.0]
    );
    assert_eq!(
        agy_quota_windows_for_model(&windows, "claude-opus-5-5-medium")
            .map(|window| window.used_percent)
            .collect::<Vec<_>>(),
        [93.0]
    );
    assert_eq!(
        agy_quota_windows_for_model(&windows, "gemini-4-argon-high")
            .map(|window| window.used_percent)
            .collect::<Vec<_>>(),
        [22.0]
    );
    assert_eq!(
        agy_quota_remaining_for_model(&windows, "gemini-4-hydrogen-medium"),
        Some(0.0)
    );
    assert_eq!(
        agy_quota_remaining_for_model(&windows, "claude-opus-5-5-medium"),
        Some(7.0)
    );
    assert_eq!(
        agy_quota_remaining_for_model(&windows, "gemini-4-argon-high"),
        Some(78.0)
    );
    assert_eq!(agy_quota_remaining_for_model(&windows, ""), Some(78.0));

    let no_reset = parse_agy_quota("Gemini Models\tFive Hour Limit Remaining\t100%\n");
    assert_eq!(no_reset.len(), 1);
    assert_eq!(
        agy_quota_remaining_for_model(&no_reset, "gemini-4-neon-medium"),
        Some(100.0)
    );
}

#[test]
fn parses_opencode_stats_and_codex_models() {
    let sample = r#"
│                      MODEL USAGE                       │
├────────────────────────────────────────────────────────┤
│ groq/qwen/qwen3.8-27b                                  │
│  Messages                                           71 │
│  Input Tokens                                    27.3K │
│  Output Tokens                                    4.7K │
│  Cache Read                                          0 │
│  Cache Write                                         0 │
│  Cost                                          $0.0408 │
├────────────────────────────────────────────────────────┤
│ opencode/deepseek-v4.1-flash-free                      │
│  Messages                                            7 │
│  Input Tokens                                        0 │
│  Output Tokens                                       0 │
│  Cost                                          $0.0000 │
└────────────────────────────────────────────────────────┘
"#;
    let parsed = parse_opencode_stats_output(sample);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].model, "groq/qwen/qwen3.8-27b");
    assert_eq!(parsed[0].turns, 71);
    assert_eq!(parsed[0].input_tokens, 27_300);
    assert_eq!(parsed[0].output_tokens, 4_700);
    assert_eq!(parsed[0].cost_usd, Some(0.0408));
    assert_eq!(parsed[1].model, "opencode/deepseek-v4.1-flash-free");
    assert_eq!(parsed[1].turns, 7);
}

#[test]
fn extracts_github_device_code_from_ansi_output() {
    let code_out =
        "\x1b[32mGo to:\x1b[0m https://github.com/login/device\nEnter code: a270-2d57\n";
    assert_eq!(extract_device_code(code_out).as_deref(), Some("A270-2D57"));
}

#[test]
fn parses_opencode_v2_stats_json() {
    let json = "\u{feff}{\n  \"models\": [\n    {\n      \"model\": { \"id\": \"big-pickle\", \"providerID\": \"opencode\", \"variant\": \"default\" },\n      \"steps\": 5,\n      \"tokens\": { \"input\": 4000, \"output\": 20, \"reasoning\": 10, \"cache\": { \"read\": 1500, \"write\": 0 } },\n      \"cost\": 0\n    },\n    {\n      \"model\": { \"id\": \"big-pickle\", \"providerID\": \"opencode\", \"variant\": \"low\" },\n      \"steps\": 1,\n      \"tokens\": { \"input\": 100, \"output\": 5, \"reasoning\": 0, \"cache\": { \"read\": 0, \"write\": 0 } },\n      \"cost\": 0\n    },\n    {\n      \"model\": { \"id\": \"gemini-3-flash-preview\", \"providerID\": \"google\", \"variant\": \"default\" },\n      \"steps\": 3,\n      \"tokens\": { \"input\": 50000, \"output\": 50, \"reasoning\": 60, \"cache\": { \"read\": 0, \"write\": 0 } },\n      \"cost\": 0.025\n    }\n  ]\n}";
    let parsed = parse_opencode_stats_json(json);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].model, "google/gemini-3-flash-preview");
    assert_eq!(parsed[0].input_tokens, 50_000);
    assert_eq!(parsed[0].output_tokens, 110);
    assert_eq!(parsed[1].model, "opencode/big-pickle");
    assert_eq!(parsed[1].turns, 6);
    assert_eq!(parsed[1].input_tokens, 4_100);
    assert_eq!(parsed[1].output_tokens, 35);
    assert_eq!(parsed[1].cache_tokens, 1_500);
}

#[test]
fn parses_antigravity_json_and_space_table_and_maps_argon_fallback() {
    let json = r#"{
        "status": "SUCCESS",
        "command": {
            "name": "usage",
            "data": {
                "groups": [
                    {
                        "name": "Gemini Models",
                        "buckets": [
                            {"id": "gemini-weekly", "name": "Weekly Limit Remaining", "window": "weekly", "remaining_fraction": 0.482, "reset_time": "2026-12-16T07:14:53Z"},
                            {"id": "gemini-5h", "name": "Five Hour Limit Remaining", "window": "5h", "remaining_fraction": 0.955, "reset_time": "2026-12-11T10:15:26Z"}
                        ]
                    },
                    {
                        "name": "Claude and GPT models",
                        "buckets": [
                            {"id": "3p-weekly", "name": "Weekly Limit Remaining", "window": "weekly", "remaining_fraction": 1.0},
                            {"id": "3p-5h", "name": "Five Hour Limit Remaining", "window": "5h", "remaining_fraction": 1.0}
                        ]
                    }
                ]
            }
        }
    }"#;
    let windows = parse_agy_quota(json);
    assert_eq!(windows.len(), 4);
    assert_eq!(windows[0].window_minutes, Some(10_080));
    assert_eq!(windows[1].window_minutes, Some(300));
    assert!((windows[0].used_percent - 51.8).abs() < 0.2);
    assert!((windows[1].used_percent - 4.5).abs() < 0.2);
    // Without a dedicated Argon group, Argon & Orchestrator map cleanly to Gemini Models.
    let argon_rem = agy_quota_remaining_for_model(&windows, "gemini-pro-orchestrator-argon");
    assert!(argon_rem.is_some_and(|r| (r - 48.2).abs() < 0.2));

    let spaced = concat!(
        "Quota:\n",
        "Gemini Models          Weekly Limit Remaining     48%   2026-12-15 23:14 PST\n",
        "Gemini Models          Five Hour Limit Remaining  96%   2026-12-11 02:15 PST\n",
        "Claude and GPT models  Weekly Limit Remaining     100%  \n",
    );
    let spaced_wins = parse_agy_quota(spaced);
    assert_eq!(spaced_wins.len(), 3);
    assert_eq!(spaced_wins[0].window_minutes, Some(10_080));
    assert_eq!(spaced_wins[1].window_minutes, Some(300));
    assert_eq!(spaced_wins[0].reset_label.as_deref(), Some("15/12 23:14"));
    assert_eq!(spaced_wins[1].used_percent, 4.0);
}

#[test]
fn codex_resets_expired_windows_and_prefers_primary_codex_limit() {
    let root = std::env::temp_dir().join(format!("codexq-exp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let sess = root.join("sessions").join("2026");
    std::fs::create_dir_all(&sess).unwrap();
    // Single session with main `codex` limit followed by an auxiliary limit_id with null windows.
    std::fs::write(
        sess.join("rollout.jsonl"),
        concat!(
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"limit_id\":\"codex\",\"plan_type\":\"prolite\",\"primary\":{\"used_percent\":85.0,\"window_minutes\":300,\"resets_at\":1700000000},\"secondary\":{\"used_percent\":26.0,\"window_minutes\":10080,\"resets_at\":1900000000}}}}\n",
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"limit_id\":\"codex_spark\",\"plan_type\":\"prolite\",\"primary\":null,\"secondary\":null}}}\n",
        ),
    )
    .unwrap();
    let (plan, wins, _, _) =
        super::codex::read_codex_quota_and_models_from_dir_at(&root, 1_800_000_000);
    assert_eq!(plan.as_deref(), Some("ChatGPT Prolite"));
    assert_eq!(wins.len(), 2);
    // Primary 5h window reset at 1.7B (< 1.8B) -> normalized to 0% used (100% free).
    assert_eq!(wins[0].used_percent, 0.0);
    assert!(wins[0].reset_label.is_none());
    // Secondary 7d window resets at 1.9B (> 1.8B) -> preserves 26% used.
    assert_eq!(wins[1].used_percent, 26.0);
    assert!(wins[1].reset_label.is_some());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn parses_claude_live_quota_summary_and_normalizes_expired() {
    let now = 1_796_960_000_i64; // 2026-12-11
    let active = super::claude::parse_claude_quota_summary(
        "allowed · five hour · 37% used · resets 12/12 10:15 UTC",
        now,
    )
    .expect("five_hour summary");
    assert_eq!(active.label, "Ventana 5h");
    assert_eq!(active.used_percent, 37.0);
    assert_eq!(active.window_minutes, Some(300));
    assert!(active.reset_at_epoch.is_some());

    let rejected = super::claude::parse_claude_quota_summary(
        "rejected · seven day sonnet · resets 15/12 00:00 UTC",
        now,
    )
    .expect("rejected sonnet summary");
    assert_eq!(rejected.label, "Sonnet 7d");
    assert_eq!(rejected.used_percent, 100.0);

    let expired = super::claude::parse_claude_quota_summary(
        "allowed · five hour · 90% used · resets 01/12 10:00 UTC",
        now,
    )
    .expect("expired summary");
    assert_eq!(expired.used_percent, 0.0);
    assert!(expired.reset_label.is_none());
}
