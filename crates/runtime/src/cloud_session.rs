//! Sesión opcional de Cockpit con Supabase Auth (Google, GitHub, Discord, Apple, Email OTP y
//! contraseña) + directorio privado de dispositivos (`user_devices` con RLS estricto).
//!
//! Principios:
//! - **100% opcional (Local-First):** sin cuenta, Cockpit funciona íntegro en local con QR/OTP.
//! - **Zero-Knowledge de chats/código:** nunca sube prompts, respuestas, diffs ni claves de IA.
//!   Solo sincroniza metadatos de tus equipos (`lan_origin`, `relay_origin`, `auto_otp` efímero)
//!   para descubrir y emparejar PC ↔ Teléfono en 1 toque sin escanear QR.
//! - **Sin `service_role`:** solo acepta Publishable Key (`sb_publishable_...`) o legacy `anon`.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use orchestrator_core::AgentId;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http_client::{HttpRequest, send as http_send};
use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const CONFIG_FILE: &str = "cloud_config.json";
const SESSION_FILE: &str = "cloud_session.json";
const COMPILED_SUPABASE_URL: Option<&str> = option_env!("COCKPIT_SUPABASE_URL");
const COMPILED_SUPABASE_KEY: Option<&str> = option_env!("COCKPIT_SUPABASE_KEY");
/// Servidor público compartido Cockpit/Cluster Cloud (Publishable Key pública protegida por RLS).
/// Siempre sobreescribible vía `COCKPIT_SUPABASE_URL`/`COCKPIT_SUPABASE_KEY` o `cloud_config.json`.
pub const DEFAULT_SUPABASE_URL: &str = "https://xgmpxbelimekyftgshgf.supabase.co";
pub const DEFAULT_SUPABASE_KEY: &str = "sb_publishable_YfjW5Sao6_FfVE-As2E1-g_A1SIlHDh";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OAuthProvider {
    Google,
    GitHub,
    Discord,
    Apple,
}

impl OAuthProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            OAuthProvider::Google => "google",
            OAuthProvider::GitHub => "github",
            OAuthProvider::Discord => "discord",
            OAuthProvider::Apple => "apple",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            OAuthProvider::Google => "Google",
            OAuthProvider::GitHub => "GitHub",
            OAuthProvider::Discord => "Discord",
            OAuthProvider::Apple => "Apple",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupabaseConfig {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub publishable_key: String,
}

impl SupabaseConfig {
    pub fn is_configured(&self) -> bool {
        !self.url.trim().is_empty() && !self.publishable_key.trim().is_empty()
    }

    pub fn normalized_url(&self) -> String {
        self.url.trim().trim_end_matches('/').to_string()
    }

