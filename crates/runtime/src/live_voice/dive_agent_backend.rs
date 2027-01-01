//! Fast direct-LLM provider resolution and negative-probe caching for Dive In PRA worker.
//!
//! Keeps CLI-only users (no raw API keys, no running Ollama) from paying 1–2s loopback TCP
//! stalls on every voice utterance by fast-probing Ollama (`40ms`) and caching negative results.

use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::provider_api::{
    self, ExternalProviderConfig, GeminiChatMessage, UniversalChatMessage, UniversalProtocol,
};

const NO_PROVIDER_CACHE_TTL: Duration = Duration::from_secs(45);

fn no_provider_cache() -> &'static Mutex<Option<Instant>> {
    static CACHE: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn is_tcp_reachable(url: &str, timeout: Duration) -> bool {
    let stripped = url
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://");
    let host_port = stripped.split('/').next().unwrap_or("").trim();
    if host_port.is_empty() {
        return false;
    }
    let with_port = if host_port.contains(':') {
        host_port.to_string()
    } else if url.trim().starts_with("https://") {
        format!("{host_port}:443")
    } else {
        format!("{host_port}:80")
    };
    let Ok(addrs) = with_port.to_socket_addrs() else {
        return false;
    };
    addrs
        .into_iter()
        .take(2)
        .any(|addr: SocketAddr| TcpStream::connect_timeout(&addr, timeout).is_ok())
}

/// Resolves the fastest available direct LLM backend (Gemini -> custom -> builtin -> local Ollama).
/// When `image` (`(mime_type, base64)`) is provided, uses multimodal Gemini Vision if available.
/// Returns `Err("no_direct_provider")` immediately (`<1ms`) if a recent probe found no live backend.
pub(super) fn call_fast_pra_model(
    system: &str,
    user_prompt: &str,
    image: Option<(&str, &str)>,
) -> Result<String, String> {
    if let Ok(g) = no_provider_cache().lock()
        && let Some(since) = *g
        && since.elapsed() < NO_PROVIDER_CACHE_TTL
    {
        return Err("no_direct_provider".into());
    }

    if provider_api::resolve_gemini_api_key_any().is_ok() {
        if let Some((mime, b64)) = image {
            return provider_api::gemini_chat_with_image(
                Some("gemini-2.5-flash"),
                Some(system),
                user_prompt,
                mime,
                b64,
            )
            .map(|r| r.text);
        }
        let msgs = [GeminiChatMessage {
            role: "user".into(),
            text: user_prompt.to_string(),
        }];
        return provider_api::gemini_chat(Some("gemini-2.5-flash"), Some(system), &msgs)
            .map(|r| r.text);
    }
    // If the user explicitly needs vision (e.g. inspect a thumbnail) and we have no direct Gemini
    // vision key, escalate cleanly to the active chat agent which can call `pc_screenshot`.
    if image.is_some() {
        return Err("no_direct_provider".into());
    }

    let u_msgs = [UniversalChatMessage {
        role: "user".into(),
        content: user_prompt.to_string(),
    }];

    for prov in provider_api::load_custom_providers() {
        let has_key = prov.is_local
            || (!prov.api_key_env.trim().is_empty()
                && std::env::var(prov.api_key_env.trim()).is_ok_and(|v| !v.trim().is_empty()));
        if !has_key {
            continue;
        }
        if prov.is_local && !is_tcp_reachable(&prov.base_url, Duration::from_millis(45)) {
            continue;
        }
        if let Ok(resp) = provider_api::universal_chat(&prov, None, Some(system), &u_msgs) {
            return Ok(resp.text);
        }
    }

    for preset in provider_api::builtin_provider_presets() {
        if !preset.api_key_env.trim().is_empty()
            && std::env::var(preset.api_key_env.trim()).is_ok_and(|v| !v.trim().is_empty())
        {
            if let Ok(resp) = provider_api::universal_chat(&preset, None, Some(system), &u_msgs) {
                return Ok(resp.text);
            }
        }
    }

    let lv_cfg = super::load_config();
    if !lv_cfg.ollama_url.trim().is_empty()
        && !lv_cfg.ollama_model.trim().is_empty()
        && is_tcp_reachable(&lv_cfg.ollama_url, Duration::from_millis(40))
    {
        let base = format!("{}/v1", lv_cfg.ollama_url.trim().trim_end_matches('/'));
        let ollama = ExternalProviderConfig {
            id: "dive-ollama".into(),
            name: "Ollama Local".into(),
            protocol: UniversalProtocol::OpenAiCompat,
            base_url: base,
            api_key_env: String::new(),
            default_model: lv_cfg.ollama_model,
            prompt_caching: false,
            is_local: true,
        };
        if let Ok(resp) = provider_api::universal_chat(&ollama, None, Some(system), &u_msgs) {
            return Ok(resp.text);
        }
    }

    if let Ok(mut g) = no_provider_cache().lock() {
        *g = Some(Instant::now());
    }
    Err("no_direct_provider".into())
}
