//! Pruebas unitarias de protocolo, remuestreo PCM y persistencia BYOK de Live Voice.

use base64::Engine as _;
use serde_json::json;

use super::audio::{resample_f32_to_pcm16le, resample_pcm16le_to_f32};
use super::protocol::{
    LIVE_CONSTRAINED_WS_ENDPOINT, LiveVoiceAuth, ServerDirective, build_audio_chunk_message,
    build_audio_stream_end_message, build_setup_message, build_text_input_message,
    build_tool_response_message, build_video_frame_message, build_ws_url_for_auth,
    parse_server_message, redact_api_key,
};
use super::{
    LiveVoiceConfig, LiveVoiceMode, load_config_from, mask_api_key, resolve_api_key_with,
    save_config_to,
};

#[test]
fn setup_message_separates_normal_voice_delegated_dive_in_and_direct_cua() {
    // 1) Default Dive In (Skydive-style delegated silent ears -> Cockpit agent brain).
    let delegated_cfg = LiveVoiceConfig {
        model: "gemini-live-1".into(),
        voice_name: "Fola".into(),
        mode: LiveVoiceMode::PushToTalk,
        dive_in_silent: true,
        dive_in_delegate_to_agent: true,
        ..Default::default()
    };
    let del_msg = build_setup_message(&delegated_cfg, true, Some("resume-handle-42"));
    let del_setup = &del_msg["setup"];
    assert_eq!(del_setup["model"], "models/gemini-live-1");
    assert_eq!(del_setup["sessionResumption"]["handle"], "resume-handle-42");
    assert!(del_setup.get("inputAudioTranscription").is_some());
    assert!(del_setup["contextWindowCompression"].get("slidingWindow").is_some());
    let del_decls = del_setup["tools"][0]["functionDeclarations"].as_array().unwrap();
    assert_eq!(del_decls.len(), 1);
    assert_eq!(del_decls[0]["name"], "pc_stop");

    // 2) Direct Voice CUA Dive In (delegate = false): ordered sync pc_* tools + thinkingLevel LOW + 0..1000 coords.
    let direct_cfg = LiveVoiceConfig {
        dive_in_delegate_to_agent: false,
        dive_in_silent: true,
        ..delegated_cfg.clone()
    };
    let msg = build_setup_message(&direct_cfg, true, Some("resume-handle-42"));
    let setup = &msg["setup"];
    assert_eq!(setup["generationConfig"]["responseModalities"], json!(["AUDIO"]));
    assert_eq!(setup["generationConfig"]["thinkingConfig"]["thinkingLevel"], "LOW");
    assert_eq!(
        setup["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"],
        "Fola"
    );
    assert!(setup.get("inputAudioTranscription").is_some());
    assert!(setup.get("outputAudioTranscription").is_some());
    assert!(setup["contextWindowCompression"].get("slidingWindow").is_some());
    assert_eq!(setup["sessionResumption"]["handle"], "resume-handle-42");
    let decls = setup["tools"][0]["functionDeclarations"].as_array().unwrap();
    let dispatch = decls.iter().find(|d| d["name"] == "dispatch_to_cockpit").unwrap();
    assert_eq!(dispatch["behavior"], "NON_BLOCKING");
    let pc_act = decls.iter().find(|d| d["name"] == "pc_act").unwrap();
    assert!(pc_act.get("behavior").is_none(), "pc_act must be synchronous for Observe->Act->Verify");
    let pc_mouse = decls.iter().find(|d| d["name"] == "pc_mouse").unwrap();
    assert!(pc_mouse["parameters"]["properties"].get("coord_space").is_some());
    for req in ["read_active_chat", "pc_inspect_screen", "pc_screenshot", "pc_annotate", "browser_act", "pc_stop"] {
        assert!(decls.iter().any(|d| d["name"] == req), "missing {req}");
    }

    // 3) Normal Live Voice (dive_in_enabled = false): chat tools ONLY, zero pc_* tools.
    let normal = build_setup_message(&delegated_cfg, false, None);
    let normal_decls = normal["setup"]["tools"][0]["functionDeclarations"].as_array().unwrap();
    assert!(normal_decls.iter().any(|d| d["name"] == "read_active_chat"));
    assert!(normal_decls.iter().any(|d| d["name"] == "dispatch_to_cockpit"));
    assert!(normal_decls.iter().any(|d| d["name"] == "get_cockpit_status"));
    assert!(!normal_decls.iter().any(|d| d["name"].as_str().unwrap_or("").starts_with("pc_")));
    let sys = normal["setup"]["systemInstruction"]["parts"][0]["text"].as_str().unwrap();
    assert!(sys.contains("read_active_chat"));
    assert!(!sys.contains("2–8 words"));
}

