// cockpit-size: La construcción y lectura de mensajes por protocolo comparten las opciones de caché y el cómputo de uso.
//! Conector universal de APIs externas (cualquier endpoint OpenAI-compatible,
//! Anthropic Messages nativo con Prompt Caching y Google Gemini nativo) más
//! enrutamiento a motores locales (Ollama / LM Studio / llama.cpp).
//!
//! Seguridad: las API keys nunca se guardan en texto plano en `providers.json`;
//! cada proveedor guarda solo el nombre de su variable de entorno o referencia segura.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::http::{https_with_headers_status, secret};
use super::local_ai::{is_loopback_http_url, loopback_http_json};

/// Protocolo nativo hablado por un proveedor externo o local.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UniversalProtocol {
    OpenAiCompat,
    AnthropicNative,
    GeminiNative,
}

/// Configuración persistible (sin secretos en texto plano) de un proveedor de API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalProviderConfig {
    pub id: String,
    pub name: String,
    pub protocol: UniversalProtocol,
    pub base_url: String,
    /// Nombre de la variable de entorno / referencia en llavero del SO (vacío en motores locales).
    pub api_key_env: String,
    pub default_model: String,
    pub prompt_caching: bool,
    pub is_local: bool,
}

/// Mensaje de conversación normalizado para cualquier API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniversalChatMessage {
    pub role: String,
    pub content: String,
}

/// Respuesta normalizada de chat directo con métricas de uso y ahorro por caché.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniversalChatResponse {
    pub provider_id: String,
    pub model: String,
    pub text: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_input_tokens: u64,
}

/// Plantillas listas para 1-clic de los principales proveedores del ecosistema.
pub fn builtin_provider_presets() -> Vec<ExternalProviderConfig> {
    vec![
        ExternalProviderConfig {
            id: "openrouter".into(),
            name: "OpenRouter (Multi-modelo)".into(),
            protocol: UniversalProtocol::OpenAiCompat,
            base_url: "https://openrouter.ai/api/v1".into(),
            api_key_env: "OPENROUTER_API_KEY".into(),
            default_model: "openrouter/auto".into(),
            prompt_caching: true,
            is_local: false,
        },
        ExternalProviderConfig {
            id: "deepseek".into(),
            name: "DeepSeek API".into(),
            protocol: UniversalProtocol::OpenAiCompat,
            base_url: "https://api.deepseek.com/v1".into(),
            api_key_env: "DEEPSEEK_API_KEY".into(),
            default_model: "deepseek-chat".into(),
            prompt_caching: true,
            is_local: false,
        },
        ExternalProviderConfig {
            id: "groq".into(),
            name: "Groq Cloud".into(),
            protocol: UniversalProtocol::OpenAiCompat,
            base_url: "https://api.groq.com/openai/v1".into(),
            api_key_env: "GROQ_API_KEY".into(),
            default_model: "llama-3.3-70b-versatile".into(),
            prompt_caching: false,
            is_local: false,
        },
        ExternalProviderConfig {
            id: "openai".into(),
            name: "OpenAI API".into(),
            protocol: UniversalProtocol::OpenAiCompat,
            base_url: "https://api.openai.com/v1".into(),
            api_key_env: "OPENAI_API_KEY".into(),
            default_model: "gpt-4.1-mini".into(),
            prompt_caching: true,
            is_local: false,
        },
        ExternalProviderConfig {
            id: "anthropic".into(),
            name: "Anthropic API (Prompt Caching)".into(),
            protocol: UniversalProtocol::AnthropicNative,
            base_url: "https://api.anthropic.com/v1".into(),
            api_key_env: "ANTHROPIC_API_KEY".into(),
            default_model: "claude-sonnet-4-5".into(),
            prompt_caching: true,
            is_local: false,
        },
        ExternalProviderConfig {
            id: "xai".into(),
            name: "xAI Grok API".into(),
            protocol: UniversalProtocol::OpenAiCompat,
            base_url: "https://api.x.ai/v1".into(),
            api_key_env: "XAI_API_KEY".into(),
            default_model: "grok-3-mini".into(),
            prompt_caching: false,
            is_local: false,
        },
        ExternalProviderConfig {
            id: "mistral".into(),
            name: "Mistral AI".into(),
            protocol: UniversalProtocol::OpenAiCompat,
            base_url: "https://api.mistral.ai/v1".into(),
            api_key_env: "MISTRAL_API_KEY".into(),
            default_model: "codestral-latest".into(),
            prompt_caching: false,
            is_local: false,
        },
        ExternalProviderConfig {
            id: "ollama".into(),
            name: "Ollama (Local $0)".into(),
            protocol: UniversalProtocol::OpenAiCompat,
            base_url: format!("{}/v1", super::LocalAiEngine::Ollama.default_base_url()),
            api_key_env: String::new(),
            default_model: "qwen2.5-coder:14b".into(),
            prompt_caching: true,
            is_local: true,
        },
    ]
}

