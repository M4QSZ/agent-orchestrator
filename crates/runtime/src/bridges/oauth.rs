//! Autenticación OAuth 2.1 + PKCE + Dynamic Client Registration (RFC 9728 / 8414 / 7591 / 7636)
//! para puentes MCP remotos Streamable HTTP (`canva`, `figma`, `slack`, `supabase`, `notion`, `linear`).
//!
//! Funciona igual en macOS, Windows y Linux con cero dependencias externas:
//! - Descubre endpoints OAuth del servidor MCP remoto.
//! - Abre el navegador predeterminado del usuario para aprobar el acceso en su sesión real.
//! - Guarda el token de acceso + `refresh_token` en `<app_data_dir>/bridge_oauth_tokens.json` (`0600`).
//! - Renueva automáticamente el token antes de expirar e inyecta `Authorization: Bearer <token>` en
//!   todos los motores (Antigravity `agy`, Codex, Claude Code y OpenCode).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine as _;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

use crate::cloud_session::generate_pkce_pair;
use crate::skills::app_data_dir;

use super::types::{Bridge, Input, State};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BridgeOAuthToken {
    pub mcp_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    pub token_endpoint: String,
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_epoch: Option<i64>,
}

type TokenStore = BTreeMap<String, BridgeOAuthToken>;

fn tokens_path() -> PathBuf {
    app_data_dir().join("bridge_oauth_tokens.json")
}

/// Devuelve la URL MCP remota OAuth para un puente del catálogo si admite OAuth 2.1.
pub fn oauth_bridge_url(bridge: &Bridge) -> Option<&'static str> {
    if bridge.id == "firecrawl" {
        // The public v2 endpoint is intentionally keyless.
        return None;
    }
    if bridge.id == "supabase" {
        return Some("https://mcp.supabase.com/mcp");
    }
    if (bridge.command.starts_with("https://") || bridge.command.starts_with("http://"))
        && matches!(bridge.input, Input::None)
    {
        return Some(bridge.command);
    }
    None
}

/// Indica si el puente usa OAuth 2.1 remoto en su configuración actual (p. ej. Canva siempre;
/// Supabase cuando no tiene PAT manual).
pub fn is_oauth_remote_bridge(bridge: &Bridge, state: &State) -> bool {
    if bridge.id == "supabase" {
        return state
            .get("supabase")
            .map(|s| s.value.trim().is_empty())
            .unwrap_or(true);
    }
    oauth_bridge_url(bridge).is_some()
}

fn load_store_from(path: &Path) -> TokenStore {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return TokenStore::new();
    };
    serde_json::from_str::<TokenStore>(&raw).unwrap_or_default()
}

