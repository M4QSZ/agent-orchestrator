//! Pruebas unitarias de descubrimiento, clasificación gratuita y JSONC de modelos.

use orchestrator_core::AgentKind;

use super::config_jsonc::{parse_provider_config, strip_jsonc, strip_trailing_commas};
use super::parse_opencode::is_opencode_free_id;
use super::*;

#[test]
fn serializes_custom_model_across_all_engines() {
    let m = CustomModel {
        id: "meta/muse-spark-1.3".into(),
        label: "Muse Spark 1.3".into(),
        kind: AgentKind::OpenCode,
        hint: "Modelo futuro".into(),
    };
    let raw = serde_json::to_string(&vec![m.clone()]).unwrap();
    let parsed: Vec<CustomModel> = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed, vec![m]);
}

#[test]
fn classifies_only_explicit_free_opencode_routes() {
    for free_id in [
        "opencode/deepseek-v4.1-flash-free",
        "opencode/big-pickle",
        "openrouter/nvidia/nemotron-3-ultra-550b-a55b:free",
        "openrouter/openrouter/free",
        "github-copilot/gpt-5-mini",
    ] {
        assert!(is_opencode_free_id(free_id), "{free_id} should be free");
    }
    assert!(!is_opencode_free_id("opencode-go/deepseek-v4-pro"));
    assert!(!is_opencode_free_id("opencode-go/glm-5"));
    assert!(!is_opencode_free_id("google/gemini-3.8-flash-medium"));
    assert!(!is_opencode_free_id("github-copilot/claude-sonnet-5-5"));
    let oc = parse_opencode_models_output(
        "github-models/gpt-4.1\nopencode-go/deepseek-v4-pro\n",
        &["github-models".into()],
    );
    assert!(!oc.iter().any(|m| m.id.starts_with("github-models/")));
    assert!(!oc.iter().any(|m| m.id.starts_with("opencode-go/")));
}

#[test]
fn distinguishes_google_free_models_from_paid_and_credit_routes() {
    let routes = [
        ("google/gemini-4-hydrogen", true),
        ("google/gemini-3.8-flash", true),
        ("google/gemini-4-carbon", false),
        ("mistral/mistral-free", false),
        ("cerebras/gpt-oss-120b", false),
        ("cloudflare/gpt-oss-120b", false),
        ("vercel/gpt-oss-120b", false),
    ];
    let raw = routes.map(|(id, _)| id).join("\n");
    let providers = ["google", "mistral", "cerebras", "cloudflare", "vercel"].map(String::from);
    let models = parse_opencode_models_output(&raw, &providers);
    for (id, free) in routes {
        assert_eq!(
            models.iter().find(|model| model.id == id).unwrap().is_free,
            free,
            "{id}"
        );
    }
    assert!(
        models
            .iter()
            .any(|model| model.hint == "Google Gemini 4 Carbon API (Live)")
    );
}

#[test]
fn parses_configured_providers_without_touching_escaped_strings() {
    let raw = r#"{
        // Preserve URLs and string escapes.
        "provider": {
            "ofox": { "options": {
                "apiKey": "test-key",
                "baseURL": "https://example.test/v1?literal=/*keep*/&q=\"quoted\"",
            }},
            "pollinations": { "options": { "baseURL": "https://example.test/openai", }},
            /* An unresolved key must not make this route available. */
            "nvidia": { "options": {
                "apiKey": "{env:COCKPIT_TEST_MISSING_NVIDIA_KEY_4E59}",
                "baseURL": "https://example.test/v1",
            }},
            "cloudflare": { "options": {
                "apiKey": "test-key",
                "baseURL": "https://example.test/{env:COCKPIT_TEST_MISSING_ACCOUNT_4E59}/v1",
            }},
            "labels-only": { "name": "Not connected" },
        },
        "enabled_provider": ["ofox",],
    }"#;
    let json: serde_json::Value =
        serde_json::from_str(&strip_trailing_commas(&strip_jsonc(raw))).unwrap();
    assert_eq!(
        json["provider"]["ofox"]["options"]["baseURL"],
        "https://example.test/v1?literal=/*keep*/&q=\"quoted\""
    );
    assert_eq!(parse_provider_config(raw), ["ofox", "pollinations"]);
}

