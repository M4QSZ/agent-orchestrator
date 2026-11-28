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

/// Valida y normaliza orígenes LAN privados (`http://<rfc1918>[:puerto]`) o remotos HTTPS:
/// - `https://<relay>[:puerto][/n/<node_id>]` (Cloudflare Worker / relay HTTPS propio)
pub fn normalize_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("https://") {
        if rest.contains('@') || rest.contains('?') || rest.contains('#') || rest.contains('\\') {
            return None;
        }
        let (authority, path_part) = match rest.split_once('/') {
            Some((a, p)) => (a, Some(p)),
            None => (rest, None),
        };
        let authority_low = authority.to_ascii_lowercase();
        let (host, port_opt) = match authority_low.split_once(':') {
            Some((h, p)) => {
                let port: u16 = p.parse().ok()?;
                if port == 0 {
                    return None;
                }
                (h, (port != 443).then_some(port))
            }
            None => (authority_low.as_str(), None),
        };
        let valid_host = !host.is_empty()
            && host.len() <= 253
            && host.contains('.')
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
            && !host.starts_with('.')
            && !host.ends_with('.')
            && !host.contains("..");
        if !valid_host {
            return None;
        }
        let clean_path = match path_part {
            None | Some("") => String::new(),
            Some(p) => {
                let node = p.strip_prefix("n/")?;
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
            }
        };
        let port_str = port_opt.map(|p| format!(":{p}")).unwrap_or_default();
        return Some(format!("https://{host}{port_str}{clean_path}"));
    }
    let rest = trimmed.strip_prefix("http://").unwrap_or(trimmed);
    if rest.contains('/') || rest.contains('?') || rest.contains('#') || rest.contains('@') {
        return None;
    }
    let (host, port) = match rest.split_once(':') {
        Some((h, p)) => {
            let port: u16 = p.parse().ok()?;
            if port == 0 {
                return None;
            }
            (h, port)
        }
        None => (rest, crate::remote_server::PORT),
    };
    is_rfc1918_ipv4(host).then(|| format!("http://{host}:{port}"))
}

/// Valida un código OTP de 8 dígitos ignorando espacios y guiones.
pub fn normalize_otp(raw: &str) -> Option<String> {
    let digits = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>();
    (digits.len() == 8 && digits.chars().all(|c| c.is_ascii_digit())).then_some(digits)
}
