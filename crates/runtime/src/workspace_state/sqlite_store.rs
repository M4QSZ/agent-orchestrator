//! Almacenamiento SQLite WAL (`workspace.db`) con upserts incrementales y paginación nativa.
// cockpit-size: SQLite WAL connection lifecycle, incremental per-turn diffing, corruption quarantine, and pagination share one schema.
//!
//! Diseñado para Escritorio (Windows/macOS/Linux) y API móvil (`/v1/*` iOS/Android):
//! - `PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;` en streaming y `FULL` en flushes durables ante apagones.
//! - Solo escribe filas `turns` cuyo hash individual cambió y omite `UPSERT` en hilos sin cambios.
//! - Paginación nativa `LIMIT/OFFSET` para carga perezosa y clientes remotos.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

use super::backups::read_session_jsonl_safe;
use super::io::{
    backups_dir_in, compact_cow, fnv1a_64, write_thread_meta_json, write_workspace_meta_json,
};
use super::shared_snapshot::{ThreadTurnsRef, fold_turn_hashes, hash_turns_detailed};
use super::types::{SavedThread, SavedTurn, SavedWorkspaceState};

pub const WORKSPACE_DB_FILE: &str = "workspace.db";

pub fn workspace_db_path_in(base_dir: &Path) -> PathBuf {
    base_dir.join(WORKSPACE_DB_FILE)
}

/// Truncates the SQLite WAL file and reclaims freed pages incrementally so `workspace.db`
/// stays compact on disk across Windows, macOS, and Linux.
pub(super) fn compact_workspace_db_in(base_dir: &Path) {
    let path = workspace_db_path_in(base_dir);
    if !path.is_file() {
        return;
    }
    if let Ok(conn) = Connection::open(&path) {
        let _ = conn.busy_timeout(std::time::Duration::from_millis(1500));
        let auto_vacuum = conn.pragma_query_value(None, "auto_vacuum", |r| r.get::<_, i64>(0));
        let freelist = conn.pragma_query_value(None, "freelist_count", |r| r.get::<_, i64>(0));
        if matches!(auto_vacuum, Ok(0)) && freelist.is_ok_and(|pages| pages > 64) {
            let _ = conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM;");
        }
        let _ = conn.execute_batch("PRAGMA incremental_vacuum;");
        let _ = conn.execute_batch("PRAGMA optimize;");
        let _ = conn.pragma(None, "wal_checkpoint", "TRUNCATE", |_| Ok(()));
        let _ = conn.execute_batch("PRAGMA shrink_memory;");
    }
}

fn open_workspace_db(base_dir: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(base_dir).map_err(|e| e.to_string())?;
    let path = workspace_db_path_in(base_dir);
    let conn = Connection::open(&path).map_err(|e| format!("sqlite open: {e}"))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -4096;
         PRAGMA mmap_size = 33554432;
         PRAGMA journal_size_limit = 4194304;
         PRAGMA wal_autocheckpoint = 200;
         PRAGMA auto_vacuum = INCREMENTAL;
         CREATE TABLE IF NOT EXISTS workspace_meta (
             key TEXT PRIMARY KEY,
             value_json TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS threads (
             id TEXT PRIMARY KEY,
             ord INTEGER NOT NULL,
             meta_json TEXT NOT NULL,
             turn_count INTEGER NOT NULL,
             turns_hash INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS turns (
             thread_id TEXT NOT NULL,
             seq INTEGER NOT NULL,
             turn_json TEXT NOT NULL,
             PRIMARY KEY (thread_id, seq)
         );
         CREATE INDEX IF NOT EXISTS idx_threads_ord ON threads(ord);",
    )
    .map_err(|e| format!("sqlite schema: {e}"))?;
    Ok(conn)
}

#[inline]
fn row_str<'a>(row: &'a rusqlite::Row<'_>, idx: usize) -> Option<&'a str> {
    match row.get_ref(idx).ok()? {
        rusqlite::types::ValueRef::Text(bytes) => std::str::from_utf8(bytes).ok(),
        _ => None,
    }
}

/// Resultado diagnóstico de un guardado en SQLite WAL.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct SqliteSaveOutcome {
    pub wrote_any: bool,
    pub turns_rows_written: usize,
    pub threads_rows_written: usize,
    pub needs_full_resync: bool,
}

#[derive(Default)]
struct SqliteWriteCache {
    /// thread_id -> (ord, meta_hash, turn_count, turns_hash)
    last_thread_meta: HashMap<String, (usize, u64, usize, u64)>,
    /// thread_id -> hashes FNV-1a individuales actualmente presentes en `turns`.
    last_turn_hashes: HashMap<String, Vec<u64>>,
    last_workspace_meta_hash: Option<u64>,
}

fn is_sqlite_corrupt_err(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("malformed")
        || lower.contains("not a database")
        || lower.contains("corrupt")
}

fn quarantine_corrupt_workspace_db(base_dir: &Path) {
    let bdir = backups_dir_in(base_dir);
    let _ = std::fs::create_dir_all(&bdir);
    let ts = chrono::Utc::now().timestamp();
    for suffix in ["", "-wal", "-shm"] {
        let src = base_dir.join(format!("{WORKSPACE_DB_FILE}{suffix}"));
        if src.is_file() {
            let dst = bdir.join(format!("{WORKSPACE_DB_FILE}.corrupt.{ts}{suffix}"));
            if std::fs::rename(&src, &dst).is_err() {
                let _ = std::fs::copy(&src, &dst);
                let _ = std::fs::remove_file(&src);
            }
        }
    }
}

/// Conexión SQLite WAL persistente reutilizada por el hilo `cockpit-persist` para evitar
/// `Connection::open` + PRAGMA + DDL en cada guardado, con reconexión automática segura,
/// caché incremental por turno y cuarentena automática si `workspace.db` se corrompe tras apagón.
pub(super) struct PersistentWorkspaceDb {
    base_dir: PathBuf,
    db_path: PathBuf,
    conn: Option<Connection>,
    cache: SqliteWriteCache,
    has_unflushed_wal: bool,
    open_count: usize,
    save_count: usize,
    #[cfg(test)]
    last_outcome: SqliteSaveOutcome,
}

