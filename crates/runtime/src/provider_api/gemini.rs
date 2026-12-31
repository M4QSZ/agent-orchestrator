//! Integración directa con Gemini API (`generateContent` / Interactions Nano Banana)
//! para planificación rápida, chat y generación nativa de imágenes sin navegador.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde::Serialize;
use serde_json::{Value, json};

use super::http::{https, https_with_status, secret};

/// Modelo por defecto para llamadas directas a Gemini API.
pub const GEMINI_CHAT_DEFAULT_MODEL: &str = "gemini-3.1-flash-lite";

/// Modelo por defecto de generación/edición nativa de imágenes (**Nano Banana 3**).
pub const GEMINI_IMAGE_DEFAULT_MODEL: &str = "gemini-nano-banana-3";

/// Modelos Nano Banana disponibles vía Gemini API.
pub const GEMINI_IMAGE_MODELS: &[&str] = &[
    "gemini-nano-banana-3",
    "gemini-nano-banana-2.1",
    "gemini-3.1-flash-lite-image",
    "gemini-3.1-flash-image",
    "gemini-3-pro-image",
    "gemini-2.5-flash-image",
];

/// Resuelve `GEMINI_API_KEY` buscando primero en los ajustes BYOK de Cockpit (`live_voice_config.json`),
/// luego en `GEMINI_API_KEY`, `GOOGLE_API_KEY` y proveedores custom guardados en Cockpit.
pub fn resolve_gemini_api_key_any() -> Result<String, String> {
    let lv_cfg = crate::live_voice::load_config();
    if let Ok((key, _)) = crate::live_voice::resolve_api_key(&lv_cfg)
        && !key.trim().is_empty()
        && !key.chars().any(char::is_control)
    {
        return Ok(key);
    }
    if let Ok(key) = secret("GEMINI_API_KEY") {
        return Ok(key);
    }
    if let Ok(key) = secret("GOOGLE_API_KEY") {
        return Ok(key);
    }
    for prov in crate::provider_api::load_custom_providers() {
        let is_google = prov.id.eq_ignore_ascii_case("gemini")
            || prov.id.eq_ignore_ascii_case("google")
            || prov.base_url.contains("generativelanguage.googleapis.com");
        if is_google
            && !prov.api_key_env.trim().is_empty()
            && let Ok(k) = secret(prov.api_key_env.trim())
        {
            return Ok(k);
        }
    }
    Err("Configura GEMINI_API_KEY en el equipo que ejecuta Cockpit (o en Ajustes → Voz en Vivo / Gemini API Key).".into())
}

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
    pub cached_input_tokens: Option<u64>,
}

/// Solicita a Gemini un plan compacto de programación (máximo 4 pasos en español).
pub fn gemini_plan(task: &str) -> Result<Value, String> {
    let key = resolve_gemini_api_key_any()?;
    let prompt = task.chars().take(6000).collect::<String>();
    let body = json!({
        "systemInstruction":{"parts":[{"text":"Produce a compact coding plan in Spanish (up to 4 steps). For each distinguish reading, focused edit and verification. Recommend a cheap model for simple work, stronger only if complexity warrants. Specify checks and evidence. Never claim execution or fabricate results."}]},
        "contents":[{"parts":[{"text":prompt}]}],
        "generationConfig":{"maxOutputTokens":768,"thinkingConfig":{"thinkingBudget":0}}
    });
    let mut last_err = String::new();
    for model in ["gemini-3.1-flash-lite", "gemini-2.5-flash-lite", "gemini-2.5-flash"] {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
        );
        match https(&url, &format!("x-goog-api-key: {key}"), Some(body.clone()), 30) {
            Ok(result) => {
                let text = result["candidates"][0]["content"]["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|p| p["thought"].as_bool() != Some(true))
                    .filter_map(|p| p["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                if !text.trim().is_empty() {
                    return Ok(json!({"plan": text, "model": model, "usage": result["usageMetadata"]}));
                }
                last_err = "Gemini no devolvió un plan.".into();
            }
            Err(e) => {
                last_err = e;
                if !last_err.contains("HTTP 404") {
                    break;
                }
            }
        }
    }
    Err(if last_err.is_empty() {
        "Gemini no devolvió un plan.".into()
    } else {
        last_err
    })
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
    if contents.len() > 30 {
        let drop_n = ((contents.len() - 24 + 5) / 6) * 6;
        let drop_n = drop_n.min(contents.len().saturating_sub(2));
        contents.drain(..drop_n);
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
        cached_input_tokens: usage["cachedContentTokenCount"].as_u64(),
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
    let key = resolve_gemini_api_key_any()?;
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

/// Resultado de generación/edición nativa de imágenes con Nano Banana (sin navegador ni Python).
#[derive(Debug, Clone, Serialize)]
pub struct GeminiImageResponse {
    pub path: PathBuf,
    pub model: String,
    pub mime_type: String,
    pub bytes: usize,
    pub caption: Option<String>,
}

fn mime_for_image_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "image/png",
    }
}

fn ext_for_image_mime(mime: &str) -> &'static str {
    match mime.to_ascii_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        _ => "png",
    }
}

