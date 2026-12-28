//! Voz en Vivo (Live Voice) nativa sobre Gemini Live API (`gemini-live-1`).
//!
//! Arquitectura modular (`<=300` líneas por archivo):
//! - [`protocol`]: cliente WebSocket (`BidiGenerateContent`), `setup`, barge-in, `goAway`, video adaptativo, tools `NON_BLOCKING`.
//! - [`audio`]: captura/reproducción PCM en tiempo real con `cpal` + downmix/resampler + ring buffer.
//! - [`screen_stream`]: captura diff-gated con máscara local de ventanas sensibles (0 frames en reposo).
//! - [`session`]: máquina de estados, reflejos `<10ms` con dedup, reconexión `sessionResumption` y eventos `flume`.

pub mod audio;
pub mod local_offline;
pub mod openai_realtime;
pub mod protocol;
pub mod resample;
pub mod screen_stream;
pub mod session;
pub mod tools;
pub mod voice_reflex;

#[cfg(test)]
mod dive_upgrades_tests;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const DEFAULT_LIVE_MODEL: &str = "gemini-live-1";
pub const LIVE_VOICE_VOICES: &[&str] = &["Fola", "Aoede", "Puck", "Charon", "Kore", "Fenrir"];
pub const LIVE_VOICE_CONFIG_FILE: &str = "live_voice_config.json";

/// Modo de captura de micrófono durante una sesión de Voz en Vivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LiveVoiceMode {
    /// Pulsar/alternar para hablar (por defecto: evita eco con altavoces).
    #[default]
    PushToTalk,
    /// Micrófono abierto continuo con detección de voz en servidor (ideal con auriculares).
    Continuous,
}

/// Estado observable de la máquina de estados de Voz en Vivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiveVoiceState {
    #[default]
    Disconnected,
    Connecting,
    Listening,
    Speaking,
    ExecutingTool,
    Error,
}

/// Motor de voz/control activo para Modo Dive In (multi-backend estilo OpenDive/Opensky).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LiveVoiceBackend {
    #[default]
    GeminiLive,
    OpenAiRealtime,
    LocalOffline,
}

/// Preferencias persistidas de Voz en Vivo + multi-backend + privacidad/dry-run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LiveVoiceConfig {
    #[serde(default)]
    pub backend: LiveVoiceBackend,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_voice")]
    pub voice_name: String,
    #[serde(default)]
    pub mode: LiveVoiceMode,
    /// Clave BYOK opcional guardada localmente; si está vacía se usa `GEMINI_API_KEY` del entorno.
    #[serde(default)]
    pub api_key: String,
    /// Clave BYOK opcional para OpenAI Realtime (o `OPENAI_API_KEY` del entorno).
    #[serde(default)]
    pub openai_api_key: String,
    #[serde(default = "default_openai_model")]
    pub openai_model: String,
    /// Endpoint y modelo local de Ollama para modo 100% offline (`$0`).
    #[serde(default = "default_ollama_url")]
    pub ollama_url: String,
    #[serde(default = "default_ollama_model")]
    pub ollama_model: String,
    /// Binario y modelo local de `whisper-cli` (whisper.cpp) para STT offline.
    #[serde(default = "default_whisper_bin")]
    pub whisper_bin: String,
    #[serde(default)]
    pub whisper_model: String,
    /// Silencia automáticamente el micrófono mientras el asistente reproduce audio (útil con altavoces).
    #[serde(default = "default_true")]
    pub speaker_echo_guard: bool,
    /// Permite a Voz en Vivo controlar tu escritorio y navegador directamente (Modo Dive In).
    #[serde(default = "default_true")]
    pub voice_computer_control: bool,
    /// Ejecuta reflejos locales instantáneos (<10ms) para "stop/para", scroll, atajos y abrir apps.
    #[serde(default = "default_true")]
    pub voice_fast_reflexes: bool,
    /// Envía frames JPEG diff-gated del escritorio (0 frames en reposo, con máscara de privacidad local).
    #[serde(default = "default_true")]
    pub screen_vision_enabled: bool,
    /// Modo Guía (solo señala y anota en pantalla sin hacer clics ni escribir).
    #[serde(default)]
    pub guide_only: bool,
    /// Modo Dry-Run (previsualiza cursor/objetivos sin inyectar clics ni teclado).
    #[serde(default)]
    pub dry_run: bool,
    /// Apps o títulos de ventana adicionales a enmascarar en negro antes de capturar pantalla.
    #[serde(default)]
    pub privacy_blackout_apps: Vec<String>,
}

