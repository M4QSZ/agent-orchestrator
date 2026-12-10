//! Hybrid Ed25519 license key (`ckpt2.<payload>.<sig>`) verification & cloud entitlement client.
//!
//! - **Local-First & Zero Paywalls:** Desktop, mobile LAN E2EE, and BYOK Live Voice stay free forever.
//! - **Asymmetric Offline Verification:** Clients embed only the 32-byte Ed25519 public key
//!   (`COCKPIT_LICENSE_PUBKEY_HEX`), so keys cannot be forged from open-source code.
//! - **Server-Backed Metered Resources:** Managed Live Voice ephemeral tokens (`/v1/voice/token`),
//!   managed 4G relay, and GPU/Voice credits verify against the configured billing worker (`COCKPIT_BILLING_URL`).

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use serde_json::json;

fn generate_device_id() -> String {
    let mut bytes = [0u8; 12];
    let _ = SystemRandom::new().fill(&mut bytes);
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("dev_{hex}")
}

fn parse_strict_uri(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let uri: hyper::Uri = trimmed.parse().ok()?;
    let scheme = uri.scheme_str()?.to_ascii_lowercase();
    let authority = uri.authority()?;
    // Reject embedded userinfo (`user:pass@host`) which breaks host/scheme assumptions.
    if authority.as_str().contains('@') {
        return None;
    }
    let host = authority.host().to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    Some((scheme, host))
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1")
}

pub(crate) fn is_valid_https_or_local_http_url(raw: &str) -> bool {
    let Some((scheme, host)) = parse_strict_uri(raw) else {
        return false;
    };
    match scheme.as_str() {
        "https" => true,
        "http" => is_loopback_host(&host),
        _ => false,
    }
}

fn is_local_http_url(raw: &str) -> bool {
    matches!(parse_strict_uri(raw), Some((scheme, host)) if scheme == "http" && is_loopback_host(&host))
}

pub(crate) fn is_valid_wss_or_local_ws_url(raw: &str) -> bool {
    let Some((scheme, host)) = parse_strict_uri(raw) else {
        return false;
    };
    match scheme.as_str() {
        "wss" => true,
        "ws" => is_loopback_host(&host),
        _ => false,
    }
}

fn post_json_billing(
    url: &str,
    headers: &[(&str, &str)],
    body: &serde_json::Value,
    timeout_secs: u64,
) -> Result<(u16, String), String> {
    if !is_valid_https_or_local_http_url(url) {
        return Err("Billing URL must use HTTPS (or localhost HTTP for local dev).".into());
    }
    let payload = serde_json::to_vec(body).map_err(|e| format!("Serialize JSON: {e}"))?;
    let mut req = crate::http_client::HttpRequest::post(url, &payload, "application/json");
    req.headers = headers;
    req.timeout_secs = timeout_secs;
    req.max_bytes = 64 * 1024;
    req.allow_http = is_local_http_url(url);
    let resp = crate::http_client::send(&req)?;
    Ok((resp.status, resp.text_lossy()))
}

pub const LICENSE_FILE_NAME: &str = "license.json";
pub const PLANS_WEB_URL: &str = "https://cockpit-web.pages.dev/#planes";

/// Optional build-time default Ed25519 public key (64 hex chars, 32 raw bytes).
/// Override at runtime with `COCKPIT_LICENSE_PUBKEY_HEX` for testing or custom deployments.
pub const BUILTIN_PUBLIC_KEY_HEX: &str = match option_env!("COCKPIT_LICENSE_PUBKEY_HEX") {
    Some(hex) => hex,
    None => "",
};

/// Optional build-time default billing server URL (empty by default for 100% Local-First builds).
/// Override at runtime with `COCKPIT_BILLING_URL` or inside `license.json`.
pub const BUILTIN_BILLING_URL: &str = match option_env!("COCKPIT_BILLING_URL") {
    Some(url) => url,
    None => "",
};

