//! Cockpit Mesh E2EE v1 — Zero-Knowledge End-to-End Encryption (`AES-256-GCM`).
//!
//! Encrypts every request and response between Android / Desktop peers and the host Cockpit PC
//! inside an opaque JSON envelope (`POST /v1/mesh`) so intermediate relays (Cloudflare Worker,
//! public Wi-Fi, or third-party networks) are 100% blind to paths, tokens, prompts, files, and replies.
//!
//! Wire format (100% compatible with Android `javax.crypto.Cipher("AES/GCM/NoPadding")`):
//! - Key: 32 bytes (256-bit random per paired device, base64url no-pad)
//! - Nonce: 12 bytes (96-bit CSPRNG per message, base64url no-pad)
//! - Ciphertext: AES-256-GCM output with 16-byte authentication tag appended, base64url no-pad
//! - Request AAD:  `cockpit-mesh-v1:req:<node_id>:<device_id>:<ts>:<nonce>`
//! - Response AAD: `cockpit-mesh-v1:res:<node_id>:<device_id>:<ts>:<req_nonce>`

use std::collections::HashMap;

use aes_gcm::aead::rand_core::RngCore as _;
use aes_gcm::aead::{Aead, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const MESH_VERSION: u8 = 1;
pub const MAX_CLOCK_SKEW_SECS: i64 = 90;
pub const NONCE_TTL_SECS: i64 = 180;
const MAX_REPLAY_ENTRIES: usize = 4096;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshRequestEnvelope {
    pub v: u8,
    pub dev: String,
    pub ts: i64,
    pub nonce: String,
    pub ct: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshInnerRequest {
    pub method: String,
    pub path: String,
    pub token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshResponseEnvelope {
    pub v: u8,
    pub ts: i64,
    pub nonce: String,
    pub ct: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshInnerResponse {
    pub status: u16,
    pub content_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_b64: Option<String>,
}

/// Decodes a strict canonical 12-byte base64url (no-pad, 16-char) nonce.
/// Rejects whitespace, padding, non-base64url chars, and non-canonical trailing bits.
pub fn decode_canonical_nonce(nonce_b64: &str) -> Result<[u8; 12], &'static str> {
    if nonce_b64.len() != 16
        || !nonce_b64
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("nonce inválido");
    }
    let decoded = URL_SAFE_NO_PAD
        .decode(nonce_b64)
        .map_err(|_| "nonce base64 inválido")?;
    let arr: [u8; 12] = decoded
        .try_into()
        .map_err(|_| "nonce debe medir 12 bytes")?;
    if URL_SAFE_NO_PAD.encode(arr) != nonce_b64 {
        return Err("nonce no canónico");
    }
    Ok(arr)
}

/// Rolling anti-replay cache preventing re-submission of captured encrypted envelopes.
#[derive(Debug, Default)]
pub struct ReplayCache {
    seen: HashMap<(String, [u8; 12]), i64>,
}

impl ReplayCache {
    /// Non-mutating check (used before AEAD decryption so unauthenticated traffic cannot pollute cache).
    pub fn peek(&self, device_id: &str, nonce: &str, ts: i64, now: i64) -> Result<(), &'static str> {
        if (now - ts).abs() > MAX_CLOCK_SKEW_SECS {
            return Err("timestamp fuera de ventana");
        }
        let nonce_bytes = decode_canonical_nonce(nonce)?;
        if let Some(&exp) = self.seen.get(&(device_id.to_string(), nonce_bytes))
            && exp > now
        {
            return Err("replay detectado");
        }
        Ok(())
    }

    /// Checks timestamp freshness (`±90s`) and atomically records `(device_id, nonce_bytes)` after AEAD auth.
    pub fn check_and_record(&mut self, device_id: &str, nonce: &str, ts: i64, now: i64) -> Result<(), &'static str> {
        self.peek(device_id, nonce, ts, now)?;
        let nonce_bytes = decode_canonical_nonce(nonce)?;
        if self.seen.len() >= MAX_REPLAY_ENTRIES {
            self.seen.retain(|_, exp| *exp > now);
            if self.seen.len() >= MAX_REPLAY_ENTRIES {
                // Emergency prune oldest half if flooded.
                let mut oldest: Vec<((String, [u8; 12]), i64)> =
                    self.seen.iter().map(|(k, v)| (k.clone(), *v)).collect();
                oldest.sort_by_key(|(_, exp)| *exp);
                for (k, _) in oldest.into_iter().take(MAX_REPLAY_ENTRIES / 2) {
                    self.seen.remove(&k);
                }
            }
        }
        self.seen.insert((device_id.to_string(), nonce_bytes), now + NONCE_TTL_SECS);
        Ok(())
    }
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    OsRng.fill_bytes(&mut buf);
    buf
}