/// Valida que la URL base sea HTTPS público para proveedores remotos o loopback para locales.
pub fn validate_provider_base_url(base_url: &str, is_local: bool) -> Result<String, String> {
    let clean = base_url.trim().trim_end_matches('/');
    if clean.is_empty() || clean.chars().any(char::is_control) {
        return Err("La URL base del proveedor está vacía o contiene caracteres inválidos.".into());
    }
    if is_local {
        if !is_loopback_http_url(clean) {
            return Err("Un proveedor local debe apuntar a http://127.0.0.1 o http://localhost.".into());
        }
        return Ok(clean.to_string());
    }
    if !clean.starts_with("https://") {
        return Err("Los proveedores externos deben usar HTTPS (https://...).".into());
    }
    let host = clean
        .strip_prefix("https://")
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if host.is_empty()
        || host == "localhost"
        || host == "127.0.0.1"
        || host == "169.254.169.254"
        || host.starts_with("10.")
        || host.starts_with("192.168.")
    {
        return Err("URL externa no permitida hacia direcciones privadas o metadata.".into());
    }
    Ok(clean.to_string())
}

/// Ruta local donde se guardan proveedores personalizados (sin API keys en claro).
pub fn custom_providers_path() -> PathBuf {
    crate::skills::app_data_dir().join("external-providers.json")
}

/// Carga proveedores personalizados guardados por el usuario.
pub fn load_custom_providers() -> Vec<ExternalProviderConfig> {
    let path = custom_providers_path();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<ExternalProviderConfig>>(&raw).ok())
        .unwrap_or_default()
}

/// Guarda o actualiza un proveedor validando previamente su URL y rechazando secretos literales.
pub fn upsert_custom_provider(mut cfg: ExternalProviderConfig) -> Result<(), String> {
    cfg.base_url = validate_provider_base_url(&cfg.base_url, cfg.is_local)?;
    if (cfg.api_key_env.starts_with("sk") && cfg.api_key_env.as_bytes().get(2) == Some(&b'-'))
        || cfg.api_key_env.len() > 64
    {
        return Err(
            "Guarda solo el NOMBRE de la variable de entorno (ej. DEEPSEEK_API_KEY), no la clave literal."
                .into(),
        );
    }
    let mut list = load_custom_providers();
    if let Some(existing) = list.iter_mut().find(|p| p.id == cfg.id) {
        *existing = cfg;
    } else {
        list.push(cfg);
    }
    let path = custom_providers_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let data = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    std::fs::write(path, data).map_err(|e| e.to_string())
}

/// Número por defecto de mensajes más recientes preservados íntegros antes de aplicar
/// Observation Masking intra-sesión (JetBrains *The Complexity Trap*, NeurIPS 2025).
pub const DEFAULT_KEEP_RECENT_MESSAGES: usize = 6;
const OBSERVATION_MASK_MIN_BYTES: usize = 900;

fn looks_like_error_text(content: &str) -> bool {
    let low = content.to_ascii_lowercase();
    low.contains("error:")
        || low.contains("error[e")
        || low.contains("failed")
        || low.contains("panic")
        || low.contains("traceback")
        || low.contains("exception")
}

