//! Almacenamiento dividido (`workspace_index.json` + `sessions/<id>.jsonl`) y carga multinivel.
// cockpit-size: Split JSONL + workspace_index atomic durability and 5-level blackout recovery share cache ordering invariants.

use std::path::{Path, PathBuf};

use chrono::Utc;

use crate::skills::app_data_dir;

use super::backups::{
    IndexBackupCache, SessionBackupAction, ensure_index_backup_exists,
    ensure_session_jsonl_backup_exists, move_session_to_trash, read_session_jsonl_safe,
    reconstruct_thread_from_turns, rotate_index_backups_cached, rotate_session_jsonl_backup,
    serialize_turns_jsonl,
};
use super::io::{
    atomic_write_bytes_inner, backups_dir_in, compact_cow, hash_turns, load_workspace_state_from,
    serialize_workspace_index_bytes, session_jsonl_bak_path_in, session_jsonl_path_in,
    sessions_dir_in, workspace_index_bak_path_in,
};
use super::recovery_agy::{hydrate_turns_from_agy_conv_in, user_home_dir};
use super::shared_snapshot::{
    ThreadTurnsRef, fold_turn_hashes, hash_shared_turns_detailed, hash_turns_detailed,
};
use super::sqlite_store::PersistentWorkspaceDb;
use super::types::{SavedThread, SavedWorkspaceState};

/// Diagnóstico de operaciones de disco ejecutadas por `save_split_shared`.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct SplitSaveOutcome {
    pub jsonl_rewrites: usize,
    pub jsonl_appends: usize,
    pub index_written: bool,
    pub needs_full_resync: bool,
}

/// Guarda los metadatos en `workspace_index.json` y los turnos de cada hilo en
/// `sessions/<id>.jsonl` (con ruta rápida append-only cuando solo hay turnos nuevos).
/// Protege ante apagones rotando `.bak` + `backups/` y enviando sesiones huérfanas a `sessions/trash/`.
pub fn save_split_workspace_state_in(
    base_dir: &Path,
    state: &SavedWorkspaceState,
    durable: bool,
    thread_cache: Option<&mut std::collections::HashMap<String, (usize, u64)>>,
) -> Result<(), String> {
    save_split_with_edit(base_dir, state, durable, thread_cache, None)
}

/// Only an explicit, confirmed history edit may replace a valid transcript
/// with an empty one. Ordinary snapshots keep the crash recovery safeguards.
pub(super) fn save_split_with_edit(
    base_dir: &Path,
    state: &SavedWorkspaceState,
    durable: bool,
    thread_cache: Option<&mut std::collections::HashMap<String, (usize, u64)>>,
    edited: Option<&str>,
) -> Result<(), String> {
    let compacted = compact_cow(state);
    let turn_hashes: Vec<u64> = compacted.threads.iter().map(|t| hash_turns(&t.turns)).collect();
    save_split_precompacted(
        base_dir,
        &compacted,
        &turn_hashes,
        durable,
        thread_cache,
        None,
        None,
        edited,
    )
}

/// Persiste un `SavedWorkspaceState` ya compactado pasando `turn_hashes` precomputados y
/// reutilizando opcionalmente una conexión SQLite persistente (sin clonar `state`).
#[allow(clippy::too_many_arguments)]
pub(super) fn save_split_precompacted(
    base_dir: &Path,
    state: &SavedWorkspaceState,
    turn_hashes: &[u64],
    durable: bool,
    thread_cache: Option<&mut std::collections::HashMap<String, (usize, u64)>>,
    persistent_db: Option<&mut PersistentWorkspaceDb>,
    index_cache: Option<&mut IndexBackupCache>,
    edited: Option<&str>,
) -> Result<(), String> {
    let turns_refs: Vec<ThreadTurnsRef<'_>> = state
        .threads
        .iter()
        .map(|t| ThreadTurnsRef::Owned(&t.turns))
        .collect();
    let per_hashes: Vec<Option<&[u64]>> = vec![None; state.threads.len()];
    let agg_hashes: Vec<Option<u64>> = state
        .threads
        .iter()
        .enumerate()
        .map(|(i, _)| turn_hashes.get(i).copied())
        .collect();
    save_split_shared(
        base_dir,
        state,
        &turns_refs,
        &per_hashes,
        &agg_hashes,
        durable,
        thread_cache,
        persistent_db,
        index_cache,
        edited,
    )
    .map(|_| ())
}

