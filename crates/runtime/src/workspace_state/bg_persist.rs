//! Escritor asíncrono en segundo plano con debounce, deduplicación, cero copias y espejo entre equipos.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::SystemTime;

use crate::skills::app_data_dir;

use super::io::{
    FNV1A_OFFSET_BASIS, FNV1A_PRIME, compact_state_for_disk, fnv1a_64,
    hash_workspace_state_with_turn_hashes, save_composer_draft,
};
use super::shared_snapshot::{
    PendingWsPayload, SharedThreadTurns, SharedWorkspaceSnapshot, ThreadTurnsRef,
    coalesce_pending_ws, hash_shared_turns_detailed, hash_turns_detailed,
    invalidate_persisted_turn_ack, update_persisted_ui_acks,
};
use super::split_store::save_split_shared;
use super::sqlite_store::{PersistentWorkspaceDb, workspace_db_path_in};
use super::types::{SavedThread, SavedWorkspaceState};

enum BgPersistJob {
    Draft(String),
    AppSettings(Box<crate::app_settings::AppSettingsSnapshot>),
    Workspace(Box<SavedWorkspaceState>),
    FlushDurable(Box<SavedWorkspaceState>, Option<flume::Sender<()>>),
    SharedWorkspace(Box<SharedWorkspaceSnapshot>),
    SharedFlushDurable(Box<SharedWorkspaceSnapshot>, Option<flume::Sender<()>>),
    HistoryEdit(
        Box<SavedWorkspaceState>,
        String,
        flume::Sender<Result<(), String>>,
    ),
}

#[derive(Default)]
struct PersistBatch {
    latest_draft: Option<String>,
    latest_settings: Option<Box<crate::app_settings::AppSettingsSnapshot>>,
    latest_ws: Option<PendingWsPayload>,
    flush_durable: bool,
    flush_acks: Vec<flume::Sender<()>>,
    edit: Option<(String, flume::Sender<Result<(), String>>)>,
}

impl PersistBatch {
    fn absorb(&mut self, job: BgPersistJob) {
        match job {
            BgPersistJob::Draft(d) => self.latest_draft = Some(d),
            BgPersistJob::AppSettings(s) => self.latest_settings = Some(s),
            BgPersistJob::Workspace(w) => {
                coalesce_pending_ws(&mut self.latest_ws, PendingWsPayload::Owned(w));
            }
            BgPersistJob::FlushDurable(w, ack) => {
                coalesce_pending_ws(&mut self.latest_ws, PendingWsPayload::Owned(w));
                self.flush_durable = true;
                if let Some(tx) = ack {
                    self.flush_acks.push(tx);
                }
            }
            BgPersistJob::SharedWorkspace(s) => {
                coalesce_pending_ws(&mut self.latest_ws, PendingWsPayload::Shared(s));
            }
            BgPersistJob::SharedFlushDurable(s, ack) => {
                coalesce_pending_ws(&mut self.latest_ws, PendingWsPayload::Shared(s));
                self.flush_durable = true;
                if let Some(tx) = ack {
                    self.flush_acks.push(tx);
                }
            }
            BgPersistJob::HistoryEdit(w, id, tx) => {
                self.latest_ws = Some(PendingWsPayload::Owned(w));
                self.edit = Some((id, tx));
            }
        }
    }
}