#[test]
fn dive_router_builds_actionable_prompt_and_resolves_normalized_mouse_coords() {
    use super::dive_router::{build_dive_in_agent_prompt, should_route_to_agent};
    use super::tools::resolve_mouse_coords;

    assert!(!should_route_to_agent(""));
    assert!(!should_route_to_agent("para"));
    assert!(!should_route_to_agent("stop!"));
    assert!(should_route_to_agent("abre configuración y activa el modo oscuro"));

    let prompt = build_dive_in_agent_prompt(
        "busca vuelos baratos",
        Some("Google Chrome"),
        &["*Google Chrome".into(), "Visual Studio Code".into()],
        &["#1 [Edit] Address bar (400,60)".into()],
        false,
        false,
    );
    assert!(prompt.contains("[Dive In · Voz] busca vuelos baratos"));
    assert!(prompt.contains("Ventana activa: Google Chrome"));
    assert!(prompt.contains("#1 [Edit] Address bar"));
    assert!(prompt.contains("UIA3 background"));

    // Normalized 0..1000 coordinates map cleanly onto multi-monitor bounds with negative origin.
    let bounds = (-1920, 0, 3840, 1080);
    assert_eq!(resolve_mouse_coords(&json!({ "x": 500, "y": 500 }), bounds), (0, 540));
    assert_eq!(
        resolve_mouse_coords(&json!({ "x": 250, "y": 500, "coord_space": "normalized_1000" }), bounds),
        (-960, 540)
    );
    assert_eq!(
        resolve_mouse_coords(&json!({ "x": 123, "y": 456, "coord_space": "pixels" }), bounds),
        (123, 456)
    );

    // Sync tool response omits `scheduling` when empty.
    let sync_resp = build_tool_response_message("fc-2", "pc_act", json!({"ok": true}), "");
    assert!(sync_resp["toolResponse"]["functionResponses"][0]["response"].get("scheduling").is_none());
}

#[test]
fn legacy_38_live_config_auto_migrates_to_gemini_live_1() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live_voice_config.json");
    std::fs::write(&path, r#"{"model":"gemini-3.8-live","voice_name":"Aoede"}"#).unwrap();
    let loaded = load_config_from(&path);
    assert_eq!(loaded.model, "gemini-live-1");
    assert_eq!(loaded.voice_name, "Aoede");
    assert!(loaded.screen_vision_enabled);
    assert!(!loaded.guide_only);
}

#[test]
fn video_frame_text_turn_and_zero_pcm_filtering_match_live_api() {
    let vf = build_video_frame_message(&[0xFF, 0xD8, 0xFF, 0xD9]);
    assert_eq!(vf["realtimeInput"]["video"]["mimeType"], "image/jpeg");
    assert!(!vf["realtimeInput"]["video"]["data"].as_str().unwrap().is_empty());

    let txt = build_text_input_message("  haz click en guardar  ");
    assert_eq!(txt["realtimeInput"]["text"], "haz click en guardar");

    // Tiny <=4 byte all-zero PCM chunks must be filtered out; interactionStatus must parse.
    let zero_b64 = base64::engine::general_purpose::STANDARD.encode([0u8, 0, 0, 0]);
    let frame = json!({
        "serverContent": {
            "interactionStatus": "IDLE",
            "modelTurn": {
                "parts": [
                    { "inlineData": { "mimeType": "audio/pcm;rate=24000", "data": zero_b64 } }
                ]
            }
        }
    })
    .to_string();
    let dirs = parse_server_message(&frame);
    assert!(!dirs.iter().any(|d| matches!(d, ServerDirective::AudioPcm24k(_))));
    assert!(dirs.contains(&ServerDirective::InteractionStatus("IDLE".into())));
}

