//! Auto-enrutamiento `/offload` (`resource_guard` + `remote_client`), **Modo Juego**,
//! inspector de progreso entre chats (local + remoto) y auto-detector multiplataforma de `sccache`.
//!
//! Estructura del módulo:
//! - [`mod.rs`]: persistencia de Modo Juego, telemetría `PeerHealth`, tipos de decisión y `sccache`.
//! - [`decision`]: heurísticas puras para decidir ejecución local vs. derivación a equipo remoto.
//! - [`dispatch`]: selección de par remoto y envío de prompts (`dispatch_to_peer*`).
//! - [`inspector`]: inspección compacta de chats locales, remotos y seguimiento `watch_chat`.

mod decision;
mod dispatch;
mod inspector;
mod local_control;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::remote_client;
use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

pub use decision::{
    evaluate_offload, evaluate_offload_detailed, evaluate_offload_with, is_heavy_offloadable_task,
};
pub use dispatch::{dispatch_to_peer, dispatch_to_peer_ex};
pub use inspector::{digest_local_chats, inspect_local_chats, inspect_remote_chats, watch_chat};
pub use local_control::{
    LocalBatchItem, LocalChatAction, LocalDispatchRequest, MAX_LOCAL_BATCH_ITEMS, dispatch_local,
    dispatch_local_batch, dispatch_local_dive_in, dispatch_local_with_owner,
    drain_local_dispatches, local_dispatch_dir, steer_local, stop_local,
};

const GAME_MODE_FILE: &str = "game_mode.json";
const GAME_MODE_ROUTING_FILE: &str = "game_mode_routing.json";

/// Configuración granular de **Modo Juego · IA remota**: qué fases delegar,
/// a qué equipo emparejado y con qué modelo preferido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameModeRoutingConfig {
    /// Delegar lectura, búsqueda y análisis de archivos a la máquina remota.
    pub delegate_read: bool,
    /// Delegar edición y escritura de código a la máquina remota.
    pub delegate_edit: bool,
    /// Delegar ejecución de terminal, compilación y pruebas a la máquina remota.
    pub delegate_execute: bool,
    /// ID del equipo destino emparejado (`None` = elegir automáticamente el mejor par).
    pub target_peer_id: Option<String>,
    /// ID o etiqueta del modelo remoto preferido (`None` = automático / modelo actual).
    pub target_model: Option<String>,
}

impl Default for GameModeRoutingConfig {
    fn default() -> Self {
        Self {
            delegate_read: true,
            delegate_edit: true,
            delegate_execute: true,
            target_peer_id: None,
            target_model: None,
        }
    }
}

impl GameModeRoutingConfig {
    pub fn any_scope_enabled(&self) -> bool {
        self.delegate_read || self.delegate_edit || self.delegate_execute
    }
}

