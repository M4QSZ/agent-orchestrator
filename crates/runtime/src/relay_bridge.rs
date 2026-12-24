//! Zero-third-party 4G Relay configuration (`relay_config.json`) + outbound tunnel bridge.
//!
//! Supports two seamless modes:
//! 1. **Managed 4G Relay (Cockpit Cloud / Pro / Teams `ckpt2` license):** Automatically connects
//!    outbound via WebSocket (`/tunnel/<node_id>`, Cloudflare Durable Object WebSocket Hibernation
//!    for $0 idle compute) authenticated with `X-Cockpit-Secret`, `X-Cockpit-License`, and
//!    `X-Cockpit-Device-Id` — zero configuration for paying users.
//! 2. **Self-Hosted Personal Relay (Free forever):** Uses the user's own `relay_config.json` or
//!    `COCKPIT_RELAY_URL` Cloudflare Worker.
//!
//! Automatically falls back to HTTP long-poll (`/tunnel-poll/` + `/tunnel-reply/`) if a strict
//! corporate proxy blocks WebSocket upgrades.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, Once, OnceLock};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

static TUNNEL_RUNNING: AtomicBool = AtomicBool::new(false);
static TUNNEL_GEN: AtomicU64 = AtomicU64::new(0);
static CONFIG_GEN: AtomicU64 = AtomicU64::new(0);
static TUNNEL_WAKEUP: OnceLock<tokio::sync::Notify> = OnceLock::new();
static RUSTLS_INIT: Once = Once::new();
static LAST_ERROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

type FileMetaSig = Option<(std::time::SystemTime, u64)>;
type RelayFilesSig = (FileMetaSig, FileMetaSig);

fn tunnel_wakeup() -> &'static tokio::sync::Notify {
    TUNNEL_WAKEUP.get_or_init(tokio::sync::Notify::new)
}

/// Bumps the monotonic relay configuration/license generation counter and wakes
/// any active tunnel loop so config changes take effect without 2s disk polling.
pub fn bump_config_generation() -> u64 {
    let next = CONFIG_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    tunnel_wakeup().notify_waiters();
    next
}

/// Returns the current monotonic relay configuration/license generation counter.
pub fn config_generation() -> u64 {
    CONFIG_GEN.load(Ordering::SeqCst)
}

fn file_meta_sig(path: &std::path::Path) -> FileMetaSig {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok().map(|t| (t, m.len())))
}

fn relay_files_mtime_sig() -> RelayFilesSig {
    (
        file_meta_sig(&config_path()),
        file_meta_sig(&crate::license::license_path()),
    )
}

