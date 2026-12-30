//! Seguridad del servidor remoto: validación de IP, anti-CSRF, HMAC Bearer, OTP y respuestas HTTP.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::{Method, Response, StatusCode};
use orchestrator_core::AgentId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

use super::types::{Device, State};

pub(super) type Signer = Hmac<Sha256>;

/// Comparación en tiempo constante para OTP y secretos compartidos.
pub(super) fn ct_eq(a: &str, b: &str) -> bool {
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

/// Permite solo loopback, LAN privada RFC1918, espacio compartido RFC 6598 (`100.64.0.0/10`)
/// e IPv6 ULA/link-local. Bloquea IPs públicas incluso si un router reenvía `:47823`.
pub fn is_allowed_remote_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || (a == 100 && (64..=127).contains(&b))
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Comprueba si una IP NO es pública (loopback, RFC1918, link-local/metadata, CGNAT, ULA, etc.).
pub(super) fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || a == 0
                || (a == 100 && (64..=127).contains(&b))
                || (a == 192 && b == 0 && c == 0)
                || (a == 198 && (b == 18 || b == 19))
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_non_public_ip(IpAddr::V4(mapped));
            }
            let s0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s0 & 0xfe00) == 0xfc00
                || (s0 & 0xffc0) == 0xfe80
        }
    }
}

/// Valida estrictamente el header `Host` contra la lista local permitida para bloquear DNS rebinding:
/// solo `localhost`, `127.0.0.1` (loopback), `[::1]` o IPv4 privada RFC1918 con `:puerto` opcional.
pub(super) fn is_allowed_local_host(raw_host: &str) -> bool {
    let h = raw_host.trim();
    if h.is_empty()
        || h.len() > 128
        || h.bytes().any(|b| {
            b <= 0x20 || b == 0x7f || matches!(b, b'@' | b'/' | b'\\' | b'?' | b'#')
        })
    {
        return false;
    }
    if let Some(rest) = h.strip_prefix('[') {
        let Some((ip_part, tail)) = rest.split_once(']') else {
            return false;
        };
        if !tail.is_empty() {
            let Some(port_str) = tail.strip_prefix(':') else {
                return false;
            };
            if port_str.parse::<u16>().ok().filter(|&p| p > 0).is_none() {
                return false;
            }
        }
        return ip_part
            .parse::<Ipv6Addr>()
            .ok()
            .is_some_and(|v6| v6.is_loopback());
    }
    let (host_only, port_opt) = match h.split_once(':') {
        Some((host_part, port_part)) => (host_part, Some(port_part)),
        None => (h, None),
    };
    if let Some(port_str) = port_opt
        && port_str.parse::<u16>().ok().filter(|&p| p > 0).is_none()
    {
        return false;
    }
    if host_only.eq_ignore_ascii_case("localhost") {
        return true;
    }
    host_only
        .parse::<Ipv4Addr>()
        .ok()
        .is_some_and(|v4| v4.is_loopback() || v4.is_private())
}

/// Token secreto por proceso para acceso MCP HTTP local en loopback (sin túnel).
/// Se lee de `COCKPIT_MCP_TOKEN` o se genera CSPRNG y guarda en `remote_mcp_token` (`0600`).
pub fn local_mcp_token() -> &'static str {
    static TOKEN: OnceLock<String> = OnceLock::new();
    TOKEN.get_or_init(|| {
        if let Ok(env_tok) = std::env::var("COCKPIT_MCP_TOKEN") {
            let trimmed = env_tok.trim();
            if trimmed.len() >= 24 && !trimmed.chars().any(char::is_whitespace) {
                return trimmed.to_string();
            }
        }
        let raw = crate::mesh_crypto::random_bytes::<32>();
        let tok = URL_SAFE_NO_PAD.encode(raw);
        let path = app_data_dir().join("remote_mcp_token");
        if atomic_write_bytes(&path, tok.as_bytes()).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
        }
        tok
    })
}

/// Sanea el header `X-Cockpit-Client-Hash` reenviado por el relay para rate-limit por cliente remoto.
pub(super) fn sanitize_client_hash(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.len() < 8
        || s.len() > 64
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(s.to_string())
}

