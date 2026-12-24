//! Escritor asíncrono en segundo plano con debounce, deduplicación y espejo entre equipos.

use crate::skills::app_data_dir;

use super::io::{
    FNV1A_OFFSET_BASIS, FNV1A_PRIME, compact_state_for_disk, fnv1a_64, hash_turns,
    hash_workspace_state_with_turn_hashes, save_composer_draft,
};
use super::split_store::save_split_precompacted;
use super::sqlite_store::PersistentWorkspaceDb;
use super::types::SavedWorkspaceState;

enum BgPersistJob {
    Draft(String),
    AppSettings(Box<crate::app_settings::AppSettingsSnapshot>),
    Workspace(Box<SavedWorkspaceState>),
    FlushDurable(Box<SavedWorkspaceState>, Option<flume::Sender<()>>),
    HistoryEdit(Box<SavedWorkspaceState>, String, flume::Sender<Result<(), String>>),
}

fn bg_persist_sender() -> &'static std::sync::mpsc::Sender<BgPersistJob> {
    static TX: std::sync::OnceLock<std::sync::mpsc::Sender<BgPersistJob>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<BgPersistJob>();
        let _ = std::thread::Builder::new()
            .name("cockpit-persist".into())
            .spawn(move || {
                let mut last_draft_hash: Option<u64> = None;
                let mut thread_turn_cache: std::collections::HashMap<String, (usize, u64)> =
                    std::collections::HashMap::new();
                let mut persistent_db = PersistentWorkspaceDb::new();
                let mut index_backup_cache = super::backups::IndexBackupCache::default();
                let mut last_index_hash: Option<u64> = None;
                let mut last_durable_flush = std::time::Instant::now();
                let mut last_peer_mirror = std::time::Instant::now()
                    .checked_sub(std::time::Duration::from_secs(60))
                    .unwrap_or_else(std::time::Instant::now);
                let mut last_mirror_hash: Option<u64> = None;
                while let Ok(first) = rx.recv() {
                    let mut latest_draft: Option<String> = None;
                    let mut latest_settings: Option<Box<crate::app_settings::AppSettingsSnapshot>> =
                        None;
                    let mut latest_ws: Option<Box<SavedWorkspaceState>> = None;
                    let mut flush_durable = false;
                    let mut flush_acks: Vec<flume::Sender<()>> = Vec::new();
                    // A confirmed edit is a write barrier. Process all older
                    // snapshots first or supersede them, never coalesce past it.
                    let mut edit = None;
                    match first {
                        BgPersistJob::Draft(d) => latest_draft = Some(d),
                        BgPersistJob::AppSettings(s) => latest_settings = Some(s),
                        BgPersistJob::Workspace(w) => latest_ws = Some(w),
                        BgPersistJob::FlushDurable(w, ack) => {
                            latest_ws = Some(w);
                            flush_durable = true;
                            if let Some(tx) = ack {
                                flush_acks.push(tx);
                            }
                        }
                        BgPersistJob::HistoryEdit(w, id, tx) => {
                            latest_ws = Some(w);
                            edit = Some((id, tx));
                        }
                    }
                    // Ventana corta de coalescencia para no saturar SSDs casi llenos.
                    let low_disk = crate::resource_guard::is_low_disk_pressure();
                    let wait_ms = if latest_ws.is_some() {
                        if low_disk { 1500 } else { 700 }
                    } else if low_disk {
                        400
                    } else {
                        220
                    };
                    let deadline =
                        std::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
                    while edit.is_none() && !flush_durable {
                        let Some(rem) = deadline.checked_duration_since(std::time::Instant::now())
                        else {
                            break;
                        };
                        match rx.recv_timeout(rem) {
                            Ok(BgPersistJob::Draft(d)) => latest_draft = Some(d),
                            Ok(BgPersistJob::AppSettings(s)) => latest_settings = Some(s),
                            Ok(BgPersistJob::Workspace(w)) => latest_ws = Some(w),
                            Ok(BgPersistJob::FlushDurable(w, ack)) => {
                                latest_ws = Some(w);
                                flush_durable = true;
                                if let Some(tx) = ack {
                                    flush_acks.push(tx);
                                }
                            }
                            Ok(BgPersistJob::HistoryEdit(w, id, tx)) => {
                                latest_ws = Some(w);
                                edit = Some((id, tx));
                            }
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    while edit.is_none() && let Ok(next) = rx.try_recv() {
                        match next {
                            BgPersistJob::Draft(d) => latest_draft = Some(d),
                            BgPersistJob::AppSettings(s) => latest_settings = Some(s),
                            BgPersistJob::Workspace(w) => latest_ws = Some(w),
                            BgPersistJob::FlushDurable(w, ack) => {
                                latest_ws = Some(w);
                                flush_durable = true;
                                if let Some(tx) = ack {
                                    flush_acks.push(tx);
                                }
                            }
                            BgPersistJob::HistoryEdit(w, id, tx) => {
                                latest_ws = Some(w);
                                edit = Some((id, tx));
                            }
                        }
                    }
                    if let Some(d) = latest_draft {
                        let h = fnv1a_64(d.as_bytes());
                        if last_draft_hash != Some(h) {
                            save_composer_draft(&d);
                            last_draft_hash = Some(h);
                        }
                    }
                    if let Some(mut s) = latest_settings {
                        if s.subagent_effort_policy.trim().is_empty() {
                            s.subagent_effort_policy = crate::app_settings::load_snapshot_in(&app_data_dir())
                                .map(|prev| prev.subagent_effort_policy)
                                .filter(|v| !v.trim().is_empty())
                                .unwrap_or_else(|| "auto".to_string());
                        }
                        let _ = crate::app_settings::save_snapshot(&s);
                    }
                    if let Some(mut w) = latest_ws {
                        // Compactar una sola vez en sitio antes de calcular hashes, SQLite,
                        // espejo dividido JSONL y replicación a pares (0 clones de estado).
                        compact_state_for_disk(&mut w);
                        let turn_hashes: Vec<u64> =
                            w.threads.iter().map(|t| hash_turns(&t.turns)).collect();
                        let state_hash = hash_workspace_state_with_turn_hashes(&w, &turn_hashes);
                        if edit.is_none() && !flush_durable && last_index_hash == Some(state_hash) {
                            continue;
                        }
                        let durable = flush_durable
                            || edit.is_some()
                            || last_durable_flush.elapsed() >= std::time::Duration::from_secs(45);
                        let result = save_split_precompacted(
                            &app_data_dir(),
                            &w,
                            &turn_hashes,
                            durable,
                            Some(&mut thread_turn_cache),
                            Some(&mut persistent_db),
                            Some(&mut index_backup_cache),
                            edit.as_ref().map(|(id, _)| id.as_str()),
                        );
                        if durable {
                            last_durable_flush = std::time::Instant::now();
                        }
                        if result.is_ok() {
                            last_index_hash = Some(state_hash);
                        }
                        if let Some((_, tx)) = edit {
                            let _ = tx.send(result);
                        }
                        for ack in flush_acks.drain(..) {
                            let _ = ack.send(());
                        }

                        // Replicación en vivo anti-apagón hacia equipos emparejados (máx. cada 30s),
                        // reutilizando `turn_hashes` y moviendo `w.threads` ya compactados sin clonar.
                        let mirror_hash = turn_hashes.iter().fold(FNV1A_OFFSET_BASIS, |acc, &th| {
                            acc.wrapping_mul(FNV1A_PRIME) ^ th
                        });
                        if last_mirror_hash != Some(mirror_hash)
                            && last_peer_mirror.elapsed() >= std::time::Duration::from_secs(30)
                        {
                            let peers = crate::remote_client::load_peers();
                            if !peers.is_empty() {
                                last_mirror_hash = Some(mirror_hash);
                                last_peer_mirror = std::time::Instant::now();
                                let payload_threads = w.threads;
                                let _ = std::thread::Builder::new()
                                    .name("cockpit-peer-mirror".into())
                                    .spawn(move || {
                                        for peer in &peers {
                                            let _ = crate::remote_client::push_sync(
                                                peer,
                                                &payload_threads,
                                            );
                                        }
                                    });
                            }
                        }
                    }
                }
            });
        tx
    })
}