fn save_store_to(path: &Path, store: &TokenStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("No se pudo crear carpeta OAuth: {e}"))?;
    }
    let body = serde_json::to_string_pretty(store)
        .map_err(|e| format!("Error serializando tokens OAuth: {e}"))?;
    std::fs::write(path, body).map_err(|e| format!("No se pudo guardar token OAuth: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Indica si el puente remoto ya cuenta con credenciales OAuth guardadas.
pub fn has_oauth_token(bridge_id: &str) -> bool {
    #[cfg(test)]
    {
        let _ = bridge_id;
        return false;
    }
    #[cfg(not(test))]
    {
        let store = load_store_from(&tokens_path());
        store
            .get(bridge_id)
            .is_some_and(|t| !t.access_token.trim().is_empty()
                && t.expires_at_epoch.is_none_or(|expiration| expiration > chrono::Utc::now().timestamp()))
    }
}

/// Elimina las credenciales OAuth guardadas para un puente.
pub fn remove_oauth_token(bridge_id: &str) -> Result<(), String> {
    let path = tokens_path();
    let mut store = load_store_from(&path);
    if store.remove(bridge_id).is_some() {
        save_store_to(&path, &store)?;
    }
    Ok(())
}

/// Devuelve un `access_token` Bearer vigente para `bridge_id`, renovándolo automáticamente si
/// está próximo a expirar y tiene `refresh_token`.
pub fn valid_bearer_token(bridge_id: &str) -> Option<String> {
    #[cfg(test)]
    {
        let _ = bridge_id;
        return None;
    }
    #[cfg(not(test))]
    {
        let path = tokens_path();
        let mut store = load_store_from(&path);
        let entry = store.get(bridge_id)?.clone();
        if entry.access_token.trim().is_empty() {
            return None;
        }
        let now = chrono::Utc::now().timestamp();
        let needs_refresh = entry
            .expires_at_epoch
            .is_some_and(|exp| now.saturating_add(120) >= exp);
        if !needs_refresh {
            return Some(entry.access_token);
        }
        if let Some(ref refresh) = entry.refresh_token
            && let Ok(updated) = refresh_access_token(&entry, refresh)
        {
            let fresh = updated.access_token.clone();
            store.insert(bridge_id.to_string(), updated);
            let _ = save_store_to(&path, &store);
            return Some(fresh);
        }
        // Si falló el refresh pero aún no expira del todo, úsalo mientras tanto.
        if entry.expires_at_epoch.is_none_or(|exp| now < exp) {
            Some(entry.access_token)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
struct DiscoveredOAuth {
    resource: String,
    authorization_endpoint: String,
    token_endpoint: String,
    registration_endpoint: String,
    scopes: Vec<String>,
}

fn split_origin_and_path(url: &str) -> Result<(String, String), String> {
    let trimmed = url.trim();
    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| format!("URL MCP inválida: `{trimmed}`"))?;
    let (authority, path) = match rest.find('/') {
        Some(ix) => (&rest[..ix], &rest[ix..]),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err(format!("URL MCP sin host: `{trimmed}`"));
    }
    let clean_path = path.split(['?', '#']).next().unwrap_or("");
    Ok((format!("{scheme}://{authority}"), clean_path.to_string()))
}

fn http_agent(timeout_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(timeout_secs))
        .timeout_read(Duration::from_secs(timeout_secs))
        .timeout_write(Duration::from_secs(timeout_secs))
        .build()
}

fn fetch_json_opt(agent: &ureq::Agent, url: &str) -> Option<serde_json::Value> {
    let resp = agent
        .get(url)
        .set("Accept", "application/json")
        .call()
        .ok()?;
    let body = resp.into_string().ok()?;
    serde_json::from_str(&body).ok()
}

fn discover_oauth_metadata(mcp_url: &str) -> Result<DiscoveredOAuth, String> {
    let (origin, path) = split_origin_and_path(mcp_url)?;
    let agent = http_agent(12);

    let mut prm_candidates = Vec::new();
    if !path.is_empty() && path != "/" {
        prm_candidates.push(format!("{origin}/.well-known/oauth-protected-resource{path}"));
    }
    prm_candidates.push(format!("{origin}/.well-known/oauth-protected-resource"));

    let mut resource = mcp_url.trim().to_string();
    let mut auth_server = origin.clone();
    let mut scopes: Vec<String> = Vec::new();

    for prm_url in prm_candidates {
        if let Some(val) = fetch_json_opt(&agent, &prm_url) {
            if let Some(r) = val.get("resource").and_then(|v| v.as_str())
                && !r.trim().is_empty()
            {
                resource = r.trim().to_string();
            }
            if let Some(a) = val
                .get("authorization_servers")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_str())
                && !a.trim().is_empty()
            {
                auth_server = a.trim().trim_end_matches('/').to_string();
            }
            if let Some(arr) = val.get("scopes_supported").and_then(|v| v.as_array()) {
                scopes = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
            }
            break;
        }
    }

    let as_candidates = [
        format!("{auth_server}/.well-known/oauth-authorization-server"),
        format!("{auth_server}/.well-known/openid-configuration"),
    ];
    let meta = as_candidates
        .iter()
        .find_map(|u| fetch_json_opt(&agent, u))
        .ok_or_else(|| {
            format!("No se pudo leer la configuración OAuth del servidor `{auth_server}`.")
        })?;

    let authorization_endpoint = meta
        .get("authorization_endpoint")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "El servidor OAuth no expone `authorization_endpoint`.".to_string())?
        .to_string();
    let token_endpoint = meta
        .get("token_endpoint")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "El servidor OAuth no expone `token_endpoint`.".to_string())?
        .to_string();
    let registration_endpoint = meta
        .get("registration_endpoint")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "Este servidor MCP requiere registro OAuth dinámico (`registration_endpoint` ausente)."
                .to_string()
        })?
        .to_string();

    Ok(DiscoveredOAuth {
        resource,
        authorization_endpoint,
        token_endpoint,
        registration_endpoint,
        scopes,
    })
}