fn should_recheck_relay_config(
    observed_gen: u64,
    current_gen: u64,
    observed_sig: RelayFilesSig,
    current_sig: RelayFilesSig,
) -> bool {
    observed_gen != current_gen || observed_sig != current_sig
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RelayConfig {
    pub relay_url: String,
    pub enabled: bool,
    /// Explicitly disables automatic Managed 4G Relay even when a paid `ckpt2` license is active.
    #[serde(default)]
    pub managed_disabled: bool,
}

#[derive(Debug, Clone)]
pub struct ActiveRelay {
    pub base_url: String,
    pub node_id: String,
    pub auth_secret: String,
    pub license_token: Option<String>,
    pub device_id: Option<String>,
    pub is_managed: bool,
}

impl ActiveRelay {
    /// Builds standard auth headers (`X-Cockpit-Secret` + optional `X-Cockpit-License` / `X-Cockpit-Device-Id`).
    pub fn auth_headers(&self) -> Vec<(&str, &str)> {
        let mut h = Vec::with_capacity(3);
        h.push(("X-Cockpit-Secret", self.auth_secret.as_str()));
        if let Some(ref tok) = self.license_token {
            h.push(("X-Cockpit-License", tok.as_str()));
        }
        if let Some(ref dev) = self.device_id {
            h.push(("X-Cockpit-Device-Id", dev.as_str()));
        }
        h
    }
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

fn set_last_error(err: Option<String>) {
    let lock = LAST_ERROR.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = err;
    }
}

pub fn last_relay_error() -> Option<String> {
    LAST_ERROR
        .get()
        .and_then(|m| m.lock().ok())
        .and_then(|g| g.clone())
}

fn is_local_http_relay(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f)
        || trimmed.contains('@')
        || trimmed.contains('\\')
    {
        return false;
    }
    let Ok(uri) = trimmed.parse::<hyper::Uri>() else {
        return false;
    };
    if uri.scheme_str() != Some("http") {
        return false;
    }
    let Some(auth) = uri.authority() else {
        return false;
    };
    if auth.as_str().contains('@') {
        return false;
    }
    if let Some(port) = auth.port_u16()
        && port == 0
    {
        return false;
    }
    matches!(auth.host().to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost")
}

fn is_allowed_relay_base(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f)
        || trimmed.contains('@')
        || trimmed.contains('\\')
        || trimmed.contains('?')
        || trimmed.contains('#')
    {
        return false;
    }
    let Ok(uri) = trimmed.parse::<hyper::Uri>() else {
        return false;
    };
    let Some(auth) = uri.authority() else {
        return false;
    };
    if auth.as_str().contains('@') {
        return false;
    }
    if let Some(port) = auth.port_u16()
        && port == 0
    {
        return false;
    }
    let host = auth.host().to_ascii_lowercase();
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return false;
    }
    match uri.scheme_str() {
        Some("https") => true,
        Some("http") => matches!(host.as_str(), "127.0.0.1" | "localhost"),
        _ => false,
    }
}

fn is_allowed_tunnel_local_path(raw_path: &str) -> bool {
    if raw_path.is_empty()
        || raw_path.len() > 4096
        || raw_path.bytes().any(|b| b < 0x20 || b == 0x7f)
        || raw_path.contains('\\')
        || raw_path.contains('#')
    {
        return false;
    }
    let (path_only, _query) = match raw_path.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (raw_path, None),
    };
    if path_only.contains("..") || path_only.starts_with("//") || path_only.contains('@') {
        return false;
    }
    if path_only == "/" {
        return true;
    }
    path_only.starts_with("/v1/") && path_only.len() > 4
}

