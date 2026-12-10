//! Persistencia de equipos emparejados (`remote_peers.json`) y validación de orígenes y OTP.

use std::net::Ipv4Addr;

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

use super::types::Peer;

const PEERS_FILE: &str = "remote_peers.json";

/// Carga la lista de equipos emparejados desde `app_data_dir()/remote_peers.json`.
pub fn load_peers() -> Vec<Peer> {
    std::fs::read(app_data_dir().join(PEERS_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Guarda atómicamente la lista de equipos emparejados.
pub fn save_peers(peers: &[Peer]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(peers).map_err(|e| e.to_string())?;
    atomic_write_bytes(&app_data_dir().join(PEERS_FILE), &bytes)
}

/// Inserta o actualiza un equipo deduplicando por dirección primaria (`origin`).
pub fn upsert_peer(peer: Peer) -> Result<(), String> {
    let mut peers = load_peers();
    peers.retain(|p| !p.origin.eq_ignore_ascii_case(&peer.origin));
    peers.push(peer);
    save_peers(&peers)
}

fn is_rfc1918_ipv4(host: &str) -> bool {
    let Ok(ip) = host.parse::<Ipv4Addr>() else {
        return false;
    };
    let [a, b, _, _] = ip.octets();
    a == 10 || (a == 192 && b == 168) || (a == 172 && (16..=31).contains(&b))
}

fn is_forbidden_remote_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    ip.is_loopback()
        || ip.is_link_local()
        || ip.is_private()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || a == 0
        || (a == 169 && b == 254)
        || (a == 100 && (64..=127).contains(&b))
}

/// Valida y normaliza orígenes LAN privados (`http://<rfc1918>[:puerto]`) o remotos HTTPS:
/// - `https://<relay>[:puerto][/n/<node_id>]` (Cloudflare Worker / relay HTTPS propio)
/// Parsea con `hyper::Uri`, rechaza userinfo `@`, IPs de metadata (`169.254.0.0/16`) y loopback.
pub fn normalize_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f)
        || trimmed.contains('@')
        || trimmed.contains('\\')
        || trimmed.contains('?')
        || trimmed.contains('#')
    {
        return None;
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    let uri = candidate.parse::<hyper::Uri>().ok()?;
    let scheme = uri.scheme_str()?;
    let auth = uri.authority()?;
    if auth.as_str().contains('@') {
        return None;
    }
    let host = auth.host().to_ascii_lowercase();
    if host.is_empty() || host.len() > 253 || host.starts_with('[') || host.contains(':') {
        return None;
    }
    match scheme {
        "https" => {
            let port_opt = match auth.port_u16() {
                Some(0) => return None,
                Some(443) | None => None,
                Some(p) => Some(p),
            };
            if host == "localhost"
                || host.ends_with(".localhost")
                || host.ends_with(".local")
                || host.ends_with(".internal")
            {
                return None;
            }
            if let Ok(v4) = host.parse::<Ipv4Addr>()
                && is_forbidden_remote_ipv4(v4)
            {
                return None;
            }
            let valid_host = host.contains('.')
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
                && !host.starts_with('.')
                && !host.ends_with('.')
                && !host.contains("..");
            if !valid_host {
                return None;
            }
            let path = uri.path();
            let clean_path = if path.is_empty() || path == "/" {
                String::new()
            } else {
                let node = path.strip_prefix("/n/")?;
                let ok_node = !node.is_empty()
                    && node.len() <= 64
                    && !node.contains('/')
                    && node
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                if !ok_node {
                    return None;
                }
                format!("/n/{node}")
            };
            let port_str = port_opt.map(|p| format!(":{p}")).unwrap_or_default();
            Some(format!("https://{host}{port_str}{clean_path}"))
        }
        "http" => {
            let path = uri.path();
            if !path.is_empty() && path != "/" {
                return None;
            }
            let port = match auth.port_u16() {
                Some(0) => return None,
                Some(p) => p,
                None => crate::remote_server::PORT,
            };
            is_rfc1918_ipv4(&host).then(|| format!("http://{host}:{port}"))
        }
        _ => None,
    }
}

/// Valida un código OTP de 8 dígitos ignorando espacios y guiones.
pub fn normalize_otp(raw: &str) -> Option<String> {
    let digits = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>();
    (digits.len() == 8 && digits.chars().all(|c| c.is_ascii_digit())).then_some(digits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_origin_blocks_metadata_loopback_and_userinfo() {
        for bad in [
            "https://169.254.169.254",
            "https://169.254.169.254/n/abc12345",
            "http://169.254.169.254:47823",
            "https://127.0.0.1",
            "http://127.0.0.1:47823",
            "https://localhost",
            "https://user:pass@relay.example.dev",
            "http://192.168.1.5@10.0.0.1:47823",
        ] {
            assert!(normalize_origin(bad).is_none(), "should reject {bad}");
        }
    }
}