fn register_dynamic_client(
    agent: &ureq::Agent,
    registration_endpoint: &str,
    redirect_uri: &str,
) -> Result<(String, Option<String>), String> {
    let payload = serde_json::json!({
        "client_name": "Cockpit",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let resp = agent
        .post(registration_endpoint)
        .set("Content-Type", "application/json")
        .set("Accept", "application/json")
        .send_string(&payload.to_string())
        .map_err(|e| format!("Error registrando cliente OAuth dinámico: {e}"))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("Error leyendo respuesta de registro OAuth: {e}"))?;
    let val: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| format!("Respuesta JSON inválida en registro OAuth: {e}"))?;
    let client_id = val
        .get("client_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "El servidor OAuth no devolvió `client_id`.".to_string())?
        .to_string();
    let client_secret = val
        .get("client_secret")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    Ok((client_id, client_secret))
}

fn generate_state_nonce() -> String {
    let mut bytes = [0u8; 24];
    let _ = SystemRandom::new().fill(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                let hi = b >> 4;
                let lo = b & 0x0f;
                out.push(if hi < 10 { (b'0' + hi) as char } else { (b'A' + hi - 10) as char });
                out.push(if lo < 10 { (b'0' + lo) as char } else { (b'A' + lo - 10) as char });
            }
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |c: u8| -> Option<u8> {
                match c {
                    b'0'..=b'9' => Some(c - b'0'),
                    b'a'..=b'f' => Some(c - b'a' + 10),
                    b'A'..=b'F' => Some(c - b'A' + 10),
                    _ => None,
                }
            };
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query_params(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((k, v)) => (percent_decode(k), percent_decode(v)),
            None => (percent_decode(pair), String::new()),
        })
        .collect()
}

fn encode_form(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn html_page(title: &str, body: &str) -> String {
    let doc = format!(
        "<!doctype html><html><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><title>{title}</title>\
         <style>body{{font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;\
         background:#111216;color:#f4f4f6;display:flex;align-items:center;justify-content:center;\
         min-height:100dvh;margin:0;padding:16px;box-sizing:border-box;}}main{{width:100%;max-width:440px;padding:28px 32px;border-radius:16px;\
         background:#1b1d24;border:1px solid rgba(255,255,255,0.12);text-align:center;}}h1{{font-size:18px;margin:0 0 10px;}}\
         p{{font-size:13.5px;color:#b2b6c4;line-height:1.5;margin:0;}}</style></head>\
         <body><main><h1>{title}</h1><p>{body}</p></main></body></html>"
    );
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        doc.len(),
        doc
    )
}

fn parse_token_response(
    val: &serde_json::Value,
    mcp_url: &str,
    resource: Option<String>,
    token_endpoint: &str,
    client_id: &str,
    client_secret: Option<String>,
    fallback_refresh: Option<String>,
) -> Result<BridgeOAuthToken, String> {
    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "El servidor OAuth no devolvió `access_token`.".to_string())?
        .to_string();
    let refresh_token = val
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or(fallback_refresh);
    let expires_at_epoch = val
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .filter(|&secs| secs > 0)
        .map(|secs| chrono::Utc::now().timestamp().saturating_add(secs));

    Ok(BridgeOAuthToken {
        mcp_url: mcp_url.to_string(),
        resource,
        token_endpoint: token_endpoint.to_string(),
        client_id: client_id.to_string(),
        client_secret,
        access_token,
        refresh_token,
        expires_at_epoch,
    })
}