#[test]
fn privacy_masking_and_reflex_dedup_work_accurately() {
    use super::screen_stream::{is_sensitive_window_title, mask_sensitive_rects_in_rgb};
    use super::tools::RecentReflexCache;
    use super::voice_reflex::VoiceReflex;

    assert!(is_sensitive_window_title("1Password — Vault"));
    assert!(is_sensitive_window_title("Bitwarden"));
    assert!(is_sensitive_window_title("Google Chrome - Incognito"));
    assert!(!is_sensitive_window_title("Visual Studio Code - main.rs"));

    // 10x10 white RGB image covering screen 0,0..100x100; mask top-left 50x50 -> top-left 5x5 becomes black.
    let mut rgb = vec![255u8; 10 * 10 * 3];
    let masked = mask_sensitive_rects_in_rgb(&mut rgb, 10, 10, 0, 0, 100, 100, &[[0, 0, 50, 50]]);
    assert_eq!(masked, 1);
    assert_eq!(&rgb[0..3], &[0, 0, 0]);
    let bottom_right = (9 * 10 + 9) * 3;
    assert_eq!(&rgb[bottom_right..bottom_right + 3], &[255, 255, 255]);

    let cache = RecentReflexCache::new();
    cache.record(&VoiceReflex::LaunchApp { target: "chrome".into() });
    // Distinct app target must NOT be suppressed within the 1.8s dedup window.
    assert!(!cache.consume_if_duplicate_for("pc_launch_app", &json!({ "target": "spotify" })));
    assert!(cache.consume_if_duplicate_for("pc_launch_app", &json!({ "target": "Google Chrome" })));
    // Consumed once -> second call must not falsely suppress.
    assert!(!cache.consume_if_duplicate_for("pc_launch_app", &json!({ "target": "chrome" })));
}

#[test]
fn voice_reflex_parses_bilingual_fast_commands_without_false_positives() {
    use super::voice_reflex::{VoiceReflex, is_emergency_stop_utterance, parse_voice_reflex};

    assert!(is_emergency_stop_utterance("Stop!"));
    assert!(is_emergency_stop_utterance("¡Para!"));
    assert!(is_emergency_stop_utterance("detente."));
    assert_eq!(parse_voice_reflex("stop"), Some(VoiceReflex::Abort));
    assert_eq!(parse_voice_reflex("scroll down"), Some(VoiceReflex::Scroll { delta: -6 }));
    assert_eq!(parse_voice_reflex("sube"), Some(VoiceReflex::Scroll { delta: 6 }));
    assert!(matches!(
        parse_voice_reflex("open Chrome"),
        Some(VoiceReflex::LaunchApp { .. })
    ));
    assert!(matches!(
        parse_voice_reflex("cambia a Safari"),
        Some(VoiceReflex::FocusWindow { ref query }) if query == "Safari"
    ));
    assert_eq!(
        parse_voice_reflex("click #4"),
        Some(VoiceReflex::ClickTarget { target: "#4".into() })
    );
    assert_eq!(
        parse_voice_reflex("haz clic en Guardar"),
        Some(VoiceReflex::ClickTarget { target: "Guardar".into() })
    );
    assert_eq!(
        parse_voice_reflex("escribe hola mundo"),
        Some(VoiceReflex::TypeText { text: "hola mundo".into() })
    );
    // Accented UTF-8 prefixes must never panic on byte slicing.
    assert!(matches!(
        parse_voice_reflex("Ábre Chrome"),
        Some(VoiceReflex::LaunchApp { .. })
    ));
    assert_eq!(
        parse_voice_reflex("Éscribe hola mundo"),
        Some(VoiceReflex::TypeText { text: "hola mundo".into() })
    );
    // Conversational / compound multi-step commands must NOT trigger local reflexes so the real agent handles them.
    assert_eq!(parse_voice_reflex("enviar"), None);
    assert_eq!(parse_voice_reflex("abre chrome y busca"), None);
    assert_eq!(parse_voice_reflex("open chrome and search"), None);
    assert_eq!(
        parse_voice_reflex("open a discussion about how we should refactor the authentication module"),
        None
    );
}