pub fn generate_nonce() -> ([u8; 12], String) {
    let raw = random_bytes::<12>();
    let encoded = URL_SAFE_NO_PAD.encode(raw);
    (raw, encoded)
}

pub fn generate_mesh_key() -> ([u8; 32], String) {
    let raw = random_bytes::<32>();
    let encoded = URL_SAFE_NO_PAD.encode(raw);
    (raw, encoded)
}

pub fn decode_mesh_key(b64: &str) -> Result<[u8; 32], String> {
    let bytes = URL_SAFE_NO_PAD
        .decode(b64.trim())
        .map_err(|e| format!("mesh_key base64 inválido: {e}"))?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "mesh_key debe ser exactamente 32 bytes".to_string())?;
    Ok(arr)
}

pub fn req_aad(node_id: &str, device_id: &str, ts: i64, nonce: &str) -> String {
    format!("cockpit-mesh-v1:req:{node_id}:{device_id}:{ts}:{nonce}")
}

/// AAD de solicitud de las apps Android/iOS publicadas, que no incluyen el nonce.
/// Aceptarlo no debilita nada: AES-GCM ya autentica el nonce al usarlo como IV.
pub fn req_aad_mobile_legacy(node_id: &str, device_id: &str, ts: i64) -> String {
    format!("cockpit-mesh-v1:req:{node_id}:{device_id}:{ts}")
}

pub fn res_aad(node_id: &str, device_id: &str, ts: i64, req_nonce: &str) -> String {
    format!("cockpit-mesh-v1:res:{node_id}:{device_id}:{ts}:{req_nonce}")
}

pub fn seal_bytes_with_nonce(
    key: &[u8; 32],
    aad: &[u8],
    nonce_bytes: &[u8; 12],
    plaintext: &[u8],
) -> Result<(String, String), String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| format!("cipher init: {e}"))?;
    let nonce = Nonce::from_slice(nonce_bytes);
    let ct = cipher
        .encrypt(nonce, Payload { msg: plaintext, aad })
        .map_err(|_| "cifrado AES-256-GCM falló".to_string())?;
    Ok((URL_SAFE_NO_PAD.encode(nonce_bytes), URL_SAFE_NO_PAD.encode(ct)))
}

pub fn seal_bytes(key: &[u8; 32], aad: &[u8], plaintext: &[u8]) -> Result<(String, String), String> {
    let nonce_bytes = random_bytes::<12>();
    seal_bytes_with_nonce(key, aad, &nonce_bytes, plaintext)
}

pub fn open_bytes(key: &[u8; 32], aad: &[u8], nonce_b64: &str, ct_b64: &str) -> Result<Vec<u8>, String> {
    let nonce_arr = decode_canonical_nonce(nonce_b64).map_err(str::to_string)?;
    if ct_b64.is_empty() || ct_b64.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err("ciphertext base64 inválido".to_string());
    }
    let ct = URL_SAFE_NO_PAD
        .decode(ct_b64)
        .map_err(|_| "ciphertext base64 inválido".to_string())?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| format!("cipher init: {e}"))?;
    let nonce = Nonce::from_slice(&nonce_arr);
    cipher
        .decrypt(nonce, Payload { msg: &ct, aad })
        .map_err(|_| "autenticación E2EE falló".to_string())
}