/// Guardado no bloqueante del borrador del compositor en el hilo de persistencia.
pub fn save_composer_draft_async(text: String) {
    let _ = bg_persist_sender().send(BgPersistJob::Draft(text));
}

/// Guardado no bloqueante y coalescido de `AppSettingsSnapshot` en el hilo de persistencia.
pub fn save_app_settings_async(snapshot: crate::app_settings::AppSettingsSnapshot) {
    let _ = bg_persist_sender().send(BgPersistJob::AppSettings(Box::new(snapshot)));
}

/// Guardado no bloqueante de la instantánea del espacio de trabajo en el hilo de persistencia.
pub fn save_workspace_state_async(state: SavedWorkspaceState) {
    let _ = bg_persist_sender().send(BgPersistJob::Workspace(Box::new(state)));
}

/// Guardado duradero inmediato en segundo plano sin bloquear el hilo de UI (p.ej. ocultar a la bandeja).
pub fn save_workspace_state_durable_async(state: SavedWorkspaceState) {
    let _ = bg_persist_sender().send(BgPersistJob::FlushDurable(Box::new(state), None));
}

/// Guardado duradero inmediato reutilizando `thread_turn_cache` con espera acotada para cierre limpio.
pub fn flush_workspace_state_durable(
    state: SavedWorkspaceState,
    timeout: std::time::Duration,
) -> bool {
    let (tx, rx) = flume::bounded(1);
    if let Err(std::sync::mpsc::SendError(BgPersistJob::FlushDurable(w, _))) =
        bg_persist_sender().send(BgPersistJob::FlushDurable(Box::new(state), Some(tx)))
    {
        super::split_store::save_workspace_state_durable(&w);
        return true;
    }
    rx.recv_timeout(timeout).is_ok()
}

/// Serialize a user-confirmed edit with the normal autosave writer.
pub fn save_history_edit_async(
    state: SavedWorkspaceState,
    thread_id: String,
) -> flume::Receiver<Result<(), String>> {
    let (tx, rx) = flume::bounded(1);
    let _ = bg_persist_sender().send(BgPersistJob::HistoryEdit(Box::new(state), thread_id, tx));
    rx
}
