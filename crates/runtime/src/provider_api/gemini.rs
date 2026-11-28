//! Integración directa con Gemini API (`generateContent`) para planificación rápida y chat.

use serde::Serialize;
use serde_json::{Value, json};

use super::http::{https, https_with_status, secret};

/// Modelo por defecto para llamadas directas a Gemini API.
pub const GEMINI_CHAT_DEFAULT_MODEL: &str = "gemini-3.1-flash-lite";

/// Modelos compatibles con `generativelanguage.googleapis.com/v1beta/models/<model>:generateContent`.
pub const GEMINI_CHAT_MODELS: &[&str] = &[
    "gemini-3.1-flash-lite",
    "gemini-2.5-flash",
    "gemini-2.5-flash-lite",
    "gemini-2.5-pro",
    "gemini-3-flash-preview",
];

/// Mensaje individual del historial de conversación enviado a Gemini API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GeminiChatMessage {
    /// `"user"` o `"model"` (`"assistant"` se normaliza automáticamente a `"model"`).
    pub role: String,
    pub text: String,
}

/// Respuesta estructurada de Gemini API incluyendo texto y conteo de tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GeminiChatResponse {
    pub text: String,
    pub model: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
}

/// Solicita a Gemini un plan compacto de programación (máximo 4 pasos en español).
pub fn gemini_plan(task: &str) -> Result<Value, String> {
    let key = secret("GEMINI_API_KEY")?;
    let prompt = task.chars().take(6000).collect::<String>();
    let result = https(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.1-flash-lite:generateContent",
        &format!("x-goog-api-key: {key}"),
        Some(json!({
            "systemInstruction":{"parts":[{"text":"Produce a compact coding plan in Spanish (up to 4 steps). For each distinguish reading, focused edit and verification. Recommend a cheap model for simple work, stronger only if complexity warrants. Specify checks and evidence. Never claim execution or fabricate results."}]},
            "contents":[{"parts":[{"text":prompt}]}],
            "generationConfig":{"maxOutputTokens":768,"thinkingConfig":{"thinkingBudget":0}}
        })),
        30,
    )?;
    let text = result["candidates"][0]["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["thought"].as_bool() != Some(true))
        .filter_map(|p| p["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if text.trim().is_empty() {
        return Err("Gemini no devolvió un plan.".into());
    }
    Ok(json!({"plan":text,"usage":result["usageMetadata"]}))
}

/// Normaliza y valida el identificador de modelo para evitar inyección en la ruta URL.
pub(super) fn normalize_gemini_model(model: Option<&str>) -> Result<String, String> {
    let raw = model.unwrap_or("").trim();
    if raw.is_empty() {
        return Ok(GEMINI_CHAT_DEFAULT_MODEL.to_string());
    }
    let trimmed = raw
        .strip_prefix("models/")
        .or_else(|| raw.strip_prefix("google/"))
        .unwrap_or(raw);
    if trimmed.is_empty()
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
    {
        return Err("Modelo de Gemini no válido.".into());
    }
    Ok(trimmed.to_string())
}

/// Construye el payload JSON de `contents` y `systemInstruction` recortado a los últimos 24 mensajes.
pub(super) fn build_gemini_chat_payload(
    system_instruction: Option<&str>,
    history: &[GeminiChatMessage],
) -> Result<Value, String> {
    let mut contents: Vec<Value> = history
        .iter()
        .filter(|msg| !msg.text.trim().is_empty())
        .map(|msg| {
            let role = match msg.role.trim().to_ascii_lowercase().as_str() {
                "model" | "assistant" => "model",
                _ => "user",
            };
            json!({
                "role": role,
                "parts": [{ "text": msg.text }]
            })
        })
        .collect();
    if contents.len() > 24 {
        contents.drain(..contents.len() - 24);
    }
    if contents.is_empty() {
        return Err("El historial de chat está vacío.".into());
    }
    let mut payload = json!({ "contents": contents });
    if let Some(system) = system_instruction.map(str::trim).filter(|s| !s.is_empty()) {
        payload["systemInstruction"] = json!({ "parts": [{ "text": system }] });
    }
    Ok(payload)
}

/// Parsea la respuesta de `generateContent`, ignorando bloques internos de pensamiento (`thought: true`).
pub(super) fn parse_gemini_chat_response(
    model: &str,
    result: &Value,
) -> Result<GeminiChatResponse, String> {
    let text = result["candidates"][0]["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["thought"].as_bool() != Some(true))
        .filter_map(|p| p["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if text.trim().is_empty() {
        if let Some(reason) = result["promptFeedback"]["blockReason"].as_str() {
            return Err(format!("Gemini bloqueó la solicitud ({reason})."));
        }
        if let Some(reason) = result["candidates"][0]["finishReason"].as_str() {
            return Err(format!("Gemini no devolvió texto ({reason})."));
        }
        return Err("Gemini no devolvió respuesta.".into());
    }
    let usage = &result["usageMetadata"];
    Ok(GeminiChatResponse {
        text,
        model: model.to_string(),
        input_tokens: usage["promptTokenCount"].as_u64(),
        output_tokens: usage["candidatesTokenCount"].as_u64(),
        total_tokens: usage["totalTokenCount"].as_u64(),
    })
}

/// Traduce errores HTTP de Gemini API a mensajes claros en español (cuota, autenticación u otros).
pub(super) fn classify_gemini_http_error(status: u16, body: &[u8]) -> String {
    let parsed: Option<Value> = serde_json::from_slice(body).ok();
    let api_status = parsed
        .as_ref()
        .and_then(|v| v["error"]["status"].as_str())
        .unwrap_or("");
    let api_message = parsed
        .as_ref()
        .and_then(|v| v["error"]["message"].as_str())
        .unwrap_or("");
    let api_reason = parsed
        .as_ref()
        .and_then(|v| v["error"]["details"].as_array())
        .and_then(|arr| arr.iter().find_map(|item| item["reason"].as_str()))
        .unwrap_or("");
    let lower_msg = api_message.to_ascii_lowercase();

    let is_quota = status == 429
        || api_status.eq_ignore_ascii_case("RESOURCE_EXHAUSTED")
        || lower_msg.contains("quota")
        || lower_msg.contains("rate limit");
    if is_quota {
        return "Cuota agotada en Gemini API (HTTP 429). Espera unos segundos o revisa los límites de tu cuenta.".into();
    }

    let is_auth = matches!(status, 401 | 403)
        || api_status.eq_ignore_ascii_case("UNAUTHENTICATED")
        || api_status.eq_ignore_ascii_case("PERMISSION_DENIED")
        || api_reason.eq_ignore_ascii_case("API_KEY_INVALID")
        || lower_msg.contains("api key not valid")
        || lower_msg.contains("api_key_invalid")
        || lower_msg.contains("invalid api key");
    if is_auth {
        return format!(
            "Error de autenticación en Gemini API (HTTP {status}). Verifica GEMINI_API_KEY en las variables de entorno del sistema."
        );
    }

    let short_msg: String = api_message.trim().chars().take(200).collect();
    if short_msg.is_empty() {
        format!("Error de Gemini API (HTTP {status}).")
    } else {
        format!("Error de Gemini API (HTTP {status}): {short_msg}")
    }
}

/// Envía una conversación completa a Gemini API usando `GEMINI_API_KEY`.
pub fn gemini_chat(
    model: Option<&str>,
    system_instruction: Option<&str>,
    history: &[GeminiChatMessage],
) -> Result<GeminiChatResponse, String> {
    let key = secret("GEMINI_API_KEY")?;
    let model_id = normalize_gemini_model(model)?;
    let payload = build_gemini_chat_payload(system_instruction, history)?;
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