pub fn load_config() -> RelayConfig {
    if let Ok(env_url) = std::env::var("COCKPIT_RELAY_URL") {
        let u = env_url.trim().trim_end_matches('/').to_string();
        if is_allowed_relay_base(&u) {
            return RelayConfig {
                relay_url: u,
                enabled: true,
                managed_disabled: false,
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
    atomic_write_bytes(&config_path(), &bytes).map_err(|e| e.to_string())?;
    bump_config_generation();
    Ok(())
}

/// Resolves the effective active 4G Relay endpoint:
/// 1. User-configured custom self-hosted relay (`relay_config.json` or `COCKPIT_RELAY_URL`).
/// 2. Automatic Managed 4G Relay for active paid `ckpt2` licenses (Cloud / Pro / Teams).
pub fn resolve_active_relay() -> Option<ActiveRelay> {
    let cfg = load_config();
    let lic = crate::license::load_license();
    let paid_lic = lic.effective_tier().is_paid();
    let license_token = paid_lic.then(|| lic.token.trim().to_string()).filter(|s| !s.is_empty());
    let device_id = (!lic.device_id.trim().is_empty()).then(|| lic.device_id.trim().to_string());

    let (base_url, is_managed) = if cfg.enabled && is_allowed_relay_base(&cfg.relay_url) {
        (cfg.relay_url.trim().trim_end_matches('/').to_string(), false)
    } else if !cfg.managed_disabled && lic.can_use_managed_relay() {
        let managed = crate::license::resolve_managed_relay_url(Some(&lic.managed_relay_url));
        if is_allowed_relay_base(&managed) {
            (managed, true)
        } else {
            return None;
        }
    } else {
        return None;
    };

    let id = crate::p2p_iroh::load_or_create_identity();
    let auth_secret = crate::p2p_iroh::relay_auth_secret(&id);
    Some(ActiveRelay {
        base_url,
        node_id: id.node_id,
        auth_secret,
        license_token,
        device_id,
        is_managed,
    })
}

pub fn is_using_managed_relay() -> bool {
    resolve_active_relay().is_some_and(|r| r.is_managed)
}

/// Returns the phone-reachable HTTPS URL (`https://<worker>/n/<node_id>`) when relay is enabled.
pub fn public_relay_origin() -> Option<String> {
    let active = resolve_active_relay()?;
    Some(format!("{}/n/{}", active.base_url, active.node_id))
}

pub fn is_tunnel_running() -> bool {
    TUNNEL_RUNNING.load(Ordering::Relaxed)
}

/// Signals any running outbound relay tunnel loop to terminate cleanly (e.g. license removed or 4G disabled).
pub fn stop_tunnel() {
    TUNNEL_GEN.fetch_add(1, Ordering::SeqCst);
    TUNNEL_RUNNING.store(false, Ordering::SeqCst);
    bump_config_generation();
    set_last_error(None);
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
    let Some(active) = resolve_active_relay() else {
        return RelayProbeResult {
            ok: false,
            latency_ms: 0,
            status: 0,
            detail: "Relay 4G desactivado. Activa una licencia Cockpit Cloud/Pro o configura tu Worker self-hosted.".into(),
        };
    };
    start_tunnel_if_configured(local_port);
    // Give WebSocket handshake a brief moment on cold start.
    std::thread::sleep(Duration::from_millis(350));
    let url = format!("{}/n/{}/v1/hello", active.base_url, active.node_id);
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
        allow_http: is_local_http_relay(&url),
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
                let mode_tag = if active.is_managed { "Managed Cloud" } else { "Self-hosted" };
                RelayProbeResult {
                    ok: true,
                    latency_ms,
                    status: resp.status,
                    detail: format!("4G Relay OK ({mode_tag} · {latency_ms} ms · túnel WebSocket activo)."),
                }
            } else if resp.status == 402 || resp.status == 403 {
                RelayProbeResult {
                    ok: false,
                    latency_ms,
                    status: resp.status,
                    detail: format!(
                        "Licencia Cockpit Cloud/Pro requerida o expirada en el Relay 4G (HTTP {}).",
                        resp.status
                    ),
                }
            } else if resp.status == 429 {
                RelayProbeResult {
                    ok: false,
                    latency_ms,
                    status: resp.status,
                    detail: "Límite diario o de ráfaga del Relay 4G alcanzado (HTTP 429).".into(),
                }
            } else if matches!(resp.status, 502..=504) {
                let extra = last_relay_error().map(|e| format!(" ({e})")).unwrap_or_default();
                RelayProbeResult {
                    ok: false,
                    latency_ms,
                    status: resp.status,
                    detail: format!(
                        "Worker alcanzó la nube pero el túnel de este PC no respondió (HTTP {}){extra}. Reintenta en 2 s.",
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
    let Some(active) = resolve_active_relay() else {
        return;
    };
    let url = format!("{}/push-notify/{}", active.base_url, active.node_id);
    let payload = json!({
        "title": title.chars().take(120).collect::<String>(),
        "body": body.chars().take(280).collect::<String>(),
        "kind": kind,
        "ts_utc": chrono::Utc::now().timestamp(),
    })
    .to_string();
    std::thread::spawn(move || {
        let hdrs = active.auth_headers();
        let req = crate::http_client::HttpRequest {
            method: "POST",
            url: &url,
            headers: &hdrs,
            body: Some(payload.as_bytes()),
            content_type: Some("application/json"),
            timeout_secs: 6,
            connect_timeout_secs: 3,
            max_bytes: 32 * 1024,
            allow_http: is_local_http_relay(&url),
            proxy: None,
        };
        let _ = crate::http_client::send(&req);
    });
}

/// Registra un token/webhook push móvil (Android/iOS) en el Cloudflare Relay si está activo.
pub fn forward_push_registration(device_id: &str, platform: &str, push_token: &str, webhook_url: &str) {
    let Some(active) = resolve_active_relay() else {
        return;
    };
    let url = format!("{}/push-register/{}", active.base_url, active.node_id);
    let payload = json!({
        "device_id": device_id,
        "platform": platform,
        "push_token": push_token,
        "webhook_url": webhook_url,
    })
    .to_string();
    std::thread::spawn(move || {
        let hdrs = active.auth_headers();
        let req = crate::http_client::HttpRequest {
            method: "POST",
            url: &url,
            headers: &hdrs,
            body: Some(payload.as_bytes()),
            content_type: Some("application/json"),
            timeout_secs: 6,
            connect_timeout_secs: 3,
            max_bytes: 16 * 1024,
            allow_http: is_local_http_relay(&url),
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
    let safe_path = req.path.as_str();
    if !is_allowed_tunnel_local_path(safe_path) {
        return json!({
            "req_id": req.req_id,
            "status": 403,
            "headers": { "content-type": "application/json; charset=utf-8" },
            "body": json!({"error": "ruta local no permitida en túnel"}).to_string(),
        });
    }
    let url = format!("{}{safe_path}", crate::http_client::loopback_origin(local_port));
    let method = match req.method.to_ascii_uppercase().as_str() {
        "POST" => "POST",
        "HEAD" => "HEAD",
        _ => "GET",
    };
    let mut hdr_owned: Vec<(String, String)> = Vec::new();
    hdr_owned.push(("x-cockpit-tunneled".into(), "1".into()));
    for (k, v) in &req.headers {
        let low = k.to_ascii_lowercase();
        if matches!(
            low.as_str(),
            "authorization" | "content-type" | "if-none-match" | "accept-encoding"
        ) {
            hdr_owned.push((low, v.clone()));
        } else if low == "x-cockpit-client-hash" {
            let clean = v.trim();
            if (8..=64).contains(&clean.len())
                && clean
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                hdr_owned.push(("x-cockpit-client-hash".into(), clean.to_string()));
            }
        }
    }
    static LOCAL_TUNNEL_AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    let agent = LOCAL_TUNNEL_AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(3))
            .timeout(Duration::from_secs(14))
            .build()
    });
    let mut ureq_req = agent.request(method, &url);
    for (k, v) in &hdr_owned {
        ureq_req = ureq_req.set(k, v);
    }
    let body_bytes = (method == "POST" && !req.body.is_empty()).then_some(req.body.as_bytes());
    let ureq_res = match body_bytes {
        Some(b) => ureq_req.send_bytes(b),
        None => ureq_req.call(),
    };
    let resp = match ureq_res {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(err) => {
            return json!({
                "req_id": req.req_id,
                "status": 502,
                "headers": { "content-type": "application/json" },
                "body": json!({"error": format!("Error HTTP local: {err}")}).to_string(),
            });
        }
    };
    let status = resp.status();
    let etag = resp.header("etag").map(str::to_string);
    let content_encoding = resp.header("content-encoding").map(str::to_string);
    let is_binary = safe_path.starts_with("/v1/attachment");
    let content_type = if is_binary {
        "application/octet-stream"
    } else if safe_path == "/" {
        "text/html; charset=utf-8"
    } else {
        "application/json; charset=utf-8"
    };
    use std::io::Read as _;
    let cap: usize = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    if let Err(err) = resp
        .into_reader()
        .take(cap as u64)
        .read_to_end(&mut bytes)
    {
        return json!({
            "req_id": req.req_id,
            "status": 502,
            "headers": { "content-type": "application/json" },
            "body": json!({"error": format!("Error leyendo respuesta local: {err}")}).to_string(),
        });
    }
    let mut resp_headers = serde_json::Map::new();
    resp_headers.insert("content-type".into(), json!(content_type));
    if let Some(et) = etag {
        resp_headers.insert("etag".into(), json!(et));
    }
    // Only forward content-encoding if bytes are actually compressed (ureq auto-decompresses gzip).
    if let Some(ce) = content_encoding
        && !(ce.eq_ignore_ascii_case("gzip") && !bytes.starts_with(&[0x1f, 0x8b]))
    {
        resp_headers.insert("content-encoding".into(), json!(ce));
    }
    if is_binary {
        json!({
            "req_id": req.req_id,
            "status": status,
            "headers": Value::Object(resp_headers),
            "body_b64": B64.encode(&bytes),
        })
    } else {
        json!({
            "req_id": req.req_id,
            "status": status,
            "headers": Value::Object(resp_headers),
            "body": String::from_utf8_lossy(&bytes),
        })
    }
}

fn to_ws_tunnel_url(base_url: &str, node_id: &str) -> Option<String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let ws_base = if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        return None;
    };
    Some(format!("{ws_base}/tunnel/{node_id}"))
}

enum WsOutcome {
    Stopped,
    AuthRejected(u16, String),
    Disconnected(String),
}

async fn run_ws_tunnel_once(active: &ActiveRelay, local_port: u16, my_gen: u64) -> WsOutcome {
    let Some(ws_url) = to_ws_tunnel_url(&active.base_url, &active.node_id) else {
        return WsOutcome::Disconnected("invalid relay url".into());
    };
    let mut req = match ws_url.into_client_request() {
        Ok(r) => r,
        Err(e) => return WsOutcome::Disconnected(format!("ws request: {e}")),
    };
    if let Ok(val) = HeaderValue::from_str(&active.auth_secret) {
        req.headers_mut().insert("X-Cockpit-Secret", val);
    }
    if let Some(ref tok) = active.license_token
        && let Ok(val) = HeaderValue::from_str(tok)
    {
        req.headers_mut().insert("X-Cockpit-License", val);
    }
    if let Some(ref dev) = active.device_id
        && let Ok(val) = HeaderValue::from_str(dev)
    {
        req.headers_mut().insert("X-Cockpit-Device-Id", val);
    }

    let (ws_stream, _) = match tokio::time::timeout(
        Duration::from_secs(12),
        tokio_tungstenite::connect_async(req),
    )
    .await
    {
        Ok(Ok(pair)) => pair,
        Ok(Err(tokio_tungstenite::tungstenite::Error::Http(resp))) => {
            let code = resp.status().as_u16();
            if code == 402 || code == 403 {
                return WsOutcome::AuthRejected(code, format!("Relay rejected license (HTTP {code})"));
            }
            return WsOutcome::Disconnected(format!("WS HTTP {code}"));
        }
        Ok(Err(e)) => return WsOutcome::Disconnected(format!("WS connect error: {e}")),
        Err(_) => return WsOutcome::Disconnected("WS connect timeout".into()),
    };

    set_last_error(None);
    let (mut ws_tx, mut ws_rx) = ws_stream.split();
    let (reply_tx, mut reply_rx) = tokio::sync::mpsc::channel::<String>(64);
    let forward_sem = std::sync::Arc::new(tokio::sync::Semaphore::new(8));
    // Aligned with the 20s WebSocket ping: no 2s disk reads or SHA-256 hashing while idle.
    let mut check_tick = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(20),
        Duration::from_secs(20),
    );
    check_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut observed_config_gen = config_generation();
    let mut observed_files_sig = relay_files_mtime_sig();

    // Tras suspender el PC o cambiar de red el socket puede quedar muerto sin dar error:
    // el Worker responde "PC offline" mientras aquí sigue pareciendo conectado.
    let mut last_rx = std::time::Instant::now();

    loop {
        let wakeup = tunnel_wakeup().notified();
        tokio::pin!(wakeup);
        wakeup.as_mut().enable();

        if TUNNEL_GEN.load(Ordering::SeqCst) != my_gen {
            let _ = ws_tx.close().await;
            return WsOutcome::Stopped;
        }
        let gen_now = config_generation();
        if gen_now != observed_config_gen {
            observed_config_gen = gen_now;
            observed_files_sig = relay_files_mtime_sig();
            let Some(now_active) = resolve_active_relay() else {
                let _ = ws_tx.close().await;
                return WsOutcome::Stopped;
            };
            if now_active.base_url != active.base_url || now_active.license_token != active.license_token {
                let _ = ws_tx.close().await;
                return WsOutcome::Disconnected("relay config changed".into());
            }
        }

        tokio::select! {
            _ = wakeup.as_mut() => {
                // Re-checked at the top of the next iteration (stop or config_gen bump).
            }
            _ = check_tick.tick() => {
                if TUNNEL_GEN.load(Ordering::SeqCst) != my_gen {
                    let _ = ws_tx.close().await;
                    return WsOutcome::Stopped;
                }
                let gen_now = config_generation();
                let files_sig = relay_files_mtime_sig();
                if should_recheck_relay_config(
                    observed_config_gen,
                    gen_now,
                    observed_files_sig,
                    files_sig,
                ) {
                    observed_config_gen = gen_now;
                    observed_files_sig = files_sig;
                    let Some(now_active) = resolve_active_relay() else {
                        let _ = ws_tx.close().await;
                        return WsOutcome::Stopped;
                    };
                    if now_active.base_url != active.base_url || now_active.license_token != active.license_token {
                        let _ = ws_tx.close().await;
                        return WsOutcome::Disconnected("relay config changed".into());
                    }
                }
                if last_rx.elapsed() > Duration::from_secs(60) {
                    return WsOutcome::Disconnected("relay sin respuesta".into());
                }
                let ping = ws_tx.send(Message::Ping(Vec::new().into()));
                if !matches!(tokio::time::timeout(Duration::from_secs(5), ping).await, Ok(Ok(()))) {
                    return WsOutcome::Disconnected("ws ping failed".into());
                }
            }
            Some(reply_json) = reply_rx.recv() => {
                if ws_tx.send(Message::Text(reply_json.into())).await.is_err() {
                    return WsOutcome::Disconnected("ws write failed".into());
                }
            }
            incoming = ws_rx.next() => {
                last_rx = std::time::Instant::now();
                match incoming {
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(req) = serde_json::from_str::<TunnelRequest>(&txt) {
                            let Ok(permit) = forward_sem.clone().try_acquire_owned() else {
                                let busy_reply = json!({
                                    "req_id": req.req_id,
                                    "status": 503,
                                    "headers": { "content-type": "application/json; charset=utf-8" },
                                    "body": json!({"error": "túnel saturado, reintenta en breve"}).to_string(),
                                });
                                let _ = reply_tx.try_send(busy_reply.to_string());
                                continue;
                            };
                            let tx = reply_tx.clone();
                            tokio::spawn(async move {
                                let _permit = permit;
                                let req_id_fallback = req.req_id.clone();
                                let reply_payload = tokio::task::spawn_blocking(move || {
                                    forward_to_local(local_port, &req)
                                })
                                .await
                                .unwrap_or_else(|_| json!({
                                    "req_id": req_id_fallback,
                                    "status": 500,
                                    "headers": { "content-type": "application/json; charset=utf-8" },
                                    "body": json!({"error": "worker local falló"}).to_string(),
                                }));
                                let _ = tokio::time::timeout(
                                    Duration::from_secs(5),
                                    tx.send(reply_payload.to_string()),
                                )
                                .await;
                            });
                        }
                    }
                    Some(Ok(Message::Ping(data))) => {
                        if ws_tx.send(Message::Pong(data)).await.is_err() {
                            return WsOutcome::Disconnected("ws pong failed".into());
                        }
                    }
                    Some(Ok(Message::Close(frame))) => {
                        if let Some(cf) = frame {
                            let code: u16 = cf.code.into();
                            if code == 4002 || code == 4003 {
                                return WsOutcome::AuthRejected(code, format!("Relay closed ({code}: {})", cf.reason));
                            }
                        }
                        return WsOutcome::Disconnected("ws closed by relay".into());
                    }
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return WsOutcome::Disconnected(format!("ws read error: {e}")),
                    None => return WsOutcome::Disconnected("ws stream ended".into()),
                }
            }
        }
    }
}