/// Calcula la clave de rate-limit para `/v1/pair` y `/v1/peer-link/exchange`.
/// Cuando la petición llega por túnel (`X-Cockpit-Tunneled`), usa una IPv6 sintética RFC 3849
/// derivada del hash del cliente remoto para no bloquear `127.0.0.1` a otros usuarios 4G.
pub(super) fn rate_limit_key(
    peer_ip: IpAddr,
    is_tunneled: bool,
    client_hash: Option<&str>,
) -> IpAddr {
    if !is_tunneled {
        return peer_ip;
    }
    let mut h = Sha256::new();
    h.update(b"cockpit-tunneled-client-v1:");
    match client_hash {
        Some(ch) if !ch.is_empty() => h.update(ch.as_bytes()),
        _ => return IpAddr::V6(Ipv6Addr::new(0x2001, 0x0db8, 0, 0, 0, 0, 0xffff, 0xffff)),
    }
    let digest = h.finalize();
    let mut octets = [0u8; 16];
    // Prefijo 2001:db8::/32 (documentación RFC 3849): jamás colisiona con IPs reales permitidas.
    octets[0] = 0x20;
    octets[1] = 0x01;
    octets[2] = 0x0d;
    octets[3] = 0xb8;
    octets[4..16].copy_from_slice(&digest[..12]);
    IpAddr::V6(Ipv6Addr::from(octets))
}

/// Guardia anti-CSRF y anti-DNS-rebinding estricta: valida `Host` contra la lista local,
/// y exige mismo origen (o `GET /`) para peticiones de navegador.
pub(super) fn is_allowed_browser_origin(
    method: &Method,
    path: &str,
    host: Option<&str>,
    origin: Option<&str>,
    sec_fetch_site: Option<&str>,
) -> bool {
    if let Some(h) = host
        && !is_allowed_local_host(h)
    {
        return false;
    }
    if let Some(sfs) = sec_fetch_site {
        let low = sfs.trim().to_ascii_lowercase();
        let ok = low == "same-origin" || (low == "none" && *method == Method::GET && path == "/");
        if !ok {
            return false;
        }
    }
    if let Some(orig) = origin {
        let Some(host) = host.map(str::trim).filter(|h| is_allowed_local_host(h)) else {
            return false;
        };
        let expected_http = format!("http://{host}");
        let expected_https = format!("https://{host}");
        if !orig.eq_ignore_ascii_case(&expected_http) && !orig.eq_ignore_ascii_case(&expected_https) {
            return false;
        }
    }
    true
}

/// Redacta secretos dentro de un árbol JSON antes de publicarlo a clientes remotos.
pub(super) fn redact_json_secrets(val: &mut Value) {
    match val {
        Value::String(s) => {
            if s.starts_with("data:image/") {
                return;
            }
            let clean = crate::diagnostics::redact_secrets(s);
            if clean != *s {
                *s = clean;
            }
        }
        Value::Array(arr) => {
            for item in arr {
                redact_json_secrets(item);
            }
        }
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                if matches!(
                    k.as_str(),
                    "avatar_data_url"
                        | "assistant_stride"
                        | "assistant_head"
                        | "assistant_gaze"
                        | "assistant_icon"
                ) {
                    continue;
                }
                redact_json_secrets(v);
            }
        }
        _ => {}
    }
}

pub(super) fn mac(secret: &[u8], token: &str) -> Signer {
    let mut mac = Signer::new_from_slice(secret).expect("HMAC accepts all key lengths");
    mac.update(token.as_bytes());
    mac
}

pub(super) fn device<'a>(state: &'a State, token: Option<&str>) -> Option<&'a Device> {
    let token = token.filter(|token| token.len() == 43)?;
    state.devices.iter().find(|device| {
        device.expires_at > chrono::Utc::now().timestamp()
            && URL_SAFE_NO_PAD
                .decode(&device.signature)
                .ok()
                .is_some_and(|signature| mac(&state.secret, token).verify_slice(&signature).is_ok())
    })
}

/// Normaliza un código OTP de 8 dígitos eliminando espacios y guiones.
pub fn normalize_otp(raw: &str) -> Option<String> {
    let digits: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    (digits.len() == 8 && digits.chars().all(|c| c.is_ascii_digit())).then_some(digits)
}

