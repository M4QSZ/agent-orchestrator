//! Seguridad del servidor remoto: validación de IP, anti-CSRF, HMAC Bearer, OTP y respuestas HTTP.

use std::net::IpAddr;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::{Method, Response, StatusCode};
use orchestrator_core::AgentId;
use serde_json::{Value, json};
use sha2::Sha256;

use crate::skills::app_data_dir;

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

/// Guardia anti-CSRF estricta: clientes nativos pasan; navegadores solo en mismo origen o `GET /`.
pub(super) fn is_allowed_browser_origin(
    method: &Method,
    path: &str,
    host: Option<&str>,
    origin: Option<&str>,
    sec_fetch_site: Option<&str>,
) -> bool {
    if let Some(sfs) = sec_fetch_site {
        let low = sfs.trim().to_ascii_lowercase();
        let ok = low == "same-origin" || (low == "none" && *method == Method::GET && path == "/");
        if !ok {
            return false;
        }
    }
    if let Some(orig) = origin {
        let Some(host) = host.map(str::trim).filter(|h| !h.is_empty()) else {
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
                if k == "avatar_data_url" {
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