#[cfg(not(test))]
fn refresh_access_token(
    current: &BridgeOAuthToken,
    refresh_token: &str,
) -> Result<BridgeOAuthToken, String> {
    let agent = http_agent(8);
    let mut fields: Vec<(&str, &str)> = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", &current.client_id),
    ];
    if let Some(ref secret) = current.client_secret {
        fields.push(("client_secret", secret));
    }
    if let Some(ref res) = current.resource {
        fields.push(("resource", res));
    }
    let body = encode_form(&fields);
    let resp = agent
        .post(&current.token_endpoint)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .set("Accept", "application/json")
        .send_string(&body)
        .map_err(|e| format!("Error renovando token OAuth: {e}"))?;
    let raw = resp
        .into_string()
        .map_err(|e| format!("Error leyendo respuesta refresh OAuth: {e}"))?;
    let val: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Respuesta JSON inválida en refresh OAuth: {e}"))?;
    parse_token_response(
        &val,
        &current.mcp_url,
        current.resource.clone(),
        &current.token_endpoint,
        &current.client_id,
        current.client_secret.clone(),
        Some(refresh_token.to_string()),
    )
}

// PostHog advertises its entire permissions catalog, including write access.
// Request only the read scopes needed for dashboard and error investigation.
fn login_scopes(bridge_id: &str, offered: &[String]) -> String {
    if bridge_id != "posthog" {
        return offered.join(" ");
    }
    const READ: [&str; 8] = [
        "organization:read", "project:read", "dashboard:read", "insight:read",
        "error_tracking:read", "logs:read", "query:read", "metrics:read",
    ];
    offered.iter().map(String::as_str)
        .filter(|s| READ.contains(s)).collect::<Vec<_>>().join(" ")
}

/// Inspect public OAuth metadata or start the same local, interactive login as
/// the desktop. Accept catalog IDs only. Never accept a URL or a secret in argv.
pub fn cli_bridge_auth(id: &str, login: bool) -> Result<String, String> {
    let bridge = super::catalog::CATALOG.iter().find(|b| b.id == id)
        .ok_or_else(|| "Unknown MCP catalog ID".to_string())?;
    let url = oauth_bridge_url(bridge)
        .ok_or_else(|| format!("{id} does not require an OAuth login"))?;
    if login {
        if std::env::var_os("COCKPIT_REMOTE_RUN").is_some()
            || std::env::var("COCKPIT_DELEGATE_DEPTH").is_ok_and(|s| s != "0")
            || std::env::var("COCKPIT_PERMISSION_PROFILE").is_ok_and(|s|
                matches!(s.as_str(), "read_only" | "readonly" | "safe" | "plan"))
        {
            return Err("Start OAuth from the local desktop or a local CLI.".into());
        }
        return oauth_login_bridge_blocking(id, url);
    }
    let auth = discover_oauth_metadata(url)?;
    let scopes = login_scopes(id, &auth.scopes);
    if id == "posthog" && scopes.is_empty() {
        return Err("No supported read scopes announced by PostHog".into());
    }
    Ok(serde_json::json!({
        "bridge": id,
        "oauth_metadata": true,
        "configured": has_oauth_token(id),
        "requested_scope_count": scopes.split_whitespace().count()
    }).to_string())
}

