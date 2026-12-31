//! Voz en Vivo (Live Voice) nativa sobre Gemini Live API (`gemini-live-1`).
//!
//! Arquitectura modular (`<=300` líneas por archivo):
//! - [`protocol`]: cliente WebSocket (`BidiGenerateContent`), `setup`, barge-in, `goAway`, video adaptativo, tools `NON_BLOCKING`.
//! - [`audio`]: captura/reproducción PCM en tiempo real con `cpal` + downmix/resampler + ring buffer.
//! - [`screen_stream`]: captura diff-gated con máscara local de ventanas sensibles (0 frames en reposo).
//! - [`session`]: máquina de estados, reflejos `<10ms` con dedup, reconexión `sessionResumption` y eventos `flume`.

pub mod audio;
mod cdp_probe;
pub mod config;
pub mod dive_agent;
mod dive_agent_backend;
pub mod dive_router;
pub mod local_offline;
pub mod openai_realtime;
pub mod protocol;
pub mod resample;
pub mod screen_stream;
pub mod session;
pub mod tiny_asr_session;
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
    TinyAsr,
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
    /// Modo Dive In silencioso estilo Skydive: no responde hablando por altavoces, solo actúa en pantalla.
    #[serde(default = "default_true")]
    pub dive_in_silent: bool,
    /// Enruta las órdenes complejas de Dive In al agente inteligente activo de Cockpit (Claude/Codex/Gemini)
    /// en lugar de dejar que el modelo de voz improvise clics.
    #[serde(default = "default_true")]
    pub dive_in_delegate_to_agent: bool,
    /// Usa TinyASR (Telegram local `$0` ES+EN con Silero VAD y EOU) como motor de oído por defecto en Modo Dive In.
    #[serde(default = "default_true")]
    pub dive_in_use_tiny_asr: bool,
    /// Apps o títulos de ventana adicionales a enmascarar en negro antes de capturar pantalla.
    #[serde(default)]
    pub privacy_blackout_apps: Vec<String>,
}

pub(crate) fn default_model() -> String {
    DEFAULT_LIVE_MODEL.to_string()
}

fn default_openai_model() -> String {
    openai_realtime::DEFAULT_OPENAI_REALTIME_MODEL.to_string()
}

fn default_ollama_url() -> String {
    local_offline::default_ollama_url()
}

fn default_ollama_model() -> String {
    local_offline::DEFAULT_OLLAMA_MODEL.to_string()
}

fn default_whisper_bin() -> String {
    "whisper-cli".to_string()
}

pub(crate) fn default_voice() -> String {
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
            dive_in_silent: true,
            dive_in_delegate_to_agent: true,
            dive_in_use_tiny_asr: true,
            privacy_blackout_apps: Vec::new(),
        }
    }
}

/// Eventos enviados por el motor Live Voice hacia la UI GPUI a través de `flume`.
#[derive(Debug, Clone)]
pub enum LiveVoiceEvent {
    StateChanged(LiveVoiceState),
    InputPartial(String),
    InputTranscript(String),
    OutputTranscript(String),
    AudioLevel(f32),
    ModelDownloadProgress { file: String, pct: u8 },
    ToolDispatched { tool: String, summary: String },
    Notice(String),
    Error(String),
}

/// Turno reciente del chat activo mantenido en memoria para que Voz en Vivo pueda leerlo al instante.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveChatTurn {
    pub role: String,
    pub text: String,
    #[serde(default)]
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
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
    SetFastReflexes(bool),
    SetScreenVision(bool),
    SetGuideOnly(bool),
    SetDryRun(bool),
    SetDiveInSilent(bool),
    SetDiveInDelegateToAgent(bool),
    SetBlackoutApps(Vec<String>),
    /// Reanuda explícitamente el control de escritorio tras pausa humana o freno `Esc`.
    ResumePcControl,
    SendText(String),
    UpdateContext(Box<LiveVoiceContext>),
    Stop,
}

/// Contexto en vivo del chat activo que se inyecta en `read_active_chat`, `dispatch_to_cockpit`
/// y herramientas PC/navegador (sin lecturas obsoletas ni truncados agresivos).
#[derive(Debug, Clone, Default)]
pub struct LiveVoiceContext {
    pub thread_id: Option<String>,
    pub thread_title: Option<String>,
    pub working_dir: PathBuf,
    pub pc_control_enabled: bool,
    pub auto_open_mic: bool,
    pub active_thread_running: bool,
    pub composer_draft: String,
    pub recent_turns: Vec<LiveChatTurn>,
}

pub use config::{
    config_path, effective_conversational_backend, has_dive_in_credentials, has_voice_credentials,
    load_config, load_config_from, mask_api_key, missing_credentials_notice, resolve_api_key,
    resolve_api_key_with, save_config, save_config_to,
};
pub use session::{LiveVoiceHandle, start_session};