/// Carga la configuración de enrutamiento remoto de Modo Juego.
pub fn load_game_mode_routing() -> GameModeRoutingConfig {
    std::fs::read(app_data_dir().join(GAME_MODE_ROUTING_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<GameModeRoutingConfig>(&b).ok())
        .unwrap_or_default()
}

/// Guarda la configuración de enrutamiento remoto de Modo Juego de forma atómica.
pub fn save_game_mode_routing(cfg: &GameModeRoutingConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    atomic_write_bytes(&app_data_dir().join(GAME_MODE_ROUTING_FILE), &bytes)
}

/// Indica si **Modo Juego** (derivar prompts y tareas pesadas a un equipo remoto emparejado)
/// está activo.
pub fn is_game_mode() -> bool {
    std::fs::read(app_data_dir().join(GAME_MODE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<bool>(&b).ok())
        .unwrap_or(false)
}

/// Persiste **Modo Juego** de forma atómica para mantener sincronizadas la UI y las herramientas MCP.
pub fn set_game_mode(enabled: bool) -> Result<(), String> {
    let bytes = serde_json::to_vec(&enabled).map_err(|e| e.to_string())?;
    atomic_write_bytes(&app_data_dir().join(GAME_MODE_FILE), &bytes)
}

/// Extrae el porcentaje `RAM XX%` de la etiqueta `state.resources` de un par remoto
/// (por ejemplo, `"CPU 18% · RAM 42% (3.2 GB)..."`).
pub fn parse_resources_ram_pct(resources: &str) -> Option<f32> {
    let idx = resources.find("RAM ")?;
    let rest = &resources[idx + 4..];
    let pct_str: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if pct_str.is_empty() {
        return None;
    }
    pct_str
        .parse::<f32>()
        .ok()
        .filter(|v| (0.0..=100.0).contains(v))
}

/// Estado instantáneo de salud y carga de un equipo remoto emparejado.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeerHealth {
    pub id: String,
    pub label: String,
    pub origin: String,
    pub trusted: bool,
    pub online: bool,
    pub ram_pct: Option<f32>,
    pub running_threads: usize,
    pub queued_threads: usize,
    pub resources: String,
}

/// Consulta `/v1/state` en cada equipo remoto emparejado para recopilar uso de RAM y carga activa.
pub fn list_peers_health() -> Vec<PeerHealth> {
    remote_client::load_peers()
        .into_iter()
        .map(|peer| match remote_client::state(&peer) {
            Ok(state) => {
                let ram_pct = parse_resources_ram_pct(&state.resources);
                let running_threads = state.threads.iter().filter(|t| t.running).count();
                let queued_threads = state.threads.iter().map(|t| t.queued).sum();
                PeerHealth {
                    id: peer.id,
                    label: peer.label,
                    origin: peer.origin,
                    trusted: peer.trusted,
                    online: true,
                    ram_pct,
                    running_threads,
                    queued_threads,
                    resources: state.resources,
                }
            }
            Err(_) => PeerHealth {
                id: peer.id,
                label: peer.label,
                origin: peer.origin,
                trusted: peer.trusted,
                online: false,
                ram_pct: None,
                running_threads: 0,
                queued_threads: 0,
                resources: String::new(),
            },
        })
        .collect()
}

/// Decisión tomada por el evaluador de descarga de trabajo (`/offload`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum OffloadDecision {
    RunLocal {
        cpu_pct: f32,
        ram_used_pct: f32,
        reason: String,
    },
    OffloadToPeer {
        peer_id: String,
        peer_label: String,
        peer_origin: String,
        cpu_pct: f32,
        ram_used_pct: f32,
        reason: String,
    },
}

/// Detecta si `sccache` está instalado en `PATH`, Homebrew (`/opt/homebrew/bin`, `/usr/local/bin`)
/// o `$CARGO_HOME/bin` para configurar `RUSTC_WRAPPER` de forma oportunista en Windows, macOS y Linux.
/// Resultado cacheado con `OnceLock` (fuera de tests) para evitar escanear `PATH` en cada comando.
pub fn detect_sccache_path() -> Option<String> {
    if let Ok(existing) = std::env::var("RUSTC_WRAPPER")
        && !existing.trim().is_empty()
    {
        return Some(existing);
    }
    if cfg!(test) {
        return detect_sccache_path_uncached();
    }
    static CACHE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    CACHE.get_or_init(detect_sccache_path_uncached).clone()
}

fn detect_sccache_path_uncached() -> Option<String> {
    let exe_name = if cfg!(windows) {
        "sccache.exe"
    } else {
        "sccache"
    };
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(exe_name);
            if cand.is_file() {
                return Some(cand.to_string_lossy().into_owned());
            }
        }
    }
    #[cfg(target_os = "macos")]
    for brew_dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let cand = PathBuf::from(brew_dir).join(exe_name);
        if cand.is_file() {
            return Some(cand.to_string_lossy().into_owned());
        }
    }
    let home_bin = std::env::var("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|_| {
            std::env::var("USERPROFILE")
                .or_else(|_| std::env::var("HOME"))
                .map(|h| PathBuf::from(h).join(".cargo"))
        })
        .ok()
        .map(|base| base.join("bin").join(exe_name));
    home_bin
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}