#[test]
fn realtime_audio_chunk_and_stream_end_match_live_api_schema() {
    let chunk = build_audio_chunk_message(&[0x01, 0x02, 0x03, 0x04]);
    assert_eq!(chunk["realtimeInput"]["audio"]["mimeType"], "audio/pcm;rate=16000");
    assert_eq!(chunk["realtimeInput"]["audio"]["data"], "AQIDBA==");
    let end = build_audio_stream_end_message();
    assert_eq!(end["realtimeInput"]["audioStreamEnd"], true);

    let resp = build_tool_response_message("fc-1", "dispatch_to_cockpit", json!({"ok": true}), "WHEN_IDLE");
    assert_eq!(resp["toolResponse"]["functionResponses"][0]["id"], "fc-1");
    assert_eq!(resp["toolResponse"]["functionResponses"][0]["response"]["scheduling"], "WHEN_IDLE");
}

#[test]
fn parses_multi_part_server_events_barge_in_resumption_go_away_and_tools() {
    let b64_pcm = base64::engine::general_purpose::STANDARD.encode([10u8, 20, 30, 40]);
    let frame = json!({
        "setupComplete": {},
        "serverContent": {
            "interrupted": true,
            "turnComplete": true,
            "modelTurn": {
                "parts": [
                    { "inlineData": { "mimeType": "audio/pcm;rate=24000", "data": b64_pcm } }
                ]
            },
            "inputTranscription": { "text": "abre el archivo" },
            "outputTranscription": { "text": "Enviando al agente." }
        },
        "sessionResumptionUpdate": { "newHandle": "h-next-99" },
        "goAway": { "timeLeft": "30s" },
        "toolCall": {
            "functionCalls": [{
                "id": "call-7",
                "name": "dispatch_to_cockpit",
                "args": { "prompt": "revisa main.rs" }
            }]
        },
        "toolCallCancellation": { "ids": ["call-6"] }
    })
    .to_string();

    let dirs = parse_server_message(&frame);
    assert!(dirs.contains(&ServerDirective::SetupComplete));
    assert!(dirs.contains(&ServerDirective::Interrupted));
    assert!(dirs.contains(&ServerDirective::TurnComplete));
    assert!(dirs.contains(&ServerDirective::AudioPcm24k(vec![10, 20, 30, 40])));
    assert!(dirs.contains(&ServerDirective::InputTranscript("abre el archivo".into())));
    assert!(dirs.contains(&ServerDirective::OutputTranscript("Enviando al agente.".into())));
    assert!(dirs.contains(&ServerDirective::SessionResumptionUpdate("h-next-99".into())));
    assert!(dirs.contains(&ServerDirective::GoAway(Some("30s".into()))));
    assert!(dirs.contains(&ServerDirective::ToolCallCancellation(vec!["call-6".into()])));
    assert!(dirs.iter().any(|d| matches!(d, ServerDirective::ToolCalls(v) if v.len() == 1 && v[0].id == "call-7")));
}

