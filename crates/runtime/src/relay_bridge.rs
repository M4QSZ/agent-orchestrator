//! Zero-third-party 4G Relay configuration (`relay_config.json`) + outbound tunnel bridge.
//!
//! Stores the optional user-deployed Cloudflare Worker relay base URL (`https://cockpit-relay.<sub>.workers.dev`)
//! and derives the public phone-reachable 4G URL (`<relay>/n/<node_id>`) using Cockpit's persistent
//! `p2p_iroh::load_or_create_identity().node_id`, so Android & Laptop work over 4G/5G with ZERO external apps.
//!
//! Outbound tunnel uses curl HTTP long-poll (`/tunnel-poll/<node_id>` + `/tunnel-reply/<node_id>`)
//! authenticated with `X-Cockpit-Secret` (from `p2p_identity.json`) so zero TLS/WebSocket crates
//! are added and every `/v1/*` request forwards straight to `http://127.0.0.1:<local_port>`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

static TUNNEL_RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RelayConfig {
    pub relay_url: String,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
struct TunnelRequest {
    req_id: String,
    method: String,
    path: String,
    #[serde(default)]
    headers: std::collections::HashMap<String, String>,
    #[serde(default)]
    body: String,
}

fn config_path() -> PathBuf {
    app_data_dir().join("relay_config.json")
}

fn is_allowed_relay_base(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://")
        || trimmed.starts_with("http://127.0.0.1:")
        || trimmed.starts_with("http://localhost:")
}

pub fn load_config() -> RelayConfig {
    if let Ok(env_url) = std::env::var("COCKPIT_RELAY_URL") {
        let u = env_url.trim().trim_end_matches('/').to_string();
        if is_allowed_relay_base(&u) {
            return RelayConfig {
                relay_url: u,
                enabled: true,
            };
        }
    }
    let Ok(bytes) = std::fs::read(config_path()) else {
        return RelayConfig::default();
    };
    let mut cfg: RelayConfig = serde_json::from_slice(&bytes).unwrap_or_default();
    if cfg.enabled && !is_allowed_relay_base(&cfg.relay_url) {
        cfg.enabled = false;
    }
    cfg
}

pub fn save_config(cfg: &RelayConfig) -> Result<(), String> {
    if cfg.enabled && !is_allowed_relay_base(&cfg.relay_url) {
        return Err("La URL del Relay 4G debe usar HTTPS (ej. https://cockpit-relay.tu-cuenta.workers.dev).".into());
    }
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    atomic_write_bytes(&config_path(), &bytes).map_err(|e| e.to_string())
}

/// Returns the phone-reachable HTTPS URL (`https://<worker>/n/<node_id>`) when relay is enabled.
pub fn public_relay_origin() -> Option<String> {
    let cfg = load_config();
    if !cfg.enabled || cfg.relay_url.trim().is_empty() {
        return None;
    }
    let id = crate::p2p_iroh::load_or_create_identity();
    let base = cfg.relay_url.trim().trim_end_matches('/');
    Some(format!("{base}/n/{}", id.node_id))
}

pub fn is_tunnel_running() -> bool {
    TUNNEL_RUNNING.load(Ordering::Relaxed)
}

#[derive(Debug, Clone)]
pub struct RelayProbeResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub status: u16,
    pub detail: String,
}

/// Verifica de extremo a extremo el Relay 4G enviando `GET <relay_origin>/v1/hello`
/// a través del Worker público de vuelta hacia este PC (ida y vuelta real).
pub fn probe_relay(local_port: u16) -> RelayProbeResult {
    let Some(origin) = public_relay_origin() else {
        return RelayProbeResult {
            ok: false,
            latency_ms: 0,
            status: 0,
            detail: "Relay 4G desactivado o sin URL configurada.".into(),
        };
    };
    start_tunnel_if_configured(local_port);
    let url = format!("{}/v1/hello", origin.trim_end_matches('/'));
    let started = std::time::Instant::now();
    let req = crate::http_client::HttpRequest {
        method: "GET",
        url: &url,
        headers: &[("Accept", "application/json")],
        body: None,
        content_type: None,
        timeout_secs: 8,
        connect_timeout_secs: 5,
        max_bytes: 16 * 1024,
        allow_http: url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:"),
        proxy: None,
    };
    let res = crate::http_client::send(&req);
    let latency_ms = started.elapsed().as_millis() as u64;
    match res {
        Ok(resp) => {
            let body = resp.text_lossy();
            let server_reached = resp.status == 200
                || (resp.status == 401 && body.contains("emparejamiento requerido"))
                || resp.status == 426;
            if server_reached {
                RelayProbeResult {
                    ok: true,
                    latency_ms,
                    status: resp.status,
                    detail: format!("4G Relay verificado OK ({latency_ms} ms · túnel activo)."),
                }
            } else if matches!(resp.status, 502..=504) {
                RelayProbeResult {
                    ok: false,
                    latency_ms,
                    status: resp.status,
                    detail: format!(
                        "Worker alcanzó la nube pero el túnel de este PC no respondió (HTTP {}). Reintenta en 2 s.",
                        resp.status
                    ),
                }
            } else {
                RelayProbeResult {
                    ok: false,
                    latency_ms,
                    status: resp.status,
                    detail: format!("Relay respondió HTTP {} ({latency_ms} ms).", resp.status),
                }
            }
        }
        Err(err) => RelayProbeResult {
            ok: false,
            latency_ms,
            status: 0,
            detail: format!("Sin respuesta del Relay 4G: {err}"),
        },
    }
}