fn extract_image_from_interactions(parsed: &Value) -> Option<(String, String, Option<String>)> {
    let mut caption_parts = Vec::new();
    let mut found_img: Option<(String, String)> = None;
    if let Some(obj) = parsed.get("output_image").and_then(Value::as_object)
        && let Some(data) = obj.get("data").and_then(Value::as_str).filter(|s| !s.is_empty())
    {
        let mime = obj
            .get("mime_type")
            .or_else(|| obj.get("mimeType"))
            .and_then(Value::as_str)
            .unwrap_or("image/png");
        found_img = Some((data.to_string(), mime.to_string()));
    }
    if let Some(outputs) = parsed.get("outputs").and_then(Value::as_array) {
        for item in outputs {
            let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
            if kind == "text"
                && let Some(t) = item.get("text").and_then(Value::as_str)
                && !t.trim().is_empty()
            {
                caption_parts.push(t.trim().to_string());
            } else if kind == "image"
                && let Some(data) = item.get("data").and_then(Value::as_str).filter(|s| !s.is_empty())
            {
                let mime = item
                    .get("mime_type")
                    .or_else(|| item.get("mimeType"))
                    .and_then(Value::as_str)
                    .unwrap_or("image/png");
                found_img = Some((data.to_string(), mime.to_string()));
            }
        }
    }
    found_img.map(|(data, mime)| {
        let cap = (!caption_parts.is_empty()).then(|| caption_parts.join("\n"));
        (data, mime, cap)
    })
}

fn extract_image_from_generate_content(parsed: &Value) -> Option<(String, String, Option<String>)> {
    let parts = parsed
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|c| c.get("content"))
        .and_then(|c| c.get("parts"))
        .and_then(Value::as_array)?;
    let mut caption_parts = Vec::new();
    let mut found_img: Option<(String, String)> = None;
    for part in parts {
        if part.get("thought").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(t) = part.get("text").and_then(Value::as_str)
            && !t.trim().is_empty()
        {
            caption_parts.push(t.trim().to_string());
        }
        if let Some(inline) = part.get("inlineData").or_else(|| part.get("inline_data"))
            && let Some(data) = inline.get("data").and_then(Value::as_str).filter(|s| !s.is_empty())
        {
            let mime = inline
                .get("mimeType")
                .or_else(|| inline.get("mime_type"))
                .and_then(Value::as_str)
                .unwrap_or("image/png");
            found_img = Some((data.to_string(), mime.to_string()));
        }
    }
    found_img.map(|(data, mime)| {
        let cap = (!caption_parts.is_empty()).then(|| caption_parts.join("\n"));
        (data, mime, cap)
    })
}

// Cool down only the affected image model and credential in this bridge.
// Store neither key material nor prompts, and never sleep on the MCP thread.
fn image_quota(key: &str, model: &str, rejection: Option<&[u8]>) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    use std::{
        collections::HashMap,
        sync::{LazyLock, Mutex},
        time::{Duration, Instant},
    };
    static UNTIL: LazyLock<Mutex<HashMap<[u8; 32], Instant>>> = LazyLock::new(Default::default);
    let id: [u8; 32] = Sha256::new()
        .chain_update(key)
        .chain_update([0])
        .chain_update(model)
        .finalize()
        .into();
    let mut limits = UNTIL.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    limits.retain(|_, expires| *expires > now);
    if let Some(body) = rejection {
        let seconds = serde_json::from_slice::<Value>(body)
            .ok()
            .and_then(|v| {
                v["error"]["details"].as_array()?.iter().find_map(|detail| {
                    detail["retryDelay"]
                        .as_str()?
                        .strip_suffix('s')?
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite() && *n > 0.)
                })
            })
            .unwrap_or(60.)
            .ceil()
            .min(86400.) as u64;
        let deadline = now + Duration::from_secs(seconds);
        limits
            .entry(id)
            .and_modify(|t| *t = (*t).max(deadline))
            .or_insert(deadline);
    }
    if let Some(deadline) = limits.get(&id) {
        let remaining = (*deadline - now).as_secs_f64().ceil() as u64;
        let reason = if rejection.is_some() {
            "Cuota de imágenes agotada"
        } else {
            "Solicitud omitida por cuota"
        };
        return Err(format!(
            "{reason} en Gemini API (HTTP 429). Espera al menos {remaining} s y revisa los límites de tu cuenta."
        ));
    }
    Ok(())
}

