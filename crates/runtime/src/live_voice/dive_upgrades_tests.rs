use std::time::Duration;

use crate::pc_control::{ScreenCapture, parse_ocr_tsv};
use crate::pc_overlay::{
    approve_pending_confirmation, deny_pending_confirmation, is_dry_run,
    request_physical_confirmation, set_dry_run, wait_for_physical_confirmation,
};

use super::local_offline::{Utterance, build_ollama_chat_payload, encode_pcm16_16k_wav};
use super::openai_realtime::{
    build_openai_session_update, parse_openai_event, resample_16k_to_24k_pcm16,
};
use super::protocol::ServerDirective;
use super::screen_stream::is_sensitive_window_title_with_custom;
use super::voice_reflex::{BrowserTabAction, VoiceReflex, is_emergency_stop_utterance, parse_voice_reflex};
use super::{LiveVoiceBackend, LiveVoiceConfig, LiveVoiceMode, has_voice_credentials};

#[test]
fn accent_insensitive_en_es_reflexes_and_new_hotkeys() {
    assert!(is_emergency_stop_utterance("¡Detén!"));
    assert!(is_emergency_stop_utterance("deten"));
    assert!(is_emergency_stop_utterance("basta"));
    assert!(
        matches!(parse_voice_reflex("atras"), Some(VoiceReflex::Hotkey { label, .. }) if label == "Back")
    );
    assert_eq!(
        parse_voice_reflex("nueva pestana"),
        Some(VoiceReflex::BrowserTab { action: BrowserTabAction::New })
    );
    assert_eq!(
        parse_voice_reflex("cerrar pestaña"),
        Some(VoiceReflex::BrowserTab { action: BrowserTabAction::Close })
    );
    assert!(
        matches!(parse_voice_reflex("maximizar"), Some(VoiceReflex::Hotkey { label, .. }) if label == "Maximize")
    );
    assert!(
        matches!(parse_voice_reflex("buscar"), Some(VoiceReflex::Hotkey { label, .. }) if label == "Find")
    );
    assert!(
        matches!(parse_voice_reflex("pagina abajo"), Some(VoiceReflex::Scroll { delta }) if delta < 0)
    );
    let open_cfg = parse_voice_reflex("abre configuracion");
    assert!(matches!(open_cfg, Some(VoiceReflex::LaunchApp { .. })));
}

#[test]
fn custom_privacy_blackout_matches_user_apps() {
    let custom = vec!["WhatsApp".to_string(), "Mi Banco".to_string()];
    assert!(is_sensitive_window_title_with_custom(
        "1Password Vault",
        &[]
    ));
    assert!(is_sensitive_window_title_with_custom(
        "WhatsApp - Mensajes",
        &custom
    ));
    assert!(is_sensitive_window_title_with_custom(
        "mi banco online",
        &custom
    ));
    assert!(!is_sensitive_window_title_with_custom(
        "Visual Studio Code",
        &custom
    ));
}

#[test]
fn physical_confirmation_gate_approve_and_deny() {
    let id = request_physical_confirmation(
        "Delete file",
        "Delete permanently",
        "click",
        "Files",
        None,
        5_000,
    );
    let waiter =
        std::thread::spawn(move || wait_for_physical_confirmation(id, Duration::from_secs(2)));
    std::thread::sleep(Duration::from_millis(45));
    assert!(approve_pending_confirmation());
    assert!(waiter.join().unwrap().is_ok());

    let id2 = request_physical_confirmation("Pay now", "Pay now", "click", "Checkout", None, 5_000);
    let waiter2 =
        std::thread::spawn(move || wait_for_physical_confirmation(id2, Duration::from_secs(2)));
    std::thread::sleep(Duration::from_millis(45));
    assert!(deny_pending_confirmation());
    assert!(waiter2.join().unwrap().is_err());

    set_dry_run(true);
    assert!(is_dry_run());
    set_dry_run(false);
    assert!(!is_dry_run());
}

#[test]
fn local_ocr_tsv_maps_coordinates_to_screen_space() {
    let cap = ScreenCapture {
        base64_data: String::new(),
        mime_type: "image/jpeg".into(),
        image_width: 1000,
        image_height: 500,
        screen_x: 0,
        screen_y: 0,
        screen_width: 2000,
        screen_height: 1000,
    };
    let nodes = parse_ocr_tsv("Submit Order\t100\t50\t80\t20\n", &cap, 10, 20);
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].id, 10);
    assert_eq!(nodes[0].control_type, "OcrText");
    assert_eq!(nodes[0].name, "Submit Order");
    assert_eq!(
        (nodes[0].x, nodes[0].y, nodes[0].width, nodes[0].height),
        (200, 100, 160, 40)
    );
}