/// Envía una notificación push en segundo plano al Cloudflare Relay (`/push-notify/<node_id>`)
/// para alertar a Android/iOS cuando un agente espera aprobación o termina un trabajo largo.
pub fn notify_mobile_push(title: &str, body: &str, kind: &str) {
    let cfg = load_config();
    if !cfg.enabled || cfg.relay_url.trim().is_empty() {
        return;
    }
    let base = cfg.relay_url.trim().trim_end_matches('/').to_string();
    let id = crate::p2p_iroh::load_or_create_identity();
    let auth_secret = crate::p2p_iroh::relay_auth_secret(&id);
    let url = format!("{base}/push-notify/{}", id.node_id);
    let payload = json!({
        "title": title.chars().take(120).collect::<String>(),
        "body": body.chars().take(280).collect::<String>(),
        "kind": kind,
        "ts_utc": chrono::Utc::now().timestamp(),
    })
    .to_string();
    std::thread::spawn(move || {
        let req = crate::http_client::HttpRequest {
            method: "POST",
            url: &url,
            headers: &[("X-Cockpit-Secret", auth_secret.as_str())],
            body: Some(payload.as_bytes()),
            content_type: Some("application/json"),
            timeout_secs: 6,
            connect_timeout_secs: 3,
            max_bytes: 32 * 1024,
            allow_http: url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:"),
            proxy: None,
        };
        let _ = crate::http_client::send(&req);
    });
}

/// Registra un token/webhook push móvil (Android/iOS) en el Cloudflare Relay si está activo.
pub fn forward_push_registration(device_id: &str, platform: &str, push_token: &str, webhook_url: &str) {
    let cfg = load_config();
    if !cfg.enabled || cfg.relay_url.trim().is_empty() {
        return;
    }
    let base = cfg.relay_url.trim().trim_end_matches('/').to_string();
    let id = crate::p2p_iroh::load_or_create_identity();
    let auth_secret = crate::p2p_iroh::relay_auth_secret(&id);
    let url = format!("{base}/push-register/{}", id.node_id);
    let payload = json!({
        "device_id": device_id,
        "platform": platform,
        "push_token": push_token,
        "webhook_url": webhook_url,
    })
    .to_string();
    std::thread::spawn(move || {
        let req = crate::http_client::HttpRequest {
            method: "POST",
            url: &url,
            headers: &[("X-Cockpit-Secret", auth_secret.as_str())],
            body: Some(payload.as_bytes()),
            content_type: Some("application/json"),
            timeout_secs: 6,
            connect_timeout_secs: 3,
            max_bytes: 16 * 1024,
            allow_http: url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:"),
            proxy: None,
        };
        let _ = crate::http_client::send(&req);
    });
}