fn is_maskable_observation(msg: &UniversalChatMessage) -> bool {
    if msg.role.eq_ignore_ascii_case("tool") {
        return msg.content.len() >= 280;
    }
    if msg.content.len() < OBSERVATION_MASK_MIN_BYTES {
        return false;
    }
    let trimmed = msg.content.trim_start();
    trimmed.starts_with('[')
        || trimmed.starts_with("STDOUT")
        || trimmed.starts_with("STDERR")
        || trimmed.starts_with("diff --git")
        || trimmed.starts_with('{')
        || msg.content.len() >= 1_800
}

fn mask_old_observations_with_cutoff(
    messages: &[UniversalChatMessage],
    cutoff: usize,
) -> (Vec<UniversalChatMessage>, usize) {
    if cutoff <= 1 {
        return (messages.to_vec(), 0);
    }
    let last_error_idx = messages[..cutoff]
        .iter()
        .rposition(|m| looks_like_error_text(&m.content));

    let mut saved_bytes = 0usize;
    let out = messages
        .iter()
        .enumerate()
        .map(|(idx, msg)| {
            let protected = idx == 0 || idx >= cutoff || Some(idx) == last_error_idx;
            if protected || !is_maskable_observation(msg) {
                return msg.clone();
            }
            let lines = msg.content.lines().count();
            let first_line: String = msg
                .content
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .chars()
                .take(120)
                .collect();
            let ticket_note = match crate::cli_filter::save_spill_ticket(&msg.content) {
                Some(id) => {
                    format!("completo en @spill:{id} (usa fs_read_range(path=\"@spill:{id}\"))")
                }
                None => "salida antigua omitida".to_string(),
            };
            let masked = format!(
                "[Observation masked: role={} turn={} ({} bytes, {} lines) — {ticket_note}. Preview: {first_line}]",
                msg.role,
                idx,
                msg.content.len(),
                lines
            );
            if masked.len() < msg.content.len() {
                saved_bytes = saved_bytes.saturating_add(msg.content.len() - masked.len());
                UniversalChatMessage {
                    role: msg.role.clone(),
                    content: masked,
                }
            } else {
                msg.clone()
            }
        })
        .collect();
    (out, saved_bytes)
}

/// Enmascara observaciones/salidas largas antiguas intra-sesión (`idx > 0` fuera de los
/// `keep_recent` más recientes), volcando el texto completo a `@spill:<id>` en disco.
///
/// Preserva siempre:
/// - Turno 0 (objetivo original del usuario)
/// - Los últimos `keep_recent` mensajes íntegros
/// - El último mensaje con error (evita el "Bypass / Re-turn Tax")
pub fn mask_old_observations(
    messages: &[UniversalChatMessage],
    keep_recent: usize,
) -> (Vec<UniversalChatMessage>, usize) {
    let keep = keep_recent.max(2);
    if messages.len() <= keep + 1 {
        return (messages.to_vec(), 0);
    }
    let cutoff = messages.len().saturating_sub(keep);
    mask_old_observations_with_cutoff(messages, cutoff)
}

/// Variante KV-cache safe de `mask_old_observations`: alinea `cutoff` a múltiplos de
/// `epoch_stride` (`cutoff = (raw_cutoff / stride) * stride`) para que el prefijo cacheado
/// solo se re-enmascare una vez cada `epoch_stride` turnos en vez de mutar en cada turno.
pub fn mask_old_observations_kv_safe(
    messages: &[UniversalChatMessage],
    keep_recent: usize,
    epoch_stride: usize,
) -> (Vec<UniversalChatMessage>, usize) {
    let keep = keep_recent.max(2);
    if messages.len() <= keep + 1 {
        return (messages.to_vec(), 0);
    }
    let stride = epoch_stride.max(1);
    let raw_cutoff = messages.len().saturating_sub(keep);
    let cutoff = (raw_cutoff / stride) * stride;
    mask_old_observations_with_cutoff(messages, cutoff)
}

