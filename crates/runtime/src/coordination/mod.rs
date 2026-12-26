//! Coordinación multi-sesión entre procesos Cockpit/MCP independientes.
//!
//! Cada ejecución persiste su estado de forma atómica en `active_sessions/`, evita
//! colisiones de edición mediante *leases* temporales por archivo (`file_leases/`)
//! y permite mensajería ligera entre hilos y recibos de lectura "Guiar" (`peer_inbox/`).

mod leases;
mod messaging;
mod sessions;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub use leases::{
    acquire_file_lock, active_file_locks, release_all_locks_for_thread, release_file_lock,
};
pub use messaging::{mark_steer_seen, read_peer_messages, send_peer_message, take_steer_receipt};
pub use sessions::{
    active_sessions, begin, begin_with_pid, clean_subagent_prompt, clean_subagent_title, conflict,
    context, context_for_workspace, finish, finish_with_preview, heartbeat, observe,
    prune_stale_sessions, recent_delegated_sessions, record_file_touch, session, sessions,
};

/// Registro persistido de una ejecución activa o reciente de un agente/subagente.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveSession {
    pub run_id: String,
    pub thread_id: String,
    pub parent_run: Option<String>,
    pub title: String,
    pub working_dir: PathBuf,
    pub engine: String,
    pub model: String,
    pub pid: u32,
    pub started_at: i64,
    pub heartbeat_at: i64,
    pub active_files: Vec<String>,
    pub modified_files: Vec<String>,
    #[serde(default)]
    pub activity: Vec<String>,
    pub status: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    #[serde(default)]
    pub result_preview: Option<String>,
    #[serde(default)]
    pub prompt_text: String,
    #[serde(default)]
    pub thinking_text: String,
    #[serde(default)]
    pub response_text: String,
}

/// Bloqueo temporal exclusivo adquirido por `fs_patch` sobre un archivo normalizado.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileLease {
    pub file: String,
    pub owner_thread: String,
    pub owner_run: String,
    pub owner_model: String,
    pub acquired_at: i64,
    pub expires_at: i64,
}

/// Mensaje inter-hilo depositado en `peer_inbox/<thread>.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerMessage {
    pub id: String,
    pub from_thread: String,
    pub to_thread: String,
    pub kind: String,
    pub body: String,
    pub created_at: i64,
}

/// Acuse de recibo generado cuando un agente activo consume notas pendientes de "Guiar".
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteerReceipt {
    pub seen_at: i64,
    pub via: String,
    pub count: usize,
}
