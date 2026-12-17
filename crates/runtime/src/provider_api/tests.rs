//! Pruebas unitarias para el módulo `provider_api`.

use serde_json::json;

use super::gemini::{
    build_gemini_chat_payload, classify_gemini_http_error, normalize_gemini_model,
    parse_gemini_chat_response,
};
use super::http::{curl_quote, secret_from, split_curl_status, url_component};
use super::universal::{build_chat_payload, mask_old_observations_kv_safe};
use super::*;

#[test]
fn curl_config_and_url_keep_untrusted_data_inside_values() {
    assert_eq!(curl_quote("x\n\"\\"), "\"x\\n\\\"\\\\\"");
    assert_eq!(url_component("a/b &á"), "a%2Fb%20%26%C3%A1");
}

#[test]
fn missing_gemini_api_key_returns_clear_error_without_secret() {
    let missing = secret_from("GEMINI_API_KEY", |_| None).unwrap_err();
    assert!(missing.contains("GEMINI_API_KEY"));
    let empty = secret_from("GEMINI_API_KEY", |_| Some(String::new())).unwrap_err();
    assert!(empty.contains("GEMINI_API_KEY"));
    let ctrl = secret_from("GEMINI_API_KEY", |_| Some("abc\ndef".into())).unwrap_err();
    assert!(ctrl.contains("GEMINI_API_KEY"));
    assert!(!ctrl.contains("abc"));
}

#[test]
fn parse_gemini_chat_response_extracts_text_skips_thoughts_and_reads_usage() {
    let raw = json!({
        "candidates": [{
            "content": {
                "role": "model",
                "parts": [
                    { "text": "razonamiento interno", "thought": true },
                    { "text": "Hola desde Gemini API." },
                    { "text": "Segunda línea." }
                ]
            },
            "finishReason": "STOP"
        }],
        "usageMetadata": {
            "promptTokenCount": 12,
            "candidatesTokenCount": 8,
            "totalTokenCount": 20,
            "cachedContentTokenCount": 9
        }
    });
    let resp =
        parse_gemini_chat_response("gemini-3.1-flash-lite", &raw).expect("valid response");
    assert_eq!(resp.text, "Hola desde Gemini API.\nSegunda línea.");
    assert_eq!(resp.model, "gemini-3.1-flash-lite");
    assert_eq!(resp.input_tokens, Some(12));
    assert_eq!(resp.output_tokens, Some(8));
    assert_eq!(resp.total_tokens, Some(20));
    assert_eq!(resp.cached_input_tokens, Some(9));
}

#[test]
fn parse_gemini_chat_response_reports_empty_or_blocked_candidates() {
    let blocked = json!({
        "promptFeedback": { "blockReason": "SAFETY" }
    });
    let err = parse_gemini_chat_response("gemini-3.1-flash-lite", &blocked).unwrap_err();
    assert!(err.contains("SAFETY"));

    let empty = json!({ "candidates": [] });
    let err = parse_gemini_chat_response("gemini-3.1-flash-lite", &empty).unwrap_err();
    assert!(err.contains("no devolvió"));
}

