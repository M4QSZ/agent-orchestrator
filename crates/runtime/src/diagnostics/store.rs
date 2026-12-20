//! Persistencia atómica del registro `diagnostics.jsonl` en el directorio de datos de Cockpit.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::skills::app_data_dir;

use super::{Entry, reclassify, redact_entry};

const FILE: &str = "diagnostics.jsonl";
const KEEP: usize = 200;
static WRITE_LOCK: Mutex<()> = Mutex::new(());

enum DiagIoJob {
    Append(Box<Entry>),
    QueueRecovery(orchestrator_core::AgentId, Box<Entry>),
    ClearRecovery(orchestrator_core::AgentId),
}

fn diag_io_sender() -> &'static std::sync::mpsc::Sender<DiagIoJob> {
    static TX: OnceLock<std::sync::mpsc::Sender<DiagIoJob>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<DiagIoJob>();
        let _ = std::thread::Builder::new()
            .name("cockpit-diag-io".into())
            .spawn(move || {
                for job in rx {
                    match job {
                        DiagIoJob::Append(entry) => {
                            let _ = append(&entry);
                        }
                        DiagIoJob::QueueRecovery(id, entry) => {
                            super::recovery::queue_recovery(id, &entry);
                        }
                        DiagIoJob::ClearRecovery(id) => {
                            super::recovery::clear_recovery(id);
                        }
                    }
                }
            });
        tx
    })
}

/// Persiste una entrada de diagnóstico en segundo plano sin bloquear el hilo de UI.
pub fn append_async(entry: Entry) {
    let _ = diag_io_sender().send(DiagIoJob::Append(Box::new(entry)));
}

pub fn queue_recovery_async(id: orchestrator_core::AgentId, entry: Entry) {
    let _ = diag_io_sender().send(DiagIoJob::QueueRecovery(id, Box::new(entry)));
}

pub fn clear_recovery_async(id: orchestrator_core::AgentId) {
    let _ = diag_io_sender().send(DiagIoJob::ClearRecovery(id));
}

/// Añade una entrada saneada al final del archivo manteniendo un máximo de `KEEP` registros.
pub fn append(entry: &Entry) -> Result<(), String> {
    crate::incident_inbox::diagnostic(entry);
    let _guard = WRITE_LOCK.lock().map_err(|e| e.to_string())?;
    let mut all = load_recent(KEEP - 1);
    all.push(redact_entry(entry));
    save_entries(&path(), &all)
}

/// Carga hasta `limit` entradas recientes en orden cronológico (más antigua primero).
pub fn load_recent(limit: usize) -> Vec<Entry> {
    let text = std::fs::read_to_string(app_data_dir().join(FILE)).unwrap_or_default();
    let all: Vec<Entry> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let skip = all.len().saturating_sub(limit);
    all.into_iter().skip(skip).collect()
}

/// Vacía el historial persistido de diagnósticos.
pub fn clear() -> Result<(), String> {
    let _guard = WRITE_LOCK.lock().map_err(|e| e.to_string())?;
    save_entries(&path(), &[])
}

/// Elimina una entrada puntual del historial persistido.
pub fn delete(entry: &Entry) -> Result<(), String> {
    let _guard = WRITE_LOCK.lock().map_err(|e| e.to_string())?;
    delete_from(&path(), entry)
}

pub(super) fn delete_from(path: &Path, entry: &Entry) -> Result<(), String> {
    let mut entries = match std::fs::read_to_string(path) {
        Ok(text) => text
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect::<Vec<Entry>>(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.to_string()),
    };
    if let Some(index) = entries.iter().rposition(|saved| {
        if saved.category == entry.category {
            return saved == entry;
        }
        let mut normalized = saved.clone();
        normalized.category = reclassify(saved).unwrap_or(saved.category);
        &normalized == entry
    }) {
        entries.remove(index);
        save_entries(path, &entries)?;
    }
    Ok(())
}

pub(super) fn save_entries(path: &Path, entries: &[Entry]) -> Result<(), String> {
    let mut body = String::new();
    for entry in entries {
        body.push_str(&serde_json::to_string(entry).map_err(|error| error.to_string())?);
        body.push('\n');
    }
    crate::workspace_state::atomic_write_bytes(path, body.as_bytes())
}

/// Ruta absoluta al archivo `diagnostics.jsonl` en el directorio de datos de la app.
pub fn path() -> PathBuf {
    app_data_dir().join(FILE)
}
