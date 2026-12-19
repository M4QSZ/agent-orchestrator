//! Escritor asíncrono en segundo plano con debounce, deduplicación y espejo entre equipos.

use crate::skills::app_data_dir;

use super::io::{compact_state_for_disk, fnv1a_64, hash_turns, save_composer_draft};
use super::split_store::save_split_with_edit;
use super::types::SavedWorkspaceState;

struct Fnv1aWriter(u64);

impl std::io::Write for Fnv1aWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for &b in buf {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn hash_workspace_state(state: &SavedWorkspaceState) -> u64 {
    let mut hasher = Fnv1aWriter(0xcbf29ce484222325);
    let _ = serde_json::to_writer(&mut hasher, state);
    hasher.0
}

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
                    if let Some(w) = latest_ws {
                        let state_hash = hash_workspace_state(&w);
                        if edit.is_none() && !flush_durable && last_index_hash == Some(state_hash) {
                            continue;
                        }
                        let durable = flush_durable
                            || edit.is_some()
                            || last_durable_flush.elapsed() >= std::time::Duration::from_secs(30);
                        let result = save_split_with_edit(
                            &app_data_dir(),
                            &w,
                            durable,
                            Some(&mut thread_turn_cache),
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

                        // Replicación en vivo anti-apagón hacia equipos emparejados (máx. cada 30s).
                        let mirror_hash = w
                            .threads
                            .iter()
                            .fold(0xcbf29ce484222325u64, |acc, t| {
                                acc.wrapping_mul(0x100000001b3) ^ hash_turns(&t.turns)
                            });
                        if last_mirror_hash != Some(mirror_hash)
                            && last_peer_mirror.elapsed() >= std::time::Duration::from_secs(30)
                        {
                            let peers = crate::remote_client::load_peers();
                            if !peers.is_empty() {
                                last_mirror_hash = Some(mirror_hash);
                                last_peer_mirror = std::time::Instant::now();
                                let mut snap_threads = w.threads.clone();
                                let mut tmp_ws = SavedWorkspaceState {
                                    threads: std::mem::take(&mut snap_threads),
                                    ..Default::default()
                                };
                                compact_state_for_disk(&mut tmp_ws);
                                let payload_threads = tmp_ws.threads;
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