#[test]
fn resampler_handles_48k_stereo_to_16k_mono_and_24k_to_48k() {
    // 480 frames stereo @ 48 kHz = 10 ms -> 160 samples @ 16 kHz = 320 bytes PCM16 LE
    let stereo_48k: Vec<f32> = vec![0.5; 480 * 2];
    let pcm_16k = resample_f32_to_pcm16le(&stereo_48k, 2, 48_000, 16_000);
    assert_eq!(pcm_16k.len(), 160 * 2);
    let first = i16::from_le_bytes([pcm_16k[0], pcm_16k[1]]);
    assert!((first - 16384).abs() <= 2);

    // 240 samples @ 24 kHz = 10 ms -> 480 samples @ 48 kHz
    let mut pcm_24k = Vec::with_capacity(240 * 2);
    for _ in 0..240 {
        pcm_24k.extend_from_slice(&(16384i16).to_le_bytes());
    }
    let out_48k = resample_pcm16le_to_f32(&pcm_24k, 24_000, 48_000);
    assert_eq!(out_48k.len(), 480);
    assert!((out_48k[0] - 0.5).abs() < 0.01);
}

#[test]
fn api_key_redaction_resolution_and_config_roundtrip_are_safe() {
    let redacted = redact_api_key(
        "failed wss://host/ws?key=AIzaSecret12345&foo=1",
        "AIzaSecret12345",
    );
    assert!(!redacted.contains("AIzaSecret12345"));
    assert!(redacted.contains("[REDACTED_KEY]"));
    assert_eq!(mask_api_key("AIzaSyTest1234567890"), "AIza••••7890");

    let mut cfg = LiveVoiceConfig::default();
    let (k_env, src_env) = resolve_api_key_with(&cfg, |_| Some("AIzaEnvKey".into())).unwrap();
    assert_eq!((k_env.as_str(), src_env), ("AIzaEnvKey", "env"));

    cfg.api_key = "AIzaSavedKey".into();
    cfg.voice_name = "Fenrir".into();
    cfg.mode = LiveVoiceMode::Continuous;
    let (k_saved, src_saved) = resolve_api_key_with(&cfg, |_| Some("AIzaEnvKey".into())).unwrap();
    assert_eq!((k_saved.as_str(), src_saved), ("AIzaSavedKey", "saved"));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live_voice_config.json");
    save_config_to(&path, &cfg).unwrap();
    let loaded = load_config_from(&path);
    assert_eq!(loaded, cfg);
}

#[test]
fn voice_dispatch_model_omits_auto_so_cockpit_respects_selected_model() {
    use super::tools::normalize_voice_dispatch_model;

    assert_eq!(normalize_voice_dispatch_model(None), None);
    assert_eq!(normalize_voice_dispatch_model(Some("")), None);
    assert_eq!(normalize_voice_dispatch_model(Some("  auto  ")), None);
    assert_eq!(normalize_voice_dispatch_model(Some("default")), None);
    assert_eq!(normalize_voice_dispatch_model(Some("CURRENT")), None);
    assert_eq!(
        normalize_voice_dispatch_model(Some(" gemini-4-neon ")),
        Some("gemini-4-neon")
    );
}

#[test]
fn ephemeral_token_ws_url_uses_constrained_endpoint_and_redacts_access_token() {
    let auth = LiveVoiceAuth::EphemeralToken {
        token: "auth_tokens/eph_secret_999".into(),
        ws_endpoint: String::new(),
        session_id: "vs_01".into(),
    };
    let url = build_ws_url_for_auth(&auth);
    assert_eq!(
        url,
        format!("{LIVE_CONSTRAINED_WS_ENDPOINT}?access_token=auth_tokens/eph_secret_999")
    );
    let redacted = redact_api_key(&format!("ws error on {url}&retry=1"), "");
    assert!(!redacted.contains("eph_secret_999"));
    assert!(redacted.contains("access_token=[REDACTED_KEY]"));
}