pub fn seal_json_with_nonce<T: Serialize>(
    key: &[u8; 32],
    aad: &[u8],
    nonce_bytes: &[u8; 12],
    value: &T,
) -> Result<(String, String), String> {
    let bytes = serde_json::to_vec(value).map_err(|e| format!("serialize: {e}"))?;
    seal_bytes_with_nonce(key, aad, nonce_bytes, &bytes)
}

pub fn seal_json<T: Serialize>(key: &[u8; 32], aad: &[u8], value: &T) -> Result<(String, String), String> {
    let bytes = serde_json::to_vec(value).map_err(|e| format!("serialize: {e}"))?;
    seal_bytes(key, aad, &bytes)
}

pub fn open_json<T: DeserializeOwned>(
    key: &[u8; 32],
    aad: &[u8],
    nonce_b64: &str,
    ct_b64: &str,
) -> Result<T, String> {
    let pt = open_bytes(key, aad, nonce_b64, ct_b64)?;
    serde_json::from_slice(&pt).map_err(|e| format!("deserialize: {e}"))
}

fn derive_storage_key(host_secret: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"cockpit-mesh-storage-key-v1:");
    h.update(host_secret);
    h.finalize().into()
}

/// Encrypts a device's 32-byte E2EE mesh key before writing it to `remote_devices.json`.
pub fn wrap_key_at_rest(host_secret: &[u8], device_id: &str, mesh_key: &[u8; 32]) -> Result<String, String> {
    let sk = derive_storage_key(host_secret);
    let aad = format!("cockpit-mesh-at-rest-v1:{device_id}");
    let (nonce_b64, ct_b64) = seal_bytes(&sk, aad.as_bytes(), mesh_key)?;
    Ok(format!("v1:{nonce_b64}:{ct_b64}"))
}

