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

#[test]
fn parses_claude_usage_command_report() {
    use chrono::TimeZone;
    let now = chrono::Local.with_ymd_and_hms(2026, 12, 31, 23, 0, 0).unwrap();
    let report = "Current session: 74% used · 2h 53m of 5h · resets Jan 1, 2:50am (America/Caracas)\nCurrent week (all models): 7% used · day 2 of 7 · resets Jan 5, 1pm (America/Caracas)\n  66%  Check which models";
    let windows = super::claude::parse_claude_usage_report(report, now);
    let got: Vec<_> = windows.iter().map(|w| (w.label.as_str(), w.used_percent)).collect();
    assert_eq!(got, [("Ventana 5h", 74.0), ("Límite 7d", 7.0)]);
    let at = |d, h, m| chrono::Local.with_ymd_and_hms(2027, 1, d, h, m, 0).unwrap().timestamp();
    assert_eq!(windows[0].reset_at_epoch, Some(at(1, 2, 50)));
    assert_eq!(windows[1].reset_at_epoch, Some(at(5, 13, 0)));
}

#[test]
fn reads_claude_credentials_state_across_layouts_and_timestamp_formats() {
    let dir = tempfile::tempdir().unwrap();
    // Missing file -> default non-existent state.
    let empty = read_claude_credentials_state(dir.path());
    assert!(!empty.exists);
    assert!(!empty.has_refresh_token);

    // Direct CLAUDE_CONFIG_DIR layout with millisecond epoch timestamps.
    let now = 1_800_000_000_i64;
    let access_exp_ms = (now - 3_600) * 1_000; // expired 1h ago
    let refresh_exp_ms = (now + 20 * 86_400) * 1_000; // valid 20d
    std::fs::write(
        dir.path().join(".credentials.json"),
        serde_json::json!({
            "claudeAiOauth": {
                "accessToken": "sk-ant-oat01-redacted",
                "refreshToken": "sk-ant-ort01-redacted",
                "expiresAt": access_exp_ms,
                "refreshTokenExpiresAt": refresh_exp_ms,
                "subscriptionType": "pro"
            }
        })
        .to_string(),
    )
    .unwrap();
    let creds = read_claude_credentials_state(dir.path());
    assert!(creds.exists);
    assert!(creds.has_access_token);
    assert!(creds.has_refresh_token);
    assert_eq!(creds.expires_at, Some(now - 3_600));
    assert_eq!(creds.refresh_token_expires_at, Some(now + 20 * 86_400));
    assert_eq!(creds.subscription_type.as_deref(), Some("Claude Pro"));
    assert!(creds.access_token_expired_at(now));
    assert!(!creds.access_token_valid_at(now));
    assert!(creds.refresh_token_valid_at(now));

    // Home-dir `.claude/.credentials.json` layout with RFC3339 & epoch-seconds.
    let home_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home_dir.path().join(".claude")).unwrap();
    std::fs::write(
        home_dir.path().join(".claude").join(".credentials.json"),
        serde_json::json!({
            "claudeAiOauth": {
                "accessToken": "tok-a",
                "refreshToken": "tok-r",
                "expiresAt": now + 7_200,
                "refreshTokenExpiresAt": "2028-01-01T00:00:00Z",
                "subscriptionType": "claude_max"
            }
        })
        .to_string(),
    )
    .unwrap();
    let home_creds = read_claude_credentials_state(home_dir.path());
    assert!(home_creds.exists);
    assert!(home_creds.access_token_valid_at(now));
    assert!(!home_creds.access_token_expired_at(now));
    assert!(home_creds.refresh_token_valid_at(now));
    assert_eq!(home_creds.subscription_type.as_deref(), Some("Claude Max"));
}

#[test]
fn effective_proxy_for_respects_uses_cockpit_proxy_and_trims() {
    for kind in [
        AgentKind::ClaudeCode,
        AgentKind::CodexCli,
        AgentKind::Antigravity,
        AgentKind::OpenCode,
    ] {
        let allowed = crate::agent_runner::uses_cockpit_proxy(kind);
        let got = effective_proxy_for(kind, Some("  http://127.0.0.1:18080  "));
        if allowed {
            assert_eq!(got, Some("http://127.0.0.1:18080"));
        } else {
            assert_eq!(got, None);
        }
        assert_eq!(effective_proxy_for(kind, Some("   ")), None);
        assert_eq!(effective_proxy_for(kind, None), None);
    }
}