fn file_mtime_len(path: &std::path::Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn spawn_peer_mirror(peers: Vec<crate::remote_client::Peer>, payload_threads: Vec<SavedThread>) {
    let _ = std::thread::Builder::new()
        .name("cockpit-peer-mirror".into())
        .spawn(move || {
            for peer in &peers {
                let _ = crate::remote_client::push_sync(peer, &payload_threads);
            }
        });
}

fn bg_persist_sender() -> &'static std::sync::mpsc::Sender<BgPersistJob> {
    static TX: OnceLock<std::sync::mpsc::Sender<BgPersistJob>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<BgPersistJob>();
        let _ = std::thread::Builder::new()
            .name("cockpit-persist".into())
            .spawn(move || {
                let mut last_draft_hash: Option<u64> = None;
                let mut last_settings_hash: Option<u64> = None;
                let mut cached_subagent_policy: Option<(Option<(SystemTime, u64)>, String)> = None;
                let mut thread_turn_cache: HashMap<String, (usize, u64)> = HashMap::new();
                let mut last_known_thread_hash: HashMap<String, u64> = HashMap::new();
                let mut persistent_db = PersistentWorkspaceDb::new();
                let mut index_backup_cache = super::backups::IndexBackupCache::default();
                let mut last_index_hash: Option<u64> = None;
                let mut last_durable_state_hash: Option<u64> = None;
                let mut last_durable_flush = std::time::Instant::now();
                let mut last_peer_mirror = std::time::Instant::now()
                    .checked_sub(std::time::Duration::from_secs(60))
                    .unwrap_or_else(std::time::Instant::now);
                let mut last_mirror_hash: Option<u64> = None;

                while let Ok(first) = rx.recv() {
                    let mut batch = PersistBatch::default();
                    batch.absorb(first);

                    // Ventana corta de coalescencia para no saturar SSDs casi llenos.
                    let low_disk = crate::resource_guard::is_low_disk_pressure();
                    let wait_ms = if batch.latest_ws.is_some() {
                        if low_disk { 1500 } else { 700 }
                    } else if low_disk {
                        400
                    } else {
                        220
                    };
                    let deadline =
                        std::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
                    while batch.edit.is_none() && !batch.flush_durable {
                        let Some(rem) = deadline.checked_duration_since(std::time::Instant::now())
                        else {
                            break;
                        };
                        match rx.recv_timeout(rem) {
                            Ok(job) => batch.absorb(job),
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                            | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    while batch.edit.is_none() && let Ok(next) = rx.try_recv() {
                        batch.absorb(next);
                    }

                    if let Some(d) = batch.latest_draft {
                        let h = fnv1a_64(d.as_bytes());
                        if last_draft_hash != Some(h) {
                            save_composer_draft(&d);
                            last_draft_hash = Some(h);
                        }
                    }
                    if let Some(mut s) = batch.latest_settings {
                        let data_dir = app_data_dir();
                        let snap_path = data_dir.join("ui_settings_snapshot.json");
                        if s.subagent_effort_policy.trim().is_empty() {
                            let stamp = file_mtime_len(&snap_path);
                            let policy = match cached_subagent_policy.as_ref() {
                                Some((prev_stamp, val)) if *prev_stamp == stamp => val.clone(),
                                _ => {
                                    let loaded = crate::app_settings::load_snapshot_in(&data_dir)
                                        .map(|prev| prev.subagent_effort_policy)
                                        .filter(|v| !v.trim().is_empty())
                                        .unwrap_or_else(|| "auto".to_string());
                                    cached_subagent_policy = Some((stamp, loaded.clone()));
                                    loaded
                                }
                            };
                            s.subagent_effort_policy = policy;
                        }
                        let sh = serde_json::to_vec(&s)
                            .map(|b| fnv1a_64(&b))
                            .unwrap_or(0);
                        if (last_settings_hash != Some(sh) || !snap_path.is_file())
                            && crate::app_settings::save_snapshot(&s).is_ok()
                        {
                            last_settings_hash = Some(sh);
                            cached_subagent_policy = Some((
                                file_mtime_len(&snap_path),
                                s.subagent_effort_policy.clone(),
                            ));
                        }
                    }

                    let Some(payload) = batch.latest_ws else {
                        continue;
                    };
                    let data_dir = app_data_dir();
                    let flush_durable = batch.flush_durable;
                    let edit = batch.edit;
                    let mut flush_acks = batch.flush_acks;

                    match payload {
                        PendingWsPayload::Owned(mut w) => {
                            compact_state_for_disk(&mut w);
                            let detailed: Vec<(Vec<u64>, u64)> = w
                                .threads
                                .iter()
                                .map(|t| hash_turns_detailed(&t.turns))
                                .collect();
                            let turn_hashes: Vec<u64> =
                                detailed.iter().map(|(_, agg)| *agg).collect();
                            let state_hash =
                                hash_workspace_state_with_turn_hashes(&w, &turn_hashes);
                            let already_durable = edit.is_none()
                                && flush_durable
                                && last_durable_state_hash == Some(state_hash)
                                && data_dir.join("workspace_index.json").is_file()
                                && workspace_db_path_in(&data_dir).is_file();
                            if (edit.is_none()
                                && !flush_durable
                                && last_index_hash == Some(state_hash))
                                || already_durable
                            {
                                for ack in flush_acks.drain(..) {
                                    let _ = ack.send(());
                                }
                                continue;
                            }
                            let durable = flush_durable
                                || edit.is_some()
                                || last_durable_flush.elapsed()
                                    >= std::time::Duration::from_secs(45);
                            let turns_refs: Vec<ThreadTurnsRef<'_>> = w
                                .threads
                                .iter()
                                .map(|t| ThreadTurnsRef::Owned(&t.turns))
                                .collect();
                            let per_refs: Vec<Option<&[u64]>> = detailed
                                .iter()
                                .map(|(v, _)| Some(v.as_slice()))
                                .collect();
                            let agg_opts: Vec<Option<u64>> =
                                turn_hashes.iter().copied().map(Some).collect();
                            let res = save_split_shared(
                                &data_dir,
                                &w,
                                &turns_refs,
                                &per_refs,
                                &agg_opts,
                                durable,
                                Some(&mut thread_turn_cache),
                                Some(&mut persistent_db),
                                Some(&mut index_backup_cache),
                                edit.as_ref().map(|(id, _)| id.as_str()),
                            );
                            if durable {
                                last_durable_flush = std::time::Instant::now();
                            }
                            if res.is_ok() {
                                last_index_hash = Some(state_hash);
                                if durable {
                                    last_durable_state_hash = Some(state_hash);
                                }
                                let live: HashSet<&str> =
                                    w.threads.iter().map(|t| t.id.as_str()).collect();
                                last_known_thread_hash.retain(|k, _| live.contains(k.as_str()));
                                for (th, &h) in w.threads.iter().zip(&turn_hashes) {
                                    last_known_thread_hash.insert(th.id.clone(), h);
                                }
                            }
                            if let Some((_, tx)) = edit {
                                let _ = tx.send(res.map(|_| ()));
                            }
                            for ack in flush_acks.drain(..) {
                                let _ = ack.send(());
                            }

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
                                    spawn_peer_mirror(peers, w.threads);
                                }
                            }
                        }
                        PendingWsPayload::Shared(shared_ws) => {
                            let mut per_storage: Vec<Option<Vec<u64>>> =
                                Vec::with_capacity(shared_ws.ws.threads.len());
                            let mut agg_opts: Vec<Option<u64>> =
                                Vec::with_capacity(shared_ws.ws.threads.len());
                            let mut turn_hashes_for_state: Vec<u64> =
                                Vec::with_capacity(shared_ws.ws.threads.len());
                            for (th, st) in shared_ws
                                .ws
                                .threads
                                .iter()
                                .zip(shared_ws.thread_turns.iter())
                            {
                                match st {
                                    SharedThreadTurns::Provided { turns, .. } => {
                                        let (per, agg) = hash_shared_turns_detailed(turns);
                                        per_storage.push(Some(per));
                                        agg_opts.push(Some(agg));
                                        turn_hashes_for_state.push(agg);
                                    }
                                    SharedThreadTurns::Unchanged { ui_fp, .. } => {
                                        per_storage.push(None);
                                        agg_opts.push(None);
                                        let known = last_known_thread_hash
                                            .get(&th.id)
                                            .copied()
                                            .unwrap_or(*ui_fp);
                                        turn_hashes_for_state.push(known);
                                    }
                                }
                            }
                            let state_hash = hash_workspace_state_with_turn_hashes(
                                &shared_ws.ws,
                                &turn_hashes_for_state,
                            );
                            let already_durable = flush_durable
                                && last_durable_state_hash == Some(state_hash)
                                && data_dir.join("workspace_index.json").is_file()
                                && workspace_db_path_in(&data_dir).is_file();
                            if (!flush_durable && last_index_hash == Some(state_hash))
                                || already_durable
                            {
                                for ack in flush_acks.drain(..) {
                                    let _ = ack.send(());
                                }
                                continue;
                            }
                            let durable = flush_durable
                                || last_durable_flush.elapsed()
                                    >= std::time::Duration::from_secs(45);
                            let turns_refs: Vec<ThreadTurnsRef<'_>> = shared_ws
                                .thread_turns
                                .iter()
                                .map(|st| match st {
                                    SharedThreadTurns::Provided { turns, .. } => {
                                        ThreadTurnsRef::Shared(turns.as_slice())
                                    }
                                    SharedThreadTurns::Unchanged { turn_count, .. } => {
                                        ThreadTurnsRef::Unchanged {
                                            turn_count: *turn_count,
                                        }
                                    }
                                })
                                .collect();
                            let per_refs: Vec<Option<&[u64]>> =
                                per_storage.iter().map(|o| o.as_deref()).collect();
                            let res = save_split_shared(
                                &data_dir,
                                &shared_ws.ws,
                                &turns_refs,
                                &per_refs,
                                &agg_opts,
                                durable,
                                Some(&mut thread_turn_cache),
                                Some(&mut persistent_db),
                                Some(&mut index_backup_cache),
                                None,
                            );
                            if durable {
                                last_durable_flush = std::time::Instant::now();
                            }
                            if let Ok(outcome) = res {
                                last_index_hash = Some(state_hash);
                                if durable {
                                    last_durable_state_hash = Some(state_hash);
                                }
                                let live: HashSet<&str> =
                                    shared_ws.ws.threads.iter().map(|t| t.id.as_str()).collect();
                                last_known_thread_hash.retain(|k, _| live.contains(k.as_str()));
                                for (th, agg) in shared_ws.ws.threads.iter().zip(agg_opts.iter()) {
                                    if let Some(h) = *agg {
                                        last_known_thread_hash.insert(th.id.clone(), h);
                                    }
                                }
                                update_persisted_ui_acks(
                                    &shared_ws.ws,
                                    &shared_ws.thread_turns,
                                    outcome.needs_full_resync,
                                );
                            }
                            for ack in flush_acks.drain(..) {
                                let _ = ack.send(());
                            }

                            let mirror_hash = turn_hashes_for_state.iter().fold(
                                FNV1A_OFFSET_BASIS,
                                |acc, &th| acc.wrapping_mul(FNV1A_PRIME) ^ th,
                            );
                            if last_mirror_hash != Some(mirror_hash)
                                && last_peer_mirror.elapsed() >= std::time::Duration::from_secs(30)
                            {
                                let peers = crate::remote_client::load_peers();
                                if !peers.is_empty() {
                                    last_mirror_hash = Some(mirror_hash);
                                    last_peer_mirror = std::time::Instant::now();
                                    let mut payload_threads = shared_ws.ws.threads;
                                    for (th, st) in payload_threads
                                        .iter_mut()
                                        .zip(shared_ws.thread_turns.into_iter())
                                    {
                                        th.turns = match st {
                                            SharedThreadTurns::Provided { turns, .. } => turns
                                                .iter()
                                                .map(|t| (*t.turn).clone())
                                                .collect(),
                                            SharedThreadTurns::Unchanged { .. } => persistent_db
                                                .load_thread_turns(&data_dir, &th.id)
                                                .unwrap_or_default(),
                                        };
                                    }
                                    spawn_peer_mirror(peers, payload_threads);
                                }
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

/// Guardado no bloqueante cero-copia (`Arc<SavedTurn>`) de la instantánea del espacio de trabajo.
pub fn save_shared_workspace_state_async(state: SharedWorkspaceSnapshot) {
    let _ = bg_persist_sender().send(BgPersistJob::SharedWorkspace(Box::new(state)));
}

/// Guardado duradero inmediato en segundo plano sin bloquear el hilo de UI (p.ej. ocultar a la bandeja).
pub fn save_workspace_state_durable_async(state: SavedWorkspaceState) {
    let _ = bg_persist_sender().send(BgPersistJob::FlushDurable(Box::new(state), None));
}

/// Guardado duradero inmediato cero-copia (`sync_all` + SQLite `FULL`) sin bloquear el hilo de UI.
pub fn save_shared_workspace_state_durable_async(state: SharedWorkspaceSnapshot) {
    let _ = bg_persist_sender().send(BgPersistJob::SharedFlushDurable(Box::new(state), None));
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
    invalidate_persisted_turn_ack(&thread_id);
    let (tx, rx) = flume::bounded(1);
    let _ = bg_persist_sender().send(BgPersistJob::HistoryEdit(Box::new(state), thread_id, tx));
    rx
}