    pub fn is_default_server(&self) -> bool {
        self.normalized_url().eq_ignore_ascii_case(DEFAULT_SUPABASE_URL)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudDevice {
    pub node_id: String,
    pub device_name: String,
    pub platform: String,
    #[serde(default)]
    pub lan_origin: String,
    #[serde(default)]
    pub relay_origin: String,
    #[serde(default)]
    pub auto_otp: String,
    #[serde(default)]
    pub otp_expires_at: i64,
    #[serde(default)]
    pub last_seen_at: i64,
    #[serde(default)]
    pub online: bool,
}

impl CloudDevice {
    pub fn has_live_auto_otp(&self, now_utc: i64) -> bool {
        self.auto_otp.len() == 8
            && self.auto_otp.bytes().all(|b| b.is_ascii_digit())
            && self.otp_expires_at > now_utc + 5
    }

    /// Devuelve el mejor origen disponible para emparejar (LAN local preferido, luego Relay 4G).
    pub fn preferred_origin(&self) -> Option<&str> {
        let lan = self.lan_origin.trim();
        if !lan.is_empty() {
            return Some(lan);
        }
        let relay = self.relay_origin.trim();
        if !relay.is_empty() {
            return Some(relay);
        }
        None
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudSession {
    pub user_id: String,
    pub email: String,
    #[serde(default)]
    pub provider: String,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub expires_at: i64,
    #[serde(default)]
    pub devices: Vec<CloudDevice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignUpOutcome {
    SignedIn(CloudSession),
    NeedsEmailConfirmation(String),
}

fn config_path_in(base: &Path) -> PathBuf {
    base.join(CONFIG_FILE)
}

fn session_path_in(base: &Path) -> PathBuf {
    base.join(SESSION_FILE)
}

pub fn validate_supabase_config(cfg: &SupabaseConfig) -> Result<SupabaseConfig, String> {
    let url = cfg.url.trim().trim_end_matches('/').to_string();
    let key = cfg.publishable_key.trim().to_string();
    if url.is_empty() && key.is_empty() {
        return Ok(SupabaseConfig::default());
    }
    let valid_scheme = url.starts_with("https://") || allow_http_for(&url);
    if !valid_scheme {
        return Err("La URL de Supabase debe usar HTTPS (ej. https://tu-proyecto.supabase.co).".into());
    }
    if key.len() < 20 {
        return Err("La Publishable Key de Supabase parece incompleta.".into());
    }
    if (key.starts_with("sb_") && key[3..].starts_with("secret_")) || key.contains("service_role") {
        return Err("Por seguridad nunca uses una secret/service_role key en el cliente; usa solo la Publishable Key (`sb_publishable_...`).".into());
    }
    Ok(SupabaseConfig {
        url,
        publishable_key: key,
    })
}

pub fn load_supabase_config() -> SupabaseConfig {
    load_supabase_config_in(&app_data_dir())
}

pub fn load_supabase_config_in(base: &Path) -> SupabaseConfig {
    if let (Ok(url), Ok(key)) = (
        std::env::var("COCKPIT_SUPABASE_URL"),
        std::env::var("COCKPIT_SUPABASE_KEY"),
    ) {
        let candidate = SupabaseConfig {
            url: url.trim().trim_end_matches('/').to_string(),
            publishable_key: key.trim().to_string(),
        };
        if let Ok(valid) = validate_supabase_config(&candidate)
            && valid.is_configured()
        {
            return valid;
        }
    }
    if let Ok(raw) = std::fs::read_to_string(config_path_in(base))
        && let Ok(parsed) = serde_json::from_str::<SupabaseConfig>(&raw)
        && let Ok(valid) = validate_supabase_config(&parsed)
        && valid.is_configured()
    {
        return valid;
    }
    if let (Some(url), Some(key)) = (COMPILED_SUPABASE_URL, COMPILED_SUPABASE_KEY) {
        let candidate = SupabaseConfig {
            url: url.trim().trim_end_matches('/').to_string(),
            publishable_key: key.trim().to_string(),
        };
        if let Ok(valid) = validate_supabase_config(&candidate)
            && valid.is_configured()
        {
            return valid;
        }
    }
    SupabaseConfig {
        url: DEFAULT_SUPABASE_URL.to_string(),
        publishable_key: DEFAULT_SUPABASE_KEY.to_string(),
    }
}

pub fn save_supabase_config(cfg: &SupabaseConfig) -> Result<SupabaseConfig, String> {
    save_supabase_config_in(&app_data_dir(), cfg)
}

pub fn save_supabase_config_in(base: &Path, cfg: &SupabaseConfig) -> Result<SupabaseConfig, String> {
    let valid = validate_supabase_config(cfg)?;
    let bytes = serde_json::to_vec_pretty(&valid).map_err(|e| e.to_string())?;
    atomic_write_bytes(&config_path_in(base), &bytes)?;
    Ok(valid)
}

pub fn load_session() -> Option<CloudSession> {
    load_session_in(&app_data_dir())
}

pub fn load_session_in(base: &Path) -> Option<CloudSession> {
    let raw = std::fs::read_to_string(session_path_in(base)).ok()?;
    let sess: CloudSession = serde_json::from_str(&raw).ok()?;
    if sess.access_token.trim().is_empty() || sess.user_id.trim().is_empty() {
        return None;
    }
    Some(sess)
}

pub fn save_session(session: &CloudSession) -> Result<(), String> {
    save_session_in(&app_data_dir(), session)
}

pub fn save_session_in(base: &Path, session: &CloudSession) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(session).map_err(|e| e.to_string())?;
    atomic_write_bytes(&session_path_in(base), &bytes)
}

pub fn clear_session_local() {
    let _ = std::fs::remove_file(session_path_in(&app_data_dir()));
}

fn require_config() -> Result<SupabaseConfig, String> {
    let cfg = load_supabase_config();
    if !cfg.is_configured() {
        return Err("Falta configurar tu proyecto Supabase (URL + Publishable Key) en «Tu perfil y sesión».".into());
    }
    Ok(cfg)
}

fn allow_http_for(url: &str) -> bool {
    crate::http_client::local_http_host(url).is_some()
}

fn extract_supabase_error(body: &str, status: u16) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        for key in ["msg", "error_description", "message", "error"] {
            if let Some(s) = v.get(key).and_then(|x| x.as_str()).filter(|s| !s.trim().is_empty()) {
                return s.trim().to_string();
            }
        }
    }
    format!("Error Supabase HTTP {status}")
}

fn parse_auth_session(val: &Value, fallback_provider: &str) -> Result<CloudSession, String> {
    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if access_token.is_empty() {
        return Err("Respuesta de sesión incompleta sin access_token.".into());
    }
    let refresh_token = val
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let now = chrono::Utc::now().timestamp();
    let expires_at = val
        .get("expires_at")
        .and_then(|v| v.as_i64())
        .or_else(|| {
            val.get("expires_in")
                .and_then(|v| v.as_i64())
                .map(|secs| now + secs)
        })
        .unwrap_or(now + 3600);
    let user = val.get("user");
    let user_id = user
        .and_then(|u| u.get("id"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let email = user
        .and_then(|u| u.get("email"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let provider = user
        .and_then(|u| u.pointer("/app_metadata/provider"))
        .and_then(|v| v.as_str())
        .unwrap_or(fallback_provider)
        .to_string();
    if user_id.is_empty() {
        return Err("Respuesta de sesión sin user.id.".into());
    }
    Ok(CloudSession {
        user_id,
        email,
        provider,
        access_token,
        refresh_token,
        expires_at,
        devices: Vec::new(),
    })
}

fn auth_post_json(cfg: &SupabaseConfig, path: &str, body: &Value, bearer: Option<&str>) -> Result<Value, String> {
    let url = format!("{}{path}", cfg.normalized_url());
    let payload = body.to_string();
    let auth_header = bearer.map(|t| format!("Bearer {t}"));
    let mut headers: Vec<(&str, &str)> = vec![("apikey", cfg.publishable_key.as_str())];
    if let Some(ref h) = auth_header {
        headers.push(("Authorization", h.as_str()));
    }
    let req = HttpRequest {
        method: "POST",
        url: &url,
        headers: &headers,
        body: Some(payload.as_bytes()),
        content_type: Some("application/json"),
        timeout_secs: 15,
        connect_timeout_secs: 6,
        max_bytes: 256 * 1024,
        allow_http: allow_http_for(&url),
        proxy: None,
    };
    let resp = http_send(&req)?;
    let text = resp.text_lossy();
    if !(200..300).contains(&resp.status) {
        return Err(extract_supabase_error(&text, resp.status));
    }
    if text.trim().is_empty() {
        return Ok(json!({ "ok": true }));
    }
    serde_json::from_str(&text).map_err(|e| format!("JSON Auth inválido: {e}"))
}

/// Genera un par PKCE S256 `(code_verifier, code_challenge)` RFC 7636.
pub fn generate_pkce_pair() -> (String, String) {
    let mut raw = Vec::with_capacity(48);
    raw.extend_from_slice(AgentId::new().0.as_bytes());
    raw.extend_from_slice(AgentId::new().0.as_bytes());
    raw.extend_from_slice(AgentId::new().0.as_bytes());
    let verifier = URL_SAFE_NO_PAD.encode(&raw);
    let challenge = pkce_challenge_for(&verifier);
    (verifier, challenge)
}

pub fn pkce_challenge_for(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(val) = u8::from_str_radix(&input[i + 1..i + 3], 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query_params(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(k), percent_decode(v))
        })
        .collect()
}

fn generate_oauth_state() -> String {
    let mut bytes = [0u8; 32];
    if SystemRandom::new().fill(&mut bytes).is_err() {
        let a = AgentId::new();
        let b = AgentId::new();
        bytes[..16].copy_from_slice(a.0.as_bytes());
        bytes[16..].copy_from_slice(b.0.as_bytes());
    }
    URL_SAFE_NO_PAD.encode(bytes)
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let diff = ab
        .iter()
        .zip(bb.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(diff) == 0
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn http_html_response(title: &str, body_msg: &str) -> String {
    let safe_title = html_escape(title);
    let safe_body = html_escape(body_msg);
    let html = format!(
        "<!doctype html><html><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><title>{safe_title}</title>\
         <style>body{{font-family:system-ui,sans-serif;background:#111318;color:#eef1f6;display:flex;align-items:center;justify-content:center;min-height:100dvh;margin:0;padding:16px;box-sizing:border-box}}\
         .card{{width:100%;max-width:420px;padding:28px;border-radius:16px;background:#191c24;border:1px solid rgba(255,255,255,0.12);text-align:center}}\
         h2{{margin:0 0 10px;font-size:18px}}p{{margin:0;color:#9aa3b2;font-size:14px;line-height:1.5}}</style></head>\
         <body><div class='card'><h2>{safe_title}</h2><p>{safe_body}</p></div></body></html>"
    );
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    )
}

fn build_oauth_authorize_url(
    cfg: &SupabaseConfig,
    provider: OAuthProvider,
    port: u16,
    challenge: &str,
    expected_state: &str,
) -> String {
    // Supabase GoTrue sobrescribe cualquier parámetro `state` de nivel superior en
    // `/auth/v1/authorize` con su propio UUID interno, pero preserva los query params
    // embebidos en `redirect_to` al redirigir de vuelta a `127.0.0.1:<puerto>/auth/callback`.
    let redirect_to = format!(
        "{}/auth/callback?state={}",
        crate::http_client::loopback_origin(port),
        percent_encode(expected_state)
    );
    format!(
        "{}/auth/v1/authorize?provider={}&redirect_to={}&code_challenge={}&code_challenge_method=s256",
        cfg.normalized_url(),
        provider.as_str(),
        percent_encode(&redirect_to),
        percent_encode(challenge),
    )
}

/// Inicia sesión OAuth (Google, GitHub, Discord o Apple) mediante PKCE en el navegador del sistema
/// y un callback efímero `http://127.0.0.1:<puerto>/auth/callback`.
pub fn oauth_sign_in_blocking(provider: OAuthProvider) -> Result<CloudSession, String> {
    let cfg = require_config()?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("No se pudo abrir callback local OAuth: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("No se pudo leer puerto local OAuth: {e}"))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Error configurando socket OAuth: {e}"))?;

    let (verifier, challenge) = generate_pkce_pair();
    let expected_state = generate_oauth_state();
    let auth_url = build_oauth_authorize_url(&cfg, provider, port, &challenge, &expected_state);
    crate::browser_open::open_url(&auth_url)
        .map_err(|e| format!("No se pudo abrir el navegador para {}: {e}", provider.label()))?;

    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req_text = String::from_utf8_lossy(&buf[..n]);
                let first_line = req_text.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if !target.starts_with("/auth/callback") {
                    let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(resp.as_bytes());
                    continue;
                }
                let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
                let params = parse_query_params(query);
                let get_param = |name: &str| {
                    params
                        .iter()
                        .find(|(k, _)| k == name)
                        .map(|(_, v)| v.clone())
                        .filter(|v| !v.is_empty())
                };

                let returned_state = get_param("state");
                if !returned_state
                    .as_deref()
                    .is_some_and(|s| constant_time_eq(s, &expected_state))
                {
                    let html = http_html_response(
                        "Error de seguridad OAuth",
                        "Parámetro de estado OAuth inválido o ausente. Intenta iniciar sesión de nuevo desde Cockpit.",
                    );
                    let _ = stream.write_all(html.as_bytes());
                    return Err(format!(
                        "OAuth {}: parámetro `state` inválido o ausente (posible CSRF).",
                        provider.label()
                    ));
                }

                if let Some(err) = get_param("error_description").or_else(|| get_param("error")) {
                    let html = http_html_response("Inicio de sesión cancelado", &err);
                    let _ = stream.write_all(html.as_bytes());
                    return Err(format!("OAuth {}: {err}", provider.label()));
                }

                if let Some(code) = get_param("code") {
                    let html = http_html_response(
                        "¡Sesión iniciada en Cockpit!",
                        "Ya puedes cerrar esta pestaña y volver a Cockpit.",
                    );
                    let _ = stream.write_all(html.as_bytes());
                    let val = auth_post_json(
                        &cfg,
                        "/auth/v1/token?grant_type=pkce",
                        &json!({ "auth_code": code, "code_verifier": verifier }),
                        None,
                    )?;
                    let session = parse_auth_session(&val, provider.as_str())?;
                    save_session(&session)?;
                    return Ok(session);
                }

                let html = http_html_response(
                    "Error en la respuesta OAuth",
                    "No se recibió un código de autorización PKCE válido.",
                );
                let _ = stream.write_all(html.as_bytes());
                return Err(format!(
                    "OAuth {}: respuesta inválida sin código de autorización PKCE.",
                    provider.label()
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(e) => return Err(format!("Error esperando callback OAuth: {e}")),
        }
    }
    Err("Tiempo de espera agotado (3 min) esperando confirmación en el navegador.".into())
}

/// Envía un código OTP / Magic Link por correo (ideal para Modo Simple sin contraseña).
pub fn send_email_otp(email: &str) -> Result<(), String> {
    let cfg = require_config()?;
    let email = email.trim().to_lowercase();
    if !email.contains('@') || email.len() < 5 {
        return Err("Introduce un correo electrónico válido.".into());
    }
    let _ = auth_post_json(
        &cfg,
        "/auth/v1/otp",
        &json!({ "email": email, "create_user": true }),
        None,
    )?;
    Ok(())
}

/// Verifica el código OTP recibido por correo y guarda la sesión.
pub fn verify_email_otp(email: &str, code: &str) -> Result<CloudSession, String> {
    let cfg = require_config()?;
    let email = email.trim().to_lowercase();
    let token: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if token.len() < 6 {
        return Err("Introduce el código de 6 dígitos enviado a tu correo.".into());
    }
    let val = auth_post_json(
        &cfg,
        "/auth/v1/verify",
        &json!({ "email": email, "token": token, "type": "email" }),
        None,
    )?;
    let session = parse_auth_session(&val, "email")?;
    save_session(&session)?;
    Ok(session)
}

/// Inicia sesión con correo y contraseña.
pub fn sign_in_password(email: &str, password: &str) -> Result<CloudSession, String> {
    let cfg = require_config()?;
    let email = email.trim().to_lowercase();
    if !email.contains('@') || password.len() < 6 {
        return Err("Introduce un correo válido y tu contraseña (mínimo 6 caracteres).".into());
    }
    let val = auth_post_json(
        &cfg,
        "/auth/v1/token?grant_type=password",
        &json!({ "email": email, "password": password }),
        None,
    )?;
    let session = parse_auth_session(&val, "email")?;
    save_session(&session)?;
    Ok(session)
}

/// Crea cuenta con correo y contraseña.
pub fn sign_up_password(email: &str, password: &str) -> Result<SignUpOutcome, String> {
    let cfg = require_config()?;
    let email = email.trim().to_lowercase();
    if !email.contains('@') {
        return Err("Introduce un correo electrónico válido.".into());
    }
    if password.len() < 8 {
        return Err("La contraseña debe tener al menos 8 caracteres.".into());
    }
    let val = auth_post_json(
        &cfg,
        "/auth/v1/signup",
        &json!({ "email": email, "password": password }),
        None,
    )?;
    if val
        .get("access_token")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty())
    {
        let session = parse_auth_session(&val, "email")?;
        save_session(&session)?;
        return Ok(SignUpOutcome::SignedIn(session));
    }
    Ok(SignUpOutcome::NeedsEmailConfirmation(email))
}

/// Detecta errores de sesión caducada o refresh token revocado/ya usado en Supabase Auth.
pub fn is_session_expired_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    low.contains("invalid refresh token")
        || low.contains("refresh token not found")
        || low.contains("already used")
        || low.contains("invalid_grant")
        || low.contains("jwt expired")
        || low.contains("session expired")
        || low.contains("sesión cockpit expiró")
        || low.contains("sesion cockpit expiro")
        || low.contains("error supabase http 401")
}

/// Refresca el JWT automáticamente si está próximo a caducar.
pub fn refresh_session_if_needed(session: &mut CloudSession) -> Result<bool, String> {
    let now = chrono::Utc::now().timestamp();
    if session.expires_at > now + 90 {
        return Ok(false);
    }
    if session.refresh_token.trim().is_empty() {
        return Err("Tu sesión Cockpit expiró. Vuelve a iniciar sesión.".into());
    }
    let cfg = require_config()?;
    let val = auth_post_json(
        &cfg,
        "/auth/v1/token?grant_type=refresh_token",
        &json!({ "refresh_token": session.refresh_token }),
        None,
    )?;
    let mut refreshed = parse_auth_session(&val, &session.provider)?;
    refreshed.devices = session.devices.clone();
    *session = refreshed;
    save_session(session)?;
    Ok(true)
}

fn current_platform_tag() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "desktop"
    }
}

/// Anuncia este equipo en `public.user_devices` (RLS dueño) y devuelve todos los equipos vinculados.
pub fn announce_and_sync_devices(
    lan_origin: Option<&str>,
    relay_origin: Option<&str>,
    auto_otp: Option<&str>,
    otp_ttl_secs: i64,
) -> Result<Vec<CloudDevice>, String> {
    let cfg = require_config()?;
    let mut session = load_session().ok_or_else(|| "Sin sesión Cockpit activa.".to_string())?;
    let _ = refresh_session_if_needed(&mut session)?;

    let id = crate::p2p_iroh::load_or_create_identity();
    let device_name = crate::remote_client::this_device_label();
    let now = chrono::Utc::now();
    let clean_otp = auto_otp
        .map(|s| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>())
        .filter(|s| s.len() == 8)
        .unwrap_or_default();
    let otp_expires_iso = if clean_otp.is_empty() {
        Value::Null
    } else {
        let exp = now + chrono::Duration::seconds(otp_ttl_secs.clamp(30, 300));
        Value::String(exp.to_rfc3339())
    };

    let row = json!({
        "user_id": session.user_id,
        "node_id": id.node_id,
        "device_name": device_name.chars().take(80).collect::<String>(),
        "platform": current_platform_tag(),
        "lan_origin": lan_origin.unwrap_or("").trim().chars().take(240).collect::<String>(),
        "relay_origin": relay_origin.unwrap_or("").trim().chars().take(240).collect::<String>(),
        "auto_otp": clean_otp,
        "otp_expires_at": otp_expires_iso,
        "last_seen_at": now.to_rfc3339(),
    });
    let upsert_url = format!("{}/rest/v1/user_devices?on_conflict=user_id,node_id", cfg.normalized_url());
    let bearer = format!("Bearer {}", session.access_token);
    let headers = [
        ("apikey", cfg.publishable_key.as_str()),
        ("Authorization", bearer.as_str()),
        ("Prefer", "resolution=merge-duplicates,return=minimal"),
    ];
    let payload = row.to_string();
    let req = HttpRequest {
        method: "POST",
        url: &upsert_url,
        headers: &headers,
        body: Some(payload.as_bytes()),
        content_type: Some("application/json"),
        timeout_secs: 12,
        connect_timeout_secs: 5,
        max_bytes: 32 * 1024,
        allow_http: allow_http_for(&upsert_url),
        proxy: None,
    };
    let resp = http_send(&req)?;
    if !(200..300).contains(&resp.status) {
        return Err(extract_supabase_error(&resp.text_lossy(), resp.status));
    }

    let devices = fetch_linked_devices_with(&cfg, &mut session)?;
    session.devices = devices.clone();
    let _ = save_session(&session);
    Ok(devices)
}

pub fn fetch_linked_devices() -> Result<Vec<CloudDevice>, String> {
    let cfg = require_config()?;
    let mut session = load_session().ok_or_else(|| "Sin sesión Cockpit activa.".to_string())?;
    let _ = refresh_session_if_needed(&mut session)?;
    let devices = fetch_linked_devices_with(&cfg, &mut session)?;
    session.devices = devices.clone();
    let _ = save_session(&session);
    Ok(devices)
}

fn fetch_linked_devices_with(
    cfg: &SupabaseConfig,
    session: &mut CloudSession,
) -> Result<Vec<CloudDevice>, String> {
    let url = format!(
        "{}/rest/v1/user_devices?select=node_id,device_name,platform,lan_origin,relay_origin,auto_otp,otp_expires_at,last_seen_at&order=last_seen_at.desc&limit=16",
        cfg.normalized_url()
    );
    let bearer = format!("Bearer {}", session.access_token);
    let headers = [
        ("apikey", cfg.publishable_key.as_str()),
        ("Authorization", bearer.as_str()),
    ];
    let req = HttpRequest {
        method: "GET",
        url: &url,
        headers: &headers,
        body: None,
        content_type: None,
        timeout_secs: 12,
        connect_timeout_secs: 5,
        max_bytes: 128 * 1024,
        allow_http: allow_http_for(&url),
        proxy: None,
    };
    let resp = http_send(&req)?;
    let text = resp.text_lossy();
    if !(200..300).contains(&resp.status) {
        return Err(extract_supabase_error(&text, resp.status));
    }
    let rows: Vec<Value> = serde_json::from_str(&text).unwrap_or_default();
    let now_secs = chrono::Utc::now().timestamp();
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let node_id = row.get("node_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if node_id.is_empty() {
            continue;
        }
        let last_seen_at = row
            .get("last_seen_at")
            .and_then(|v| v.as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.timestamp())
            .unwrap_or(0);
        let otp_expires_at = row
            .get("otp_expires_at")
            .and_then(|v| v.as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.timestamp())
            .unwrap_or(0);
        let raw_otp = row.get("auto_otp").and_then(|v| v.as_str()).unwrap_or("");
        let valid_otp = if otp_expires_at > now_secs { raw_otp } else { "" };
        out.push(CloudDevice {
            node_id,
            device_name: row.get("device_name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            platform: row.get("platform").and_then(|v| v.as_str()).unwrap_or("desktop").to_string(),
            lan_origin: row.get("lan_origin").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            relay_origin: row.get("relay_origin").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            auto_otp: valid_otp.to_string(),
            otp_expires_at: if valid_otp.is_empty() { 0 } else { otp_expires_at },
            last_seen_at,
            online: now_secs.saturating_sub(last_seen_at) <= 180,
        });
    }
    Ok(out)
}

/// Cierra sesión de forma segura revocando el token en Supabase y limpiando el archivo local.
pub fn sign_out() -> Result<(), String> {
    if let (Ok(cfg), Some(session)) = (require_config(), load_session()) {
        // Limpiar auto_otp de este equipo antes de revocar la sesión.
        let _ = announce_and_sync_devices(None, None, None, 0);
        let _ = auth_post_json(&cfg, "/auth/v1/logout", &json!({}), Some(&session.access_token));
    }
    clear_session_local();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_expired_or_revoked_supabase_session_errors() {
        assert!(is_session_expired_error("Invalid Refresh Token: Already Used"));
        assert!(is_session_expired_error("Refresh Token Not Found"));
        assert!(is_session_expired_error("invalid_grant"));
        assert!(is_session_expired_error("JWT expired"));
        assert!(is_session_expired_error("Tu sesión Cockpit expiró. Vuelve a iniciar sesión."));
        assert!(is_session_expired_error("Error Supabase HTTP 401"));
        assert!(!is_session_expired_error("Error de red: connection reset"));
    }

    #[test]
    fn local_http_requires_real_port_and_exact_authority() {
        assert!(allow_http_for("http://localhost:43210/callback"));
        assert!(allow_http_for("http://127.0.0.1:8080/api"));
        for url in ["http://localhost:", "http://127.0.0.1:65536", "http://localhost:1234@example.org/"] {
            assert!(!allow_http_for(url));
        }
    }

    #[test]
    fn validates_supabase_config_and_rejects_secret_keys() {
        let bad_secret = SupabaseConfig {
            url: "https://abc.supabase.co".into(),
            publishable_key: "sb_secret_12345678901234567890".into(),
        };
        assert!(validate_supabase_config(&bad_secret).is_err());

        let bad_scheme = SupabaseConfig {
            url: "http://evil.example.com".into(),
            publishable_key: "sb_publishable_12345678901234567890".into(),
        };
        assert!(validate_supabase_config(&bad_scheme).is_err());

        let good = SupabaseConfig {
            url: "https://abc.supabase.co/".into(),
            publishable_key: "sb_publishable_12345678901234567890".into(),
        };
        let cleaned = validate_supabase_config(&good).unwrap();
        assert_eq!(cleaned.url, "https://abc.supabase.co");
        assert!(cleaned.is_configured());
    }

    #[test]
    fn pkce_challenge_matches_rfc7636_and_roundtrips_persistence() {
        // RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge_for(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let (v, c) = generate_pkce_pair();
        assert!(v.len() >= 43);
        assert_eq!(pkce_challenge_for(&v), c);

        let dir = tempfile::tempdir().unwrap();
        let cfg = SupabaseConfig {
            url: "https://demo.supabase.co".into(),
            publishable_key: "sb_publishable_abcdefghijklmnop123456".into(),
        };
        save_supabase_config_in(dir.path(), &cfg).unwrap();
        let loaded = load_supabase_config_in(dir.path());
        assert_eq!(loaded.url, "https://demo.supabase.co");

        let sess = CloudSession {
            user_id: "uid-1".into(),
            email: "dev@example.com".into(),
            provider: "google".into(),
            access_token: "tok-abc".into(),
            refresh_token: "ref-xyz".into(),
            expires_at: 2_000_000_000,
            devices: vec![CloudDevice {
                node_id: "node-1234".into(),
                device_name: "Laptop Linux".into(),
                platform: "linux".into(),
                lan_origin: "http://192.168.1.20:47823".into(),
                relay_origin: "https://cockpit-relay.example.workers.dev/n/node-1234".into(),
                auto_otp: "12345678".into(),
                otp_expires_at: 2_000_000_000,
                last_seen_at: 1_999_999_990,
                online: true,
            }],
        };
        save_session_in(dir.path(), &sess).unwrap();
        let got = load_session_in(dir.path()).unwrap();
        assert_eq!(got.email, "dev@example.com");
        assert!(got.devices[0].has_live_auto_otp(1_999_999_900));
        assert_eq!(
            got.devices[0].preferred_origin(),
            Some("http://192.168.1.20:47823")
        );
    }

    #[test]
    fn oauth_html_response_escapes_xss_and_sets_security_headers() {
        let resp = http_html_response(
            "Error <script>alert(1)</script>",
            "Bad \"quote\" & 'single' <img src=x onerror=alert(1)>",
        );
        assert!(resp.contains("Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'"));
        assert!(resp.contains("X-Content-Type-Options: nosniff"));
        assert!(!resp.contains("<script>"));
        assert!(!resp.contains("<img "));
        assert!(resp.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(resp.contains("&quot;quote&quot; &amp; &#39;single&#39;"));
    }

    #[test]
    fn oauth_state_token_is_random_and_constant_time_verified() {
        let s1 = generate_oauth_state();
        let s2 = generate_oauth_state();
        assert!(s1.len() >= 40);
        assert_ne!(s1, s2);
        assert!(constant_time_eq(&s1, &s1));
        assert!(!constant_time_eq(&s1, &s2));
        assert!(!constant_time_eq(&s1, ""));
    }

    #[test]
    fn oauth_authorize_url_embeds_state_inside_redirect_to_for_supabase() {
        let cfg = SupabaseConfig {
            url: DEFAULT_SUPABASE_URL.into(),
            publishable_key: DEFAULT_SUPABASE_KEY.into(),
        };
        assert!(cfg.is_configured());
        assert!(cfg.is_default_server());
        let url = build_oauth_authorize_url(
            &cfg,
            OAuthProvider::Google,
            54321,
            "challenge_abc",
            "state_xyz",
        );
        assert!(url.contains("provider=google"));
        assert!(url.contains("code_challenge_method=s256"));
        assert!(url.contains("redirect_to=http%3A%2F%2F127.0.0.1%3A54321%2Fauth%2Fcallback%3Fstate%3Dstate_xyz"));
        assert!(!url.contains("&state="));

        // Simula el redirect final que Supabase GoTrue devuelve al navegador:
        let callback_query = "code=pkce-code-123&state=state_xyz";
        let params = parse_query_params(callback_query);
        assert!(params.iter().any(|(k, v)| k == "code" && v == "pkce-code-123"));
        assert!(params.iter().any(|(k, v)| k == "state" && v == "state_xyz"));
    }
}
