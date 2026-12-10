//! Zero-config P2P identity & optional embedded `iroh` QUIC relay transport (no external VPN needed).
//!
//! - Always provides a persistent node ID (`p2p_identity.json`) + LAN discovery metadata (`0` extra deps).
//! - When compiled with `--features p2p-iroh`, binds an embedded `iroh::Endpoint` (`ALPN = cockpit/p2p/1`)
//!   that proxies encrypted QUIC streams straight into the local Cockpit HTTP server (`127.0.0.1:47823`),
//!   allowing 4G/5G connections through NAT/CGNAT with zero third-party apps.

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

pub const ALPN: &[u8] = b"cockpit/p2p/1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct P2pIdentity {
    pub node_id: String,
    pub secret_hex: String,
    pub created_at: i64,
    /// Clave secreta persistente de 32 bytes (64 hex) para `iroh::SecretKey`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iroh_secret_hex: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct P2pStatus {
    pub node_id: String,
    pub iroh_compiled: bool,
    pub lan_url: Option<String>,
    pub ticket: String,
}

fn identity_path() -> PathBuf {
    app_data_dir().join("p2p_identity.json")
}

fn allowed_peers_path() -> PathBuf {
    app_data_dir().join("p2p_allowed_peers.json")
}

fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic_write_bytes(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn decode_hex_32(raw: &str) -> Option<[u8; 32]> {
    let s = raw.trim();
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Derives a public `node_id` via domain-separated SHA-256 so the secret is NEVER leaked in `node_id`.
pub fn derive_node_id(secret_hex: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"cockpit-mesh-node-id-v1:");
    h.update(secret_hex.as_bytes());
    let digest = h.finalize();
    let hex: String = digest.iter().take(12).map(|b| format!("{b:02x}")).collect();
    format!("ckpt-{hex}")
}

/// Derives a relay-specific authentication secret via HMAC-SHA256 so the relay never learns `secret_hex`.
pub fn relay_auth_secret(id: &P2pIdentity) -> String {
    type HmacSha256 = Hmac<Sha256>;
    let mut mac = HmacSha256::new_from_slice(id.secret_hex.as_bytes()).expect("hmac key");
    mac.update(b"cockpit-mesh-relay-auth-v1:");
    mac.update(id.node_id.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Loads or creates a persistent 32-byte CSPRNG node identity for this Cockpit installation.
/// Automatically upgrades legacy identities whose `node_id` leaked a prefix of `secret_hex`.
pub fn load_or_create_identity() -> P2pIdentity {
    let path = identity_path();
    if let Ok(bytes) = std::fs::read(&path)
        && let Ok(mut id) = serde_json::from_slice::<P2pIdentity>(&bytes)
        && !id.node_id.is_empty()
        && id.secret_hex.len() == 64
    {
        let mut dirty = false;
        let legacy_leaked = format!("ckpt-{}", &id.secret_hex[..24]);
        if id.node_id == legacy_leaked {
            id.node_id = derive_node_id(&id.secret_hex);
            dirty = true;
        }
        if id
            .iroh_secret_hex
            .as_deref()
            .and_then(decode_hex_32)
            .is_none()
        {
            id.iroh_secret_hex = Some(encode_hex(&crate::mesh_crypto::random_bytes::<32>()));
            dirty = true;
        }
        if dirty
            && let Ok(upgraded) = serde_json::to_vec_pretty(&id)
        {
            let _ = write_private_file(&path, &upgraded);
        } else {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
        }
        return id;
    }
    let raw = crate::mesh_crypto::random_bytes::<32>();
    let secret_hex = encode_hex(&raw);
    let iroh_secret_hex = encode_hex(&crate::mesh_crypto::random_bytes::<32>());
    let node_id = derive_node_id(&secret_hex);
    let id = P2pIdentity {
        node_id,
        secret_hex,
        created_at: chrono::Utc::now().timestamp(),
        iroh_secret_hex: Some(iroh_secret_hex),
    };
    if let Ok(bytes) = serde_json::to_vec_pretty(&id) {
        let _ = write_private_file(&path, &bytes);
    }
    id
}

/// Loads or creates the persistent 32-byte `iroh::SecretKey` material from `p2p_identity.json`.
pub fn load_or_create_iroh_secret_bytes() -> [u8; 32] {
    let id = load_or_create_identity();
    if let Some(bytes) = id.iroh_secret_hex.as_deref().and_then(decode_hex_32) {
        return bytes;
    }
    crate::mesh_crypto::random_bytes::<32>()
}

/// Persists an authorized remote iroh peer node ID in `p2p_allowed_peers.json` (`0600`).
pub fn allow_iroh_peer(node_id: &str) -> Result<(), String> {
    let trimmed = node_id.trim();
    if trimmed.is_empty() || trimmed.len() > 128 || trimmed.chars().any(char::is_whitespace) {
        return Err("ID de nodo P2P inválido.".into());
    }
    let path = allowed_peers_path();
    let mut allowed: Vec<String> = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if !allowed.iter().any(|x| x == trimmed) {
        allowed.push(trimmed.to_string());
    }
    let bytes = serde_json::to_vec_pretty(&allowed).map_err(|e| e.to_string())?;
    write_private_file(&path, &bytes)
}

/// Verifies whether a remote iroh node ID is explicitly authorized via paired peers or allowlist.
/// Fails closed (`false`) when no allowlist entry or paired peer matches.
pub fn is_allowed_iroh_peer(remote_id: &str) -> bool {
    let trimmed = remote_id.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Ok(env_allow) = std::env::var("COCKPIT_P2P_ALLOWED_NODES")
        && env_allow
            .split(',')
            .map(str::trim)
            .any(|allowed| !allowed.is_empty() && allowed == trimmed)
    {
        return true;
    }
    if let Ok(bytes) = std::fs::read(allowed_peers_path())
        && let Ok(allowed) = serde_json::from_slice::<Vec<String>>(&bytes)
        && allowed.iter().any(|x| x.trim() == trimmed)
    {
        return true;
    }
    let now = chrono::Utc::now().timestamp();
    crate::remote_client::load_peers().into_iter().any(|p| {
        (p.expires_at == 0 || p.expires_at > now)
            && (p.id == trimmed
                || p.relay_origin
                    .as_deref()
                    .is_some_and(|r| r.ends_with(&format!("/n/{trimmed}"))))
    })
}

/// Returns current P2P status and a shareable zero-config ticket combining node ID + LAN endpoint.
pub fn status() -> P2pStatus {
    let id = load_or_create_identity();
    let lan_url = crate::remote_server::local_lan_origin();
    let ticket = match &lan_url {
        Some(url) => format!("cockpit://p2p/{}?lan={url}", id.node_id),
        None => format!("cockpit://p2p/{}", id.node_id),
    };
    P2pStatus {
        node_id: id.node_id,
        iroh_compiled: cfg!(feature = "p2p-iroh"),
        lan_url,
        ticket,
    }
}

/// Starts the embedded `iroh` QUIC bridge when built with `--features p2p-iroh`.
/// Authenticates remote node IDs against paired peers / allowlist and enforces concurrency + idle timeouts.
#[cfg(feature = "p2p-iroh")]
pub fn start_embedded_relay(local_port: u16) {
    let _ = std::thread::Builder::new()
        .name("cockpit-iroh-p2p".into())
        .spawn(move || {
            use std::sync::Arc;
            use std::time::Duration;

            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async move {
                let secret_bytes = load_or_create_iroh_secret_bytes();
                let secret_key = iroh::SecretKey::from_bytes(&secret_bytes);
                let Ok(ep) = iroh::Endpoint::builder()
                    .secret_key(secret_key)
                    .alpns(vec![ALPN.to_vec()])
                    .bind()
                    .await
                else {
                    return;
                };
                let conn_sem = Arc::new(tokio::sync::Semaphore::new(16));
                let stream_sem = Arc::new(tokio::sync::Semaphore::new(32));
                while let Some(incoming) = ep.accept().await {
                    let Ok(conn_permit) = conn_sem.clone().try_acquire_owned() else {
                        continue;
                    };
                    let stream_sem = Arc::clone(&stream_sem);
                    tokio::spawn(async move {
                        let _conn_permit = conn_permit;
                        let Ok(Ok(conn)) =
                            tokio::time::timeout(Duration::from_secs(10), incoming).await
                        else {
                            return;
                        };
                        let remote_id = conn.remote_id().to_string();
                        if !is_allowed_iroh_peer(&remote_id) {
                            conn.close(1u32.into(), b"unauthorized");
                            return;
                        }
                        loop {
                            let accepted = tokio::time::timeout(
                                Duration::from_secs(60),
                                conn.accept_bi(),
                            )
                            .await;
                            let Ok(Ok((mut send, mut recv))) = accepted else {
                                break;
                            };
                            let Ok(stream_permit) = stream_sem.clone().try_acquire_owned() else {
                                let _ = send.finish();
                                continue;
                            };
                            tokio::spawn(async move {
                                let _stream_permit = stream_permit;
                                let Ok(Ok(mut local)) = tokio::time::timeout(
                                    Duration::from_secs(5),
                                    tokio::net::TcpStream::connect(("127.0.0.1", local_port)),
                                )
                                .await
                                else {
                                    let _ = send.finish();
                                    return;
                                };
                                let (mut lr, mut lw) = local.split();
                                let _ = tokio::time::timeout(Duration::from_secs(30), async {
                                    let _ = tokio::join!(
                                        tokio::io::copy(&mut recv, &mut lw),
                                        tokio::io::copy(&mut lr, &mut send)
                                    );
                                })
                                .await;
                                let _ = send.finish();
                            });
                        }
                    });
                }
            });
        });
}

#[cfg(not(feature = "p2p-iroh"))]
pub fn start_embedded_relay(_local_port: u16) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_and_ticket_are_deterministic_and_non_empty() {
        let id = load_or_create_identity();
        let s1 = status();
        let s2 = status();
        assert_eq!(s1.node_id, s2.node_id);
        assert!(s1.node_id.starts_with("ckpt-"));
        assert!(s1.ticket.starts_with("cockpit://p2p/ckpt-"));
        // Hardened: node_id must NEVER leak a prefix of secret_hex, and relay auth is derived.
        assert_ne!(id.node_id, format!("ckpt-{}", &id.secret_hex[..24]));
        let relay_sec = relay_auth_secret(&id);
        assert_eq!(relay_sec.len(), 64);
        assert_ne!(relay_sec, id.secret_hex);
        // Persistent iroh secret key material is deterministic across reads.
        let k1 = load_or_create_iroh_secret_bytes();
        let k2 = load_or_create_iroh_secret_bytes();
        assert_eq!(k1, k2);
        // Unknown remote peers must be denied by default (fail-closed).
        assert!(!is_allowed_iroh_peer("unpaired-attacker-node-id-0000"));
    }
}