#[test]
fn format_ws_close_frame_preserves_code_and_reason() {
    use tokio_tungstenite::tungstenite::protocol::{CloseFrame, frame::coding::CloseCode};

    let with_reason = CloseFrame {
        code: CloseCode::Error,
        reason: "Your prepayment credits are depleted.".into(),
    };
    assert_eq!(
        super::session::format_ws_close_frame(Some(&with_reason)),
        "1011: Your prepayment credits are depleted."
    );
    let empty_reason = CloseFrame {
        code: CloseCode::Policy,
        reason: "".into(),
    };
    assert_eq!(
        super::session::format_ws_close_frame(Some(&empty_reason)),
        "código 1008"
    );
    assert_eq!(
        super::session::format_ws_close_frame(None),
        "cierre del servidor"
    );
}

#[test]
fn read_active_chat_returns_full_live_turns_and_composer_draft_and_pc_tools_respect_abort() {
    use std::sync::{Arc, Mutex};
    use super::protocol::LiveToolCall;
    use super::tools::{RecentReflexCache, run_live_tool_sync};
    use super::{LiveChatTurn, LiveVoiceContext};

    let long_reply = "A".repeat(900);
    let ctx = Arc::new(Mutex::new(LiveVoiceContext {
        thread_id: Some("thread-1".into()),
        thread_title: Some("Mi Chat".into()),
        pc_control_enabled: true,
        composer_draft: "revisa el login".into(),
        recent_turns: vec![
            LiveChatTurn {
                role: "user".into(),
                text: "hola".into(),
                model: String::new(),
                error: None,
            },
            LiveChatTurn {
                role: "assistant".into(),
                text: long_reply.clone(),
                model: "Gemini".into(),
                error: None,
            },
        ],
        ..Default::default()
    }));
    let cache = Arc::new(RecentReflexCache::new());
    let (vtx, _vrx) = flume::bounded(2);
    let (etx, _erx) = flume::unbounded();

    let (_, name, res) = run_live_tool_sync(
        LiveToolCall {
            id: "read-1".into(),
            name: "read_active_chat".into(),
            args: json!({ "max_turns": 6 }),
        },
        &ctx,
        &cache,
        &vtx,
        &etx,
    );
    assert_eq!(name, "read_active_chat");
    assert_eq!(res["ok"], true);
    assert_eq!(res["composer_draft"], "revisa el login");
    assert_eq!(res["recent_turns"][1]["text"], long_reply);

    // Emergency stop must block subsequent pc_* and browser_act calls instead of being cleared.
    crate::pc_overlay::abort_pc_control("test abort");
    let (_, pc_name, pc_res) = run_live_tool_sync(
        LiveToolCall {
            id: "pc-1".into(),
            name: "pc_act".into(),
            args: json!({ "target": "#1", "action": "click" }),
        },
        &ctx,
        &cache,
        &vtx,
        &etx,
    );
    let (_, br_name, br_res) = run_live_tool_sync(
        LiveToolCall {
            id: "br-1".into(),
            name: "browser_act".into(),
            args: json!({ "action": "click_element", "id": 1 }),
        },
        &ctx,
        &cache,
        &vtx,
        &etx,
    );
    crate::pc_overlay::clear_pc_control_abort();
    assert_eq!(pc_name, "pc_act");
    assert_eq!(pc_res["ok"], false, "expected pc_act blocked: {pc_res}");
    assert_eq!(pc_res["paused_or_aborted"], true, "unexpected pc_act result: {pc_res}");
    assert_eq!(br_name, "browser_act");
    assert_eq!(br_res["ok"], false);
    assert_eq!(br_res["paused_or_aborted"], true);

    // Guide Mode must block mutating browser_act actions.
    crate::pc_overlay::set_guide_only(true);
    let (_, g_name, g_res) = run_live_tool_sync(
        LiveToolCall {
            id: "br-2".into(),
            name: "browser_act".into(),
            args: json!({ "action": "click_element", "id": 2 }),
        },
        &ctx,
        &cache,
        &vtx,
        &etx,
    );
    crate::pc_overlay::set_guide_only(false);
    assert_eq!(g_name, "browser_act");
    assert_eq!(g_res["ok"], false);
    assert_eq!(g_res["guide_only"], true);
}