/// Optional build-time default Managed 4G Relay URL (for paid Cloud/Pro/Teams licenses).
/// Override at runtime with `COCKPIT_MANAGED_RELAY_URL` or synced from `/v1/licenses/verify`.
pub const BUILTIN_MANAGED_RELAY_URL: &str = match option_env!("COCKPIT_MANAGED_RELAY_URL") {
    Some(url) => url,
    None => "",
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LicenseTier {
    #[default]
    Free,
    Cloud,
    Pro,
    Teams,
}

impl LicenseTier {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "cloud" | "cloud_monthly" | "cloud_yearly" => Self::Cloud,
            "pro" | "pro_monthly" | "pro_yearly" => Self::Pro,
            "teams" | "team" | "teams_monthly" | "teams_yearly" | "team_seat" => Self::Teams,
            _ => Self::Free,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Free => "Local + BYOK",
            Self::Cloud => "Cockpit Cloud",
            Self::Pro => "Cockpit Pro",
            Self::Teams => "Cockpit Teams",
        }
    }

    pub fn is_paid(self) -> bool {
        !matches!(self, Self::Free)
    }
}

/// Signed claims inside a `ckpt2.<payload_b64url>.<ed25519_sig_b64url>` license key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseClaims {
    #[serde(default)]
    pub lic: String,
    pub sub: String,
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub exp: i64,
    #[serde(default)]
    pub iat: i64,
    #[serde(default)]
    pub voice_min_mo: u32,
    #[serde(default)]
    pub gpu_credits: u32,
    #[serde(default = "default_max_devices")]
    pub max_devices: u32,
    #[serde(default = "default_seats")]
    pub seats: u32,
}

fn default_max_devices() -> u32 {
    3
}

fn default_seats() -> u32 {
    1
}

/// Local persisted license record (`app_data_dir()/license.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredLicense {
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub billing_url: String,
    #[serde(default)]
    pub managed_relay_url: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub tier: LicenseTier,
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub expires_at: i64,
    #[serde(default)]
    pub voice_minutes_remaining: u32,
    #[serde(default)]
    pub daily_voice_cap: u32,
    #[serde(default)]
    pub daily_voice_used: u32,
    #[serde(default)]
    pub gpu_credits: u32,
    #[serde(default)]
    pub last_verified_at: i64,
}

impl Default for StoredLicense {
    fn default() -> Self {
        Self {
            token: String::new(),
            billing_url: String::new(),
            managed_relay_url: String::new(),
            device_id: generate_device_id(),
            tier: LicenseTier::Free,
            plan: "free".into(),
            email: String::new(),
            expires_at: 0,
            voice_minutes_remaining: 0,
            daily_voice_cap: 0,
            daily_voice_used: 0,
            gpu_credits: 0,
            last_verified_at: 0,
        }
    }
}

impl StoredLicense {
    pub fn has_token(&self) -> bool {
        !self.token.trim().is_empty()
    }

    pub fn is_expired_at(&self, now_sec: i64) -> bool {
        self.expires_at > 0 && now_sec > self.expires_at
    }

    pub fn effective_tier(&self) -> LicenseTier {
        let now = chrono::Utc::now().timestamp();
        if !self.has_token() || self.is_expired_at(now) {
            LicenseTier::Free
        } else {
            self.tier
        }
    }

    /// True when this license unlocks the Managed 4G E2EE Relay (Cloud, Pro, or Teams only).
    pub fn can_use_managed_relay(&self) -> bool {
        self.effective_tier().is_paid()
            && !resolve_managed_relay_url(Some(&self.managed_relay_url)).is_empty()
    }

    /// True when the user can request a Managed Live Voice ephemeral token from the billing server.
    pub fn can_use_managed_voice(&self) -> bool {
        self.has_token()
            && !self.is_expired_at(chrono::Utc::now().timestamp())
            && !resolve_billing_url(Some(&self.billing_url)).is_empty()
            && (self.tier.is_paid() || self.voice_minutes_remaining > 0)
    }
}