/// Ejecuta el flujo completo OAuth 2.1 + PKCE en el navegador predeterminado del usuario para un
/// puente MCP remoto (`canva`, `figma`, `slack`, `supabase`, `notion`, `linear`), guarda el token
/// persistente y resincroniza todos los motores (Antigravity, Codex, Claude Code y OpenCode).
pub fn oauth_login_bridge_blocking(bridge_id: &str, mcp_url: &str) -> Result<String, String> {
    let discovered = discover_oauth_metadata(mcp_url)?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("No se pudo abrir puerto local OAuth: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("No se pudo leer puerto local OAuth: {e}"))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Error configurando socket OAuth: {e}"))?;
    let redirect_uri = format!("{}/callback", crate::http_client::loopback_origin(port));

    let agent = http_agent(15);
    let (client_id, client_secret) =
        register_dynamic_client(&agent, &discovered.registration_endpoint, &redirect_uri)?;

    let (verifier, challenge) = generate_pkce_pair();
    let expected_state = generate_state_nonce();

    let mut auth_params: Vec<(&str, String)> = vec![
        ("response_type", "code".into()),
        ("client_id", client_id.clone()),
        ("redirect_uri", redirect_uri.clone()),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256".into()),
        ("state", expected_state.clone()),
        ("resource", discovered.resource.clone()),
    ];
    let scopes = login_scopes(bridge_id, &discovered.scopes);
    if scopes.is_empty() && bridge_id == "posthog" {
        return Err("PostHog no anunció los permisos de lectura necesarios.".into());
    }
    if !scopes.is_empty() {
        auth_params.push(("scope", scopes));
    }
    let query = auth_params
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let sep = if discovered.authorization_endpoint.contains('?') {
        "&"
    } else {
        "?"
    };
    let authorize_url = format!("{}{sep}{query}", discovered.authorization_endpoint);

    crate::browser_open::open_url(&authorize_url)
        .map_err(|e| format!("No se pudo abrir el navegador para autorizar `{bridge_id}`: {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(180);
    let code = loop {
        if Instant::now() >= deadline {
            return Err(format!(
                "Tiempo agotado esperando la autorización OAuth de `{bridge_id}` en el navegador."
            ));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req_text = String::from_utf8_lossy(&buf[..n]);
                let first_line = req_text.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if target.split('?').next() != Some("/callback") {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                }
                let q = target.split_once('?').map(|(_, q)| q).unwrap_or("");
                let params = parse_query_params(q);
                let get_param = |name: &str| {
                    params
                        .iter()
                        .find(|(k, _)| k == name)
                        .map(|(_, v)| v.clone())
                        .filter(|v| !v.is_empty())
                };
                if let Some(err) = get_param("error_description").or_else(|| get_param("error")) {
                    let resp = html_page(
                        "Autorización cancelada",
                        "El proveedor no concedió acceso. Puedes cerrar esta pestaña.",
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    return Err(format!("OAuth `{bridge_id}` rechazado: {err}"));
                }
                let returned_state = get_param("state").unwrap_or_default();
                if !constant_time_eq(&returned_state, &expected_state) {
                    let resp = html_page(
                        "Error de seguridad OAuth",
                        "Estado OAuth inválido o caducado. Intenta conectar de nuevo desde Cockpit.",
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    return Err(format!("OAuth `{bridge_id}`: `state` inválido."));
                }
                let Some(auth_code) = get_param("code") else {
                    let resp = html_page(
                        "Falta código OAuth",
                        "El proveedor no devolvió código de autorización. Vuelve a intentarlo desde Cockpit.",
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    return Err(format!("OAuth `{bridge_id}`: código de autorización ausente."));
                };
                let resp = html_page(
                    "Autorización recibida",
                    "Vuelve a Cockpit para comprobar si terminó la conexión.",
                );
                let _ = stream.write_all(resp.as_bytes());
                break auth_code;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(e) => {
                return Err(format!("Error escuchando callback OAuth: {e}"));
            }
        }
    };

    let mut form_fields: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &redirect_uri),
        ("client_id", &client_id),
        ("code_verifier", &verifier),
        ("resource", &discovered.resource),
    ];
    if let Some(ref secret) = client_secret {
        form_fields.push(("client_secret", secret));
    }
    let body = encode_form(&form_fields);
    let resp = agent
        .post(&discovered.token_endpoint)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .set("Accept", "application/json")
        .send_string(&body)
        .map_err(|e| format!("Error intercambiando código OAuth de `{bridge_id}`: {e}"))?;
    let raw = resp
        .into_string()
        .map_err(|e| format!("Error leyendo token OAuth de `{bridge_id}`: {e}"))?;
    let val: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Respuesta JSON inválida en token OAuth de `{bridge_id}`: {e}"))?;
    let token = parse_token_response(
        &val,
        mcp_url,
        Some(discovered.resource),
        &discovered.token_endpoint,
        &client_id,
        client_secret,
        None,
    )?;

    let path = tokens_path();
    let mut store = load_store_from(&path);
    store.insert(bridge_id.to_string(), token);
    save_store_to(&path, &store)?;

    // Activar el puente si aún no lo estaba y resincronizar todos los motores (AGY, Codex, Claude, OpenCode).
    let mut state = super::storage::load_state();
    state
        .entry(bridge_id.to_string())
        .or_default()
        .enabled = true;
    let pc = crate::app_settings::load_snapshot().pc_control;
    super::storage::save_state_with_pc(&state, pc)?;

    Ok(format!(
        "✓ `{bridge_id}` conectado por OAuth en Cockpit."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_origin_and_path_for_mcp_discovery() {
        let (o, p) = split_origin_and_path("https://mcp.canva.com/mcp").unwrap();
        assert_eq!(o, "https://mcp.canva.com");
        assert_eq!(p, "/mcp");

        let (o2, p2) = split_origin_and_path("https://mcp.figma.com/mcp?foo=1").unwrap();
        assert_eq!(o2, "https://mcp.figma.com");
        assert_eq!(p2, "/mcp");
    }

    #[test]
    fn parses_token_response_and_roundtrips_store() {
        let val = serde_json::json!({
            "access_token": "eyJ_demo_access",
            "refresh_token": "rt_demo_refresh",
            "expires_in": 3600
        });
        let tok = parse_token_response(
            &val,
            "https://mcp.canva.com/mcp",
            Some("https://mcp.canva.com/mcp".into()),
            "https://mcp.canva.com/token",
            "client_123",
            None,
            None,
        )
        .unwrap();
        assert_eq!(tok.access_token, "eyJ_demo_access");
        assert_eq!(tok.refresh_token.as_deref(), Some("rt_demo_refresh"));
        assert!(tok.expires_at_epoch.is_some());

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bridge_oauth_tokens.json");
        let mut store = TokenStore::new();
        store.insert("canva".into(), tok.clone());
        save_store_to(&path, &store).unwrap();
        let loaded = load_store_from(&path);
        assert_eq!(loaded.get("canva"), Some(&tok));
    }

    #[test]
    fn auth_cli_never_accepts_urls_or_keyless_logins() {
        for login in [false, true] {
            for id in ["", "https://example.invalid/mcp", "firecrawl", "playwright"] {
                assert!(cli_bridge_auth(id, login).is_err());
            }
        }
    }

    #[test]
    fn research_bridges_use_the_expected_endpoint_and_authentication() {
        for (id, url) in [
            ("firecrawl", "https://mcp.firecrawl.dev/v2/mcp"),
            ("perplexity", "https://api.perplexity.ai/mcp"),
            ("posthog", "https://mcp.posthog.com/mcp"),
            ("composio", "https://connect.composio.dev/mcp"),
        ] {
            let catalog = super::super::catalog::CATALOG;
            let mut entries = catalog.iter().filter(|bridge| bridge.id == id);
            let bridge = entries.next().unwrap();
            assert!(entries.next().is_none());
            assert_eq!(bridge.command, url);
            assert_eq!(oauth_bridge_url(bridge), (id != "firecrawl").then_some(url));
            assert!(bridge.args.is_empty());
        }
        let offered = ["project:read", "project:write", "logs:read", "billing:read"].map(String::from);
        assert_eq!(login_scopes("posthog", &offered), "project:read logs:read");
        assert_eq!(login_scopes("posthog", &[]), "");
        assert_eq!(login_scopes("canva", &offered), offered.join(" "));
    }

    #[test]
    fn recognizes_oauth_remote_bridges() {
        let empty = State::new();
        let canva = super::super::catalog::CATALOG
            .iter()
            .find(|b| b.id == "canva")
            .unwrap();
        assert!(is_oauth_remote_bridge(canva, &empty));
        assert_eq!(oauth_bridge_url(canva), Some("https://mcp.canva.com/mcp"));

        let supa = super::super::catalog::CATALOG
            .iter()
            .find(|b| b.id == "supabase")
            .unwrap();
        assert!(is_oauth_remote_bridge(supa, &empty));

        let mut with_pat = State::new();
        with_pat.insert(
            "supabase".into(),
            super::super::types::BridgeState {
                enabled: true,
                value: "sbp_12345".into(),
            },
        );
        assert!(!is_oauth_remote_bridge(supa, &with_pat));
    }
}
