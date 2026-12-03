//! Protocolo WebSocket oficial de Gemini Live API (`BidiGenerateContent` v1beta).

use base64::Engine as _;
use serde_json::{Value, json};

use super::LiveVoiceConfig;

pub const LIVE_WS_ENDPOINT: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
pub const LIVE_CONSTRAINED_WS_ENDPOINT: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContentConstrained";

/// Credential mode for Gemini Live WebSocket: user BYOK key or short-lived Managed ephemeral token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveVoiceAuth {
    ApiKey(String),
    EphemeralToken {
        token: String,
        ws_endpoint: String,
        session_id: String,
    },
}

impl LiveVoiceAuth {
    pub fn secret(&self) -> &str {
        match self {
            Self::ApiKey(k) => k.as_str(),
            Self::EphemeralToken { token, .. } => token.as_str(),
        }
    }
}

/// Llamada a herramienta emitida por Gemini durante la conversación en vivo.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

/// Directivas estructuradas extraídas de un solo evento del servidor (un frame puede traer varias).
#[derive(Debug, Clone, PartialEq)]
pub enum ServerDirective {
    SetupComplete,
    AudioPcm24k(Vec<u8>),
    InputTranscript(String),
    OutputTranscript(String),
    Interrupted,
    TurnComplete,
    SessionResumptionUpdate(String),
    GoAway(Option<String>),
    ToolCalls(Vec<LiveToolCall>),
    ToolCallCancellation(Vec<String>),
}

/// Construye la URL autenticada WebSocket (NO loguear jamás el valor devuelto).
pub fn build_ws_url(api_key: &str) -> String {
    format!("{LIVE_WS_ENDPOINT}?key={}", api_key.trim())
}

/// Construye la URL WebSocket para BYOK (`?key=`) o token efímero gestionado (`?access_token=`).
pub fn build_ws_url_for_auth(auth: &LiveVoiceAuth) -> String {
    match auth {
        LiveVoiceAuth::ApiKey(k) => build_ws_url(k),
        LiveVoiceAuth::EphemeralToken { token, ws_endpoint, .. } => {
            let base = if ws_endpoint.trim().is_empty() {
                LIVE_CONSTRAINED_WS_ENDPOINT
            } else {
                ws_endpoint.trim()
            };
            format!("{base}?access_token={}", token.trim())
        }
    }
}

/// Redacta cualquier aparición de la clave BYOK o `access_token` efímero en errores o trazas.
pub fn redact_api_key(text: &str, api_key: &str) -> String {
    let trimmed = api_key.trim();
    let mut out = if trimmed.is_empty() {
        text.to_string()
    } else {
        text.replace(trimmed, "[REDACTED_KEY]")
    };
    for marker in ["key=", "access_token="] {
        if let Some(pos) = out.find(marker) {
            let start = pos + marker.len();
            let tail = &out[start..];
            let end = tail
                .find(|c: char| c.is_whitespace() || matches!(c, '&' | '"' | '\'' | ')' | ']'))
                .unwrap_or(tail.len());
            if end > 0 && &tail[..end] != "[REDACTED_KEY]" {
                out.replace_range(start..start + end, "[REDACTED_KEY]");
            }
        }
    }
    out
}

/// Genera el primer mensaje `BidiGenerateContentSetup` obligatorio del protocolo Live.
pub fn build_setup_message(cfg: &LiveVoiceConfig, resumption_handle: Option<&str>) -> Value {
    let model_name = if cfg.model.starts_with("models/") {
        cfg.model.clone()
    } else {
        format!("models/{}", cfg.model)
    };
    let session_resumption = match resumption_handle.map(str::trim).filter(|s| !s.is_empty()) {
        Some(handle) => json!({ "handle": handle }),
        None => json!({}),
    };
    json!({
        "setup": {
            "model": model_name,
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "speechConfig": {
                    "voiceConfig": {
                        "prebuiltVoiceConfig": {
                            "voiceName": cfg.voice_name
                        }
                    }
                }
            },
            "systemInstruction": {
                "parts": [{
                    "text": "You are Cockpit Live Voice, a concise real-time voice copilot inside the Cockpit IDE orchestrator. Match the user's language (Spanish or English). Keep spoken replies short and natural. Whenever the user asks to edit code, run commands, inspect files, or execute work in a project, call `dispatch_to_cockpit` asynchronously and briefly confirm what you dispatched while staying ready to talk. Always omit the `model` parameter in `dispatch_to_cockpit` unless the user explicitly asks to switch to a specific model, so Cockpit uses the model currently selected by the user. Use `get_cockpit_status` when asked about active chats or status."
                }]
            },
            "inputAudioTranscription": {},
            "outputAudioTranscription": {},
            "contextWindowCompression": {
                "slidingWindow": {}
            },
            "sessionResumption": session_resumption,
            "tools": [{
                "functionDeclarations": [
                    {
                        "name": "dispatch_to_cockpit",
                        "description": "Dispatch a coding, debugging, or research prompt to Cockpit's local agent without blocking this voice conversation.",
                        "behavior": "NON_BLOCKING",
                        "parameters": {
                            "type": "OBJECT",
                            "properties": {
                                "prompt": {
                                    "type": "STRING",
                                    "description": "Clear, actionable instruction for Cockpit's agent."
                                },
                                "project": {
                                    "type": "STRING",
                                    "description": "Optional project folder path or name (omit to use current active project)."
                                },
                                "model": {
                                    "type": "STRING",
                                    "description": "Optional model id ONLY if the user explicitly asks to use a specific model. Omit by default so Cockpit uses the user's currently selected model."
                                },
                                "new_chat": {
                                    "type": "BOOLEAN",
                                    "description": "Set true to open a brand new chat tab instead of continuing the active chat."
                                }
                            },
                            "required": ["prompt"]
                        }
                    },
                    {
                        "name": "get_cockpit_status",
                        "description": "Inspect the current active Cockpit project, thread id, and recent local chats.",
                        "behavior": "NON_BLOCKING",
                        "parameters": {
                            "type": "OBJECT",
                            "properties": {}
                        }
                    }
                ]
            }]
        }
    })
}