/// Opciones avanzadas 2026 de KV-cache y esfuerzo de razonamiento para `build_chat_payload_with_options`.
#[derive(Debug, Clone, Default)]
pub struct UniversalChatOptions<'a> {
    /// Clave estable (p. ej. `thread_id`) para fijar réplicas de KV-cache en endpoints OpenAI-compat.
    pub prompt_cache_key: Option<&'a str>,
    /// Usa TTL extendido (`"1h"`) en `cache_control` de Anthropic para sesiones largas con builds/tests.
    pub cache_ttl_1h: bool,
    /// Nivel de esfuerzo (`"low"`, `"medium"`, `"high"`) para reducir tokens ocultos en tareas simples.
    pub reasoning_effort: Option<&'a str>,
}

fn stable_prompt_cache_key(
    cfg: &ExternalProviderConfig,
    model: &str,
    system_prompt: Option<&str>,
    messages: &[UniversalChatMessage],
) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x100000001b3);
    };
    mix(cfg.id.as_bytes());
    mix(model.as_bytes());
    if let Some(sys) = system_prompt {
        mix(sys.as_bytes());
    }
    if let Some(first) = messages.first() {
        mix(first.role.as_bytes());
        let prefix = first.content.as_bytes();
        mix(&prefix[..prefix.len().min(512)]);
    }
    format!("cockpit-{h:016x}")
}

/// Construye el payload OpenAI-compatible o Anthropic nativo (con Prompt Caching y
/// Observation Masking intra-sesión automático para reducir tokens en sesiones largas).
pub fn build_chat_payload(
    cfg: &ExternalProviderConfig,
    model: &str,
    system_prompt: Option<&str>,
    messages: &[UniversalChatMessage],
) -> Value {
    build_chat_payload_with_options(
        cfg,
        model,
        system_prompt,
        messages,
        &UniversalChatOptions::default(),
    )
}

/// Variante con opciones explícitas de `prompt_cache_key`, TTL extendido 1h y `reasoning_effort`.
pub fn build_chat_payload_with_options(
    cfg: &ExternalProviderConfig,
    model: &str,
    system_prompt: Option<&str>,
    messages: &[UniversalChatMessage],
    opts: &UniversalChatOptions<'_>,
) -> Value {
    let (masked_msgs, saved_bytes) = if cfg.prompt_caching {
        mask_old_observations_kv_safe(messages, DEFAULT_KEEP_RECENT_MESSAGES, 6)
    } else {
        mask_old_observations(messages, DEFAULT_KEEP_RECENT_MESSAGES)
    };
    if saved_bytes > 0 {
        let orig_bytes: usize = messages.iter().map(|m| m.content.len()).sum();
        let new_bytes = orig_bytes.saturating_sub(saved_bytes);
        crate::telemetry::record_token_saving("obs_mask", orig_bytes, new_bytes, &cfg.id);
    }
    match cfg.protocol {
        UniversalProtocol::AnthropicNative => {
            let cache_ctrl = if opts.cache_ttl_1h {
                json!({"type": "ephemeral", "ttl": "1h"})
            } else {
                json!({"type": "ephemeral"})
            };
            let cache_history_idx = if cfg.prompt_caching && masked_msgs.len() >= 3 {
                Some(masked_msgs.len() - 2)
            } else {
                None
            };
            let msgs: Vec<Value> = masked_msgs
                .iter()
                .enumerate()
                .map(|(idx, m)| {
                    // Anthropic Messages API rejects `role: "tool"`; map tool outputs to `user`.
                    let role = if m.role == "tool" { "user" } else { m.role.as_str() };
                    if Some(idx) == cache_history_idx {
                        json!({
                            "role": role,
                            "content": [{
                                "type": "text",
                                "text": m.content,
                                "cache_control": cache_ctrl.clone()
                            }]
                        })
                    } else {
                        json!({"role": role, "content": m.content})
                    }
                })
                .collect();
            let mut body = json!({
                "model": model,
                "max_tokens": 4096,
                "messages": msgs,
            });
            if let Some(sys) = system_prompt.filter(|s| !s.trim().is_empty()) {
                body["system"] = if cfg.prompt_caching {
                    json!([{"type": "text", "text": sys, "cache_control": cache_ctrl}])
                } else {
                    json!(sys)
                };
            }
            if let Some(effort) = opts.reasoning_effort.map(str::trim) {
                let budget = match effort {
                    "low" => Some(1024u64),
                    "medium" => Some(4096u64),
                    "high" | "xhigh" | "max" => Some(10240u64),
                    _ => None,
                };
                if let Some(budget_tokens) = budget {
                    body["thinking"] = json!({"type": "enabled", "budget_tokens": budget_tokens});
                    if body["max_tokens"].as_u64().unwrap_or(0) <= budget_tokens {
                        body["max_tokens"] = json!(budget_tokens + 4096);
                    }
                }
            }
            body
        }
        UniversalProtocol::OpenAiCompat | UniversalProtocol::GeminiNative => {
            let mut msgs: Vec<Value> = Vec::with_capacity(masked_msgs.len() + 1);
            if let Some(sys) = system_prompt.filter(|s| !s.trim().is_empty()) {
                msgs.push(json!({"role": "system", "content": sys}));
            }
            for m in &masked_msgs {
                msgs.push(json!({"role": m.role, "content": m.content}));
            }
            let mut body = json!({
                "model": model,
                "messages": msgs,
                "temperature": 0.2,
            });
            if cfg.prompt_caching && cfg.protocol == UniversalProtocol::OpenAiCompat && !cfg.is_local
            {
                let key = opts
                    .prompt_cache_key
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| stable_prompt_cache_key(cfg, model, system_prompt, messages));
                body["prompt_cache_key"] = json!(key);
            }
            if let Some(effort) = opts
                .reasoning_effort
                .map(str::trim)
                .filter(|e| matches!(*e, "low" | "medium" | "high"))
            {
                body["reasoning_effort"] = json!(effort);
            }
            body
        }
    }
}