#[test]
fn claude_probe_never_downgrades_valid_refresh_token_on_transient_timeout_or_proxy_error() {
    let now = 1_800_000_000_i64;
    let expired_access_valid_refresh = ClaudeCredentialsState {
        exists: true,
        has_access_token: true,
        has_refresh_token: true,
        expires_at: Some(now - 7_200),
        refresh_token_expires_at: Some(now + 25 * 86_400),
        subscription_type: Some("Claude Pro".into()),
    };

    // 1. CLI timeout with valid refreshToken -> stays logged_in=true + TokenNeedsRefresh + healthy preflight.
    let tel_timeout = super::inspect::resolve_claude_telemetry_from_probe(
        Err("Status probe timed out after 8s"),
        &expired_access_valid_refresh,
        Some("dev@example.com".into()),
        Some("Claude Pro".into()),
        None,
        Vec::new(),
        Default::default(),
        Vec::new(),
        true,
        now,
    );
    assert!(tel_timeout.logged_in);
    assert_eq!(
        tel_timeout.auth_state,
        Some(AuthState::TokenNeedsRefresh {
            refresh_valid_until: Some(now + 25 * 86_400),
        })
    );
    assert!(
        preflight_engine_health(AgentKind::ClaudeCode, Some(&tel_timeout)).healthy,
        "TokenNeedsRefresh must NOT block preflight as signed out"
    );

    // 2. Proxy error with valid accessToken -> stays logged_in=true + ProbeError { transient: true, proxy_error: true }.
    let valid_access = ClaudeCredentialsState {
        expires_at: Some(now + 3_600),
        ..expired_access_valid_refresh.clone()
    };
    let tel_proxy = super::inspect::resolve_claude_telemetry_from_probe(
        Err("ERR_PROXY_TUNNEL 127.0.0.1:18080"),
        &valid_access,
        Some("dev@example.com".into()),
        None,
        None,
        Vec::new(),
        Default::default(),
        Vec::new(),
        true,
        now,
    );
    assert!(tel_proxy.logged_in);
    assert_eq!(
        tel_proxy.auth_state,
        Some(AuthState::ProbeError {
            transient: true,
            proxy_error: true,
        })
    );
    assert!(preflight_engine_health(AgentKind::ClaudeCode, Some(&tel_proxy)).healthy);

    // 3. CLI reports loggedIn:false while refreshToken is still valid -> stays logged_in=true + TokenNeedsRefresh.
    let tel_false_with_refresh = super::inspect::resolve_claude_telemetry_from_probe(
        Ok(r#"{"loggedIn":false}"#),
        &expired_access_valid_refresh,
        Some("dev@example.com".into()),
        None,
        None,
        Vec::new(),
        Default::default(),
        Vec::new(),
        true,
        now,
    );
    assert!(tel_false_with_refresh.logged_in);
    assert!(matches!(
        tel_false_with_refresh.auth_state,
        Some(AuthState::TokenNeedsRefresh { .. })
    ));

    // 4. Both access and refresh expired -> SessionExpired + logged_in=false + unhealthy preflight.
    let both_expired = ClaudeCredentialsState {
        exists: true,
        has_access_token: true,
        has_refresh_token: true,
        expires_at: Some(now - 7_200),
        refresh_token_expires_at: Some(now - 60),
        subscription_type: None,
    };
    let tel_expired = super::inspect::resolve_claude_telemetry_from_probe(
        Ok(r#"{"loggedIn":false}"#),
        &both_expired,
        None,
        None,
        None,
        Vec::new(),
        Default::default(),
        Vec::new(),
        true,
        now,
    );
    assert!(!tel_expired.logged_in);
    assert_eq!(tel_expired.auth_state, Some(AuthState::SessionExpired));
    assert!(!preflight_engine_health(AgentKind::ClaudeCode, Some(&tel_expired)).healthy);

    // 5. Truly signed out (no credentials) -> SignedOut + logged_in=false + unhealthy preflight.
    let tel_signed_out = super::inspect::resolve_claude_telemetry_from_probe(
        Ok(r#"{"loggedIn":false}"#),
        &ClaudeCredentialsState::default(),
        None,
        None,
        None,
        Vec::new(),
        Default::default(),
        Vec::new(),
        true,
        now,
    );
    assert!(!tel_signed_out.logged_in);
    assert_eq!(tel_signed_out.auth_state, Some(AuthState::SignedOut));
    assert!(!preflight_engine_health(AgentKind::ClaudeCode, Some(&tel_signed_out)).healthy);

    // 6. Connected status + /usage proxy error surfaces error in note instead of swallowing it.
    let usage_proxy_err = super::claude::ClaudeUsageFetchOutcome {
        windows: Vec::new(),
        probe_error: Some("ERR_PROXY_TUNNEL connecting to 127.0.0.1:18080".into()),
        proxy_error: true,
        auth_error: false,
        transient: true,
        skipped: false,
    };
    let tel_usage_err = super::inspect::resolve_claude_telemetry_from_probe(
        Ok(r#"{"loggedIn":true,"email":"dev@example.com","subscriptionType":"pro"}"#),
        &valid_access,
        None,
        None,
        None,
        Vec::new(),
        usage_proxy_err,
        Vec::new(),
        true,
        now,
    );
    assert!(tel_usage_err.logged_in);
    assert_eq!(
        tel_usage_err.auth_state,
        Some(AuthState::ProbeError {
            transient: true,
            proxy_error: true,
        })
    );
    assert!(
        tel_usage_err
            .note
            .as_deref()
            .is_some_and(|n| n.contains("ERR_PROXY_TUNNEL"))
    );
}

#[test]
fn claude_usage_probe_skip_policy_and_cross_process_lock() {
    let now = 1_800_000_000_i64;
    let expired_access_valid_refresh = ClaudeCredentialsState {
        exists: true,
        has_access_token: true,
        has_refresh_token: true,
        expires_at: Some(now - 600),
        refresh_token_expires_at: Some(now + 86_400),
        subscription_type: None,
    };
    let valid_access = ClaudeCredentialsState {
        expires_at: Some(now + 3_600),
        ..expired_access_valid_refresh.clone()
    };

    assert!(super::claude::should_skip_claude_usage_probe(
        &valid_access,
        now,
        false,
        Some("http://127.0.0.1:18080")
    ));
    assert!(super::claude::should_skip_claude_usage_probe(
        &expired_access_valid_refresh,
        now,
        true,
        None
    ));
    assert!(!super::claude::should_skip_claude_usage_probe(
        &expired_access_valid_refresh,
        now,
        true,
        Some("http://127.0.0.1:18080")
    ));
    assert!(!super::claude::should_skip_claude_usage_probe(
        &valid_access,
        now,
        true,
        None
    ));

    // Cross-process lock: acquire, reject concurrent, release on drop, recover stale lock.
    let dir = tempfile::tempdir().unwrap();
    let lock1 = super::claude::acquire_claude_probe_lock_in(
        dir.path(),
        Some("work"),
        std::time::Duration::from_millis(50),
        std::time::Duration::from_secs(60),
    )
    .expect("initial lock should succeed");
    assert!(dir.path().join("claude_probe_work.lock").is_file());
    let lock2 = super::claude::acquire_claude_probe_lock_in(
        dir.path(),
        Some("work"),
        std::time::Duration::from_millis(120),
        std::time::Duration::from_secs(60),
    );
    assert!(lock2.is_none(), "concurrent lock must not succeed while held");
    drop(lock1);
    assert!(!dir.path().join("claude_probe_work.lock").exists());

    // Simulate stale crashed lock file.
    std::fs::write(dir.path().join("claude_probe_work.lock"), "pid=99999\nts=1\n").unwrap();
    let recovered = super::claude::acquire_claude_probe_lock_in(
        dir.path(),
        Some("work"),
        std::time::Duration::from_millis(50),
        std::time::Duration::from_secs(60),
    );
    assert!(recovered.is_some(), "stale lock should be recovered cleanly");
}

#[test]
fn codex_multiline_status_and_auth_json_timeout_fallback() {
    let noisy_ok = "\x1b[33mWARNING: update available (v0.99)\x1b[0m\nChecking credentials...\nLogged in using ChatGPT (user@example.com)\n";
    let (logged, line) = super::codex::parse_codex_login_status(noisy_ok);
    assert!(logged);
    assert_eq!(
        line.as_deref(),
        Some("Logged in using ChatGPT (user@example.com)")
    );

    let noisy_out = "WARNING: proxy slow\nNot logged in\n";
    let (logged_out, line_out) = super::codex::parse_codex_login_status(noisy_out);
    assert!(!logged_out);
    assert_eq!(line_out.as_deref(), Some("Not logged in"));

    let dir = tempfile::tempdir().unwrap();
    assert!(!super::codex::codex_auth_has_tokens(dir.path()));
    std::fs::write(
        dir.path().join("auth.json"),
        r#"{"tokens":{"access_token":"tok","refresh_token":"ref"}}"#,
    )
    .unwrap();
    assert!(super::codex::codex_auth_has_tokens(dir.path()));

    // Timeout fallback preserves logged_in=true when auth.json has tokens.
    let tel_fallback = super::inspect::resolve_codex_telemetry_from_probe(
        Err("Status probe timed out after 8s"),
        true,
        Some("dev@example.com".into()),
        Some("ChatGPT Plus".into()),
        None,
        Vec::new(),
        None,
        Vec::new(),
        true,
    );
    assert!(tel_fallback.logged_in);
    assert_eq!(
        tel_fallback.auth_state,
        Some(AuthState::ProbeError {
            transient: true,
            proxy_error: false,
        })
    );

    let tel_no_tokens = super::inspect::resolve_codex_telemetry_from_probe(
        Err("Status probe timed out after 8s"),
        false,
        None,
        None,
        None,
        Vec::new(),
        None,
        Vec::new(),
        true,
    );
    assert!(!tel_no_tokens.logged_in);
}

#[test]
fn usage_period_model_row_populates_fields_without_codex_cache_double_count() {
    let now = 1_800_000_000_i64;
    let events = vec![
        UsageEvent {
            ts_utc: now - 300,
            model_key: "Codex · GPT-6.2 Sol".into(),
            input: 100_000, // OpenAI input includes cached_input_tokens (80_000)
            output: 10_000,
            cache: 80_000,
            thinking: 2_000,
            api_cost_usd: 0.0,
            is_free: false,
            project: Some("repo".into()),
            latency_ms: 2_000,
            succeeded: true,
            undone: false,
            steered: false,
            task_category: Some("coding".into()),
        },
        UsageEvent {
            ts_utc: now - 200,
            model_key: "Claude · Sonnet 5.5".into(),
            input: 50_000, // Claude input excludes cache
            output: 5_000,
            cache: 30_000,
            thinking: 1_000,
            api_cost_usd: 0.0,
            is_free: false,
            project: Some("repo".into()),
            latency_ms: 1_500,
            succeeded: true,
            undone: false,
            steered: false,
            task_category: Some("coding".into()),
        },
    ];
    let empty = std::collections::HashMap::new();
    let summary = summarize_usage_period(&events, &empty, UsagePeriod::Hour, now, 20.0);

    let codex_row = summary
        .by_model
        .iter()
        .find(|r| r.model_key == "Codex · GPT-6.2 Sol")
        .expect("codex row");
    assert_eq!(codex_row.input, 20_000);
    assert_eq!(codex_row.cache, 80_000);
    assert_eq!(codex_row.output, 10_000);
    assert_eq!(codex_row.thinking, 2_000);
    assert_eq!(codex_row.tokens, 110_000);

    let claude_row = summary
        .by_model
        .iter()
        .find(|r| r.model_key == "Claude · Sonnet 5.5")
        .expect("claude row");
    assert_eq!(claude_row.input, 50_000);
    assert_eq!(claude_row.cache, 30_000);
    assert_eq!(claude_row.output, 5_000);
    assert_eq!(claude_row.thinking, 1_000);
    assert_eq!(claude_row.tokens, 85_000);

    assert_eq!(summary.input_tokens, 70_000);
    assert_eq!(summary.cache_tokens, 110_000);
    assert_eq!(summary.output_tokens, 15_000);
    assert_eq!(summary.total_tokens, 195_000);
}

#[test]
fn caches_claude_and_codex_jsonl_and_updates_when_file_grows() {
    let dir = tempfile::tempdir().unwrap();
    let claude_proj = dir.path().join(".claude").join("projects").join("p1");
    std::fs::create_dir_all(&claude_proj).unwrap();
    let claude_file = claude_proj.join("session.jsonl");
    let line1 = "{\"message\":{\"id\":\"m1\",\"model\":\"claude-sonnet-5-5\",\"usage\":{\"input_tokens\":100,\"output_tokens\":20,\"cache_read_input_tokens\":50}}}\n";
    std::fs::write(&claude_file, line1).unwrap();

    let first = super::claude::read_claude_recent_model_usage(dir.path());
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].input_tokens, 100);
    // Second read hits cache.
    let second = super::claude::read_claude_recent_model_usage(dir.path());
    assert_eq!(second[0].input_tokens, 100);

    // Growing the file invalidates `(path, mtime, len)` cache.
    let line2 = "{\"message\":{\"id\":\"m2\",\"model\":\"claude-sonnet-5-5\",\"usage\":{\"input_tokens\":250,\"output_tokens\":40,\"cache_read_input_tokens\":0}}}\n";
    std::fs::write(&claude_file, format!("{line1}{line2}")).unwrap();
    let third = super::claude::read_claude_recent_model_usage(dir.path());
    assert_eq!(third[0].input_tokens, 350);
    assert_eq!(third[0].turns, 2);
}

#[test]
fn extracts_oauth_urls_device_codes_and_disconnects_opencode_atomically() {
    assert_eq!(
        extract_oauth_url("Visit https://claude.ai/oauth/authorize?client_id=abc&state=123.").as_deref(),
        Some("https://claude.ai/oauth/authorize?client_id=abc&state=123")
    );
    assert_eq!(
        extract_oauth_url("\x1b]8;;https://auth.openai.com/codex/device?x=1\x07click\x1b]8;;\x07")
            .as_deref(),
        Some("https://auth.openai.com/codex/device?x=1")
    );
    assert_eq!(
        extract_oauth_url("https://claude.ai.evil.example/oauth"),
        None
    );
    assert_eq!(extract_device_code("Code: ABCD-12345").as_deref(), Some("ABCD-12345"));
    assert_eq!(extract_device_code("auto-save is enabled"), None);

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("auth.json"),
        r#"{"github-copilot":{"token":"x"},"openrouter":{"token":"y"}}"#,
    )
    .unwrap();
    let acc_raw = r#"{"accounts":{"a1":{"serviceID":"openrouter"}},"active":{"openrouter":"a1"}}"#;
    std::fs::write(dir.path().join("account.json"), acc_raw).unwrap();

    let changed = super::auth::disconnect_opencode_provider_in(dir.path(), "github-copilot").unwrap();
    assert!(changed);
    let auth_after: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("auth.json")).unwrap())
            .unwrap();
    assert!(auth_after.get("github-copilot").is_none());
    assert!(auth_after.get("openrouter").is_some());
    // Unrelated account.json must not have been rewritten.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("account.json")).unwrap(),
        acc_raw
    );

    // Generalized cancelable login status API.
    cancel_engine_login(AgentKind::CodexCli);
    let st = engine_login_status(AgentKind::CodexCli);
    assert_eq!(st.kind, AgentKind::CodexCli);
    assert_eq!(st.phase, EngineLoginPhase::Cancelled);
    assert!(!st.phase.is_active());
}
