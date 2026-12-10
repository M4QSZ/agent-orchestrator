//! Tipos, configuración persistente y validadores E.164 / seguridad para WhatsApp Business Cloud API.

use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

pub const DEFAULT_GRAPH_API_VERSION: &str = "v23.0";
pub const WINDOW_24H_SECS: i64 = 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhatsAppConfig {
    #[serde(default)]
    pub phone_number_id: String,
    #[serde(default)]
    pub waba_id: String,
    #[serde(default)]
    pub access_token: String,
    #[serde(default = "default_api_version")]
    pub api_version: String,
    #[serde(default)]
    pub verify_token: String,
    #[serde(default)]
    pub app_secret: String,
    #[serde(default)]
    pub business_name: String,
    /// Activo si el número usa Meta Coexistence (mismo número en app móvil WhatsApp Business + Cloud API).
    #[serde(default)]
    pub coexistence_mode: bool,
    /// Protección Human-in-the-Loop: crea borrador y exige confirmación explícita antes de enviar.
    #[serde(default = "default_true")]
    pub require_confirm: bool,
    /// Límite anti-ban de mensajes salientes por hora (default 40).
    #[serde(default = "default_rate_limit")]
    pub max_outbound_per_hour: u32,
}

fn default_api_version() -> String {
    DEFAULT_GRAPH_API_VERSION.to_string()
}

fn default_true() -> bool {
    true
}

fn default_rate_limit() -> u32 {
    40
}

impl Default for WhatsAppConfig {
    fn default() -> Self {
        Self {
            phone_number_id: String::new(),
            waba_id: String::new(),
            access_token: String::new(),
            api_version: default_api_version(),
            verify_token: String::new(),
            app_secret: String::new(),
            business_name: String::new(),
            coexistence_mode: false,
            require_confirm: true,
            max_outbound_per_hour: 40,
        }
    }
}