/// Ejecuta un turno de chat contra cualquier proveedor configurado (remoto HTTPS o local loopback).
pub fn universal_chat(
    cfg: &ExternalProviderConfig,
    model_override: Option<&str>,
    system_prompt: Option<&str>,
    messages: &[UniversalChatMessage],
) -> Result<UniversalChatResponse, String> {
    let default_opts = UniversalChatOptions {
        prompt_cache_key: None,
        cache_ttl_1h: cfg.prompt_caching
            && cfg.protocol == UniversalProtocol::AnthropicNative
            && cfg.base_url.to_ascii_lowercase().contains("anthropic.com")
            && messages.len() >= 4,
        reasoning_effort: None,
    };
    universal_chat_with_options(cfg, model_override, system_prompt, messages, &default_opts)
}

/// Variante de `universal_chat` con opciones explícitas de KV-cache (`prompt_cache_key`,
/// `cache_ttl_1h`) y `reasoning_effort`.
pub fn universal_chat_with_options(
    cfg: &ExternalProviderConfig,
    model_override: Option<&str>,
    system_prompt: Option<&str>,
    messages: &[UniversalChatMessage],
    opts: &UniversalChatOptions<'_>,
) -> Result<UniversalChatResponse, String> {
    let system = format!("{}{}", crate::hooks::source_size::RULE, system_prompt.unwrap_or_default());
    let system_prompt = Some(system.as_str());
    let base = validate_provider_base_url(&cfg.base_url, cfg.is_local)?;
    let model = model_override
        .filter(|m| !m.trim().is_empty())
        .unwrap_or(&cfg.default_model);

    if cfg.protocol == UniversalProtocol::GeminiNative {
        let (masked_msgs, saved_bytes) = if cfg.prompt_caching {
            mask_old_observations_kv_safe(messages, DEFAULT_KEEP_RECENT_MESSAGES, 6)
        } else {
            mask_old_observations(messages, DEFAULT_KEEP_RECENT_MESSAGES)
        };
        if saved_bytes > 0 {
            let orig_bytes: usize = messages.iter().map(|m| m.content.len()).sum();
            crate::telemetry::record_token_saving(
                "obs_mask",
                orig_bytes,
                orig_bytes.saturating_sub(saved_bytes),
                &cfg.id,
            );
        }
        let converted: Vec<super::GeminiChatMessage> = masked_msgs
            .iter()
            .map(|m| super::GeminiChatMessage {
                role: m.role.clone(),
                text: m.content.clone(),
            })
            .collect();
        let res = super::gemini_chat(Some(model), system_prompt, &converted)?;
        return Ok(UniversalChatResponse {
            provider_id: cfg.id.clone(),
            model: res.model,
            text: res.text,
            input_tokens: res.input_tokens.unwrap_or(0),
            output_tokens: res.output_tokens.unwrap_or(0),
            cached_input_tokens: res.cached_input_tokens.unwrap_or(0),
        });
    }

    let payload = build_chat_payload_with_options(cfg, model, system_prompt, messages, opts);
    let raw_json: Value = if cfg.is_local {
        let url = format!("{base}/chat/completions");
        loopback_http_json(&url, Some(payload), 120)?
    } else {
        let key = secret(&cfg.api_key_env)?;
        let (status, bytes) = match cfg.protocol {
            UniversalProtocol::AnthropicNative => {
                let url = format!("{base}/messages");
                let mut headers: Vec<(&str, &str)> = vec![
                    ("x-api-key", key.as_str()),
                    ("anthropic-version", "2023-06-01"),
                ];
                if cfg.prompt_caching && opts.cache_ttl_1h {
                    headers.push(("anthropic-beta", "extended-cache-ttl-2025-04-11"));
                }
                https_with_headers_status(&url, &headers, Some(payload), 90)?
            }
            UniversalProtocol::OpenAiCompat | UniversalProtocol::GeminiNative => {
                let url = format!("{base}/chat/completions");
                let auth = format!("Bearer {key}");
                let headers = [("Authorization", auth.as_str())];
                https_with_headers_status(&url, &headers, Some(payload), 90)?
            }
        };
        if status >= 400 {
            return Err(format!("Proveedor `{}` devolvió HTTP {status}.", cfg.name));
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| "Respuesta JSON inválida del proveedor.".to_string())?
    };

    parse_universal_response(&cfg.id, cfg.protocol, model, &raw_json)
}