/// Construye un mensaje `realtimeInput.audio` con PCM 16-bit LE mono 16 kHz en Base64.
pub fn build_audio_chunk_message(pcm16_16k: &[u8]) -> Value {
    let encoded = base64::engine::general_purpose::STANDARD.encode(pcm16_16k);
    json!({
        "realtimeInput": {
            "audio": {
                "mimeType": "audio/pcm;rate=16000",
                "data": encoded
            }
        }
    })
}

/// Notifica fin de flujo de micrófono (al soltar Push-to-Talk o mutear).
pub fn build_audio_stream_end_message() -> Value {
    json!({
        "realtimeInput": {
            "audioStreamEnd": true
        }
    })
}

/// Construye `toolResponse.functionResponses` con `scheduling` para tools `NON_BLOCKING`.
pub fn build_tool_response_message(
    call_id: &str,
    name: &str,
    payload: Value,
    scheduling: &str,
) -> Value {
    let mut response_obj = match payload {
        Value::Object(map) => map,
        other => {
            let mut m = serde_json::Map::new();
            m.insert("result".into(), other);
            m
        }
    };
    response_obj.insert("scheduling".into(), Value::String(scheduling.to_string()));
    json!({
        "toolResponse": {
            "functionResponses": [{
                "id": call_id,
                "name": name,
                "response": Value::Object(response_obj)
            }]
        }
    })
}

/// Extrae todas las directivas de un frame JSON del servidor (procesando todas las `parts`).
pub fn parse_server_message(raw: &str) -> Vec<ServerDirective> {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    if val.get("setupComplete").is_some() {
        out.push(ServerDirective::SetupComplete);
    }

    if let Some(sc) = val.get("serverContent") {
        if sc.get("interrupted").and_then(Value::as_bool) == Some(true) {
            out.push(ServerDirective::Interrupted);
        }
        if let Some(parts) = sc
            .get("modelTurn")
            .and_then(|mt| mt.get("parts"))
            .and_then(Value::as_array)
        {
            for part in parts {
                if let Some(inline) = part.get("inlineData") {
                    let mime = inline
                        .get("mimeType")
                        .and_then(Value::as_str)
                        .unwrap_or("audio/pcm");
                    if mime.starts_with("audio/")
                        && let Some(b64) = inline.get("data").and_then(Value::as_str)
                        && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64)
                        && !bytes.is_empty()
                    {
                        out.push(ServerDirective::AudioPcm24k(bytes));
                    }
                }
            }
        }
        if let Some(text) = sc
            .get("inputTranscription")
            .and_then(|t| t.get("text"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            out.push(ServerDirective::InputTranscript(text.to_string()));
        }
        if let Some(text) = sc
            .get("outputTranscription")
            .and_then(|t| t.get("text"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            out.push(ServerDirective::OutputTranscript(text.to_string()));
        }
        if sc.get("turnComplete").and_then(Value::as_bool) == Some(true) {
            out.push(ServerDirective::TurnComplete);
        }
    }

    if let Some(handle) = val
        .get("sessionResumptionUpdate")
        .and_then(|u| u.get("newHandle"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        out.push(ServerDirective::SessionResumptionUpdate(handle.to_string()));
    }

    if let Some(ga) = val.get("goAway") {
        let left = ga.get("timeLeft").and_then(Value::as_str).map(ToOwned::to_owned);
        out.push(ServerDirective::GoAway(left));
    }

    if let Some(fcs) = val
        .get("toolCall")
        .and_then(|tc| tc.get("functionCalls"))
        .and_then(Value::as_array)
    {
        let calls: Vec<LiveToolCall> = fcs
            .iter()
            .filter_map(|fc| {
                let name = fc.get("name").and_then(Value::as_str)?.to_string();
                let id = fc
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                Some(LiveToolCall { id, name, args })
            })
            .collect();
        if !calls.is_empty() {
            out.push(ServerDirective::ToolCalls(calls));
        }
    }

    if let Some(ids) = val
        .get("toolCallCancellation")
        .and_then(|c| c.get("ids"))
        .and_then(Value::as_array)
    {
        let cancelled: Vec<String> = ids
            .iter()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect();
        if !cancelled.is_empty() {
            out.push(ServerDirective::ToolCallCancellation(cancelled));
        }
    }

    out
}
