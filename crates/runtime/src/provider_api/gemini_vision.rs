//! Multimodal single-turn vision helper (`gemini_chat_with_image`) for fast screen inspection.

use serde_json::{Value, json};

use super::gemini::{
    GeminiChatResponse, classify_gemini_http_error, normalize_gemini_model,
    parse_gemini_chat_response, resolve_gemini_api_key_any,
};
use super::http::https_with_status;

/// Envía un turno multimodal (texto + imagen base64 inline) a Gemini API usando `GEMINI_API_KEY`.
pub fn gemini_chat_with_image(
    model: Option<&str>,
    system_instruction: Option<&str>,
    prompt: &str,
    mime_type: &str,
    image_base64: &str,
) -> Result<GeminiChatResponse, String> {
    let key = resolve_gemini_api_key_any()?;
    let model_id = normalize_gemini_model(model)?;
    let mut payload = json!({
        "contents": [{
            "role": "user",
            "parts": [
                { "text": prompt },
                { "inlineData": { "mimeType": mime_type, "data": image_base64 } }
            ]
        }]
    });
    if let Some(system) = system_instruction.map(str::trim).filter(|s| !s.is_empty()) {
        payload["systemInstruction"] = json!({ "parts": [{ "text": system }] });
    }
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model_id}:generateContent"
    );
    let (status, body) = https_with_status(
        &url,
        &format!("x-goog-api-key: {key}"),
        Some(payload),
        60,
    )?;
    if status >= 400 {
        return Err(classify_gemini_http_error(status, &body));
    }
    let parsed: Value =
        serde_json::from_slice(&body).map_err(|_| "Respuesta de Gemini API no válida.".to_string())?;
    parse_gemini_chat_response(&model_id, &parsed)
}