/// Fallback single HTTP long-poll step if WebSocket upgrade fails (e.g. corporate HTTP proxy).
fn run_http_long_poll_once(active: &ActiveRelay, local_port: u16) -> Result<bool, (u16, String)> {
    let poll_url = format!("{}/tunnel-poll/{}", active.base_url, active.node_id);
    let reply_url = format!("{}/tunnel-reply/{}", active.base_url, active.node_id);
    let hdrs = active.auth_headers();
    let poll_req = crate::http_client::HttpRequest {
        method: "GET",
        url: &poll_url,
        headers: &hdrs,
        body: None,
        content_type: None,
        timeout_secs: 28,
        connect_timeout_secs: 6,
        max_bytes: 4 * 1024 * 1024,
        allow_http: is_local_http_relay(&poll_url),
        proxy: None,
    };
    match crate::http_client::send(&poll_req) {
        Ok(resp) if resp.status == 204 => {
            set_last_error(None);
            Ok(true)
        }
        Ok(resp) if resp.status == 200 => {
            set_last_error(None);
            if let Ok(req) = serde_json::from_slice::<TunnelRequest>(&resp.body) {
                let reply_payload = forward_to_local(local_port, &req);
                let payload_bytes = reply_payload.to_string();
                let reply_req = crate::http_client::HttpRequest {
                    method: "POST",
                    url: &reply_url,
                    headers: &hdrs,
                    body: Some(payload_bytes.as_bytes()),
                    content_type: Some("application/json"),
                    timeout_secs: 10,
                    connect_timeout_secs: 5,
                    max_bytes: 256 * 1024,
                    allow_http: is_local_http_relay(&reply_url),
                    proxy: None,
                };
                let _ = crate::http_client::send(&reply_req);
            }
            Ok(true)
        }
        Ok(resp) => Err((resp.status, format!("HTTP {}", resp.status))),
        Err(e) => Err((0, e)),
    }
}