#[cfg(test)]
fn quote_curl(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn forward_to_local(local_port: u16, req: &TunnelRequest) -> Value {
    let safe_path = if req.path.starts_with('/') {
        req.path.as_str()
    } else {
        "/"
    };
    let url = format!("http://127.0.0.1:{local_port}{safe_path}");
    let method = match req.method.to_ascii_uppercase().as_str() {
        "POST" => "POST",
        "HEAD" => "HEAD",
        _ => "GET",
    };
    let mut hdr_owned: Vec<(String, String)> = Vec::new();
    for (k, v) in &req.headers {
        let low = k.to_ascii_lowercase();
        if matches!(low.as_str(), "authorization" | "content-type" | "if-none-match") {
            hdr_owned.push((low, v.clone()));
        }
    }
    let hdr_refs: Vec<(&str, &str)> = hdr_owned
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let body_bytes = (method == "POST" && !req.body.is_empty()).then_some(req.body.as_bytes());
    let http_req = crate::http_client::HttpRequest {
        method,
        url: &url,
        headers: &hdr_refs,
        body: body_bytes,
        content_type: None,
        timeout_secs: 14,
        connect_timeout_secs: 3,
        max_bytes: 8 * 1024 * 1024,
        allow_http: true,
        proxy: None,
    };

    match crate::http_client::send(&http_req) {
        Ok(resp) => {
            let status = resp.status;
            let bytes = resp.body;
            let is_binary = safe_path.starts_with("/v1/attachment");
            let content_type = if is_binary {
                "application/octet-stream"
            } else if safe_path == "/" {
                "text/html; charset=utf-8"
            } else {
                "application/json; charset=utf-8"
            };
            if is_binary {
                json!({
                    "req_id": req.req_id,
                    "status": status,
                    "headers": { "content-type": content_type },
                    "body_b64": B64.encode(&bytes),
                })
            } else {
                json!({
                    "req_id": req.req_id,
                    "status": status,
                    "headers": { "content-type": content_type },
                    "body": String::from_utf8_lossy(&bytes),
                })
            }
        }
        Err(err) => json!({
            "req_id": req.req_id,
            "status": 502,
            "headers": { "content-type": "application/json" },
            "body": json!({"error": err}).to_string(),
        }),
    }
}

/// Starts the outbound Cloudflare Worker long-poll tunnel in a background daemon thread
/// when `relay_config.json` (or `COCKPIT_RELAY_URL`) is enabled. Idempotent.
pub fn start_tunnel_if_configured(local_port: u16) {
    let cfg = load_config();
    if !cfg.enabled || cfg.relay_url.trim().is_empty() {
        return;
    }
    if TUNNEL_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("cockpit-relay-tunnel".into())
        .spawn(move || {
            let mut backoff_ms = 1_000u64;
            loop {
                let current = load_config();
                if !current.enabled || current.relay_url.trim().is_empty() {
                    TUNNEL_RUNNING.store(false, Ordering::SeqCst);
                    return;
                }
                let base = current.relay_url.trim().trim_end_matches('/').to_string();
                let id = crate::p2p_iroh::load_or_create_identity();
                let auth_secret = crate::p2p_iroh::relay_auth_secret(&id);
                let poll_url = format!("{base}/tunnel-poll/{}", id.node_id);
                let reply_url = format!("{base}/tunnel-reply/{}", id.node_id);
                let poll_req = crate::http_client::HttpRequest {
                    method: "GET",
                    url: &poll_url,
                    headers: &[("X-Cockpit-Secret", auth_secret.as_str())],
                    body: None,
                    content_type: None,
                    timeout_secs: 28,
                    connect_timeout_secs: 6,
                    max_bytes: 4 * 1024 * 1024,
                    allow_http: poll_url.starts_with("http://127.0.0.1:") || poll_url.starts_with("http://localhost:"),
                    proxy: None,
                };
                match crate::http_client::send(&poll_req) {
                    Ok(resp) if resp.status == 204 => {
                        backoff_ms = 1_000;
                    }
                    Ok(resp) if resp.status == 200 => {
                        backoff_ms = 1_000;
                        if let Ok(req) = serde_json::from_slice::<TunnelRequest>(&resp.body) {
                            let reply_payload = forward_to_local(local_port, &req);
                            let payload_bytes = reply_payload.to_string();
                            let reply_req = crate::http_client::HttpRequest {
                                method: "POST",
                                url: &reply_url,
                                headers: &[("X-Cockpit-Secret", auth_secret.as_str())],
                                body: Some(payload_bytes.as_bytes()),
                                content_type: Some("application/json"),
                                timeout_secs: 10,
                                connect_timeout_secs: 5,
                                max_bytes: 256 * 1024,
                                allow_http: reply_url.starts_with("http://127.0.0.1:") || reply_url.starts_with("http://localhost:"),
                                proxy: None,
                            };
                            let _ = crate::http_client::send(&reply_req);
                        }
                    }
                    _ => {
                        std::thread::sleep(std::time::Duration::from_millis(backoff_ms));
                        backoff_ms = (backoff_ms * 2).min(15_000);
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_relay_origin_format() {
        let id = crate::p2p_iroh::load_or_create_identity();
        let origin = format!("https://cockpit-relay.example.workers.dev/n/{}", id.node_id);
        assert!(origin.contains("/n/ckpt-"));
        assert_eq!(id.secret_hex.len(), 64);
    }

    #[test]
    fn curl_quote_escapes_json_safely() {
        let q = quote_curl("{\"a\":\"b\\c\"\n}");
        assert!(q.starts_with('"') && q.ends_with('"'));
        assert!(q.contains("\\\"a\\\""));
        assert!(q.contains("\\n"));
    }

    #[test]
    fn relay_base_requires_https_except_localhost() {
        assert!(is_allowed_relay_base("https://cockpit-relay.demo.workers.dev"));
        assert!(is_allowed_relay_base("http://127.0.0.1:8787"));
        assert!(!is_allowed_relay_base("http://cockpit-relay.demo.workers.dev"));
        assert!(!is_allowed_relay_base("http://192.168.1.5:8787"));
    }
}