#[test]
fn catalog_joins_both_config_files_and_only_seeds_dots_for_openrouter() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("opencode.jsonc"),
        r#"{"provider":{"ofox":{"options":{"apiKey":"test"}},}}"#,
    )
    .unwrap();
    std::fs::write(
        dir.path().join("opencode.json"),
        r#"{"provider":{"ofox":{"options":{"apiKey":"test"}},"openrouter":{"options":{"apiKey":"test"}}}}"#,
    )
    .unwrap();
    let providers = read_opencode_providers(None, Some(dir.path()));
    assert_eq!(providers, ["ofox", "openrouter"]);
    let raw = "ofox/example\n";
    assert!(parse_opencode_models_output(raw, &[]).is_empty());
    let models = parse_opencode_models_output(raw, &providers);
    assert!(models.iter().any(|model| model.id == "ofox/example"));
    assert!(models.iter().any(|model| {
        model.id == "openrouter/dots-studio/dots-3-note-preview:free"
            && model.is_free
            && model.context_window == Some(512 * 1024)
    }));
}

#[test]
fn parses_agy_models_including_future_carbon_and_orchestrator() {
    let sample = "\
Fetching available models...
gemini-4-carbon-low\tGemini 4 Carbon (Low)
gemini-4-carbon-medium\tGemini 4 Carbon (Medium)
gemini-4-carbon-high\tGemini 4 Carbon (High)
gemini-pro-orchestrator-g1-pro\tOrchestrator (Argon)
gpt-oss-120b-medium\tGPT-OSS 120B (Medium)
";
    let list = parse_agy_models_output(sample);
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].id, "gemini-4-carbon");
    assert_eq!(list[0].label, "Gemini 4 Carbon");
    assert_eq!(list[0].efforts, vec!["low", "medium", "high"]);
    assert_eq!(list[1].id, "gemini-pro-orchestrator-g1-pro");
    assert!(list[1].efforts.is_empty());
    assert_eq!(list[2].efforts, vec!["medium"]);
}

#[test]
fn parses_codex_models_cache_and_opencode_live_models() {
    let codex_json = r#"{
      "models": [
        {
          "slug": "gpt-6.5-nova",
          "display_name": "GPT-6.5-Nova",
          "description": "Next flagship coding engine.",
          "visibility": "list",
          "supported_in_api": true,
          "priority": 0,
          "context_window": 1000000,
          "supported_reasoning_levels": [{"effort":"low"},{"effort":"high"}]
        },
        {
          "slug": "hidden-internal",
          "visibility": "hide"
        }
      ]
    }"#;
    let codex = parse_codex_models_cache(codex_json);
    assert_eq!(codex.len(), 1);
    assert_eq!(codex[0].id, "gpt-6.5-nova");
    assert_eq!(codex[0].efforts, vec!["low", "high"]);

    let oc_raw = "\
opencode/iceman-free
opencode-go/deepseek-v4-pro
google/gemini-4-carbon
github-copilot/gpt-5-mini
openrouter/nvidia/nemotron-3-ultra-550b-a55b:free
";
    let oc = parse_opencode_models_output(
        oc_raw,
        &[
            "google".into(),
            "openrouter".into(),
            "github-copilot".into(),
        ],
    );
    let ids: Vec<&str> = oc.iter().map(|m| m.id.as_str()).collect();
    assert!(ids.contains(&"opencode/iceman-free"));
    assert!(ids.contains(&"google/gemini-4-carbon"));
    assert!(ids.contains(&"github-copilot/gpt-5-mini"));
    assert!(ids.contains(&"openrouter/nvidia/nemotron-3-ultra-550b-a55b:free"));
    assert!(!ids.contains(&"opencode-go/deepseek-v4-pro"));
    let disconnected = parse_opencode_models_output(oc_raw, &[]);
    assert!(!disconnected.iter().any(|m| m.id.starts_with("github-copilot/")));
    assert!(!disconnected.iter().any(|m| m.id.starts_with("google/")));
}