/// Persiste el estado dividido (`workspace_index.json` + `sessions/*.jsonl` + SQLite WAL)
/// aceptando vistas cero-copia (`ThreadTurnsRef`) y omitiendo reescrituras+`fsync` de archivos
/// idénticos tras arranques en frío sin debilitar ninguna guardia anti-apagón.
#[allow(clippy::too_many_arguments)]
pub(super) fn save_split_shared(
    base_dir: &Path,
    state: &SavedWorkspaceState,
    turns: &[ThreadTurnsRef<'_>],
    per_turn_hashes: &[Option<&[u64]>],
    turn_hashes: &[Option<u64>],
    durable: bool,
    thread_cache: Option<&mut std::collections::HashMap<String, (usize, u64)>>,
    mut persistent_db: Option<&mut PersistentWorkspaceDb>,
    mut index_cache: Option<&mut IndexBackupCache>,
    edited: Option<&str>,
) -> Result<SplitSaveOutcome, String> {
    use std::io::Write as _;
    if let Some(id) = edited
        && state.threads.iter().filter(|t| t.id == id).count() != 1
    {
        return Err("Invalid history edit target".into());
    }
    let mut outcome = SplitSaveOutcome::default();
    let index_path = base_dir.join("workspace_index.json");

    // En snapshots no durables (streaming), escribir únicamente en SQLite WAL si ya existe índice.
    if !durable && edited.is_none() && index_path.is_file() {
        let sqlite_res = match persistent_db.as_deref_mut() {
            Some(db) => db.save_shared(
                base_dir,
                state,
                turns,
                per_turn_hashes,
                turn_hashes,
                false,
                false,
                edited,
            ),
            None => super::sqlite_store::save_workspace_sqlite_shared_in(
                base_dir,
                state,
                turns,
                per_turn_hashes,
                turn_hashes,
                false,
                false,
                edited,
            ),
        };
        if let Ok(sql_out) = sqlite_res {
            outcome.needs_full_resync = sql_out.needs_full_resync;
            return Ok(outcome);
        }
    }

    let sdir = sessions_dir_in(base_dir);
    std::fs::create_dir_all(&sdir).map_err(|e| e.to_string())?;

    let mut active_files = std::collections::HashSet::<PathBuf>::with_capacity(state.threads.len());
    let mut active_baks = std::collections::HashSet::<PathBuf>::with_capacity(state.threads.len());
    let mut cache_ref = thread_cache;
    let mut scratch_buf: Vec<u8> = Vec::with_capacity(4096);

    for (ord, thread) in state.threads.iter().enumerate() {
        let spath = session_jsonl_path_in(base_dir, &thread.id);
        let bak_path = session_jsonl_bak_path_in(base_dir, &thread.id);
        active_files.insert(spath.clone());
        active_baks.insert(bak_path.clone());
        let turns_ref = turns
            .get(ord)
            .copied()
            .unwrap_or(ThreadTurnsRef::Owned(&thread.turns));

        if edited == Some(thread.id.as_str()) {
            // A pre-edit recovery file must never bring deleted turns back.
            // Serialize strictly: a malformed row must not drop a neighboring turn.
            turns_ref.serialize_jsonl_into(&mut scratch_buf)?;
            atomic_write_bytes_inner(&bak_path, &scratch_buf, true)?;
            let pending = super::io::session_jsonl_restore_path_in(base_dir, &thread.id);
            if pending.is_file() {
                std::fs::remove_file(&pending).map_err(|e| e.to_string())?;
            }
            atomic_write_bytes_inner(&spath, &scratch_buf, true)?;
            outcome.jsonl_rewrites += 1;
            let new_len = turns_ref.len();
            let full_hash = turn_hashes
                .get(ord)
                .and_then(|o| *o)
                .unwrap_or_else(|| match turns_ref {
                    ThreadTurnsRef::Owned(s) => hash_turns(s),
                    ThreadTurnsRef::Shared(s) => hash_shared_turns_detailed(s).1,
                    ThreadTurnsRef::Unchanged { .. } => 0,
                });
            if let Some(m) = cache_ref.as_deref_mut() {
                m.insert(thread.id.clone(), (new_len, full_hash));
            }
            continue;
        }

        if let ThreadTurnsRef::Unchanged { turn_count } = turns_ref {
            let synced_ok = cache_ref
                .as_deref()
                .and_then(|m| m.get(&thread.id).copied())
                .is_some_and(|(pl, _)| pl == turn_count)
                && spath.is_file();
            if synced_ok {
                continue;
            }
            // El hilo llegó sin cambios desde UI pero aún no se ha verificado/reconciliado su `.jsonl`
            // (p.ej. tras arranque en frío o borrado externo): auto-reparar leyendo desde `workspace.db`.
            let hydrated = match persistent_db.as_deref_mut() {
                Some(db) => db.load_thread_turns(base_dir, &thread.id).ok(),
                None => super::sqlite_store::load_thread_turns_page_sqlite_in(
                    base_dir,
                    &thread.id,
                    0,
                    turn_count.max(1).min(500),
                )
                .ok()
                .filter(|(v, total)| v.len() == *total)
                .map(|(v, _)| v),
            };
            if let Some(hydrated_turns) = hydrated
                && hydrated_turns.len() == turn_count
            {
                let (_, full_h) = hash_turns_detailed(&hydrated_turns);
                let href = ThreadTurnsRef::Owned(&hydrated_turns);
                href.serialize_jsonl_into(&mut scratch_buf)?;
                match rotate_session_jsonl_backup(
                    base_dir,
                    &thread.id,
                    &scratch_buf,
                    hydrated_turns.len(),
                    durable,
                ) {
                    SessionBackupAction::Write => {
                        atomic_write_bytes_inner(&spath, &scratch_buf, durable)?;
                        outcome.jsonl_rewrites += 1;
                        if let Some(m) = cache_ref.as_deref_mut() {
                            m.insert(thread.id.clone(), (hydrated_turns.len(), full_h));
                        }
                    }
                    SessionBackupAction::Unchanged => {
                        if let Some(m) = cache_ref.as_deref_mut() {
                            m.insert(thread.id.clone(), (hydrated_turns.len(), full_h));
                        }
                    }
                    SessionBackupAction::VetoedEmptyWipe => {}
                }
            } else {
                outcome.needs_full_resync = true;
            }
            continue;
        }

        let new_len = turns_ref.len();
        let owned_per: Vec<u64>;
        let (per_h, full_hash): (Option<&[u64]>, u64) = match (
            per_turn_hashes.get(ord).and_then(|o| *o),
            turn_hashes.get(ord).and_then(|o| *o),
        ) {
            (Some(ph), Some(agg)) if ph.len() == new_len => (Some(ph), agg),
            (Some(ph), None) if ph.len() == new_len => (Some(ph), fold_turn_hashes(ph)),
            (None, Some(agg)) => (None, agg),
            _ => {
                let (v, agg) = match turns_ref {
                    ThreadTurnsRef::Owned(s) => hash_turns_detailed(s),
                    ThreadTurnsRef::Shared(s) => hash_shared_turns_detailed(s),
                    ThreadTurnsRef::Unchanged { .. } => unreachable!(),
                };
                owned_per = v;
                (Some(&owned_per), agg)
            }
        };

        let prev = cache_ref
            .as_deref()
            .and_then(|m| m.get(&thread.id).copied());

        if let Some((prev_len, prev_hash)) = prev {
            if prev_len == new_len && prev_hash == full_hash && spath.is_file() {
                continue;
            }
            // Ruta rápida append-only: el prefijo no cambió y solo se agregaron turnos nuevos.
            let prefix_matches = new_len > prev_len
                && spath.is_file()
                && match per_h {
                    Some(ph) => fold_turn_hashes(&ph[..prev_len]) == prev_hash,
                    None => match turns_ref {
                        ThreadTurnsRef::Owned(s) => hash_turns(&s[..prev_len]) == prev_hash,
                        ThreadTurnsRef::Shared(s) => {
                            hash_shared_turns_detailed(&s[..prev_len]).1 == prev_hash
                        }
                        ThreadTurnsRef::Unchanged { .. } => false,
                    },
                };
            if prefix_matches {
                let refresh_bak = (new_len / 16) > (prev_len / 16);
                ensure_session_jsonl_backup_exists(base_dir, &thread.id, refresh_bak);
                if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&spath) {
                    if turns_ref
                        .serialize_jsonl_range_into(prev_len, &mut scratch_buf)
                        .is_ok()
                        && f.write_all(&scratch_buf).is_ok()
                        && f.flush().is_ok()
                        && (!durable || f.sync_all().is_ok())
                    {
                        outcome.jsonl_appends += 1;
                        if let Some(m) = cache_ref.as_deref_mut() {
                            m.insert(thread.id.clone(), (new_len, full_hash));
                        }
                        continue;
                    }
                }
            }
        }

        // Reescritura completa con respaldo `.jsonl.bak`, guardia anti-borrado y omisión si es idéntico.
        turns_ref.serialize_jsonl_into(&mut scratch_buf)?;
        match rotate_session_jsonl_backup(base_dir, &thread.id, &scratch_buf, new_len, durable) {
            SessionBackupAction::Write => {
                atomic_write_bytes_inner(&spath, &scratch_buf, durable)?;
                outcome.jsonl_rewrites += 1;
                if let Some(m) = cache_ref.as_deref_mut() {
                    m.insert(thread.id.clone(), (new_len, full_hash));
                }
            }
            SessionBackupAction::Unchanged => {
                if let Some(m) = cache_ref.as_deref_mut() {
                    m.insert(thread.id.clone(), (new_len, full_hash));
                }
            }
            SessionBackupAction::VetoedEmptyWipe => {}
        }
    }

    // Escribir el índice ligero `workspace_index.json` solo si cambió respecto al disco o faltaba durabilidad.
    let index_bytes = serialize_workspace_index_bytes(state)?;
    let cached_same = index_cache.as_deref().is_some_and(|c| {
        c.last_bytes.as_deref() == Some(index_bytes.as_slice())
            && (!durable || c.last_durable)
            && index_path.is_file()
    });
    let cold_same = !cached_same
        && index_cache
            .as_deref()
            .is_none_or(|c| c.last_bytes.is_none())
        && std::fs::read(&index_path)
            .ok()
            .is_some_and(|disk| disk == index_bytes);

    if cached_same {
        outcome.index_written = false;
    } else if cold_same {
        ensure_index_backup_exists(base_dir, &index_bytes);
        if let Some(c) = index_cache {
            c.last_bytes = Some(index_bytes);
            c.last_thread_count = Some(state.threads.len());
            c.last_durable = true;
        }
        outcome.index_written = false;
    } else {
        rotate_index_backups_cached(
            base_dir,
            &index_bytes,
            state.threads.len(),
            durable,
            index_cache.as_deref_mut(),
        );
        atomic_write_bytes_inner(&index_path, &index_bytes, durable)?;
        if let Some(c) = index_cache {
            c.last_bytes = Some(index_bytes);
            c.last_thread_count = Some(state.threads.len());
            c.last_durable = durable;
        }
        outcome.index_written = true;
    }

    // Mover sesiones no referenciadas a `sessions/trash/` para evitar pérdida permanente.
    if let Ok(rd) = std::fs::read_dir(&sdir) {
        for entry in rd.flatten() {
            if !entry.file_type().is_ok_and(|ft| ft.is_file()) {
                continue;
            }
            let p = entry.path();
            let ext = p.extension().and_then(|e| e.to_str());
            if ext == Some("jsonl") && !active_files.contains(&p) {
                move_session_to_trash(base_dir, &p);
            } else if ext == Some("bak") && !active_baks.contains(&p) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    // Persistir en SQLite WAL DESPUÉS de `workspace_index.json` para que `max(db_mtime, wal_mtime) >= idx_mtime`
    // habilite la carga rápida Level-0 en el arranque real sin enmascarar corrupciones posteriores en disco.
    // En flushes durables usa `PRAGMA synchronous = FULL` para garantizar durabilidad ante apagón físico.
    let sql_res = match persistent_db {
        Some(db) => db.save_shared(
            base_dir,
            state,
            turns,
            per_turn_hashes,
            turn_hashes,
            durable,
            outcome.index_written,
            edited,
        ),
        None => super::sqlite_store::save_workspace_sqlite_shared_in(
            base_dir,
            state,
            turns,
            per_turn_hashes,
            turn_hashes,
            durable,
            outcome.index_written,
            edited,
        ),
    };
    if let Ok(sql_out) = sql_res {
        outcome.needs_full_resync |= sql_out.needs_full_resync;
    }
    Ok(outcome)
}

/// Carga `workspace_index.json` + `sessions/<id>.jsonl` con recuperación en 5 niveles:
/// 1. `workspace_index.json`
/// 2. `workspace_index.json.bak`
/// 3. Última instantánea válida en `backups/workspace_index-*.json`
/// 4. Archivo monolítico heredado `workspace_state.json`
/// 5. Reconstrucción automática de sesiones huérfanas en `sessions/*.jsonl`.
/// Returns true when `workspace.db` (or its WAL) exists, is at least as new as
/// `workspace_index.json` and every `sessions/*.jsonl`, has no pending `.jsonl.restore`
/// staging file, and `workspace_index.json` (if present) starts with `{`.
pub(super) fn sqlite_is_authoritative(base_dir: &Path) -> bool {
    let index_path = base_dir.join("workspace_index.json");
    let db_path = super::sqlite_store::workspace_db_path_in(base_dir);
    if !db_path.is_file() {
        return false;
    }
    if !index_path.is_file() {
        return true;
    }
    let index_looks_valid = std::fs::File::open(&index_path)
        .ok()
        .and_then(|mut f| {
            use std::io::Read as _;
            let mut b = [0u8; 1];
            f.read_exact(&mut b).ok().map(|_| b[0] == b'{')
        })
        .unwrap_or(false);
    let db_mtime = std::fs::metadata(&db_path).and_then(|m| m.modified()).ok();
    let wal_path = base_dir.join(format!("{}-wal", super::sqlite_store::WORKSPACE_DB_FILE));
    let wal_mtime = std::fs::metadata(&wal_path).and_then(|m| m.modified()).ok();
    let effective_db_mtime = match (db_mtime, wal_mtime) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    let idx_mtime = std::fs::metadata(&index_path).and_then(|m| m.modified()).ok();
    let sessions_ok = effective_db_mtime.is_some_and(|db_t| {
        let sdir = sessions_dir_in(base_dir);
        let Ok(rd) = std::fs::read_dir(&sdir) else {
            return true;
        };
        for entry in rd.flatten() {
            if !entry.file_type().is_ok_and(|ft| ft.is_file()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".jsonl.restore") {
                return false;
            }
            if name.ends_with(".jsonl")
                && entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .is_some_and(|st| st > db_t)
            {
                return false;
            }
        }
        true
    });
    index_looks_valid
        && sessions_ok
        && match (effective_db_mtime, idx_mtime) {
            (Some(d), Some(i)) => d >= i,
            _ => false,
        }
}

pub fn load_workspace_state_in(base_dir: &Path) -> Option<SavedWorkspaceState> {
    crate::register_predictive_hooks();
    let index_path = base_dir.join("workspace_index.json");
    // Nivel 0 (SQLite WAL): si `workspace.db` (o su `-wal`) existe y es autoritativo,
    // cargar directamente desde SQLite WAL.
    if sqlite_is_authoritative(base_dir) {
        if let Some(st) = super::sqlite_store::load_workspace_sqlite_in(base_dir) {
            if !st.threads.is_empty() || !index_path.is_file() {
                return Some(st);
            }
        }
    }
    let mut loaded_from_fallback = false;
    let mut state_opt: Option<SavedWorkspaceState> = None;

    // Nivel 1: índice principal `workspace_index.json`.
    if index_path.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&index_path) {
            if let Ok(st) = serde_json::from_str::<SavedWorkspaceState>(&raw) {
                state_opt = Some(st);
            }
        }
        if state_opt.is_none() {
            let bdir = backups_dir_in(base_dir);
            if std::fs::create_dir_all(&bdir).is_ok() {
                let ts = Utc::now().timestamp();
                let _ = std::fs::copy(
                    &index_path,
                    bdir.join(format!("workspace_index.corrupt.{ts}.json")),
                );
            }
            loaded_from_fallback = true;
        }
    } else {
        loaded_from_fallback = true;
    }

    // Nivel 2: respaldo verificado `workspace_index.json.bak`.
    if state_opt.is_none() {
        let bak = workspace_index_bak_path_in(base_dir);
        if let Some(st) = load_workspace_state_from(&bak) {
            state_opt = Some(st);
            loaded_from_fallback = true;
        }
    }

    // Nivel 3: instantánea rotativa más reciente en `backups/workspace_index-*.json`.
    if state_opt.is_none() {
        let bdir = backups_dir_in(base_dir);
        if let Ok(rd) = std::fs::read_dir(&bdir) {
            let mut snaps: Vec<(std::time::SystemTime, PathBuf)> = rd
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if !name.starts_with("workspace_index-")
                        || (!name.ends_with(".json") && !name.ends_with(".json.gz"))
                    {
                        return None;
                    }
                    let mtime = e.metadata().ok()?.modified().ok()?;
                    Some((mtime, e.path()))
                })
                .collect();
            snaps.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, snap_path) in snaps {
                let loaded = if snap_path
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("gz"))
                {
                    std::fs::read(&snap_path).ok().and_then(|bytes| {
                        use std::io::Read as _;
                        let mut dec = flate2::read::GzDecoder::new(bytes.as_slice());
                        let mut out = String::new();
                        dec.read_to_string(&mut out).ok()?;
                        serde_json::from_str::<super::types::SavedWorkspaceState>(&out).ok()
                    })
                } else {
                    load_workspace_state_from(&snap_path)
                };
                if let Some(st) = loaded {
                    state_opt = Some(st);
                    loaded_from_fallback = true;
                    break;
                }
            }
        }
    }

    // Nivel 4: archivo monolítico heredado `workspace_state.json`.
    if state_opt.is_none() {
        if let Some(st) = load_workspace_state_from(&base_dir.join("workspace_state.json")) {
            state_opt = Some(st);
            loaded_from_fallback = true;
        }
    }

    // Nivel 5: si no existe ningún índice, comprobar si hay sesiones recuperables en `sessions/`.
    let sdir = sessions_dir_in(base_dir);
    let has_session_files = std::fs::read_dir(&sdir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            let p = e.path();
            p.is_file() && p.extension().and_then(|x| x.to_str()) == Some("jsonl")
        });
    let mut state = match state_opt {
        Some(st) => st,
        None if has_session_files => {
            loaded_from_fallback = true;
            SavedWorkspaceState::default()
        }
        None => return None,
    };

    // Hidratar los turnos desde `sessions/<id>.jsonl` (con respaldo `.jsonl.bak`, staging
    // `.jsonl.restore` y auto-recuperación desde el transcript CLI de Antigravity si quedó vacío).
    let home = user_home_dir();
    for thread in &mut state.threads {
        let jsonl_turns = read_session_jsonl_safe(base_dir, &thread.id);
        if !jsonl_turns.is_empty()
            && (thread.turns.is_empty() || jsonl_turns.len() > thread.turns.len())
        {
            thread.turns = jsonl_turns;
        }
        if thread.turns.is_empty()
            && let Some(conv_id) = thread.cli_sessions[2].as_deref().filter(|s| !s.trim().is_empty())
            && let Some(recovered) =
                hydrate_turns_from_agy_conv_in(home.as_deref(), conv_id, &thread.working_dir)
        {
            let spath = session_jsonl_path_in(base_dir, &thread.id);
            let bak_path = session_jsonl_bak_path_in(base_dir, &thread.id);
            let bytes = serialize_turns_jsonl(&recovered);
            let _ = atomic_write_bytes_inner(&spath, &bytes, true);
            let _ = atomic_write_bytes_inner(&bak_path, &bytes, true);
            thread.turns = recovered;
        }
    }

    // Al recuperar desde respaldo, reconstruir cualquier `.jsonl` no presente en el índice.
    if loaded_from_fallback {
        let known_ids: std::collections::HashSet<String> =
            state.threads.iter().map(|t| t.id.clone()).collect();
        let fallback_dir = state.active_working_dir.clone();
        let mut recovered: Vec<(std::time::SystemTime, SavedThread)> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&sdir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if !p.is_file() || p.extension().and_then(|x| x.to_str()) != Some("jsonl") {
                    continue;
                }
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if known_ids.contains(stem) {
                    continue;
                }
                let turns = read_session_jsonl_safe(base_dir, stem);
                if turns.is_empty() {
                    continue;
                }
                let mtime = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                let thread = reconstruct_thread_from_turns(stem.to_string(), turns, &fallback_dir);
                recovered.push((mtime, thread));
            }
        }
        recovered.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, thread) in recovered {
            if !thread.working_dir.is_empty() && !state.open_projects.contains(&thread.working_dir)
            {
                state.open_projects.push(thread.working_dir.clone());
            }
            state.threads.insert(0, thread);
        }
    }

    Some(state)
}

/// Guarda el estado completo de forma durable (`sync_all`) en `app_data_dir()`.
pub fn save_workspace_state_durable(state: &SavedWorkspaceState) {
    let _ = save_split_workspace_state_in(&app_data_dir(), state, true, None);
}

/// Carga el estado del espacio de trabajo desde `app_data_dir()`.
pub fn load_workspace_state() -> Option<SavedWorkspaceState> {
    load_workspace_state_in(&app_data_dir())
}

/// Guarda el estado del espacio de trabajo de forma rápida en `app_data_dir()`.
pub fn save_workspace_state(state: &SavedWorkspaceState) {
    let _ = save_split_workspace_state_in(&app_data_dir(), state, false, None);
}