/// Short-lived Gemini Live ephemeral token grant returned by `POST /v1/voice/token`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedVoiceGrant {
    pub session_id: String,
    pub auth_token: String,
    pub ws_endpoint: String,
    pub model: String,
    pub expires_at: i64,
    pub voice_minutes_remaining: u32,
}

pub fn license_path() -> PathBuf {
    crate::skills::app_data_dir().join(LICENSE_FILE_NAME)
}

pub fn resolve_public_key_hex() -> String {
    std::env::var("COCKPIT_LICENSE_PUBKEY_HEX")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| BUILTIN_PUBLIC_KEY_HEX.trim().to_string())
}

pub fn resolve_billing_url(saved_override: Option<&str>) -> String {
    if let Some(s) = saved_override.map(str::trim).filter(|s| !s.is_empty()) {
        return s.trim_end_matches('/').to_string();
    }
    if let Ok(env_url) = std::env::var("COCKPIT_BILLING_URL") {
        let t = env_url.trim();
        if !t.is_empty() {
            return t.trim_end_matches('/').to_string();
        }
    }
    BUILTIN_BILLING_URL.trim().trim_end_matches('/').to_string()
}

pub fn resolve_managed_relay_url(saved_override: Option<&str>) -> String {
    if let Some(s) = saved_override.map(str::trim).filter(|s| !s.is_empty()) {
        return s.trim_end_matches('/').to_string();
    }
    if let Ok(env_url) = std::env::var("COCKPIT_MANAGED_RELAY_URL") {
        let t = env_url.trim();
        if !t.is_empty() {
            return t.trim_end_matches('/').to_string();
        }
    }
    BUILTIN_MANAGED_RELAY_URL.trim().trim_end_matches('/').to_string()
}

pub fn load_license() -> StoredLicense {
    load_license_from(&license_path())
}

pub fn load_license_from(path: &Path) -> StoredLicense {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return StoredLicense::default();
    };
    let mut lic: StoredLicense = serde_json::from_str(&raw).unwrap_or_default();
    if lic.device_id.trim().is_empty() {
        lic.device_id = generate_device_id();
    }
    lic
}

pub fn save_license(lic: &StoredLicense) -> Result<(), String> {
    save_license_to(&license_path(), lic)
}

pub fn save_license_to(path: &Path, lic: &StoredLicense) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(lic).map_err(|e| format!("Serialize license: {e}"))?;
    crate::workspace_state::atomic_write_bytes(path, &bytes)
}

pub fn clear_license() -> Result<StoredLicense, String> {
    let prev = load_license();
    let cleared = StoredLicense {
        device_id: prev.device_id,
        billing_url: prev.billing_url,
        ..StoredLicense::default()
    };
    save_license(&cleared)?;
    Ok(cleared)
}

pub fn decode_hex_32(hex: &str) -> Result<[u8; 32], String> {
    let clean = hex.trim();
    if clean.len() != 64 {
        return Err("Ed25519 public key must be 64 hex chars (32 bytes).".into());
    }
    let mut out = [0u8; 32];
    for (i, chunk) in clean.as_bytes().chunks_exact(2).enumerate() {
        let s = std::str::from_utf8(chunk).map_err(|_| "Invalid UTF-8 in hex key.")?;
        out[i] = u8::from_str_radix(s, 16).map_err(|_| "Invalid hex byte in Ed25519 key.")?;
    }
    Ok(out)
}

/// Verifies a `ckpt2.<payload_b64url>.<ed25519_sig_b64url>` license key completely offline.
pub fn verify_ed25519_token_offline(
    token: &str,
    public_key_hex: &str,
    now_sec: i64,
) -> Result<LicenseClaims, String> {
    let trimmed = token.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 || parts[0] != "ckpt2" {
        return Err("Invalid license key format (expected `ckpt2.<payload>.<sig>`).".into());
    }
    let pub_bytes = decode_hex_32(public_key_hex)?;
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(parts[2])
        .map_err(|_| "Invalid base64url signature in license key.")?;
    if sig_bytes.len() != 64 {
        return Err("Invalid Ed25519 signature length.".into());
    }
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let verifier = UnparsedPublicKey::new(&ED25519, &pub_bytes);
    verifier
        .verify(signing_input.as_bytes(), &sig_bytes)
        .map_err(|_| "Invalid Ed25519 license signature.")?;

    let payload_bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|_| "Invalid base64url payload in license key.")?;
    let claims: LicenseClaims = serde_json::from_slice(&payload_bytes)
        .map_err(|_| "Corrupted JSON payload in license key.")?;
    if claims.exp > 0 && now_sec > claims.exp {
        return Err("License key has expired.".into());
    }
    Ok(claims)
}