#[test]
fn parses_claude_model_catalog_filters_overflow_and_resolves_alias_targets() {
    let raw = r#"{
      "version": 2,
      "fetchedAt": 1795131849683,
      "catalog": {
        "surface": "cc",
        "config": {
          "models": [
            {
              "id": "claude-opus-6",
              "name": "Opus 6",
              "section": "main",
              "runtime": { "max_input_tokens": 1000000, "effort_levels": ["low", "medium", "high", "xhigh", "max"] }
            },
            {
              "id": "claude-fable-5-2",
              "name": "Fable 5.2",
              "section": "main",
              "billing": "usage_credits",
              "runtime": { "max_input_tokens": 1000000, "effort_levels": ["medium", "high", "max"] }
            },
            {
              "id": "claude-opus-4-6",
              "name": "Opus 4.6",
              "section": "overflow",
              "runtime": { "max_input_tokens": 1000000, "effort_levels": ["low", "high"] }
            }
          ],
          "provider_alias_targets": {
            "opus": { "default": "claude-opus-6" }
          }
        }
      }
    }"#;
    let parsed = parse_claude_model_catalog_json(raw);
    assert!(has_authoritative_discovery(AgentKind::ClaudeCode, &parsed));
    assert!(parsed.iter().any(|m| m.id == "claude-opus-6" && m.efforts.contains(&"xhigh".to_string())));
    assert!(parsed.iter().any(|m| m.id == "claude-fable-5-2" && m.hint.contains("Créditos de uso")));
    assert!(!parsed.iter().any(|m| m.id == "claude-opus-4-6"));
    let opus_alias = parsed.iter().find(|m| m.id == "opus").unwrap();
    assert!(opus_alias.hint.contains("Opus 6"));

    // Without cache/model-catalog, alias-only fallback is NOT authoritative.
    let dir = tempfile::tempdir().unwrap();
    let fallback = parse_claude_discovered_models(Some(dir.path()));
    assert!(!has_authoritative_discovery(AgentKind::ClaudeCode, &fallback));

    // When cache/model-catalog/*.json exists, surface "cc" wins and is authoritative.
    let catalog_dir = dir.path().join("cache").join("model-catalog");
    std::fs::create_dir_all(&catalog_dir).unwrap();
    std::fs::write(catalog_dir.join("user-cc.json"), raw).unwrap();
    let live = parse_claude_discovered_models(Some(dir.path()));
    assert!(has_authoritative_discovery(AgentKind::ClaudeCode, &live));
    assert_eq!(
        resolve_live_engine_model(AgentKind::ClaudeCode, &live, false).as_deref(),
        Some("claude-opus-6")
    );
}

#[test]
fn parses_claude_published_v1_model_catalog_and_beats_stale_legacy_ccd() {
    let stale_legacy = r#"{
      "version": 2,
      "fetchedAt": 1795367217575,
      "catalog": {
        "surface": "ccd",
        "config": {
          "models": [
            { "id": "claude-opus-5-5", "name": "Opus 5.5", "section": "main" }
          ]
        }
      }
    }"#;
    let published_v1 = r#"{
      "version": 2,
      "fetchedAt": 1797902346305,
      "source": "hosted",
      "document": {
        "schema_version": 1,
        "surfaces": {
          "cc": {
            "model_selector_config": [
              {
                "id": "cc",
                "models": [
                  {
                    "id": "claude-opus-5-6",
                    "name": "Opus 5.6",
                    "section": "main",
                    "runtime": { "max_input_tokens": 1000000, "effort_levels": ["low", "medium", "high", "xhigh", "max"] }
                  },
                  {
                    "id": "claude-sonnet-5-6",
                    "name": "Sonnet 5.6",
                    "section": "main",
                    "runtime": { "max_input_tokens": 1000000, "effort_levels": ["low", "medium", "high", "xhigh", "max"] }
                  },
                  {
                    "id": "claude-opus-4-6",
                    "name": "Opus 4.6",
                    "section": "overflow"
                  }
                ],
                "provider_alias_targets": {
                  "opus": { "default": "claude-opus-5-6" },
                  "sonnet": { "default": "claude-sonnet-5-6" }
                }
              }
            ]
          }
        }
      }
    }"#;

    let dir = tempfile::tempdir().unwrap();
    let catalog_dir = dir.path().join("cache").join("model-catalog");
    std::fs::create_dir_all(&catalog_dir).unwrap();
    std::fs::write(catalog_dir.join("old-ccd.json"), stale_legacy).unwrap();
    std::fs::write(catalog_dir.join("published-abc.json"), published_v1).unwrap();

    let live = parse_claude_discovered_models(Some(dir.path()));
    assert!(has_authoritative_discovery(AgentKind::ClaudeCode, &live));
    assert!(live.iter().any(|m| m.id == "claude-opus-5-6" && m.label == "Opus 5.6"));
    assert!(live.iter().any(|m| m.id == "claude-sonnet-5-6" && m.label == "Sonnet 5.6"));
    assert!(!live.iter().any(|m| m.id == "claude-opus-4-6"));
    assert_eq!(
        live.iter().find(|m| m.id == "opus").map(|m| m.hint.as_str()),
        Some("Alias auto -> Opus 5.6")
    );
}