#[test]
fn openai_realtime_protocol_and_local_offline_wav() {
    // Default delegated silent Dive In uses text-only modality, zero desktop tools & create_response=false.
    let delegated = build_openai_session_update(&LiveVoiceConfig::default(), true);
    assert_eq!(delegated["type"], "session.update");
    assert_eq!(delegated["session"]["modalities"], serde_json::json!(["text"]));
    assert_eq!(delegated["session"]["turn_detection"]["create_response"], false);
    assert!(delegated["session"]["tools"].as_array().unwrap().is_empty());

    // Direct CUA mode keeps pc_act, pc_focus_window, and browser_act available.
    let direct_cfg = LiveVoiceConfig {
        dive_in_delegate_to_agent: false,
        dive_in_silent: false,
        ..Default::default()
    };
    let upd = build_openai_session_update(&direct_cfg, true);
    assert_eq!(upd["session"]["modalities"], serde_json::json!(["audio", "text"]));
    let tool_names: Vec<&str> = upd["session"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(tool_names.contains(&"pc_act"));
    assert!(tool_names.contains(&"pc_focus_window"));
    assert!(tool_names.contains(&"browser_act"));

    let pcm16 = vec![0u8; 320]; // 160 samples at 16kHz -> 240 samples (480 bytes) at 24kHz
    assert_eq!(resample_16k_to_24k_pcm16(&pcm16).len(), 480);

    let ev = parse_openai_event(
        r#"{"type":"response.function_call_arguments.done","call_id":"c1","name":"pc_stop","arguments":"{}"}"#,
    );
    assert!(matches!(ev.first(), Some(ServerDirective::ToolCalls(v)) if v[0].name == "pc_stop"));

    let wav = encode_pcm16_16k_wav(&pcm16);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(wav.len(), 44 + pcm16.len());

    let payload = build_ollama_chat_payload("qwen2.5:7b", "abre chrome", true);
    assert_eq!(payload["model"], "qwen2.5:7b");
    assert!(
        payload["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["function"]["name"] == "pc_act")
    );
}

#[test]
fn credentials_follow_the_selected_voice_backend() {
    let mut cfg = LiveVoiceConfig {
        backend: LiveVoiceBackend::GeminiLive,
        api_key: "test-gemini".into(),
        ..Default::default()
    };
    assert!(has_voice_credentials(&cfg));

    cfg.backend = LiveVoiceBackend::OpenAiRealtime;
    // The Gemini key alone must not enable Realtime. Leave the process environment intact.
    let env_key = std::env::var("OPENAI_API_KEY").is_ok_and(|key| !key.trim().is_empty());
    assert_eq!(has_voice_credentials(&cfg), env_key);
    cfg.api_key.clear();
    cfg.openai_api_key = "test-openai".into();
    assert!(has_voice_credentials(&cfg));

    cfg.openai_api_key.clear();
    cfg.backend = LiveVoiceBackend::LocalOffline;
    assert!(has_voice_credentials(&cfg));

    // TinyASR is Dive In's automatic local ear ($0), never a conversational voice backend.
    cfg.backend = LiveVoiceBackend::TinyAsr;
    assert_eq!(super::effective_conversational_backend(&cfg), LiveVoiceBackend::GeminiLive);
    assert!(super::has_dive_in_credentials(&cfg));
    let bare_cfg = LiveVoiceConfig {
        backend: LiveVoiceBackend::GeminiLive,
        dive_in_use_tiny_asr: false,
        ..Default::default()
    };
    assert!(super::has_dive_in_credentials(&bare_cfg));
}

#[test]
fn openai_error_preserves_the_server_message() {
    let raw = r#"{"type":"error","error":{"code":"invalid_request","message":"Invalid voice"}}"#;
    assert_eq!(
        parse_openai_event(raw),
        vec![ServerDirective::InteractionStatus("Invalid voice".into())]
    );
}

#[test]
fn normal_voice_exposes_chat_and_drafts_without_desktop_tools() {
    let cfg = LiveVoiceConfig {
        voice_computer_control: true,
        ..Default::default()
    };
    let openai = build_openai_session_update(&cfg, false);
    let local = build_ollama_chat_payload("local", "Read my draft", false);
    for (tools, nested) in [
        (&openai["session"]["tools"], false),
        (&local["tools"], true),
    ] {
        let functions: Vec<_> = tools
            .as_array()
            .unwrap()
            .iter()
            .map(|t| if nested { &t["function"] } else { t })
            .collect();
        let names: Vec<_> = functions
            .iter()
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        assert!(!names.iter().any(|name| name.starts_with("pc_")));
        for required in [
            "read_active_chat",
            "dispatch_to_cockpit",
            "get_cockpit_status",
        ] {
            assert!(names.contains(&required));
        }
        let dispatch = functions
            .iter()
            .find(|f| f["name"] == "dispatch_to_cockpit")
            .unwrap();
        let schema = &dispatch["parameters"];
        assert_eq!(schema["properties"]["use_draft"]["type"], "boolean");
        assert!(schema["required"].as_array().is_none_or(Vec::is_empty));
    }
}

#[test]
fn openai_turn_detection_follows_the_mic_mode() {
    let mut cfg = LiveVoiceConfig::default();
    let ptt = build_openai_session_update(&cfg, false);
    assert_eq!(
        ptt.pointer("/session/turn_detection"),
        Some(&serde_json::Value::Null)
    );
    cfg.mode = LiveVoiceMode::Continuous;
    let continuous = build_openai_session_update(&cfg, false);
    assert_eq!(
        continuous["session"]["turn_detection"]["type"],
        "server_vad"
    );
}

#[test]
fn offline_vad_waits_for_speech_then_900_ms_of_uninterrupted_silence() {
    let mut capture = Utterance::default();
    let quiet = vec![0; 3200]; // 100 ms at 16 kHz, mono PCM16
    let speech = 1200_i16.to_le_bytes().repeat(1600);
    let mode = LiveVoiceMode::Continuous;
    for _ in 0..12 {
        assert!(!capture.push(&quiet, mode));
    }
    for _ in 0..2 {
        assert!(!capture.push(&speech, mode));
        for _ in 0..8 {
            assert!(!capture.push(&quiet, mode));
        }
    }
    assert!(capture.push(&quiet, mode));
}

#[test]
fn dive_router_emergency_stop_works_even_in_guide_mode_and_dry_run_mouse_scales() {
    use std::sync::{Arc, Mutex};
    use super::dive_router::try_fire_reflex_or_route;
    use super::protocol::LiveToolCall;
    use super::tools::{RecentReflexCache, run_live_tool_sync};
    use super::LiveVoiceContext;

    crate::pc_overlay::clear_pc_control_abort();
    let cfg = LiveVoiceConfig {
        voice_fast_reflexes: false,
        guide_only: true,
        ..Default::default()
    };
    let ctx = Arc::new(Mutex::new(LiveVoiceContext {
        pc_control_enabled: true,
        ..Default::default()
    }));
    let cache = Arc::new(RecentReflexCache::new());
    let (ev_tx, _ev_rx) = flume::unbounded();
    assert!(try_fire_reflex_or_route("para", &cfg, &ctx, &cache, &ev_tx));
    assert!(crate::pc_overlay::load_state().aborted);
    crate::pc_overlay::clear_pc_control_abort();

    // Dry-Run pc_mouse with normalized_1000 must succeed without throwing or using raw 0..1000 pixels.
    set_dry_run(true);
    let (vtx, _vrx) = flume::bounded(2);
    let (_, name, res) = run_live_tool_sync(
        LiveToolCall {
            id: "dry-mouse-1".into(),
            name: "pc_mouse".into(),
            args: serde_json::json!({
                "action": "click",
                "x": 500,
                "y": 500,
                "coord_space": "normalized_1000"
            }),
        },
        &ctx,
        &cache,
        &vtx,
        &ev_tx,
    );
    set_dry_run(false);
    assert_eq!(name, "pc_mouse");
    assert_eq!(res["ok"], true);
    assert_eq!(res["dry_run"], true);
}

#[test]
fn reflex_cache_suppresses_duplicate_launches_and_tabs_but_not_scroll() {
    use super::tools::RecentReflexCache;
    use super::voice_reflex::{BrowserTabAction, VoiceReflex};
    use std::time::Duration;

    let cache = RecentReflexCache::new();
    let open_tab = VoiceReflex::BrowserTab { action: BrowserTabAction::New };
    assert!(!cache.is_recent_reflex(&open_tab, Duration::from_secs(2)));
    cache.record(&open_tab);
    assert!(cache.is_recent_reflex(&open_tab, Duration::from_secs(2)));

    let close_tab = VoiceReflex::BrowserTab { action: BrowserTabAction::Close };
    assert!(!cache.is_recent_reflex(&close_tab, Duration::from_secs(2)));

    let scroll = VoiceReflex::Scroll { delta: -6 };
    cache.record(&scroll);
    assert!(!cache.is_recent_reflex(&scroll, Duration::from_secs(2)));
}

#[test]
fn pra_dedup_key_and_compound_goal_prevent_repeated_launches() {
    use super::dive_agent::{PraAction, is_compound_goal, pra_action_dedup_key};

    let a1 = PraAction {
        action: "Browser_Tab".into(),
        target: "https://youtube.com".into(),
        x: None,
        y: None,
        text: String::new(),
        keys: String::new(),
        delta: 0,
        engine: String::new(),
        label: String::new(),
    };
    let a2 = PraAction {
        action: "browser_tab".into(),
        target: " https://youtube.com ".into(),
        ..a1.clone()
    };
    assert_eq!(pra_action_dedup_key(&a1), pra_action_dedup_key(&a2));
    assert!(!is_compound_goal("abre youtube"));
    assert!(is_compound_goal("abre youtube y busca musica"));
}

#[test]
fn secondary_cursor_flight_glides_on_curved_arc_and_arrives_cleanly() {
    use crate::pc_overlay::CursorFlight;

    let mut f = CursorFlight::default();
    f.set_target(100.0, 400.0, 0, false);
    f.set_target(900.0, 400.0, 1, true);
    f.step(0.03);
    // Curved arc lifts off the flat horizontal line mid-flight.
    assert!((f.cur_y - 400.0).abs() > 0.5, "expected subtle arc lift, got y={}", f.cur_y);
    assert!(f.click_scale() < 1.0, "expected click press dip");
    for _ in 0..20 {
        f.step(0.02);
    }
    assert!((f.cur_x - 900.0).abs() < 0.01);
    assert!((f.cur_y - 400.0).abs() < 0.01);
}

#[test]
fn visual_requests_trigger_screenshot_and_are_not_hijacked_by_app_reflex() {
    use super::dive_agent::{needs_visual_perception, normalized_to_screen_xy, parse_pra_action};
    use super::dive_router::build_dive_in_agent_prompt;

    // Visual queries like "ver una miniatura" must trigger multimodal screen inspection.
    assert!(needs_visual_perception("ve esa miniatura", 12, false));
    assert!(needs_visual_perception("mira la miniatura de youtube", 12, false));
    assert!(needs_visual_perception("qué dice esta imagen", 12, false));
    assert!(needs_visual_perception("abre la miniatura", 12, false));
    assert!(needs_visual_perception("haz clic", 2, false)); // sparse UIA
    assert!(needs_visual_perception("haz clic", 12, true)); // error fallback
    assert!(!needs_visual_perception("sube el volumen", 12, false));

    // Must NOT be hijacked as LaunchApp/FocusWindow reflexes.
    assert!(parse_voice_reflex("abre la miniatura").is_none());
    assert!(parse_voice_reflex("ve a la miniatura").is_none());
    assert!(parse_voice_reflex("abre ese video").is_none());
    assert!(parse_voice_reflex("abre esta foto").is_none());
    assert!(matches!(parse_voice_reflex("abre chrome"), Some(VoiceReflex::LaunchApp { .. })));

    // Coordinate actions parse and map normalized 0..=1000 accurately.
    let act = parse_pra_action(r#"{"action":"click_xy","x":250,"y":750,"label":"Clic en miniatura"}"#)
        .expect("should parse click_xy");
    assert_eq!(act.action, "click_xy");
    assert_eq!(act.x, Some(250));
    assert_eq!(act.y, Some(750));
    assert_eq!(normalized_to_screen_xy(250, 750, (-1920, 0, 1920, 1080)), (-1440, 810));

    // Chat fallback prompt must demand immediate pc_screenshot for visual queries.
    let controls = vec!["#1 [Button] Search".to_string(); 8];
    let prompt = build_dive_in_agent_prompt(
        "mira esta miniatura y dime qué opinas",
        Some("YouTube"),
        &[],
        &controls,
        false,
        false,
    );
    assert!(prompt.contains("pc_screenshot"));
    assert!(prompt.contains("PETICIÓN VISUAL DETECTADA"));
}

#[test]
fn cursor_ssaa_renders_crisp_hidpi_premultiplied_bitmap() {
    use crate::pc_overlay::{
        CURSOR_CANVAS_LOGICAL, CursorRenderParams, PixelFormat, render_cursor_bitmap,
    };

    for sf in [1.0f32, 1.5, 2.0] {
        let dim = ((CURSOR_CANVAS_LOGICAL as f32) * sf).round() as u32;
        let mut buf = vec![0u8; (dim * dim * 4) as usize];
        render_cursor_bitmap(&mut buf, dim, dim, sf, CursorRenderParams::default(), PixelFormat::BgraPremul);
        let mut opaque = 0usize;
        let mut aa_edge = 0usize;
        for px in buf.chunks_exact(4) {
            let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
            assert!(b <= a && g <= a && r <= a, "invalid premul at sf={sf}");
            if a >= 250 {
                opaque += 1;
            } else if a > 10 && a < 245 {
                aa_edge += 1;
            }
        }
        assert!(opaque > 40, "expected crisp opaque cursor body at sf={sf}, got {opaque}");
        assert!(aa_edge > 20, "expected smooth AA edges/glow at sf={sf}, got {aa_edge}");
    }
}