fn default_model() -> String {
    DEFAULT_LIVE_MODEL.to_string()
}

fn default_openai_model() -> String {
    openai_realtime::DEFAULT_OPENAI_REALTIME_MODEL.to_string()
}

fn default_ollama_url() -> String {
    local_offline::DEFAULT_OLLAMA_URL.to_string()
}

fn default_ollama_model() -> String {
    local_offline::DEFAULT_OLLAMA_MODEL.to_string()
}

fn default_whisper_bin() -> String {
    "whisper-cli".to_string()
}

fn default_voice() -> String {
    "Fola".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for LiveVoiceConfig {
    fn default() -> Self {
        Self {
            backend: LiveVoiceBackend::GeminiLive,
            model: default_model(),
            voice_name: default_voice(),
            mode: LiveVoiceMode::PushToTalk,
            api_key: String::new(),
            openai_api_key: String::new(),
            openai_model: default_openai_model(),
            ollama_url: default_ollama_url(),
            ollama_model: default_ollama_model(),
            whisper_bin: default_whisper_bin(),
            whisper_model: String::new(),
            speaker_echo_guard: true,
            voice_computer_control: true,
            voice_fast_reflexes: true,
            screen_vision_enabled: true,
            guide_only: false,
            dry_run: false,
            privacy_blackout_apps: Vec::new(),
        }
    }
}

/// Eventos enviados por el motor Live Voice hacia la UI GPUI a través de `flume`.
#[derive(Debug, Clone)]
pub enum LiveVoiceEvent {
    StateChanged(LiveVoiceState),
    InputTranscript(String),
    OutputTranscript(String),
    ToolDispatched { tool: String, summary: String },
    Notice(String),
    Error(String),
}

/// Comandos de control enviados desde la UI hacia la sesión activa.
#[derive(Debug, Clone)]
pub enum LiveVoiceCommand {
    /// En modo PTT o mute manual: activa/pausa envío de audio y manda `audioStreamEnd` al pausar.
    SetMicActive(bool),
    /// Silencia/reactiva la reproducción de voz del asistente en los altavoces.
    SetSpeakerMuted(bool),
    SetMode(LiveVoiceMode),
    SetEchoGuard(bool),
    SetComputerControl(bool),
    SetScreenVision(bool),
    SetGuideOnly(bool),
    SetDryRun(bool),
    SetBlackoutApps(Vec<String>),
    SendText(String),
    UpdateContext {
        thread_id: Option<String>,
        working_dir: PathBuf,
        pc_control_enabled: bool,
    },
    Stop,
}

/// Contexto del chat activo que se inyecta en `dispatch_to_cockpit` y herramientas PC/navegador.
#[derive(Debug, Clone)]
pub struct LiveVoiceContext {
    pub thread_id: Option<String>,
    pub working_dir: PathBuf,
    pub pc_control_enabled: bool,
}

pub fn config_path() -> PathBuf {
    crate::skills::app_data_dir().join(LIVE_VOICE_CONFIG_FILE)
}

pub fn load_config() -> LiveVoiceConfig {
    load_config_from(&config_path())
}

pub fn load_config_from(path: &std::path::Path) -> LiveVoiceConfig {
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

pub fn save_config_to(path: &std::path::Path, cfg: &LiveVoiceConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("No se pudo crear carpeta config: {e}"))?;
    }
    let body = serde_json::to_string_pretty(cfg).map_err(|e| format!("Serialización config falló: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body).map_err(|e| format!("No se pudo guardar config temporal: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("No se pudo actualizar live_voice_config.json: {e}"))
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

/// Oculta la clave para mostrarla de forma segura en la interfaz (`AIza...9f2K`).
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

/// True when either a BYOK `GEMINI_API_KEY` or an active Managed Live Voice license is available.
pub fn has_voice_credentials(cfg: &LiveVoiceConfig) -> bool {
    resolve_api_key(cfg).is_ok() || crate::license::load_license().can_use_managed_voice()
}

pub use session::{LiveVoiceHandle, start_session};