#[test]
fn image_quota_respects_retry_delay_and_isolates_accounts() {
    let response = br#"{"error":{"details":[{"retryDelay":"12.5s"}]}}"#;
    assert!(
        image_quota("a", "img", Some(response))
            .unwrap_err()
            .contains("13 s")
    );
    assert!(
        image_quota("a", "img", None)
            .unwrap_err()
            .contains("omitida")
    );
    assert!(image_quota("b", "img", None).is_ok());
    assert!(image_quota("a", "other", None).is_ok());
    assert!(
        image_quota("b", "img", Some(b""))
            .unwrap_err()
            .contains("60 s")
    );
}

/// Genera o edita una imagen directamente vía Gemini Nano Banana API en Rust puro (0 navegador, 0 Python).
pub fn gemini_generate_image(
    prompt: &str,
    model: Option<&str>,
    aspect_ratio: Option<&str>,
    reference_image: Option<&Path>,
    out_path: &Path,
) -> Result<GeminiImageResponse, String> {
    let clean_prompt = prompt.trim();
    if clean_prompt.is_empty() {
        return Err("El prompt de imagen está vacío.".into());
    }
    let key = resolve_gemini_api_key_any()?;
    let primary_model = normalize_gemini_model(model.or(Some(GEMINI_IMAGE_DEFAULT_MODEL)))?;

    let primary_quota_err = image_quota(&key, &primary_model, None).err();
    let ref_b64: Option<(String, &'static str)> = match reference_image {
        Some(p) => {
            let bytes = std::fs::read(p)
                .map_err(|e| format!("No se pudo leer la imagen de referencia `{}`: {e}", p.display()))?;
            if bytes.len() > 16 * 1024 * 1024 {
                return Err("La imagen de referencia supera 16 MB.".into());
            }
            let enc = base64::engine::general_purpose::STANDARD.encode(&bytes);
            Some((enc, mime_for_image_path(p)))
        }
        None => None,
    };

    let clean_ar = aspect_ratio
        .map(str::trim)
        .filter(|s| matches!(*s, "1:1" | "16:9" | "9:16" | "4:3" | "3:4" | "3:2" | "2:3" | "4:5" | "5:4" | "21:9"));

    let mut last_err = primary_quota_err.clone().unwrap_or_default();
    let mut extracted: Option<(String, String, Option<String>, String)> = None;

    // 1) Intento primario: Interactions API (Nano Banana 2.1 / 3.1 / Pro) si no está en cooldown 429.
    if primary_quota_err.is_none() {
        let mut input_items = vec![json!({ "type": "text", "text": clean_prompt })];
        if let Some((ref data, mime)) = ref_b64 {
            input_items.push(json!({
                "type": "image",
                "data": data,
                "mime_type": mime,
            }));
        }
        let mut inter_body = json!({
            "model": primary_model,
            "input": input_items,
        });
        if let Some(ar) = clean_ar {
            inter_body["generation_config"] = json!({
                "image_config": { "aspect_ratio": ar }
            });
        }
        let inter_body_str = inter_body.to_string();
        let inter_headers = [
            ("x-goog-api-key", key.as_str()),
            ("Api-Revision", "2026-05-20"),
        ];
        let inter_req = crate::http_client::HttpRequest {
            method: "POST",
            url: "https://generativelanguage.googleapis.com/v1beta/interactions",
            headers: &inter_headers,
            body: Some(inter_body_str.as_bytes()),
            content_type: Some("application/json"),
            timeout_secs: 90,
            connect_timeout_secs: 6,
            max_bytes: 24 * 1024 * 1024,
            allow_http: false,
            proxy: None,
        };
        match crate::http_client::send(&inter_req) {
            Ok(resp) if resp.status < 400 => {
                if let Ok(parsed) = serde_json::from_slice::<Value>(&resp.body)
                    && let Some((b64, mime, cap)) = extract_image_from_interactions(&parsed)
                {
                    extracted = Some((b64, mime, cap, primary_model.clone()));
                } else {
                    last_err = "Interactions API respondió sin bloque de imagen.".into();
                }
            }
            Ok(resp) => {
                if resp.status == 429 {
                    if let Err(q_err) = image_quota(&key, &primary_model, Some(&resp.body)) {
                        last_err = q_err;
                    }
                } else {
                    last_err = classify_gemini_http_error(resp.status, &resp.body);
                }
                // Abortar inmediatamente solo si la clave es inválida; en 429 intentar modelos fallback con cuota separada.
                if matches!(resp.status, 401 | 403) {
                    return Err(last_err);
                }
            }
            Err(e) => last_err = e,
        }
    }

    // 2) Fallback automático: classic generateContent con responseModalities=["TEXT","IMAGE"].
    if extracted.is_none() {
        let fallback_models: Vec<String> = {
            let mut list = vec![primary_model.clone()];
            for m in ["gemini-nano-banana-2.1", "gemini-3.1-flash-image", "gemini-2.5-flash-image"] {
                if !list.iter().any(|x| x == m) {
                    list.push(m.to_string());
                }
            }
            list
        };
        let mut parts = vec![json!({ "text": clean_prompt })];
        if let Some((ref data, mime)) = ref_b64 {
            parts.push(json!({
                "inlineData": { "mimeType": mime, "data": data }
            }));
        }
        let mut gen_cfg = json!({ "responseModalities": ["TEXT", "IMAGE"] });
        if let Some(ar) = clean_ar {
            gen_cfg["imageConfig"] = json!({ "aspectRatio": ar });
        }
        let gc_body = json!({
            "contents": [{ "parts": parts }],
            "generationConfig": gen_cfg,
        })
        .to_string();

        for candidate_model in fallback_models {
            if let Err(q_err) = image_quota(&key, &candidate_model, None) {
                last_err = q_err;
                continue;
            }
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{candidate_model}:generateContent"
            );
            let gc_headers = [("x-goog-api-key", key.as_str())];
            let req = crate::http_client::HttpRequest {
                method: "POST",
                url: &url,
                headers: &gc_headers,
                body: Some(gc_body.as_bytes()),
                content_type: Some("application/json"),
                timeout_secs: 90,
                connect_timeout_secs: 6,
                max_bytes: 24 * 1024 * 1024,
                allow_http: false,
                proxy: None,
            };
            match crate::http_client::send(&req) {
                Ok(resp) if resp.status < 400 => {
                    if let Ok(parsed) = serde_json::from_slice::<Value>(&resp.body)
                        && let Some((b64, mime, cap)) = extract_image_from_generate_content(&parsed)
                    {
                        extracted = Some((b64, mime, cap, candidate_model));
                        break;
                    }
                    last_err = format!("Modelo `{candidate_model}` devolvió texto sin imagen.");
                }
                Ok(resp) => {
                    if resp.status == 429 {
                        if let Err(q_err) = image_quota(&key, &candidate_model, Some(&resp.body)) {
                            last_err = q_err;
                        }
                        continue;
                    }
                    last_err = classify_gemini_http_error(resp.status, &resp.body);
                    if matches!(resp.status, 401 | 403) {
                        return Err(last_err);
                    }
                }
                Err(e) => last_err = e,
            }
        }
    }

    let Some((b64, mime, caption, used_model)) = extracted else {
        return Err(if last_err.is_empty() {
            "Nano Banana no devolvió ninguna imagen.".into()
        } else {
            last_err
        });
    };

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("Imagen base64 inválida devuelta por Gemini: {e}"))?;
    let mut final_path = out_path.to_path_buf();
    if final_path.extension().is_none() {
        final_path.set_extension(ext_for_image_mime(&mime));
    }
    if let Some(parent) = final_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&final_path, &bytes)
        .map_err(|e| format!("No se pudo guardar imagen en `{}`: {e}", final_path.display()))?;

    Ok(GeminiImageResponse {
        path: final_path,
        model: used_model,
        mime_type: mime,
        bytes: bytes.len(),
        caption,
    })
}