#[test]
fn classify_gemini_http_error_handles_quota_auth_and_other_codes() {
    let quota_body =
        br#"{"error":{"code":429,"message":"Quota exceeded","status":"RESOURCE_EXHAUSTED"}}"#;
    let quota_err = classify_gemini_http_error(429, quota_body);
    assert!(quota_err.contains("429"));
    assert!(quota_err.to_lowercase().contains("cuota"));

    let auth_401 =
        classify_gemini_http_error(401, br#"{"error":{"status":"UNAUTHENTICATED"}}"#);
    assert!(auth_401.contains("401"));
    assert!(auth_401.contains("GEMINI_API_KEY"));

    let auth_400 = classify_gemini_http_error(
        400,
        br#"{"error":{"code":400,"message":"API key not valid.","details":[{"reason":"API_KEY_INVALID"}]}}"#,
    );
    assert!(auth_400.contains("autenticación"));
    assert!(auth_400.contains("GEMINI_API_KEY"));

    let other = classify_gemini_http_error(
        503,
        br#"{"error":{"message":"Service unavailable"}}"#,
    );
    assert!(other.contains("503"));
    assert!(other.contains("Service unavailable"));
}

#[test]
fn build_gemini_chat_payload_normalizes_roles_and_system_instruction() {
    let history = vec![
        GeminiChatMessage {
            role: "user".into(),
            text: "Hola".into(),
        },
        GeminiChatMessage {
            role: "assistant".into(),
            text: "Buenas".into(),
        },
        GeminiChatMessage {
            role: "user".into(),
            text: "   ".into(),
        },
    ];
    let payload =
        build_gemini_chat_payload(Some("Responde breve."), &history).expect("payload");
    let contents = payload["contents"].as_array().expect("contents array");
    assert_eq!(contents.len(), 2);
    assert_eq!(contents[0]["role"], "user");
    assert_eq!(contents[1]["role"], "model");
    assert_eq!(
        payload["systemInstruction"]["parts"][0]["text"],
        "Responde breve."
    );

    let empty_err = build_gemini_chat_payload(None, &[]).unwrap_err();
    assert!(empty_err.contains("vacío"));
}

#[test]
fn normalize_gemini_model_uses_default_and_rejects_invalid_ids() {
    assert_eq!(
        normalize_gemini_model(None).unwrap(),
        GEMINI_CHAT_DEFAULT_MODEL
    );
    assert_eq!(
        normalize_gemini_model(Some("google/gemini-2.5-flash")).unwrap(),
        "gemini-2.5-flash"
    );
    assert_eq!(
        normalize_gemini_model(Some("models/gemini-3.1-flash-lite")).unwrap(),
        "gemini-3.1-flash-lite"
    );
    assert!(normalize_gemini_model(Some("../evil?key=x")).is_err());
}

#[test]
fn split_curl_status_separates_body_and_http_code() {
    let (code, body) = split_curl_status(b"{\"ok\":true}\n200").unwrap();
    assert_eq!(code, 200);
    assert_eq!(body, b"{\"ok\":true}");

    let (code, body) = split_curl_status(b"\n429").unwrap();
    assert_eq!(code, 429);
    assert!(body.is_empty());
}

#[test]
fn gemini_payload_trims_in_epoch_aligned_strides_to_preserve_kv_cache() {
    let make_history = |n: usize| -> Vec<GeminiChatMessage> {
        (0..n)
            .map(|i| GeminiChatMessage {
                role: if i % 2 == 0 { "user" } else { "model" }.into(),
                text: format!("msg-{i}"),
            })
            .collect()
    };

    // <= 30 messages: no trimming yet (preserves implicit cache across 6 turns above 24).
    let p30 = build_gemini_chat_payload(None, &make_history(30)).expect("p30");
    let c30 = p30["contents"].as_array().unwrap();
    assert_eq!(c30.len(), 30);
    assert_eq!(c30[0]["parts"][0]["text"], "msg-0");

    // 31..=36 messages: drops exactly 12 (aligned to stride 6), keeping prefix stable from 31 to 36.
    let p31 = build_gemini_chat_payload(None, &make_history(31)).expect("p31");
    let c31 = p31["contents"].as_array().unwrap();
    assert_eq!(c31[0]["parts"][0]["text"], "msg-12");

    let p35 = build_gemini_chat_payload(None, &make_history(35)).expect("p35");
    let c35 = p35["contents"].as_array().unwrap();
    assert_eq!(c35[0]["parts"][0]["text"], "msg-12");
}

#[test]
fn kv_safe_observation_masking_holds_prefix_stable_across_epoch_stride() {
    let big = format!("[fs_read_range: file.rs]\n{}", "line\n".repeat(300));
    let mut msgs = Vec::new();
    for i in 0..13 {
        msgs.push(UniversalChatMessage {
            role: if i == 0 {
                "user"
            } else if i % 2 == 1 {
                "tool"
            } else {
                "assistant"
            }
            .into(),
            content: if i % 2 == 1 {
                big.clone()
            } else {
                format!("turn-{i}")
            },
        });
    }
    // len=13, keep=6 => raw_cutoff=7 => aligned cutoff=6 (masks idx 1,3,5).
    let (m13, saved13) = mask_old_observations_kv_safe(&msgs, 6, 6);
    assert!(saved13 > 0);
    assert!(m13[5].content.contains("[Observation masked:"));
    assert_eq!(m13[7].content, big);

    // Adding one turn (len=14, raw_cutoff=8) still aligns to cutoff=6 so prefix 0..13 stays identical!
    msgs.push(UniversalChatMessage {
        role: "user".into(),
        content: "turn-13".into(),
    });
    let (m14, _) = mask_old_observations_kv_safe(&msgs, 6, 6);
    assert_eq!(&m14[..13], &m13[..13]);
}

#[test]
fn anthropic_payload_marks_second_to_last_message_with_cache_control() {
    let cfg = builtin_provider_presets()
        .into_iter()
        .find(|p| p.id == "anthropic")
        .unwrap();
    let msgs = vec![
        UniversalChatMessage {
            role: "user".into(),
            content: "Primera pregunta".into(),
        },
        UniversalChatMessage {
            role: "assistant".into(),
            content: "Primera respuesta".into(),
        },
        UniversalChatMessage {
            role: "user".into(),
            content: "Segunda pregunta".into(),
        },
    ];
    let body = build_chat_payload(&cfg, "claude-sonnet-4-5", Some("System"), &msgs);
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["messages"][0]["content"], "Primera pregunta");
    assert_eq!(
        body["messages"][1]["content"][0]["cache_control"]["type"],
        "ephemeral"
    );
    assert_eq!(body["messages"][1]["content"][0]["text"], "Primera respuesta");
    assert_eq!(body["messages"][2]["content"], "Segunda pregunta");
}