/// Activates a pasted `ckpt2...` key (verifies offline when pubkey is set, and online when
/// `billing_url` is configured) and persists `license.json`.
pub fn activate_license(
    token: &str,
    billing_url_override: Option<&str>,
) -> Result<StoredLicense, String> {
    let clean_token = token.trim();
    if clean_token.is_empty() {
        return Err("Paste a valid `ckpt2...` license key.".into());
    }
    if clean_token.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("License key contains invalid whitespace or control characters.".into());
    }

    let mut stored = load_license();
    let now = chrono::Utc::now().timestamp();
    let pub_hex = resolve_public_key_hex();
    let effective_url = resolve_billing_url(
        billing_url_override.or_else(|| (!stored.billing_url.is_empty()).then_some(stored.billing_url.as_str())),
    );

    if pub_hex.is_empty() && effective_url.is_empty() {
        return Err(
            "Configure `COCKPIT_LICENSE_PUBKEY_HEX` or `COCKPIT_BILLING_URL` to verify keys.".into(),
        );
    }

    if !pub_hex.is_empty() {
        let claims = verify_ed25519_token_offline(clean_token, &pub_hex, now)?;
        stored.tier = LicenseTier::from_str_lossy(if claims.tier.is_empty() {
            &claims.plan
        } else {
            &claims.tier
        });
        stored.plan = claims.plan;
        stored.email = claims.sub;
        stored.expires_at = claims.exp;
        stored.voice_minutes_remaining = claims.voice_min_mo;
        stored.gpu_credits = claims.gpu_credits;
        stored.last_verified_at = now;
    }

    stored.token = clean_token.to_string();
    if let Some(u) = billing_url_override {
        stored.billing_url = u.trim().trim_end_matches('/').to_string();
    }

    if !effective_url.is_empty() {
        // Online sync pulls live voice minutes, GPU credits, revocation, and device slot.
        stored = verify_license_online(&stored, &effective_url)?;
    }

    save_license(&stored)?;
    Ok(stored)
}

/// Refreshes live entitlements (voice minutes, GPU credits, revocation) from the billing worker.
pub fn verify_license_online(
    current: &StoredLicense,
    billing_url: &str,
) -> Result<StoredLicense, String> {
    let base = billing_url.trim().trim_end_matches('/');
    if !is_valid_https_or_local_http_url(base) {
        return Err("Billing URL must use HTTPS.".into());
    }
    let endpoint = format!("{base}/v1/licenses/verify");
    let body = json!({
        "token": current.token.trim(),
        "device_id": current.device_id,
    });
    let (status, resp_body) = post_json_billing(&endpoint, &[], &body, 10)?;
    let parsed: serde_json::Value = serde_json::from_str(&resp_body)
        .map_err(|_| format!("Invalid billing server response (HTTP {status})."))?;
    if status >= 400 || parsed.get("valid").and_then(|v| v.as_bool()) != Some(true) {
        let reason = parsed
            .get("reason")
            .or_else(|| parsed.get("error"))
            .and_then(|v| v.as_str())
            .unwrap_or("License verification rejected.");
        return Err(reason.to_string());
    }

    let mut next = current.clone();
    let tier_raw = parsed
        .get("tier")
        .or_else(|| parsed.get("plan"))
        .and_then(|v| v.as_str())
        .unwrap_or("free");
    next.tier = LicenseTier::from_str_lossy(tier_raw);
    if let Some(p) = parsed.get("plan").and_then(|v| v.as_str()) {
        next.plan = p.to_string();
    }
    if let Some(e) = parsed.get("email").and_then(|v| v.as_str()) {
        next.email = e.to_string();
    }
    if let Some(exp) = parsed.get("expires_at").and_then(|v| v.as_i64()) {
        next.expires_at = exp;
    }
    if let Some(vm) = parsed.get("voice_minutes_remaining").and_then(|v| v.as_u64()) {
        next.voice_minutes_remaining = vm as u32;
    }
    if let Some(dc) = parsed.get("daily_voice_cap").and_then(|v| v.as_u64()) {
        next.daily_voice_cap = dc as u32;
    }
    if let Some(du) = parsed.get("daily_voice_used").and_then(|v| v.as_u64()) {
        next.daily_voice_used = du as u32;
    }
    if let Some(gc) = parsed.get("gpu_credits").and_then(|v| v.as_u64()) {
        next.gpu_credits = gc as u32;
    }
    if let Some(mr) = parsed.get("managed_relay_url").and_then(|v| v.as_str()) {
        let trimmed = mr.trim().trim_end_matches('/');
        if is_valid_https_or_local_http_url(trimmed) {
            next.managed_relay_url = trimmed.to_string();
        } else {
            next.managed_relay_url.clear();
        }
    }
    next.last_verified_at = chrono::Utc::now().timestamp();
    Ok(next)
}