impl PersistentWorkspaceDb {
    pub(super) fn new() -> Self {
        Self {
            base_dir: PathBuf::new(),
            db_path: PathBuf::new(),
            conn: None,
            cache: SqliteWriteCache::default(),
            has_unflushed_wal: false,
            open_count: 0,
            save_count: 0,
            #[cfg(test)]
            last_outcome: SqliteSaveOutcome::default(),
        }
    }

    fn reconnect(&mut self, base_dir: &Path) -> Result<&mut Connection, String> {
        self.conn = None;
        self.cache = SqliteWriteCache::default();
        self.has_unflushed_wal = false;
        let conn = open_workspace_db(base_dir)?;
        self.base_dir = base_dir.to_path_buf();
        self.db_path = workspace_db_path_in(base_dir);
        self.conn = Some(conn);
        self.open_count += 1;
        self.conn
            .as_mut()
            .ok_or_else(|| "sqlite connection unavailable".to_string())
    }

    fn ensure_conn(&mut self, base_dir: &Path) -> Result<&mut Connection, String> {
        let target_path = workspace_db_path_in(base_dir);
        let needs_open = self.conn.is_none()
            || self.base_dir != base_dir
            || self.db_path != target_path
            || !self.db_path.is_file();
        if needs_open {
            return self.reconnect(base_dir);
        }
        self.conn
            .as_mut()
            .ok_or_else(|| "sqlite connection unavailable".to_string())
    }