/// Starts the outbound Cloudflare Worker tunnel in a background daemon thread when either
/// a custom self-hosted relay OR a paid Managed 4G Relay license is active. Idempotent.
pub fn start_tunnel_if_configured(local_port: u16) {
    if resolve_active_relay().is_none() {
        return;
    }
    if TUNNEL_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        // Notify an already-running tunnel in case license or relay config just changed.
        bump_config_generation();
        return;
    }
    RUSTLS_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    let my_gen = TUNNEL_GEN.load(Ordering::SeqCst);
    let _ = std::thread::Builder::new()
        .name("cockpit-relay-tunnel".into())
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                TUNNEL_RUNNING.store(false, Ordering::SeqCst);
                return;
            };
            let mut backoff_ms = 1_000u64;
            let mut consecutive_ws_fails = 0u32;
            loop {
                if TUNNEL_GEN.load(Ordering::SeqCst) != my_gen {
                    TUNNEL_RUNNING.store(false, Ordering::SeqCst);
                    return;
                }
                let Some(active) = resolve_active_relay() else {
                    TUNNEL_RUNNING.store(false, Ordering::SeqCst);
                    return;
                };

                // Prefer WebSocket Hibernation ($0 idle DO cost). If WS fails 2x in a row
                // (e.g. corporate HTTP proxy), run HTTP long-poll fallback for a few cycles.
                if consecutive_ws_fails < 2 {
                    match rt.block_on(run_ws_tunnel_once(&active, local_port, my_gen)) {
                        WsOutcome::Stopped => {
                            TUNNEL_RUNNING.store(false, Ordering::SeqCst);
                            return;
                        }
                        WsOutcome::AuthRejected(code, msg) => {
                            set_last_error(Some(msg));
                            let auth_reject_gen = config_generation();
                            let sleep_s = if code == 402 || code == 4002 || code == 403 || code == 4003 {
                                60
                            } else {
                                15
                            };
                            for _ in 0..sleep_s {
                                if TUNNEL_GEN.load(Ordering::SeqCst) != my_gen {
                                    TUNNEL_RUNNING.store(false, Ordering::SeqCst);
                                    return;
                                }
                                if config_generation() != auth_reject_gen {
                                    break;
                                }
                                std::thread::sleep(Duration::from_secs(1));
                            }
                            continue;
                        }
                        WsOutcome::Disconnected(reason) => {
                            set_last_error(Some(reason));
                            consecutive_ws_fails += 1;
                            std::thread::sleep(Duration::from_millis(backoff_ms));
                            backoff_ms = (backoff_ms * 2).min(15_000);
                        }
                    }
                } else {
                    match run_http_long_poll_once(&active, local_port) {
                        Ok(_) => {
                            backoff_ms = 1_000;
                            // Periodically re-attempt WebSocket upgrade to minimize DO duration.
                            consecutive_ws_fails += 1;
                            if consecutive_ws_fails >= 8 {
                                consecutive_ws_fails = 0;
                            }
                        }
                        Err((code, msg)) => {
                            set_last_error(Some(msg));
                            if code == 402 || code == 403 || code == 429 {
                                std::thread::sleep(Duration::from_secs(45));
                            } else {
                                std::thread::sleep(Duration::from_millis(backoff_ms));
                                backoff_ms = (backoff_ms * 2).min(15_000);
                            }
                            consecutive_ws_fails = 0;
                        }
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
        assert!(is_allowed_relay_base("http://localhost:8787"));
        assert!(!is_allowed_relay_base("http://cockpit-relay.demo.workers.dev"));
        assert!(!is_allowed_relay_base("http://192.168.1.5:8787"));
        // Reject userinfo / prefix confusion bypasses.
        assert!(!is_allowed_relay_base("http://127.0.0.1:80@attacker.example"));
        assert!(!is_allowed_relay_base("http://localhost.attacker.example:8787"));
        assert!(!is_allowed_relay_base("https://user:pass@cockpit-relay.demo.workers.dev"));
        assert!(!is_allowed_relay_base("http://127.0.0.1.attacker.example:8787"));
    }

    #[test]
    fn tunnel_local_path_allowlist_blocks_mcp_and_traversal() {
        assert!(is_allowed_tunnel_local_path("/"));
        assert!(is_allowed_tunnel_local_path("/v1/hello"));
        assert!(is_allowed_tunnel_local_path("/v1/state?foo=bar"));
        assert!(is_allowed_tunnel_local_path("/v1/logout"));
        assert!(!is_allowed_tunnel_local_path("/mcp"));
        assert!(!is_allowed_tunnel_local_path("/.well-known/mcp.json"));
        assert!(!is_allowed_tunnel_local_path("/v1/../mcp"));
        assert!(!is_allowed_tunnel_local_path("//127.0.0.1/mcp"));
        assert!(!is_allowed_tunnel_local_path("/v1/"));
    }

    #[test]
    fn derives_wss_tunnel_url_cleanly() {
        assert_eq!(
            to_ws_tunnel_url("https://cockpit-relay.maqzdev.workers.dev/", "ckpt-abc").as_deref(),
            Some("wss://cockpit-relay.maqzdev.workers.dev/tunnel/ckpt-abc")
        );
        assert_eq!(
            to_ws_tunnel_url("http://127.0.0.1:8787", "ckpt-abc").as_deref(),
            Some("ws://127.0.0.1:8787/tunnel/ckpt-abc")
        );
    }

    #[test]
    fn config_generation_counter_is_monotonic_and_gates_rechecks() {
        let g0 = config_generation();
        let g1 = bump_config_generation();
        assert!(g1 > g0);
        assert_eq!(config_generation(), g1);

        let g2 = bump_config_generation();
        assert!(g2 > g1);

        let sig_a: RelayFilesSig = (Some((std::time::UNIX_EPOCH, 128)), None);
        let sig_b: RelayFilesSig = (Some((std::time::UNIX_EPOCH, 256)), None);
        assert!(!should_recheck_relay_config(g2, g2, sig_a, sig_a));
        assert!(should_recheck_relay_config(g2, g2 + 1, sig_a, sig_a));
        assert!(should_recheck_relay_config(g2, g2, sig_a, sig_b));
    }
}