/// Requests a short-lived constrained Gemini Live ephemeral token using the active license key.
pub fn request_managed_voice_token(lic: &StoredLicense) -> Result<ManagedVoiceGrant, String> {
    let base = resolve_billing_url(Some(&lic.billing_url));
    if base.is_empty() {
        return Err("Billing server URL is not configured for Managed Live Voice.".into());
    }
    if !lic.has_token() {
        return Err("No active Cockpit Cloud/Pro license key found.".into());
    }
    let endpoint = format!("{base}/v1/voice/token");
    let auth_header = format!("Bearer {}", lic.token.trim());
    let body = json!({ "device_id": lic.device_id });
    let (status, resp_body) =
        post_json_billing(&endpoint, &[("Authorization", auth_header.as_str())], &body, 12)?;
    let parsed: serde_json::Value = serde_json::from_str(&resp_body)
        .map_err(|_| format!("Invalid voice token response (HTTP {status})."))?;
    if status >= 400 || parsed.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let msg = parsed
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Managed Live Voice token request failed.");
        return Err(msg.to_string());
    }
    let auth_token = parsed
        .get("auth_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Server returned empty auth_token.".to_string())?
        .to_string();
    let session_id = parsed
        .get("session_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let ws_endpoint = parsed
        .get("ws_endpoint")
        .and_then(|v| v.as_str())
        .unwrap_or(crate::live_voice::protocol::LIVE_CONSTRAINED_WS_ENDPOINT)
        .trim()
        .to_string();
    if !is_valid_wss_or_local_ws_url(&ws_endpoint) {
        return Err("Server returned an insecure or invalid ws_endpoint (must use wss://).".into());
    }
    let model = parsed
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or(crate::live_voice::DEFAULT_LIVE_MODEL)
        .to_string();
    let expires_at = parsed.get("expires_at").and_then(|v| v.as_i64()).unwrap_or(0);
    let remaining = parsed
        .get("voice_minutes_remaining")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let daily_cap = parsed.get("daily_voice_cap").and_then(|v| v.as_u64());
    let daily_used = parsed.get("daily_voice_used").and_then(|v| v.as_u64());

    // Persist updated balance locally so UI reflects deducted minutes immediately.
    let mut updated = lic.clone();
    updated.voice_minutes_remaining = remaining;
    if let Some(dc) = daily_cap {
        updated.daily_voice_cap = dc as u32;
    }
    if let Some(du) = daily_used {
        updated.daily_voice_used = du as u32;
    }
    updated.last_verified_at = chrono::Utc::now().timestamp();
    let _ = save_license(&updated);

    Ok(ManagedVoiceGrant {
        session_id,
        auth_token,
        ws_endpoint,
        model,
        expires_at,
        voice_minutes_remaining: remaining,
    })
}