/// Formatea un OTP de 8 dígitos como `XXXX XXXX` para facilitar la lectura visual.
pub fn format_otp(otp: &str) -> String {
    match normalize_otp(otp) {
        Some(d) => format!("{} {}", &d[..4], &d[4..]),
        None => otp.to_string(),
    }
}

/// Construye el URI canónico `cockpit://pair?v=1&url=...&otp=...` compartido en el QR.
pub fn pairing_uri(origin: &str, otp: &str) -> String {
    let digits = normalize_otp(otp).unwrap_or_else(|| otp.trim().to_string());
    let mut encoded_url = String::with_capacity(origin.len() + 16);
    for b in origin.trim().bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            encoded_url.push(b as char);
        } else {
            encoded_url.push_str(&format!("%{b:02X}"));
        }
    }
    format!("cockpit://pair?v=1&url={encoded_url}&otp={digits}")
}

pub(super) fn percent_decode_simple(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
                && let Ok(v) = u8::from_str_radix(hex, 16)
            {
                out.push(v);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn audit(device: Option<AgentId>, action: &str, id: Option<AgentId>) {
    use std::io::Write as _;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(app_data_dir().join("remote_audit.jsonl"))
    {
        let _ = writeln!(
            file,
            "{}",
            json!({"ts":chrono::Utc::now(),"device":device,"action":action,"id":id})
        );
    }
}

pub(super) fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub(super) fn etag_matches(if_none_match: Option<&str>, etag: &str, rev: u64) -> bool {
    let Some(header) = if_none_match else {
        return false;
    };
    let bare = format!("rev-{rev}");
    header.split(',').any(|part| {
        let p = part.trim().trim_start_matches("W/");
        p == etag || p.trim_matches('"') == bare || p == "*"
    })
}

pub(super) fn accepts_gzip(headers: &hyper::HeaderMap) -> bool {
    headers
        .get(hyper::header::ACCEPT_ENCODING)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|v| {
            v.split(',').any(|enc| {
                enc.split(';')
                    .next()
                    .is_some_and(|e| e.trim().eq_ignore_ascii_case("gzip"))
            })
        })
}

pub(super) fn maybe_gzip_bytes(raw: Bytes, accept_gzip: bool) -> (Bytes, bool) {
    if !accept_gzip || raw.len() <= 1024 {
        return (raw, false);
    }
    use std::io::Write as _;
    let mut encoder = flate2::write::GzEncoder::new(
        Vec::with_capacity(raw.len() / 2),
        flate2::Compression::fast(),
    );
    if encoder.write_all(&raw).is_ok()
        && let Ok(compressed) = encoder.finish()
        && compressed.len() < raw.len()
    {
        return (Bytes::from(compressed), true);
    }
    (raw, false)
}

pub(super) async fn maybe_gzip_response(
    resp: Response<Full<Bytes>>,
    accept_gzip: bool,
) -> Response<Full<Bytes>> {
    if !accept_gzip
        || resp.status() != StatusCode::OK
        || resp.headers().contains_key(hyper::header::CONTENT_ENCODING)
    {
        return resp;
    }
    let (mut parts, body) = resp.into_parts();
    let raw = body.collect().await.map(|c| c.to_bytes()).unwrap_or_default();
    let (final_bytes, compressed) = maybe_gzip_bytes(raw, true);
    if compressed {
        parts.headers.insert(
            hyper::header::CONTENT_ENCODING,
            hyper::header::HeaderValue::from_static("gzip"),
        );
        parts.headers.insert(
            hyper::header::VARY,
            hyper::header::HeaderValue::from_static("Accept-Encoding"),
        );
        parts.headers.remove(hyper::header::CONTENT_LENGTH);
    }
    Response::from_parts(parts, Full::new(final_bytes))
}

pub(super) fn reply(status: StatusCode, data: Value) -> Response<Full<Bytes>> {
    response(status, Bytes::from(data.to_string()))
}

pub(super) fn response(status: StatusCode, bytes: Bytes) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json; charset=utf-8")
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .header("x-frame-options", "DENY")
        .header("referrer-policy", "no-referrer")
        .body(Full::new(bytes))
        .expect("static headers")
}
