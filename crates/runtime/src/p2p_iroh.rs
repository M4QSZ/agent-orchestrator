//! Zero-config P2P identity & optional embedded `iroh` QUIC relay transport (no external VPN needed).
//!
//! - Always provides a persistent node ID (`p2p_identity.json`) + LAN discovery metadata (`0` extra deps).
//! - When compiled with `--features p2p-iroh`, binds an embedded `iroh::Endpoint` (`ALPN = cockpit/p2p/1`)
//!   that proxies encrypted QUIC streams straight into the local Cockpit HTTP server (`127.0.0.1:47823`),
//!   allowing 4G/5G connections through NAT/CGNAT with zero third-party apps.

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

pub const ALPN: &[u8] = b"cockpit/p2p/1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct P2pIdentity {
    pub node_id: String,
    pub secret_hex: String,
    pub created_at: i64,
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
        let legacy_leaked = format!("ckpt-{}", &id.secret_hex[..24]);
        if id.node_id == legacy_leaked {
            id.node_id = derive_node_id(&id.secret_hex);
            if let Ok(upgraded) = serde_json::to_vec_pretty(&id) {
                let _ = atomic_write_bytes(&path, &upgraded);
            }
        }
        return id;
    }
    let raw = crate::mesh_crypto::random_bytes::<32>();
    let secret_hex: String = raw.iter().map(|byte| format!("{byte:02x}")).collect();
    let node_id = derive_node_id(&secret_hex);
    let id = P2pIdentity {
        node_id,
        secret_hex,
        created_at: chrono::Utc::now().timestamp(),
    };
    if let Ok(bytes) = serde_json::to_vec_pretty(&id) {
        let _ = atomic_write_bytes(&path, &bytes);
    }
    id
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
/// Streams received on `ALPN` are forwarded directly to `127.0.0.1:<local_port>`.
#[cfg(feature = "p2p-iroh")]
pub fn start_embedded_relay(local_port: u16) {
    let _ = std::thread::Builder::new()
        .name("cockpit-iroh-p2p".into())
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async move {
                let Ok(ep) = iroh::Endpoint::builder()
                    .alpns(vec![ALPN.to_vec()])
                    .bind()
                    .await
                else {
                    return;
                };
                while let Some(incoming) = ep.accept().await {
                    tokio::spawn(async move {
                        let Ok(conn) = incoming.await else { return };
                        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
                            tokio::spawn(async move {
                                let Ok(mut local) =
                                    tokio::net::TcpStream::connect(("127.0.0.1", local_port)).await
                                else {
                                    return;
                                };
                                let (mut lr, mut lw) = local.split();
                                let _ = tokio::join!(
                                    tokio::io::copy(&mut recv, &mut lw),
                                    tokio::io::copy(&mut lr, &mut send)
                                );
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
    }
}