/// Reports elapsed seconds when a Managed Live Voice session closes so the server reconciles quota.
pub fn report_managed_voice_usage(lic: &StoredLicense, session_id: &str, duration_secs: u64) {
    let base = resolve_billing_url(Some(&lic.billing_url));
    if base.is_empty() || !lic.has_token() || session_id.trim().is_empty() {
        return;
    }
    let endpoint = format!("{base}/v1/voice/usage");
    let auth_header = format!("Bearer {}", lic.token.trim());
    let body = json!({
        "session_id": session_id,
        "duration_secs": duration_secs,
        "device_id": lic.device_id,
    });
    if let Ok((_, resp_body)) =
        post_json_billing(&endpoint, &[("Authorization", auth_header.as_str())], &body, 8)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&resp_body)
        && let Some(rem) = v.get("voice_minutes_remaining").and_then(|x| x.as_u64())
    {
        let mut updated = load_license();
        updated.voice_minutes_remaining = rem as u32;
        updated.last_verified_at = chrono::Utc::now().timestamp();
        let _ = save_license(&updated);
    }
}

pub fn mask_license_token(token: &str) -> String {
    let t = token.trim();
    if t.len() <= 14 {
        return "ckpt2••••".into();
    }
    format!("{}••••{}", &t[..10], &t[t.len() - 4..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn bytes_to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn mint_test_token(seed: &[u8; 32], claims: &LicenseClaims) -> (String, String) {
        let kp = Ed25519KeyPair::from_seed_unchecked(seed).unwrap();
        let pub_hex = bytes_to_hex(kp.public_key().as_ref());
        let payload_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(claims).unwrap());
        let signing_input = format!("ckpt2.{payload_b64}");
        let sig = kp.sign(signing_input.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(sig.as_ref());
        (format!("{signing_input}.{sig_b64}"), pub_hex)
    }

    #[test]
    fn verifies_valid_ed25519_ckpt2_token_and_rejects_tamper_or_expiry() {
        let seed = [0x42u8; 32];
        let now = 1_800_000_000;
        let claims = LicenseClaims {
            lic: "lic_test01".into(),
            sub: "dev@cockpit.app".into(),
            plan: "pro_monthly".into(),
            tier: "pro".into(),
            exp: now + 3600,
            iat: now,
            voice_min_mo: 350,
            gpu_credits: 100,
            max_devices: 3,
            seats: 1,
        };
        let (token, pub_hex) = mint_test_token(&seed, &claims);

        let verified = verify_ed25519_token_offline(&token, &pub_hex, now + 120).unwrap();
        assert_eq!(verified.sub, "dev@cockpit.app");
        assert_eq!(verified.voice_min_mo, 350);
        assert_eq!(LicenseTier::from_str_lossy(&verified.tier), LicenseTier::Pro);

        // Tampered payload/signature must fail.
        let mut bad_token = token.clone();
        bad_token.pop();
        bad_token.push(if token.ends_with('A') { 'B' } else { 'A' });
        assert!(verify_ed25519_token_offline(&bad_token, &pub_hex, now + 120).is_err());

        // Expired token must fail.
        assert!(verify_ed25519_token_offline(&token, &pub_hex, now + 7200).is_err());

        // Wrong public key must fail.
        let other_kp = Ed25519KeyPair::from_seed_unchecked(&[0x99u8; 32]).unwrap();
        let wrong_pub = bytes_to_hex(other_kp.public_key().as_ref());
        assert!(verify_ed25519_token_offline(&token, &wrong_pub, now + 120).is_err());
    }

    #[test]
    fn roundtrip_license_persistence_and_masking() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("license.json");
        let lic = StoredLicense {
            token: "ckpt2.eyJzdWIiOiJhQGIuY29tIn0.abcdef123456".into(),
            billing_url: "https://billing.example.com".into(),
            managed_relay_url: "https://cockpit-relay.example.workers.dev".into(),
            device_id: "dev_fixed123".into(),
            tier: LicenseTier::Pro,
            plan: "pro_monthly".into(),
            email: "a@b.com".into(),
            expires_at: 2_000_000_000,
            voice_minutes_remaining: 250,
            daily_voice_cap: 60,
            daily_voice_used: 5,
            gpu_credits: 0,
            last_verified_at: 1_800_000_000,
        };
        save_license_to(&path, &lic).unwrap();
        let loaded = load_license_from(&path);
        assert_eq!(loaded, lic);
        assert_eq!(mask_license_token(&lic.token), "ckpt2.eyJz••••3456");
    }

    #[test]
    fn verifies_webcrypto_worker_signed_ckpt2_token_cross_language() {
        // Throwaway test vector minted by Cloudflare/Node WebCrypto Ed25519 (private seed discarded).
        let pub_hex = "99a162c42b3ef28d3efa20416b4b10c96ca5c4e0c239a4a83a626b5412d38fe5";
        let token = "ckpt2.eyJsaWMiOiJsaWNfaW50ZXJvcDAxIiwic3ViIjoiaW50ZXJvcEBjb2NrcGl0LmFwcCIsInBsYW4iOiJwcm9fbW9udGhseSIsInRpZXIiOiJwcm8iLCJleHAiOjIwMDAwMDAwMDAsImlhdCI6MTgwMDAwMDAwMCwidm9pY2VfbWluX21vIjozNTAsImdwdV9jcmVkaXRzIjoxMDAsIm1heF9kZXZpY2VzIjozLCJzZWF0cyI6MX0.wOZlKIoe1Hc8v6VtHr1ipaigd8qyeEfmhHstyE4qJQgeuvIPv46qXGmoA4ZTmMxJuRaEuuwHOub_s9-uH8cPCQ";
        let claims = verify_ed25519_token_offline(token, pub_hex, 1_850_000_000).unwrap();
        assert_eq!(claims.lic, "lic_interop01");
        assert_eq!(claims.sub, "interop@cockpit.app");
        assert_eq!(claims.plan, "pro_monthly");
        assert_eq!(claims.voice_min_mo, 350);
        assert_eq!(claims.gpu_credits, 100);
        assert_eq!(LicenseTier::from_str_lossy(&claims.tier), LicenseTier::Pro);
    }

    #[test]
    fn validates_billing_https_and_ws_endpoints_strictly() {
        assert!(is_valid_https_or_local_http_url("https://billing.example.com"));
        assert!(is_valid_https_or_local_http_url("http://127.0.0.1:8787"));
        assert!(is_valid_https_or_local_http_url("http://localhost:8787"));
        assert!(is_valid_https_or_local_http_url("http://[::1]:8787"));

        assert!(!is_valid_https_or_local_http_url("http://127.0.0.1.evil.com"));
        assert!(!is_valid_https_or_local_http_url("http://localhost.evil.com"));
        assert!(!is_valid_https_or_local_http_url("http://localhost@evil.com"));
        assert!(!is_valid_https_or_local_http_url("https://user:pass@billing.example.com"));
        assert!(!is_valid_https_or_local_http_url("http://billing.example.com"));

        assert!(is_valid_wss_or_local_ws_url(
            "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContentConstrained"
        ));
        assert!(is_valid_wss_or_local_ws_url("ws://127.0.0.1:9000/ws"));
        assert!(is_valid_wss_or_local_ws_url("ws://localhost:9000/ws"));
        assert!(!is_valid_wss_or_local_ws_url("ws://evil.example.com/ws"));
        assert!(!is_valid_wss_or_local_ws_url("ws://localhost.evil.com/ws"));
        assert!(!is_valid_wss_or_local_ws_url("ws://localhost@evil.com/ws"));
        assert!(!is_valid_wss_or_local_ws_url("https://evil.example.com/ws"));
    }

    #[cfg(unix)]
    #[test]
    fn save_license_sets_owner_only_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("license.json");
        save_license_to(&path, &StoredLicense::default()).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