/// Parsea una respuesta OpenAI-compatible o Anthropic Messages al formato unificado de Cockpit.
pub fn parse_universal_response(
    provider_id: &str,
    protocol: UniversalProtocol,
    fallback_model: &str,
    json: &Value,
) -> Result<UniversalChatResponse, String> {
    let model = json
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or(fallback_model)
        .to_string();
    let usage = json.get("usage");

    match protocol {
        UniversalProtocol::AnthropicNative => {
            let text = json
                .get("content")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            Ok(UniversalChatResponse {
                provider_id: provider_id.to_string(),
                model,
                text,
                input_tokens: usage.and_then(|u| u.get("input_tokens")).and_then(|v| v.as_u64()).unwrap_or(0),
                output_tokens: usage.and_then(|u| u.get("output_tokens")).and_then(|v| v.as_u64()).unwrap_or(0),
                cached_input_tokens: usage
                    .and_then(|u| u.get("cache_read_input_tokens"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
            })
        }
        UniversalProtocol::OpenAiCompat | UniversalProtocol::GeminiNative => {
            let text = json
                .get("choices")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let cached = usage
                .and_then(|u| u.get("prompt_tokens_details"))
                .and_then(|d| d.get("cached_tokens"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            Ok(UniversalChatResponse {
                provider_id: provider_id.to_string(),
                model,
                text,
                input_tokens: usage.and_then(|u| u.get("prompt_tokens")).and_then(|v| v.as_u64()).unwrap_or(0),
                output_tokens: usage.and_then(|u| u.get("completion_tokens")).and_then(|v| v.as_u64()).unwrap_or(0),
                cached_input_tokens: cached,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_remote_https_and_blocks_ssrf_targets() {
        assert!(validate_provider_base_url("https://api.deepseek.com/v1/", false).is_ok());
        assert!(validate_provider_base_url("http://api.deepseek.com/v1", false).is_err());
        assert!(validate_provider_base_url("https://169.254.169.254/v1", false).is_err());
        assert!(validate_provider_base_url("http://127.0.0.1:11434/v1", true).is_ok());
    }

    #[test]
    fn builds_anthropic_prompt_cache_payload_and_parses_cached_tokens() {
        let cfg = builtin_provider_presets()
            .into_iter()
            .find(|p| p.id == "anthropic")
            .unwrap();
        let body = build_chat_payload(
            &cfg,
            "claude-sonnet-4-5",
            Some("Reglas del repositorio"),
            &[UniversalChatMessage {
                role: "user".into(),
                content: "Audita el código".into(),
            }],
        );
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");

        let resp = parse_universal_response(
            "anthropic",
            UniversalProtocol::AnthropicNative,
            "claude-sonnet-4-5",
            &json!({
                "model": "claude-sonnet-4-5",
                "content": [{"type": "text", "text": "Listo"}],
                "usage": {"input_tokens": 1200, "output_tokens": 90, "cache_read_input_tokens": 1050}
            }),
        )
        .unwrap();
        assert_eq!(resp.cached_input_tokens, 1050);
        assert_eq!(resp.text, "Listo");

        let opts = UniversalChatOptions {
            prompt_cache_key: Some("thread-42"),
            cache_ttl_1h: true,
            reasoning_effort: Some("low"),
        };
        let with_tool = build_chat_payload_with_options(
            &cfg,
            "claude-sonnet-4-5",
            Some("Reglas"),
            &[
                UniversalChatMessage { role: "user".into(), content: "Hola".into() },
                UniversalChatMessage { role: "tool".into(), content: "ok".into() },
            ],
            &opts,
        );
        assert_eq!(with_tool["system"][0]["cache_control"]["ttl"], "1h");
        assert_eq!(with_tool["messages"][1]["role"], "user");
        assert_eq!(with_tool["thinking"]["budget_tokens"], 1024);
    }

    #[test]
    fn observation_masking_spills_old_tool_outputs_but_keeps_goal_last_error_and_recent() {
        let huge_ok = format!("[fs_read_range: old.rs]\n{}", "line ok\n".repeat(250));
        let huge_err = format!("[cargo test]\nerror[E0308]: mismatched types\n{}", "detail\n".repeat(220));
        let recent_big = format!("[fs_read_range: cur.rs]\n{}", "recent\n".repeat(250));
        let msgs = vec![
            UniversalChatMessage {
                role: "user".into(),
                content: "Objetivo inicial muy importante".into(),
            },
            UniversalChatMessage {
                role: "tool".into(),
                content: huge_ok.clone(),
            },
            UniversalChatMessage {
                role: "tool".into(),
                content: huge_err.clone(),
            },
            UniversalChatMessage {
                role: "assistant".into(),
                content: "Arreglando tipo".into(),
            },
            UniversalChatMessage {
                role: "user".into(),
                content: "Sigue".into(),
            },
            UniversalChatMessage {
                role: "tool".into(),
                content: recent_big.clone(),
            },
        ];

        let (masked, saved) = mask_old_observations(&msgs, 3);
        assert!(saved > 1_000, "Debe ahorrar >1KB al enmascarar tool antiguo");
        assert_eq!(masked[0].content, msgs[0].content, "Turno 0 protegido");
        assert!(
            masked[1].content.contains("[Observation masked:") && masked[1].content.contains("@spill:"),
            "Observación antigua debe enmascararse con puntero @spill"
        );
        assert_eq!(
            masked[2].content, huge_err,
            "Último error previo al cutoff debe preservarse intacto"
        );
        assert_eq!(
            masked[5].content, recent_big,
            "Mensajes recientes deben quedar intactos"
        );
    }
}
