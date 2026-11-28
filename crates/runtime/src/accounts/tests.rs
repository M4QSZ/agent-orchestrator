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
    let windows = parse_claude_oauth_usage_json(
        r#"{
            "five_hour":{"utilization":20.0},
            "seven_day":{"utilization":35.0},
            "seven_day_sonnet":{"utilization":100.0},
            "seven_day_opus":{"utilization":75.0}
        }"#,
    )
    .unwrap();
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
fn parses_github_copilot_quota_json_and_device_code() {
    let code_out =
        "\x1b[32mGo to:\x1b[0m https://github.com/login/device\nEnter code: a270-2d57\n";
    assert_eq!(extract_device_code(code_out).as_deref(), Some("A270-2D57"));

    let json = r#"{
      "login": "octocat",
      "access_type_sku": "free_limited_copilot",
      "quota_reset_date": "2026-12-01",
      "quota_snapshots": {
        "chat": { "percent_remaining": 100.0, "remaining": 200, "entitlement": 200 },
        "completions": { "percent_remaining": 95.5, "remaining": 1910, "entitlement": 2000 },
        "premium_interactions": { "percent_remaining": 0.0, "remaining": 0, "entitlement": 0 }
      }
    }"#;
    let (plan, wins) = parse_github_copilot_quota_json(json).unwrap();
    assert_eq!(plan, "Copilot Free (octocat)");
    assert_eq!(wins.len(), 2);
    assert_eq!(wins[0].label, "Copilot Chat (200/200)");
    assert_eq!(wins[0].used_percent, 0.0);
    assert_eq!(wins[0].reset_label.as_deref(), Some("2026-12-01"));
    assert_eq!(wins[1].label, "Copilot Completions (1910/2000)");
    assert!((wins[1].used_percent - 4.5).abs() < 0.01);
}

#[test]
fn parses_claude_oauth_usage_json_5h_and_7d() {
    let json = r#"{
      "five_hour": { "utilization": 0.0, "resets_at": "2026-11-17T19:10:00.160485+00:00" },
      "seven_day": { "utilization": 89.0, "resets_at": "2026-11-22T17:00:00.160508+00:00" },
      "seven_day_sonnet": null
    }"#;
    let wins = parse_claude_oauth_usage_json(json).unwrap();
    assert_eq!(wins.len(), 2);
    assert_eq!(wins[0].label, "Ventana 5h");
    assert_eq!(wins[0].used_percent, 0.0);
    assert!(wins[0].reset_label.is_some());
    assert_eq!(wins[1].label, "Límite 7d");
    assert_eq!(wins[1].used_percent, 89.0);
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
