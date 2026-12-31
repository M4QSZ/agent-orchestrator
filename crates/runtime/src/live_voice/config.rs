//! Persistencia y resolución de credenciales multi-backend para Voz en Vivo y Modo Dive In.

use std::path::{Path, PathBuf};

use super::{
    LIVE_VOICE_CONFIG_FILE, LIVE_VOICE_VOICES, LiveVoiceBackend, LiveVoiceConfig, default_model,
    default_voice, openai_realtime,
};

pub fn config_path() -> PathBuf {
    crate::skills::app_data_dir().join(LIVE_VOICE_CONFIG_FILE)
}

pub fn load_config() -> LiveVoiceConfig {
    load_config_from(&config_path())
}

pub fn load_config_from(path: &Path) -> LiveVoiceConfig {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return LiveVoiceConfig::default();
    };
    let mut cfg: LiveVoiceConfig = serde_json::from_str(&raw).unwrap_or_default();
    let trimmed_model = cfg.model.trim();
    if trimmed_model.is_empty()
        || trimmed_model == "gemini-3.8-live"
        || trimmed_model == "models/gemini-3.8-live"
    {
        cfg.model = default_model();
    }
    if !LIVE_VOICE_VOICES.contains(&cfg.voice_name.as_str()) {
        cfg.voice_name = default_voice();
    }
    cfg
}

pub fn save_config(cfg: &LiveVoiceConfig) -> Result<(), String> {
    save_config_to(&config_path(), cfg)
}

pub fn save_config_to(path: &Path, cfg: &LiveVoiceConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear carpeta config: {e}"))?;
    }
    let body = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Serialización config falló: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body).map_err(|e| format!("No se pudo guardar config temporal: {e}"))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("No se pudo actualizar live_voice_config.json: {e}"))
}

/// Resuelve la clave efectiva BYOK (configuración guardada -> variable de entorno `GEMINI_API_KEY`).
pub fn resolve_api_key(cfg: &LiveVoiceConfig) -> Result<(String, &'static str), String> {
    resolve_api_key_with(cfg, |name| std::env::var(name).ok())
}

pub fn resolve_api_key_with(
    cfg: &LiveVoiceConfig,
    env_lookup: impl Fn(&str) -> Option<String>,
) -> Result<(String, &'static str), String> {
    let saved = cfg.api_key.trim();
    if !saved.is_empty() {
        validate_key(saved)?;
        return Ok((saved.to_string(), "saved"));
    }
    if let Some(env_val) = env_lookup("GEMINI_API_KEY") {
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            validate_key(trimmed)?;
            return Ok((trimmed.to_string(), "env"));
        }
    }
    Err("Falta GEMINI_API_KEY (BYOK). Pégala en los ajustes de Voz en Vivo o defínela como variable de entorno.".into())
}

fn validate_key(key: &str) -> Result<(), String> {
    if key.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("GEMINI_API_KEY contiene espacios o caracteres de control inválidos.".into());
    }
    Ok(())
}

/// Oculta la clave para mostrarla de forma segura en la interfaz (`AIza••••9f2K`).
pub fn mask_api_key(key: &str) -> String {
    let trimmed = key.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "••••••••".to_string();
    }
    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{prefix}••••{suffix}")
}

/// Resolves the conversational voice backend (TinyASR is STT-only for Dive In & dictation,
/// never a conversational voice assistant that speaks back).
pub fn effective_conversational_backend(cfg: &LiveVoiceConfig) -> LiveVoiceBackend {
    match cfg.backend {
        LiveVoiceBackend::TinyAsr => LiveVoiceBackend::GeminiLive,
        other => other,
    }
}

/// True when the currently selected conversational voice backend has valid credentials.
pub fn has_voice_credentials(cfg: &LiveVoiceConfig) -> bool {
    match effective_conversational_backend(cfg) {
        LiveVoiceBackend::GeminiLive => {
            resolve_api_key(cfg).is_ok() || crate::license::load_license().can_use_managed_voice()
        }
        LiveVoiceBackend::OpenAiRealtime => openai_realtime::resolve_openai_key(cfg).is_ok(),
        LiveVoiceBackend::LocalOffline => true,
        LiveVoiceBackend::TinyAsr => false,
    }
}

/// Dive In Mode always runs locally on TinyASR ES+EN ($0) with zero cloud API keys required.
pub fn has_dive_in_credentials(_cfg: &LiveVoiceConfig) -> bool {
    true
}

/// Bilingual setup prompt shown when the active conversational voice backend is missing credentials.
pub fn missing_credentials_notice(cfg: &LiveVoiceConfig) -> (&'static str, &'static str) {
    match effective_conversational_backend(cfg) {
        LiveVoiceBackend::GeminiLive => (
            "Paste a BYOK GEMINI_API_KEY or activate a Cockpit Cloud/Pro license in Profile to start Live Voice.",
            "Pega tu GEMINI_API_KEY (BYOK) o activa tu clave Cockpit Cloud/Pro en Perfil para hablar en vivo.",
        ),
        LiveVoiceBackend::OpenAiRealtime => (
            "Paste your OPENAI_API_KEY in Live Voice settings (or set the OPENAI_API_KEY env var) to use OpenAI Realtime.",
            "Pega tu OPENAI_API_KEY en los ajustes de Voz en Vivo (o define OPENAI_API_KEY) para usar OpenAI Realtime.",
        ),
        LiveVoiceBackend::LocalOffline => (
            "Local Offline voice needs no cloud key.",
            "La voz Local Offline no necesita clave en la nube.",
        ),
        LiveVoiceBackend::TinyAsr => (
            "TinyASR runs 100% locally ($0, Spanish + English) with no API key required.",
            "TinyASR corre 100% local ($0, Español + Inglés) sin necesidad de API key.",
        ),
    }
}