#[test]
fn claude_badges_file_does_not_replace_the_full_model_catalog() {
    let badges = r#"{"fetchedAt":2,"catalog":{"surface":"cc","config":{"models":[
      {"id":"claude-opus-5-6","section":"main"}]}}}"#;
    let full = r#"{"fetchedAt":2,"catalog":{"surface":"cc","config":{"models":[
      {"id":"claude-opus-5-6","name":"Opus 5.6","section":"main",
       "runtime":{"max_input_tokens":1000000,"effort_levels":["low","high"]}}]}}}"#;

    let dir = tempfile::tempdir().unwrap();
    let catalog_dir = dir.path().join("cache").join("model-catalog");
    std::fs::create_dir_all(&catalog_dir).unwrap();
    std::fs::write(catalog_dir.join("a-cc.badges.json"), badges).unwrap();
    std::fs::write(catalog_dir.join("b-cc.json"), full).unwrap();

    assert!(parse_claude_model_catalog_json(badges).is_empty());
    let live = parse_claude_discovered_models(Some(dir.path()));
    let opus = live.iter().find(|m| m.id == "claude-opus-5-6").unwrap();
    assert_eq!(opus.efforts, ["low", "high"]);
    assert_eq!(opus.context_window, Some(1_000_000));
}

#[test]
fn agy_parser_tags_claude_models_and_resolves_live_models_without_retired_ids() {
    let sample = "\
Fetching available models...
gemini-4-neon-high\tGemini 4 Neon (High)
gemini-4-carbon-medium\tGemini 4 Carbon (Medium)
gemini-4-hydrogen-low\tGemini 4 Hydrogen (Low)
gemini-4-hydrogen-medium\tGemini 4 Hydrogen (Medium)
claude-opus-5-5-high\tClaude Opus 5.5 (High)
";
    let list = parse_agy_models_output(sample);
    assert!(has_authoritative_discovery(AgentKind::Antigravity, &list));
    let opus = list.iter().find(|m| m.id == "claude-opus-5-5").unwrap();
    assert_eq!(opus.label, "Opus 5.5 (AGY)");
    assert_eq!(
        resolve_live_engine_model(AgentKind::Antigravity, &list, true).as_deref(),
        Some("gemini-4-hydrogen-medium")
    );
    assert_eq!(
        resolve_live_engine_model(AgentKind::Antigravity, &list, false).as_deref(),
        Some("gemini-4-neon-high")
    );
}

#[test]
fn no_synthetic_reasoning_levels_on_bare_opencode_routes() {
    let routes = parse_opencode_models_output("opencode/big-pickle\nopencode/demo-free#high\nopencode/demo-free#max", &[]);
    assert!(routes.iter().find(|m| m.id=="opencode/big-pickle").unwrap().efforts.is_empty());
    assert_eq!(routes.iter().find(|m| m.id=="opencode/demo-free").unwrap().efforts, ["high","max"]);
}

#[test]
fn prettify_joins_version_segments_with_a_dot() {
    assert_eq!(super::store::prettify_model_slug("claude-sonnet-5-6"), "Claude Sonnet 5.6");
    assert_eq!(
        super::store::prettify_model_slug("claude-haiku-4-5-20251001"),
        "Claude Haiku 4.5 20251001"
    );
}
