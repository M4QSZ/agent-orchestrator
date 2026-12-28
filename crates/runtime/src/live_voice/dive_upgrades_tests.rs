use std::time::Duration;

use crate::pc_control::{ScreenCapture, parse_ocr_tsv};
use crate::pc_overlay::{
    approve_pending_confirmation, deny_pending_confirmation, is_dry_run,
    request_physical_confirmation, set_dry_run, wait_for_physical_confirmation,
};

use super::local_offline::{build_ollama_chat_payload, encode_pcm16_16k_wav};
use super::openai_realtime::{
    build_openai_session_update, parse_openai_event, resample_16k_to_24k_pcm16,
};
use super::protocol::ServerDirective;
use super::screen_stream::is_sensitive_window_title_with_custom;
use super::voice_reflex::{VoiceReflex, is_emergency_stop_utterance, parse_voice_reflex};
use super::{LiveVoiceBackend, LiveVoiceConfig};

#[test]
fn accent_insensitive_en_es_reflexes_and_new_hotkeys() {
    assert!(is_emergency_stop_utterance("¡Detén!"));
    assert!(is_emergency_stop_utterance("deten"));
    assert!(is_emergency_stop_utterance("basta"));
    assert!(matches!(parse_voice_reflex("atras"), Some(VoiceReflex::Hotkey { label, .. }) if label == "Back"));
    assert!(matches!(parse_voice_reflex("nueva pestana"), Some(VoiceReflex::Hotkey { label, .. }) if label == "New Tab"));
    assert!(matches!(parse_voice_reflex("cerrar pestaña"), Some(VoiceReflex::Hotkey { label, .. }) if label == "Close Tab"));
    assert!(matches!(parse_voice_reflex("maximizar"), Some(VoiceReflex::Hotkey { label, .. }) if label == "Maximize"));
    assert!(matches!(parse_voice_reflex("buscar"), Some(VoiceReflex::Hotkey { label, .. }) if label == "Find"));
    assert!(matches!(parse_voice_reflex("pagina abajo"), Some(VoiceReflex::Scroll { delta }) if delta < 0));
    let open_cfg = parse_voice_reflex("abre configuracion");
    assert!(matches!(open_cfg, Some(VoiceReflex::LaunchApp { .. })));
}

#[test]
fn custom_privacy_blackout_matches_user_apps() {
    let custom = vec!["WhatsApp".to_string(), "Mi Banco".to_string()];
    assert!(is_sensitive_window_title_with_custom("1Password Vault", &[]));
    assert!(is_sensitive_window_title_with_custom("WhatsApp - Mensajes", &custom));
    assert!(is_sensitive_window_title_with_custom("mi banco online", &custom));
    assert!(!is_sensitive_window_title_with_custom("Visual Studio Code", &custom));
}

#[test]
fn physical_confirmation_gate_approve_and_deny() {
    let id = request_physical_confirmation("Delete file", "Delete permanently", "click", "Files", None, 5_000);
    let waiter = std::thread::spawn(move || wait_for_physical_confirmation(id, Duration::from_secs(2)));
    std::thread::sleep(Duration::from_millis(45));
    assert!(approve_pending_confirmation());
    assert!(waiter.join().unwrap().is_ok());

    let id2 = request_physical_confirmation("Pay now", "Pay now", "click", "Checkout", None, 5_000);
    let waiter2 = std::thread::spawn(move || wait_for_physical_confirmation(id2, Duration::from_secs(2)));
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
    assert_eq!((nodes[0].x, nodes[0].y, nodes[0].width, nodes[0].height), (200, 100, 160, 40));
}

#[test]
fn openai_realtime_protocol_and_local_offline_wav() {
    let mut cfg = LiveVoiceConfig::default();
    cfg.backend = LiveVoiceBackend::OpenAiRealtime;
    let upd = build_openai_session_update(&cfg);
    assert_eq!(upd["type"], "session.update");
    assert!(!upd["session"]["tools"].as_array().unwrap().is_empty());

    let pcm16 = vec![0u8; 320]; // 160 samples at 16kHz -> 240 samples (480 bytes) at 24kHz
    assert_eq!(resample_16k_to_24k_pcm16(&pcm16).len(), 480);

    let ev = parse_openai_event(r#"{"type":"response.function_call_arguments.done","call_id":"c1","name":"pc_stop","arguments":"{}"}"#);
    assert!(matches!(ev.first(), Some(ServerDirective::ToolCalls(v)) if v[0].name == "pc_stop"));

    let wav = encode_pcm16_16k_wav(&pcm16);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(wav.len(), 44 + pcm16.len());

    let payload = build_ollama_chat_payload("qwen2.5:7b", "abre chrome");
    assert_eq!(payload["model"], "qwen2.5:7b");
}