    /// Lee los turnos actuales de un hilo usando la conexión persistente (para auto-reparar `.jsonl`).
    pub(super) fn load_thread_turns(
        &mut self,
        base_dir: &Path,
        thread_id: &str,
    ) -> Result<Vec<SavedTurn>, String> {
        let conn = self.ensure_conn(base_dir)?;
        let mut stmt = conn
            .prepare_cached("SELECT turn_json FROM turns WHERE thread_id = ?1 ORDER BY seq ASC")
            .map_err(|e| format!("sqlite load_thread_turns prep: {e}"))?;
        let mut rows = stmt
            .query(params![thread_id])
            .map_err(|e| format!("sqlite load_thread_turns query: {e}"))?;
        let mut out = Vec::new();
        while let Some(row) = rows
            .next()
            .map_err(|e| format!("sqlite load_thread_turns next: {e}"))?
        {
            if let Some(raw) = row_str(row, 0) {
                let turn = serde_json::from_str::<SavedTurn>(raw)
                    .map_err(|e| format!("sqlite load_thread_turns json: {e}"))?;
                out.push(turn);
            }
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn save_shared(
        &mut self,
        base_dir: &Path,
        state: &SavedWorkspaceState,
        turns: &[ThreadTurnsRef<'_>],
        per_turn_hashes: &[Option<&[u64]>],
        turn_hashes: &[Option<u64>],
        durable: bool,
        force_touch_mtime: bool,
        edited: Option<&str>,
    ) -> Result<SqliteSaveOutcome, String> {
        let had_conn = self.conn.is_some();
        let target_path = workspace_db_path_in(base_dir);
        let first = {
            let needs_open = self.conn.is_none()
                || self.base_dir != base_dir
                || self.db_path != target_path
                || !self.db_path.is_file();
            let open_res = if needs_open {
                self.reconnect(base_dir).map(|_| ())
            } else {
                Ok(())
            };
            open_res.and_then(|()| {
                let conn = self
                    .conn
                    .as_mut()
                    .ok_or_else(|| "sqlite connection unavailable".to_string())?;
                save_workspace_sqlite_shared_with_conn(
                    conn,
                    base_dir,
                    state,
                    turns,
                    per_turn_hashes,
                    turn_hashes,
                    durable,
                    force_touch_mtime,
                    edited,
                    &mut self.cache,
                    &mut self.has_unflushed_wal,
                )
            })
        };
        let res = match first {
            Ok(outcome) => Ok(outcome),
            Err(err) if is_sqlite_corrupt_err(&err) => {
                // Auto-curación ante apagón: poner en cuarentena `workspace.db` corrupto y reconstruir limpio.
                self.conn = None;
                self.cache = SqliteWriteCache::default();
                self.has_unflushed_wal = false;
                quarantine_corrupt_workspace_db(base_dir);
                let _ = self.reconnect(base_dir)?;
                let conn = self
                    .conn
                    .as_mut()
                    .ok_or_else(|| "sqlite connection unavailable".to_string())?;
                save_workspace_sqlite_shared_with_conn(
                    conn,
                    base_dir,
                    state,
                    turns,
                    per_turn_hashes,
                    turn_hashes,
                    durable,
                    true,
                    edited,
                    &mut self.cache,
                    &mut self.has_unflushed_wal,
                )
                .map(|mut o| {
                    o.needs_full_resync = true;
                    o
                })
            }
            Err(_) if had_conn => {
                // Fallback seguro de reconexión si la conexión persistente falló (DB reemplazada/bloqueada).
                let _ = self.reconnect(base_dir)?;
                let conn = self
                    .conn
                    .as_mut()
                    .ok_or_else(|| "sqlite connection unavailable".to_string())?;
                save_workspace_sqlite_shared_with_conn(
                    conn,
                    base_dir,
                    state,
                    turns,
                    per_turn_hashes,
                    turn_hashes,
                    durable,
                    force_touch_mtime,
                    edited,
                    &mut self.cache,
                    &mut self.has_unflushed_wal,
                )
            }
            Err(err) => Err(err),
        };
        if let Ok(outcome) = res {
            #[cfg(test)]
            {
                self.last_outcome = outcome;
            }
            self.save_count = self.save_count.wrapping_add(1);
            if self.save_count.is_multiple_of(16)
                && let Some(conn) = self.conn.as_ref()
            {
                let _ = conn.execute_batch(
                    "PRAGMA incremental_vacuum(64); PRAGMA shrink_memory;",
                );
            }
        }
        res
    }

    #[cfg(test)]
    pub(super) fn save_precompacted(
        &mut self,
        base_dir: &Path,
        state: &SavedWorkspaceState,
        turn_hashes: &[u64],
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
        self.save_shared(
            base_dir,
            state,
            &turns_refs,
            &per_hashes,
            &agg_hashes,
            false,
            false,
            edited,
        )
        .map(|_| ())
    }

    #[cfg(test)]
    pub(super) fn open_count(&self) -> usize {
        self.open_count
    }

    #[cfg(test)]
    pub(super) fn last_outcome(&self) -> SqliteSaveOutcome {
        self.last_outcome
    }
}

#[allow(clippy::too_many_arguments)]
fn save_workspace_sqlite_shared_with_conn(
    conn: &mut Connection,
    base_dir: &Path,
    state: &SavedWorkspaceState,
    turns: &[ThreadTurnsRef<'_>],
    per_turn_hashes: &[Option<&[u64]>],
    turn_hashes: &[Option<u64>],
    durable: bool,
    force_touch_mtime: bool,
    edited: Option<&str>,
    cache: &mut SqliteWriteCache,
    has_unflushed_wal: &mut bool,
) -> Result<SqliteSaveOutcome, String> {
    if durable {
        let _ = conn.execute_batch("PRAGMA synchronous = FULL;");
    }
    let tx_res = save_workspace_sqlite_tx(
        conn,
        base_dir,
        state,
        turns,
        per_turn_hashes,
        turn_hashes,
        force_touch_mtime,
        edited,
        cache,
    );
    if durable {
        let _ = conn.execute_batch("PRAGMA synchronous = NORMAL;");
    }
    let outcome = match tx_res {
        Ok(o) => o,
        Err(e) => {
            *cache = SqliteWriteCache::default();
            return Err(e);
        }
    };
    if durable {
        if !outcome.wrote_any && (*has_unflushed_wal || force_touch_mtime) {
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        }
        *has_unflushed_wal = false;
    } else if outcome.wrote_any {
        *has_unflushed_wal = true;
    }
    Ok(outcome)
}

#[allow(clippy::too_many_arguments)]
fn save_workspace_sqlite_tx(
    conn: &mut Connection,
    base_dir: &Path,
    state: &SavedWorkspaceState,
    turns: &[ThreadTurnsRef<'_>],
    per_turn_hashes: &[Option<&[u64]>],
    turn_hashes: &[Option<u64>],
    force_touch_mtime: bool,
    edited: Option<&str>,
    cache: &mut SqliteWriteCache,
) -> Result<SqliteSaveOutcome, String> {
    let tx = conn.transaction().map_err(|e| format!("sqlite tx: {e}"))?;
    let mut outcome = SqliteSaveOutcome::default();

    // Leer estado previo (ord, turn_count, turns_hash) por hilo para upsert incremental.
    let mut existing: HashMap<String, (usize, usize, u64)> = HashMap::new();
    {
        let mut stmt = tx
            .prepare_cached("SELECT id, ord, turn_count, turns_hash FROM threads")
            .map_err(|e| format!("sqlite prep threads: {e}"))?;
        let mut rows = stmt
            .query([])
            .map_err(|e| format!("sqlite query threads: {e}"))?;
        while let Some(r) = rows
            .next()
            .map_err(|e| format!("sqlite next threads: {e}"))?
        {
            if let Some(id) = row_str(r, 0) {
                let ord_i: i64 = r.get(1).unwrap_or(0);
                let cnt: i64 = r.get(2).unwrap_or(0);
                let hash: i64 = r.get(3).unwrap_or(0);
                existing.insert(
                    id.to_owned(),
                    (ord_i.max(0) as usize, cnt.max(0) as usize, hash as u64),
                );
            }
        }
    }

    let mut active_ids = HashSet::<&str>::with_capacity(state.threads.len());
    let mut json_buf: Vec<u8> = Vec::with_capacity(2048);
    let mut pending_turn_hashes: Vec<(String, Vec<u64>)> = Vec::new();
    let mut pending_thread_meta: Vec<(String, (usize, u64, usize, u64))> = Vec::new();
    let mut removed_ids: Vec<String> = Vec::new();

    for (ord, thread) in state.threads.iter().enumerate() {
        active_ids.insert(thread.id.as_str());
        let is_edited = edited == Some(thread.id.as_str());
        let prev = existing.get(&thread.id).copied();
        let turns_ref = turns
            .get(ord)
            .copied()
            .unwrap_or(ThreadTurnsRef::Owned(&thread.turns));

        let (stored_len, stored_hash) = match turns_ref {
            ThreadTurnsRef::Unchanged { turn_count } => {
                if !is_edited && let Some((_, pl, ph)) = prev && pl == turn_count {
                    (pl, ph)
                } else {
                    // DB sin este hilo (p.ej. `workspace.db` borrado/corrupto): auto-reparar desde `.jsonl`.
                    outcome.needs_full_resync = true;
                    let healed = read_session_jsonl_safe(base_dir, &thread.id);
                    let (healed_per, healed_agg) = hash_turns_detailed(&healed);
                    let veto = !is_edited
                        && healed.is_empty()
                        && prev.is_some_and(|(_, pl, _)| pl > 0);
                    if veto {
                        let (_, pl, ph) = prev.unwrap();
                        (pl, ph)
                    } else {
                        {
                            let mut del = tx
                                .prepare_cached("DELETE FROM turns WHERE thread_id = ?1")
                                .map_err(|e| format!("sqlite prep del turns: {e}"))?;
                            del.execute(params![&thread.id])
                                .map_err(|e| format!("sqlite del turns: {e}"))?;
                        }
                        let mut ins = tx
                            .prepare_cached(
                                "INSERT INTO turns(thread_id, seq, turn_json) VALUES (?1, ?2, ?3)",
                            )
                            .map_err(|e| format!("sqlite ins turn: {e}"))?;
                        for (seq, turn) in healed.iter().enumerate() {
                            json_buf.clear();
                            serde_json::to_writer(&mut json_buf, turn)
                                .map_err(|e| e.to_string())?;
                            let json =
                                std::str::from_utf8(&json_buf).map_err(|e| e.to_string())?;
                            ins.execute(params![&thread.id, seq as i64, json])
                                .map_err(|e| format!("sqlite exec turn: {e}"))?;
                            outcome.turns_rows_written += 1;
                        }
                        outcome.wrote_any = true;
                        pending_turn_hashes.push((thread.id.clone(), healed_per));
                        (healed.len(), healed_agg)
                    }
                }
            }
            ThreadTurnsRef::Owned(_) | ThreadTurnsRef::Shared(_) => {
                let new_len = turns_ref.len();
                let owned_per: Vec<u64>;
                let (per_h, full_hash): (&[u64], u64) = match (
                    per_turn_hashes.get(ord).and_then(|o| *o),
                    turn_hashes.get(ord).and_then(|o| *o),
                ) {
                    (Some(ph), Some(agg)) if ph.len() == new_len => (ph, agg),
                    (Some(ph), None) if ph.len() == new_len => (ph, fold_turn_hashes(ph)),
                    _ => {
                        let (v, agg) = match turns_ref {
                            ThreadTurnsRef::Owned(s) => hash_turns_detailed(s),
                            ThreadTurnsRef::Shared(s) => {
                                super::shared_snapshot::hash_shared_turns_detailed(s)
                            }
                            ThreadTurnsRef::Unchanged { .. } => unreachable!(),
                        };
                        owned_per = v;
                        (&owned_per, agg)
                    }
                };

                // Guardia anti-borrado equivalente a `split_store`: un snapshot ordinario (no `edited`)
                // con 0 turnos nunca debe vaciar un hilo que ya tenía turnos válidos persistidos.
                let veto_empty_wipe =
                    !is_edited && new_len == 0 && prev.is_some_and(|(_, pl, _)| pl > 0);
                let unchanged = !is_edited
                    && (veto_empty_wipe
                        || prev.is_some_and(|(_, pl, ph)| pl == new_len && ph == full_hash));

                if !unchanged {
                    outcome.wrote_any = true;
                    let can_diff_per_turn = !is_edited
                        && cache.last_turn_hashes.get(&thread.id).is_some_and(|prev_h| {
                            prev.is_some_and(|(_, pl, ph)| {
                                pl == prev_h.len() && fold_turn_hashes(prev_h) == ph
                            })
                        });
                    if can_diff_per_turn {
                        let prev_h = &cache.last_turn_hashes[&thread.id];
                        let mut ins = tx
                            .prepare_cached(
                                "INSERT OR REPLACE INTO turns(thread_id, seq, turn_json) VALUES (?1, ?2, ?3)",
                            )
                            .map_err(|e| format!("sqlite ins turn: {e}"))?;
                        for (seq, &h) in per_h.iter().enumerate() {
                            if prev_h.get(seq) != Some(&h)
                                && let Some(turn) = turns_ref.get(seq)
                            {
                                json_buf.clear();
                                serde_json::to_writer(&mut json_buf, turn)
                                    .map_err(|e| e.to_string())?;
                                let json =
                                    std::str::from_utf8(&json_buf).map_err(|e| e.to_string())?;
                                ins.execute(params![&thread.id, seq as i64, json])
                                    .map_err(|e| format!("sqlite exec turn: {e}"))?;
                                outcome.turns_rows_written += 1;
                            }
                        }
                        if new_len < prev_h.len() {
                            let mut del_tail = tx
                                .prepare_cached(
                                    "DELETE FROM turns WHERE thread_id = ?1 AND seq >= ?2",
                                )
                                .map_err(|e| format!("sqlite prep del tail: {e}"))?;
                            del_tail
                                .execute(params![&thread.id, new_len as i64])
                                .map_err(|e| format!("sqlite del tail: {e}"))?;
                        }
                    } else if !is_edited
                        && let Some((_, pl, ph)) = prev
                        && new_len > pl
                        && fold_turn_hashes(&per_h[..pl]) == ph
                    {
                        let mut ins = tx
                            .prepare_cached(
                                "INSERT OR REPLACE INTO turns(thread_id, seq, turn_json) VALUES (?1, ?2, ?3)",
                            )
                            .map_err(|e| format!("sqlite ins turn: {e}"))?;
                        for seq in pl..new_len {
                            if let Some(turn) = turns_ref.get(seq) {
                                json_buf.clear();
                                serde_json::to_writer(&mut json_buf, turn)
                                    .map_err(|e| e.to_string())?;
                                let json =
                                    std::str::from_utf8(&json_buf).map_err(|e| e.to_string())?;
                                ins.execute(params![&thread.id, seq as i64, json])
                                    .map_err(|e| format!("sqlite exec turn: {e}"))?;
                                outcome.turns_rows_written += 1;
                            }
                        }
                    } else {
                        {
                            let mut del = tx
                                .prepare_cached("DELETE FROM turns WHERE thread_id = ?1")
                                .map_err(|e| format!("sqlite prep del turns: {e}"))?;
                            del.execute(params![&thread.id])
                                .map_err(|e| format!("sqlite del turns: {e}"))?;
                        }
                        let mut ins = tx
                            .prepare_cached(
                                "INSERT INTO turns(thread_id, seq, turn_json) VALUES (?1, ?2, ?3)",
                            )
                            .map_err(|e| format!("sqlite ins turn: {e}"))?;
                        for seq in 0..new_len {
                            if let Some(turn) = turns_ref.get(seq) {
                                json_buf.clear();
                                serde_json::to_writer(&mut json_buf, turn)
                                    .map_err(|e| e.to_string())?;
                                let json =
                                    std::str::from_utf8(&json_buf).map_err(|e| e.to_string())?;
                                ins.execute(params![&thread.id, seq as i64, json])
                                    .map_err(|e| format!("sqlite exec turn: {e}"))?;
                                outcome.turns_rows_written += 1;
                            }
                        }
                    }
                }

                if !veto_empty_wipe
                    && cache.last_turn_hashes.get(&thread.id).map(Vec::as_slice) != Some(per_h)
                {
                    pending_turn_hashes.push((thread.id.clone(), per_h.to_vec()));
                }

                if veto_empty_wipe {
                    prev.map(|(_, pl, ph)| (pl, ph))
                        .unwrap_or((new_len, full_hash))
                } else {
                    (new_len, full_hash)
                }
            }
        };

        // Serializar metadatos del hilo sin turns embebidos y omitir `UPSERT` si no cambiaron.
        json_buf.clear();
        write_thread_meta_json(&mut json_buf, thread)?;
        let meta_hash = fnv1a_64(&json_buf);
        let expected_meta = (ord, meta_hash, stored_len, stored_hash);
        let db_matches = prev == Some((ord, stored_len, stored_hash));
        let cache_matches = cache.last_thread_meta.get(&thread.id) == Some(&expected_meta);
        if !(db_matches && cache_matches) {
            let meta_json = std::str::from_utf8(&json_buf).map_err(|e| e.to_string())?;
            let mut upsert_thread = tx
                .prepare_cached(
                    "INSERT INTO threads(id, ord, meta_json, turn_count, turns_hash)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(id) DO UPDATE SET
                       ord = excluded.ord,
                       meta_json = excluded.meta_json,
                       turn_count = excluded.turn_count,
                       turns_hash = excluded.turns_hash",
                )
                .map_err(|e| format!("sqlite prep upsert thread: {e}"))?;
            upsert_thread
                .execute(params![
                    &thread.id,
                    ord as i64,
                    meta_json,
                    stored_len as i64,
                    stored_hash as i64
                ])
                .map_err(|e| format!("sqlite upsert thread: {e}"))?;
            outcome.wrote_any = true;
            outcome.threads_rows_written += 1;
            pending_thread_meta.push((thread.id.clone(), expected_meta));
        }
    }

    // Borrar hilos eliminados del workspace.
    for old_id in existing.keys() {
        if !active_ids.contains(old_id.as_str()) {
            let mut del_turns = tx
                .prepare_cached("DELETE FROM turns WHERE thread_id = ?1")
                .map_err(|e| format!("sqlite prep prune turns: {e}"))?;
            del_turns
                .execute(params![old_id])
                .map_err(|e| format!("sqlite prune turns: {e}"))?;
            let mut del_thread = tx
                .prepare_cached("DELETE FROM threads WHERE id = ?1")
                .map_err(|e| format!("sqlite prep prune thread: {e}"))?;
            del_thread
                .execute(params![old_id])
                .map_err(|e| format!("sqlite prune thread: {e}"))?;
            outcome.wrote_any = true;
            removed_ids.push(old_id.clone());
        }
    }

    // Guardar metadatos globales (con `threads` vacío) solo si cambiaron o hay que actualizar mtime.
    json_buf.clear();
    write_workspace_meta_json(&mut json_buf, state)?;
    let ws_meta_hash = fnv1a_64(&json_buf);
    let mut pending_ws_meta_hash = None;
    if cache.last_workspace_meta_hash != Some(ws_meta_hash)
        || (force_touch_mtime && !outcome.wrote_any)
    {
        let meta_json = std::str::from_utf8(&json_buf).map_err(|e| e.to_string())?;
        let mut upsert_meta = tx
            .prepare_cached(
                "INSERT INTO workspace_meta(key, value_json) VALUES ('state', ?1)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            )
            .map_err(|e| format!("sqlite prep upsert meta: {e}"))?;
        upsert_meta
            .execute(params![meta_json])
            .map_err(|e| format!("sqlite upsert meta: {e}"))?;
        outcome.wrote_any = true;
        pending_ws_meta_hash = Some(ws_meta_hash);
    }

    tx.commit().map_err(|e| format!("sqlite commit: {e}"))?;

    // Actualizar caché solo tras `commit()` exitoso.
    for (id, hashes) in pending_turn_hashes {
        cache.last_turn_hashes.insert(id, hashes);
    }
    for (id, meta) in pending_thread_meta {
        cache.last_thread_meta.insert(id, meta);
    }
    for id in removed_ids {
        cache.last_turn_hashes.remove(&id);
        cache.last_thread_meta.remove(&id);
    }
    if let Some(h) = pending_ws_meta_hash {
        cache.last_workspace_meta_hash = Some(h);
    }

    Ok(outcome)
}

/// Persiste un estado ya compactado con hashes precomputados abriendo una conexión puntual.
#[allow(clippy::too_many_arguments)]
pub(super) fn save_workspace_sqlite_shared_in(
    base_dir: &Path,
    state: &SavedWorkspaceState,
    turns: &[ThreadTurnsRef<'_>],
    per_turn_hashes: &[Option<&[u64]>],
    turn_hashes: &[Option<u64>],
    durable: bool,
    force_touch_mtime: bool,
    edited: Option<&str>,
) -> Result<SqliteSaveOutcome, String> {
    let mut conn = open_workspace_db(base_dir)?;
    let mut cache = SqliteWriteCache::default();
    let mut unflushed = false;
    save_workspace_sqlite_shared_with_conn(
        &mut conn,
        base_dir,
        state,
        turns,
        per_turn_hashes,
        turn_hashes,
        durable,
        force_touch_mtime,
        edited,
        &mut cache,
        &mut unflushed,
    )
}

/// Persiste el espacio de trabajo en `workspace.db` (SQLite WAL) dentro de una única transacción.
/// Solo reescribe turnos de los hilos modificados (o hace append de turnos nuevos).
pub fn save_workspace_sqlite_in(
    base_dir: &Path,
    state: &SavedWorkspaceState,
    edited: Option<&str>,
) -> Result<(), String> {
    let compacted = compact_cow(state);
    let turns_refs: Vec<ThreadTurnsRef<'_>> = compacted
        .threads
        .iter()
        .map(|t| ThreadTurnsRef::Owned(&t.turns))
        .collect();
    let per_hashes: Vec<Option<&[u64]>> = vec![None; compacted.threads.len()];
    let agg_hashes: Vec<Option<u64>> = vec![None; compacted.threads.len()];
    save_workspace_sqlite_shared_in(
        base_dir,
        &compacted,
        &turns_refs,
        &per_hashes,
        &agg_hashes,
        false,
        false,
        edited,
    )
    .map(|_| ())
}

/// Lightweight reference snapshot used by background cleanup (T+15s) to avoid
/// deserializing all full turn markdown/thinking/tool payloads into RAM.
#[derive(Debug, Default)]
pub(super) struct CleanupRefs {
    pub thread_ids: HashSet<String>,
    pub queued_attachment_names: HashSet<String>,
    pub turn_attachment_names: HashSet<String>,
}

fn collect_attachment_basenames(items: &[AttachPathOnly], out: &mut HashSet<String>) {
    for a in items {
        if let Some(name) = Path::new(&a.path).file_name().and_then(|n| n.to_str()) {
            out.insert(name.to_ascii_lowercase());
        }
    }
}

#[derive(serde::Deserialize, Default)]
struct AttachPathOnly {
    #[serde(default)]
    path: String,
}

/// Reads only thread IDs and attachment basenames from `workspace.db` (SQLite WAL).
/// Avoids deserializing 4,950+ full turns just to run orphan/expiry cleanup.
/// Returns `None` if SQLite is not authoritative or on ANY read error (never returns partial refs).
pub(super) fn load_cleanup_refs_sqlite_in(base_dir: &Path) -> Option<CleanupRefs> {
    if !super::split_store::sqlite_is_authoritative(base_dir) {
        return None;
    }
    let db_path = workspace_db_path_in(base_dir);
    let conn = Connection::open(&db_path).ok()?;
    let _ = conn.execute_batch("PRAGMA busy_timeout = 3000; PRAGMA temp_store = MEMORY;");
    let mut refs = CleanupRefs::default();

    #[derive(serde::Deserialize, Default)]
    struct ThreadQueuedOnly {
        #[serde(default)]
        queued_prompts: Vec<QueuedAttachOnly>,
    }
    #[derive(serde::Deserialize, Default)]
    struct QueuedAttachOnly {
        #[serde(default)]
        attachments: Vec<AttachPathOnly>,
    }
    #[derive(serde::Deserialize, Default)]
    struct TurnAttachOnly {
        #[serde(default)]
        attachments: Vec<AttachPathOnly>,
    }

    {
        let mut stmt = conn.prepare("SELECT id, meta_json FROM threads").ok()?;
        let mut rows = stmt.query([]).ok()?;
        while let Some(row) = rows.next().ok()? {
            let Some(tid) = row_str(row, 0) else {
                continue;
            };
            refs.thread_ids.insert(tid.to_owned());
            if let Some(meta) = row_str(row, 1)
                && let Ok(parsed) = serde_json::from_str::<ThreadQueuedOnly>(meta)
            {
                for q in parsed.queued_prompts {
                    collect_attachment_basenames(&q.attachments, &mut refs.queued_attachment_names);
                }
            }
        }
    }

    if refs.thread_ids.is_empty() {
        return None;
    }

    // Fast path: SQLite skips rows that don't even contain `"attachments"`.
    // Propagate any SQLite error so we fall back instead of returning partial refs.
    {
        let mut stmt = conn
            .prepare("SELECT turn_json FROM turns WHERE instr(turn_json, '\"attachments\"') > 0")
            .ok()?;
        let mut rows = stmt.query([]).ok()?;
        while let Some(row) = rows.next().ok()? {
            if let Some(raw) = row_str(row, 0)
                && let Ok(parsed) = serde_json::from_str::<TurnAttachOnly>(raw)
            {
                collect_attachment_basenames(&parsed.attachments, &mut refs.turn_attachment_names);
            }
        }
    }

    Some(refs)
}

/// Carga el estado completo del espacio de trabajo desde `workspace.db` (SQLite WAL).
/// Usa 1 consulta para `threads` y 1 barrido secuencial único sobre `turns` (sin consultas N+1).
/// Propaga cualquier error SQLite o pérdida/corrupción de turnos devolviendo `None` para activar
/// la recuperación multinivel desde `workspace_index.json` + `sessions/*.jsonl` + `.bak`.
pub fn load_workspace_sqlite_in(base_dir: &Path) -> Option<SavedWorkspaceState> {
    let db_path = workspace_db_path_in(base_dir);
    if !db_path.is_file() {
        return None;
    }
    let conn = Connection::open(&db_path).ok()?;
    let _ = conn.execute_batch(
        "PRAGMA busy_timeout = 3000; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -4096; PRAGMA mmap_size = 33554432;",
    );
    let mut state: SavedWorkspaceState = conn
        .query_row(
            "SELECT value_json FROM workspace_meta WHERE key = 'state'",
            [],
            |r| {
                let raw = row_str(r, 0).unwrap_or_default();
                Ok(serde_json::from_str::<SavedWorkspaceState>(raw).ok())
            },
        )
        .optional()
        .ok()?
        .flatten()?;

    let mut threads: Vec<SavedThread> = Vec::new();
    let mut expected_counts: Vec<usize> = Vec::new();
    let mut thread_index: HashMap<String, usize> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, meta_json, turn_count FROM threads ORDER BY ord ASC")
            .ok()?;
        let mut rows = stmt.query([]).ok()?;
        while let Some(row) = rows.next().ok()? {
            let tid = row_str(row, 0)?;
            let tmeta = row_str(row, 1)?;
            let mut thread = serde_json::from_str::<SavedThread>(tmeta).ok()?;
            let cnt = row.get::<_, i64>(2).ok()?.max(0) as usize;
            if cnt > 0 {
                thread.turns = Vec::with_capacity(cnt);
            }
            let ix = threads.len();
            thread_index.insert(tid.to_owned(), ix);
            expected_counts.push(cnt);
            threads.push(thread);
        }
    }

    if !threads.is_empty() {
        let mut turn_stmt = conn
            .prepare("SELECT thread_id, turn_json FROM turns ORDER BY thread_id ASC, seq ASC")
            .ok()?;
        let mut rows = turn_stmt.query([]).ok()?;
        while let Some(row) = rows.next().ok()? {
            let tid = row_str(row, 0)?;
            let Some(&ix) = thread_index.get(tid) else {
                continue;
            };
            let raw = row_str(row, 1)?;
            let turn = serde_json::from_str::<SavedTurn>(raw).ok()?;
            threads[ix].turns.push(turn);
        }
        // Verificación de integridad anti-apagón: si un hilo esperaba turnos pero faltan filas
        // (p.ej. página corrupta en `turns`), devolver `None` para caer a `sessions/*.jsonl` + `.bak`.
        for (thread, &expected) in threads.iter().zip(&expected_counts) {
            if expected > 0 && thread.turns.len() < expected {
                return None;
            }
        }
    }

    state.threads = threads;
    Some(state)
}

/// Carga una página de turnos de un hilo desde `workspace.db` (`LIMIT / OFFSET`) + total.
pub fn load_thread_turns_page_sqlite_in(
    base_dir: &Path,
    thread_id: &str,
    offset: usize,
    limit: usize,
) -> Result<(Vec<SavedTurn>, usize), String> {
    let db_path = workspace_db_path_in(base_dir);
    if !db_path.is_file() {
        return Err("workspace.db not found".into());
    }
    let conn = Connection::open(&db_path).map_err(|e| format!("sqlite open: {e}"))?;
    let _ = conn.execute_batch(
        "PRAGMA busy_timeout = 3000; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -4096; PRAGMA mmap_size = 33554432;",
    );
    let total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM turns WHERE thread_id = ?1",
            params![thread_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("sqlite count: {e}"))?;
    let lim = limit.clamp(1, 500) as i64;
    let off = offset as i64;
    let mut stmt = conn
        .prepare(
            "SELECT turn_json FROM turns WHERE thread_id = ?1 ORDER BY seq ASC LIMIT ?2 OFFSET ?3",
        )
        .map_err(|e| format!("sqlite page prep: {e}"))?;
    let mut rows = stmt
        .query(params![thread_id, lim, off])
        .map_err(|e| format!("sqlite page query: {e}"))?;
    let mut turns = Vec::with_capacity(lim as usize);
    while let Some(row) = rows
        .next()
        .map_err(|e| format!("sqlite page next: {e}"))?
    {
        if let Some(raw) = row_str(row, 0)
            && let Ok(turn) = serde_json::from_str::<SavedTurn>(raw)
        {
            turns.push(turn);
        }
    }
    Ok((turns, total.max(0) as usize))
}

#[cfg(test)]
mod wave3a_tests {
    use super::*;
    use crate::workspace_state::io::{
        FNV1A_OFFSET_BASIS, FNV1A_PRIME, compact_state_for_disk, fnv1a_64, hash_turns,
        serialize_workspace_index_bytes,
    };
    use crate::workspace_state::split_store::save_split_precompacted;
    use crate::workspace_state::types::{SavedModifiedFile, SavedUsageTotals};
    use orchestrator_core::AgentKind;

    fn fixture_turn(id: usize, text: &str, long_thinking: bool) -> SavedTurn {
        SavedTurn {
            id,
            is_user: id % 2 == 1,
            user_text: if id % 2 == 1 {
                text.to_string()
            } else {
                String::new()
            },
            attachments: Vec::new(),
            markdown_text: if id % 2 == 0 {
                format!("resp {text} — café 🚀")
            } else {
                String::new()
            },
            kind: AgentKind::Antigravity,
            model_label: "Gemini 4 Neon".into(),
            working_dir: "C:/repo".into(),
            was_active: false,
            thinking_text: if long_thinking {
                "t".repeat(3_500)
            } else {
                String::new()
            },
            analyzed_files: vec!["src/main.rs".into()],
            modified_files: vec![SavedModifiedFile {
                path: "src/lib.rs".into(),
                snippet: if long_thinking {
                    Some("s".repeat(1_200))
                } else {
                    Some("+ok".into())
                },
            }],
            tools: if long_thinking {
                (0..28).map(|i| (format!("tool_{i}"), "ok".into())).collect()
            } else {
                vec![("fs_read".into(), "ok".into())]
            },
            usage: SavedUsageTotals {
                input: 120,
                output: 45,
                cache: 30,
                thinking: 10,
                cost: 0.0,
                has_cost: false,
                turns: 1,
            },
            error_text: None,
            task_plan: None,
            starred: id == 2,
        }
    }

    fn fixture_thread(id: &str, turns: Vec<SavedTurn>) -> SavedThread {
        serde_json::from_value::<SavedThread>(serde_json::json!({
            "id": id,
            "title": format!("Thread {id}"),
            "working_dir": "C:/repo",
            "last_kind": "Antigravity",
            "last_model_label": "Gemini 4 Neon",
            "usage": { "input": 100, "output": 50, "cache": 10, "thinking": 5, "cost": 0.0, "has_cost": false, "turns": 2 }
        }))
        .map(|mut t| {
            t.turns = turns;
            t
        })
        .unwrap()
    }

    #[test]
    fn fnv1a_writer_hash_turns_is_deterministic_and_matches_vec_reference() {
        let turns = vec![
            fixture_turn(1, "hello world", false),
            fixture_turn(2, "second turn", true),
            fixture_turn(3, "third turn", false),
        ];

        // Legacy reference hash via serde_json::to_vec + fnv1a_64.
        let mut expected = FNV1A_OFFSET_BASIS;
        for t in &turns {
            let bytes = serde_json::to_vec(t).unwrap();
            expected ^= fnv1a_64(&bytes);
            expected = expected.wrapping_mul(FNV1A_PRIME);
        }

        let h1 = hash_turns(&turns);
        let h2 = hash_turns(&turns);
        assert_eq!(h1, h2, "hash_turns must be deterministic");
        assert_eq!(
            h1, expected,
            "Fnv1aWriter hash_turns must match legacy Vec<u8> FNV-1a bit-for-bit"
        );

        let mut modified = turns.clone();
        modified[1].starred = !modified[1].starred;
        assert_ne!(hash_turns(&modified), h1, "starred mutation must change hash");

        // Verify zero-clone serializers match clone+clear reference byte-for-byte,
        // including preserving nested `usage.turns` integer fields.
        let state = SavedWorkspaceState {
            active_working_dir: "C:/repo".into(),
            account_choice: [Some("work".into()), None, None, None],
            threads: vec![fixture_thread("t-ser", turns)],
            ..Default::default()
        };

        let mut thread_ref = state.threads[0].clone();
        thread_ref.turns.clear();
        let expected_thread_json = serde_json::to_vec(&thread_ref).unwrap();
        let mut actual_thread_json = Vec::new();
        write_thread_meta_json(&mut actual_thread_json, &state.threads[0]).unwrap();
        assert_eq!(actual_thread_json, expected_thread_json);

        let mut ws_meta_ref = state.clone();
        ws_meta_ref.threads.clear();
        let expected_ws_meta = serde_json::to_vec(&ws_meta_ref).unwrap();
        let mut actual_ws_meta = Vec::new();
        write_workspace_meta_json(&mut actual_ws_meta, &state).unwrap();
        assert_eq!(actual_ws_meta, expected_ws_meta);

        let mut ws_idx_ref = state.clone();
        for t in &mut ws_idx_ref.threads {
            t.turns.clear();
        }
        let expected_idx = serde_json::to_vec(&ws_idx_ref).unwrap();
        let actual_idx = serialize_workspace_index_bytes(&state).unwrap();
        assert_eq!(actual_idx, expected_idx);
    }

    #[test]
    fn persistent_sqlite_connection_reuses_handle_and_saves_100_threads_incrementally() {
        let dir1 = tempfile::tempdir().unwrap();
        let dir2 = tempfile::tempdir().unwrap();

        let threads: Vec<SavedThread> = (0..100)
            .map(|i| {
                let turns = (1..=6)
                    .map(|seq| fixture_turn(seq, &format!("t{i}-turn{seq}"), seq <= 2))
                    .collect();
                fixture_thread(&format!("thread-{i:03}"), turns)
            })
            .collect();

        let mut state = SavedWorkspaceState {
            active_working_dir: "C:/repo".into(),
            active_thread_id: Some("thread-042".into()),
            account_choice: [Some("acct-a".into()), None, None, None],
            threads,
            ..Default::default()
        };

        let mut db = PersistentWorkspaceDb::new();
        let mut split_cache: HashMap<String, (usize, u64)> = HashMap::new();

        // Save 1 (initial durable save of 100 threads).
        compact_state_for_disk(&mut state);
        let hashes1: Vec<u64> = state.threads.iter().map(|t| hash_turns(&t.turns)).collect();
        save_split_precompacted(
            dir1.path(),
            &state,
            &hashes1,
            true,
            Some(&mut split_cache),
            Some(&mut db),
            None,
            None,
        )
        .unwrap();
        assert_eq!(db.open_count(), 1, "first save must open SQLite once");

        // Save 2 (incremental: append 1 turn to thread-042 and edit 1 turn in thread-007).
        state.threads[42]
            .turns
            .push(fixture_turn(7, "brand new turn 7", false));
        state.threads[7].turns[5].markdown_text = "edited reply in thread 7".into();
        compact_state_for_disk(&mut state);
        let hashes2: Vec<u64> = state.threads.iter().map(|t| hash_turns(&t.turns)).collect();
        save_split_precompacted(
            dir1.path(),
            &state,
            &hashes2,
            false,
            Some(&mut split_cache),
            Some(&mut db),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            db.open_count(),
            1,
            "second save must reuse persistent SQLite connection"
        );

        // Save 3 (durable flush on same path still reuses the same handle).
        save_split_precompacted(
            dir1.path(),
            &state,
            &hashes2,
            true,
            Some(&mut split_cache),
            Some(&mut db),
            None,
            None,
        )
        .unwrap();
        assert_eq!(db.open_count(), 1);

        let reloaded = load_workspace_sqlite_in(dir1.path()).expect("reload 100 threads");
        assert_eq!(reloaded.threads.len(), 100);
        assert_eq!(reloaded.account_choice, state.account_choice);
        assert_eq!(reloaded.threads[42].turns.len(), 7);
        assert_eq!(reloaded.threads[42].turns[6].user_text, "brand new turn 7");
        assert_eq!(
            reloaded.threads[7].turns[5].markdown_text,
            "edited reply in thread 7"
        );
        // Unchanged thread preserves all turns and compaction bounds on old turns.
        assert_eq!(reloaded.threads[0].turns.len(), 6);
        assert!(reloaded.threads[0].turns[0].thinking_text.chars().count() <= 2_001);
        assert_eq!(reloaded.threads[0].turns[0].tools.len(), 20);
        assert_eq!(reloaded.threads[99].turns.len(), 6);

        // Anti-empty-wipe guard: accidental empty turns without `edited` must not wipe SQLite rows.
        let mut accidental = state.clone();
        accidental.threads[10].turns.clear();
        let accidental_hashes: Vec<u64> = accidental
            .threads
            .iter()
            .map(|t| hash_turns(&t.turns))
            .collect();
        db.save_precompacted(dir1.path(), &accidental, &accidental_hashes, None)
            .unwrap();
        assert_eq!(db.open_count(), 1);
        let protected = load_workspace_sqlite_in(dir1.path()).unwrap();
        assert_eq!(
            protected.threads[10].turns.len(),
            6,
            "ordinary empty snapshot must not wipe persisted SQLite turns"
        );

        // Path change triggers safe reconnect fallback to the new database file.
        db.save_precompacted(dir2.path(), &state, &hashes2, None)
            .unwrap();
        assert_eq!(
            db.open_count(),
            2,
            "switching base_dir must reconnect cleanly to the new workspace.db"
        );
        let reloaded_dir2 = load_workspace_sqlite_in(dir2.path()).expect("reload dir2");
        assert_eq!(reloaded_dir2.threads.len(), 100);
        assert_eq!(reloaded_dir2.threads[42].turns.len(), 7);
    }
}