/// Decrypts a stored `mesh_key_enc` from `remote_devices.json` using the host's local secret.
pub fn unwrap_key_at_rest(host_secret: &[u8], device_id: &str, wrapped: &str) -> Result<[u8; 32], String> {
    let mut parts = wrapped.split(':');
    let ver = parts.next().unwrap_or("");
    let nonce_b64 = parts.next().unwrap_or("");
    let ct_b64 = parts.next().unwrap_or("");
    if ver != "v1" || nonce_b64.is_empty() || ct_b64.is_empty() {
        return Err("formato mesh_key_enc inválido".into());
    }
    let sk = derive_storage_key(host_secret);
    let aad = format!("cockpit-mesh-at-rest-v1:{device_id}");
    let raw = open_bytes(&sk, aad.as_bytes(), nonce_b64, ct_b64)?;
    raw.try_into()
        .map_err(|_| "longitud de mesh_key recuperada inválida".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trips_e2ee_request_and_response_and_rejects_tamper() {
        let (key, b64) = generate_mesh_key();
        assert_eq!(decode_mesh_key(&b64).unwrap(), key);

        let node_id = "ckpt-deadbeef1234567890abcdef";
        let dev_id = "dev-01";
        let ts = 1_795_567_000;
        let (nonce_raw, nonce_b64) = generate_nonce();
        let aad = req_aad(node_id, dev_id, ts, &nonce_b64);
        let req = MeshInnerRequest {
            method: "POST".into(),
            path: "/v1/prompt".into(),
            token: "tok-secret-43".into(),
            body: Some(json!({"text": "hola privado"})),
        };
        let (nonce, ct) = seal_json_with_nonce(&key, aad.as_bytes(), &nonce_raw, &req).unwrap();
        assert_eq!(nonce, nonce_b64);
        // Ciphertext must not leak plaintext strings.
        assert!(!ct.contains("hola"));
        assert!(!ct.contains("prompt"));

        let opened: MeshInnerRequest = open_json(&key, aad.as_bytes(), &nonce, &ct).unwrap();
        assert_eq!(opened.path, "/v1/prompt");
        assert_eq!(opened.token, "tok-secret-43");

        // Whitespace-padded nonce must be rejected strictly (anti-replay hardening).
        assert!(open_json::<MeshInnerRequest>(&key, aad.as_bytes(), &format!(" {nonce} "), &ct).is_err());

        // Wrong AAD (timestamp or nonce swap) must fail GCM authentication.
        let bad_aad = req_aad(node_id, dev_id, ts + 1, &nonce);
        assert!(open_json::<MeshInnerRequest>(&key, bad_aad.as_bytes(), &nonce, &ct).is_err());
        let (_, other_nonce) = generate_nonce();
        let bad_nonce_aad = req_aad(node_id, dev_id, ts, &other_nonce);
        assert!(open_json::<MeshInnerRequest>(&key, bad_nonce_aad.as_bytes(), &nonce, &ct).is_err());

        // Response bound to request nonce round-trips and rejects mismatched request nonce.
        let res_aad_ok = res_aad(node_id, dev_id, ts + 1, &nonce);
        let resp = MeshInnerResponse {
            status: 200,
            content_type: "application/json".into(),
            body: Some("{\"ok\":true}".into()),
            body_b64: None,
        };
        let (rn, rct) = seal_json(&key, res_aad_ok.as_bytes(), &resp).unwrap();
        let opened_resp: MeshInnerResponse = open_json(&key, res_aad_ok.as_bytes(), &rn, &rct).unwrap();
        assert_eq!(opened_resp.status, 200);
        let bad_res_aad = res_aad(node_id, dev_id, ts + 1, "different-req-nonce");
        assert!(open_json::<MeshInnerResponse>(&key, bad_res_aad.as_bytes(), &rn, &rct).is_err());
    }

    #[test]
    fn replay_cache_blocks_duplicate_nonces_whitespace_and_expired_timestamps() {
        let mut cache = ReplayCache::default();
        let now = 1_795_567_000;
        let (_, n1) = generate_nonce();
        let (_, n2) = generate_nonce();
        let (_, n3) = generate_nonce();
        assert!(cache.check_and_record("dev-1", &n1, now, now).is_ok());
        // Exact replay rejected.
        assert!(cache.check_and_record("dev-1", &n1, now, now + 5).is_err());
        // Whitespace-padded or malformed nonce rejected (anti-replay bypass prevention).
        assert!(cache.check_and_record("dev-1", &format!("{n1} "), now, now + 5).is_err());
        assert!(cache.check_and_record("dev-1", &format!(" {n2}"), now, now).is_err());
        assert!(cache.check_and_record("dev-1", "short-nonce", now, now).is_err());
        // Different device with same nonce is distinct, stale/future timestamps rejected.
        assert!(cache.check_and_record("dev-2", &n1, now, now + 5).is_ok());
        assert!(cache.check_and_record("dev-1", &n2, now - 120, now).is_err());
        assert!(cache.check_and_record("dev-1", &n3, now + 120, now).is_err());
    }

    #[test]
    fn wraps_and_unwraps_mesh_key_at_rest_bound_to_device() {
        let host_secret = b"host-secret-32-bytes-0123456789ab";
        let (key, _) = generate_mesh_key();
        let wrapped = wrap_key_at_rest(host_secret, "dev-abc", &key).unwrap();
        assert_eq!(unwrap_key_at_rest(host_secret, "dev-abc", &wrapped).unwrap(), key);
        assert!(unwrap_key_at_rest(host_secret, "dev-other", &wrapped).is_err());
        assert!(unwrap_key_at_rest(b"wrong-host-secret", "dev-abc", &wrapped).is_err());
    }
}