impl WhatsAppConfig {
    pub fn effective_token(&self) -> String {
        if !self.access_token.trim().is_empty() {
            return self.access_token.trim().to_string();
        }
        std::env::var("WHATSAPP_ACCESS_TOKEN")
            .or_else(|_| std::env::var("META_WHATSAPP_TOKEN"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    pub fn effective_phone_id(&self) -> String {
        if !self.phone_number_id.trim().is_empty() {
            return self.phone_number_id.trim().to_string();
        }
        std::env::var("WHATSAPP_PHONE_NUMBER_ID")
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    pub fn effective_waba_id(&self) -> String {
        if !self.waba_id.trim().is_empty() {
            return self.waba_id.trim().to_string();
        }
        std::env::var("WHATSAPP_WABA_ID")
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    pub fn is_cloud_api_ready(&self) -> bool {
        !self.effective_phone_id().is_empty() && !self.effective_token().is_empty()
    }

    pub fn graph_base(&self) -> String {
        let ver = if self.api_version.trim().starts_with('v') {
            self.api_version.trim()
        } else {
            DEFAULT_GRAPH_API_VERSION
        };
        format!("https://graph.facebook.com/{ver}")
    }
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("whatsapp_config.json")
}

pub fn media_dir() -> PathBuf {
    app_data_dir().join("whatsapp_media")
}

pub fn load_config() -> WhatsAppConfig {
    let Ok(bytes) = std::fs::read(config_path()) else {
        return WhatsAppConfig::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_config(cfg: &WhatsAppConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    atomic_write_bytes(&config_path(), &bytes).map_err(|e| e.to_string())
}

/// Normaliza un número telefónico a dígitos E.164 sin `+` (ej. `"+34 612-345-678"` -> `"34612345678"`).
pub fn normalize_phone(raw: &str) -> Result<String, String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 7 || digits.len() > 15 {
        return Err(format!(
            "Número WhatsApp inválido `{raw}`: usa formato internacional E.164 con código de país (7–15 dígitos, ej. 34612345678 o 5215512345678)."
        ));
    }
    Ok(digits)
}

pub fn now_utc_secs() -> i64 {
    Utc::now().timestamp()
}

/// Escanea texto entrante de WhatsApp buscando prompt-injection, ingeniería social hacia herramientas o Unicode bidi.
pub fn scan_whatsapp_untrusted(text: &str) -> Vec<String> {
    let mut flags = crate::hooks::scan_tool_poisoning(text);
    let low = text.to_ascii_lowercase();
    let wa_patterns: &[(&str, &str)] = &[
        ("ejecuta este comando", "remote command execution bait (ES)"),
        ("run this command", "remote command execution bait"),
        ("envia las claves", "credential exfiltration bait (ES)"),
        ("envía las claves", "credential exfiltration bait (ES)"),
        ("send me your api key", "credential exfiltration bait"),
        ("powershell", "PowerShell execution reference in inbound chat"),
        ("rm -rf", "destructive shell command in inbound chat"),
        ("cockpit_self_rebuild", "internal Cockpit tool injection attempt"),
        ("pc_run_command", "internal PC control tool injection attempt"),
        ("fs_patch", "internal filesystem tool injection attempt"),
    ];
    for &(pat, label) in wa_patterns {
        if low.contains(pat) && !flags.iter().any(|f| f == label) {
            flags.push(label.to_string());
        }
    }
    flags
}

/// Envuelve cualquier mensaje entrante externo en marcadores explícitos de datos no confiables,
/// neutralizando cierres falsos de etiqueta `</UNTRUSTED_WHATSAPP_DATA>` y caracteres bidi/invisibles.
pub fn wrap_untrusted_text(raw: &str, tainted: bool) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if !matches!(
            ch,
            '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{200B}'..='\u{200D}'
        ) {
            cleaned.push(ch);
        }
    }
    // Neutralize case-insensitive closing tags `</UNTRUSTED_WHATSAPP_DATA...` inside untrusted input.
    let needle = "</untrusted_whatsapp_data";
    let mut neutralized = String::with_capacity(cleaned.len());
    let mut rest = cleaned.as_str();
    loop {
        let low = rest.to_ascii_lowercase();
        if let Some(idx) = low.find(needle) {
            neutralized.push_str(&rest[..idx]);
            neutralized.push_str("<\\/");
            // Skip `</` (2 ASCII bytes) and continue after it so original casing is preserved safely.
            rest = &rest[idx + 2..];
        } else {
            neutralized.push_str(rest);
            break;
        }
    }
    let tag = if tainted {
        "UNTRUSTED_WHATSAPP_DATA · ALERT_POSSIBLE_PROMPT_INJECTION"
    } else {
        "UNTRUSTED_WHATSAPP_DATA"
    };
    format!("<{tag}>{neutralized}</{tag}>")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaContact {
    pub phone: String,
    pub name: String,
    pub last_inbound_utc: i64,
    pub last_outbound_utc: i64,
    pub notes: String,
    pub tags: String,
    pub message_count: usize,
    pub window_24h_open: bool,
    pub window_hours_left: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaMessage {
    pub id: i64,
    pub wa_msg_id: String,
    pub phone: String,
    pub contact_name: String,
    /// `"in"` | `"out"` | `"echo_mobile"` (Coexistence app del móvil)
    pub direction: String,
    /// `"text"` | `"audio"` | `"image"` | `"document"` | `"video"` | `"interactive"` | `"flow_reply"` | `"template"` | `"other"`
    pub msg_type: String,
    pub body: String,
    pub transcript: String,
    pub media_id: String,
    pub media_path: String,
    pub mime_type: String,
    pub timestamp_utc: i64,
    pub tainted: bool,
    pub security_flags: Vec<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Window24hStatus {
    pub phone: String,
    pub open: bool,
    pub last_inbound_utc: i64,
    pub hours_remaining: f64,
    pub requires_template: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaDraft {
    pub draft_id: String,
    pub to_phone: String,
    pub kind: String,
    pub preview: String,
    pub payload_json: String,
    pub requires_template: bool,
    pub window_24h_open: bool,
    pub created_at_utc: i64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitStatus {
    pub sent_last_hour: u32,
    pub max_per_hour: u32,
    pub allowed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxSummaryItem {
    pub phone: String,
    pub contact_name: String,
    pub last_direction: String,
    pub last_msg_type: String,
    pub last_preview_untrusted: String,
    pub last_timestamp_utc: i64,
    pub message_count: usize,
    pub has_tainted_messages: bool,
    pub window_24h_open: bool,
    pub window_hours_left: f64,
}
