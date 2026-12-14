//! Tipos públicos del ejecutor de agentes y aislamiento de variables proxy internas de Cockpit.

use orchestrator_core::{AgentId, AgentKind, AgentLaunchSpec};
use tokio::sync::mpsc;

#[cfg(target_os = "windows")]
pub(super) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const PROXY_KEYS: [&str; 6] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
];

pub fn uses_cockpit_proxy(kind: AgentKind) -> bool {
    matches!(
        kind,
        AgentKind::ClaudeCode | AgentKind::CodexCli | AgentKind::Antigravity
    )
}

fn is_cockpit_proxy(value: &str) -> bool {
    let value = value.trim().trim_end_matches('/');
    let endpoint = value
        .split_once("://")
        .map_or(value, |(_, endpoint)| endpoint);
    matches!(
        endpoint,
        "127.0.0.1:18080" | "localhost:18080" | "127.0.0.1:18081" | "localhost:18081"
    )
}

pub(crate) fn cockpit_proxy_keys(
    mut lookup: impl FnMut(&str) -> Option<String>,
) -> Vec<&'static str> {
    PROXY_KEYS
        .into_iter()
        .filter(|key| lookup(key).as_deref().is_some_and(is_cockpit_proxy))
        .collect()
}

pub(super) fn proxy_changes(
    spec: &AgentLaunchSpec,
    lookup: impl FnMut(&str) -> Option<String>,
) -> Vec<(&'static str, Option<String>)> {
    if !uses_cockpit_proxy(spec.kind) {
        return cockpit_proxy_keys(lookup)
            .into_iter()
            .map(|key| (key, None))
            .collect();
    }
    let Some(proxy) = &spec.proxy_url else {
        return Vec::new();
    };
    ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"]
        .into_iter()
        .map(|key| (key, Some(proxy.clone())))
        .chain(
            ["NO_PROXY", "no_proxy"]
                .into_iter()
                .map(|key| (key, Some("localhost,127.0.0.1,::1".into()))),
        )
        .collect()
}

pub(super) fn inherited_proxy_value(spec: &AgentLaunchSpec, key: &str) -> Option<String> {
    spec.env
        .iter()
        .rev()
        .find(|(name, _)| {
            if cfg!(windows) {
                name.eq_ignore_ascii_case(key)
            } else {
                name == key
            }
        })
        .map(|(_, value)| value.clone())
        .or_else(|| std::env::var(key).ok())
}

/// Comandos de control enviados a una sesión activa de agente.
#[derive(Debug)]
pub enum AgentInputCommand {
    SendLine(String),
    Resize { rows: u16, cols: u16 },
    Interrupt,
    Kill,
}

/// Manejador mantenido por el orquestador para controlar un subproceso de agente vivo.
pub struct RunningAgent {
    pub id: AgentId,
    pub kind: AgentKind,
    pub input_tx: mpsc::Sender<AgentInputCommand>,
}

/// Resultado de una ejecución síncrona de subagente invocada vía `cockpit_delegate_agent`.
#[derive(Debug, Clone, Default)]
pub struct DelegatedResult {
    pub output: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: Option<f64>,
    pub exit_code: Option<i32>,
    pub modified_files: Vec<String>,
    pub analyzed_files: Vec<String>,
    pub tool_steps: Vec<String>,
    pub diff_summary: Option<String>,
    /// Nombres canónicos de herramientas invocadas en orden (telemetría de trayectoria).
    pub tool_names: Vec<String>,
    pub tool_failures: u32,
    pub thinking_chars: usize,
    pub thinking_aborted: bool,
    pub loop_aborted: bool,
    pub timed_out: bool,
    /// Avisos no fatales de admisión de recursos (p. ej. espera de RAM o puente exclusivo).
    pub runtime_warnings: Vec<String>,
}
