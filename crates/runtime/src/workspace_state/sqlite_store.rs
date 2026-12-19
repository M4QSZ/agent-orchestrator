//! Almacenamiento SQLite WAL (`workspace.db`) con upserts incrementales y paginación nativa.
//!
//! Diseñado para Escritorio (Windows/macOS/Linux) y API móvil (`/v1/*` iOS/Android):
//! - `PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;` -> commits en microsegundos, seguros ante apagones.
//! - Solo escribe filas `turns` de hilos cuyo hash de turnos cambió (con ruta rápida append-only).
//! - Paginación nativa `LIMIT/OFFSET` para carga perezosa y clientes remotos.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

use super::io::{compact_state_for_disk, hash_turns};
use super::types::{SavedThread, SavedTurn, SavedWorkspaceState};

pub const WORKSPACE_DB_FILE: &str = "workspace.db";

pub fn workspace_db_path_in(base_dir: &Path) -> PathBuf {
    base_dir.join(WORKSPACE_DB_FILE)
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

/// Persiste el espacio de trabajo en `workspace.db` (SQLite WAL) dentro de una única transacción.
/// Solo reescribe turnos de los hilos modificados (o hace append de turnos nuevos).
pub fn save_workspace_sqlite_in(
    base_dir: &Path,
    state: &SavedWorkspaceState,
    edited: Option<&str>,
) -> Result<(), String> {
    let mut compacted = state.clone();
    compact_state_for_disk(&mut compacted);

    let mut conn = open_workspace_db(base_dir)?;
    let tx = conn.transaction().map_err(|e| format!("sqlite tx: {e}"))?;

    // Leer estado previo de hashes/longitudes por hilo para upsert incremental.
    let mut existing: HashMap<String, (usize, u64)> = HashMap::new();
    {
        let mut stmt = tx
            .prepare("SELECT id, turn_count, turns_hash FROM threads")
            .map_err(|e| format!("sqlite prep threads: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                let id: String = r.get(0)?;
                let cnt: i64 = r.get(1)?;
                let hash: i64 = r.get(2)?;
                Ok((id, (cnt.max(0) as usize, hash as u64)))
            })
            .map_err(|e| format!("sqlite query threads: {e}"))?;
        for row in rows.flatten() {
            existing.insert(row.0, row.1);
        }
    }

    let mut active_ids = HashSet::with_capacity(compacted.threads.len());
    for (ord, thread) in compacted.threads.iter_mut().enumerate() {
        active_ids.insert(thread.id.clone());
        let new_len = thread.turns.len();
        let full_hash = hash_turns(&thread.turns);
        let is_edited = edited == Some(thread.id.as_str());
        let prev = existing.get(&thread.id).copied();

        let unchanged = !is_edited
            && prev.is_some_and(|(pl, ph)| pl == new_len && ph == full_hash);

        if !unchanged {
            let can_append = !is_edited
                && prev.is_some_and(|(pl, ph)| {
                    new_len > pl && hash_turns(&thread.turns[..pl]) == ph
                });
            if can_append {
                let prev_len = prev.map(|(pl, _)| pl).unwrap_or(0);
                let mut ins = tx
                    .prepare_cached(
                        "INSERT OR REPLACE INTO turns(thread_id, seq, turn_json) VALUES (?1, ?2, ?3)",
                    )
                    .map_err(|e| format!("sqlite ins turn: {e}"))?;
                for (offset, turn) in thread.turns[prev_len..].iter().enumerate() {
                    let seq = (prev_len + offset) as i64;
                    let json = serde_json::to_string(turn).map_err(|e| e.to_string())?;
                    ins.execute(params![&thread.id, seq, json])
                        .map_err(|e| format!("sqlite exec turn: {e}"))?;
                }
            } else {
                tx.execute("DELETE FROM turns WHERE thread_id = ?1", params![&thread.id])
                    .map_err(|e| format!("sqlite del turns: {e}"))?;
                let mut ins = tx
                    .prepare_cached(
                        "INSERT INTO turns(thread_id, seq, turn_json) VALUES (?1, ?2, ?3)",
                    )
                    .map_err(|e| format!("sqlite ins turn: {e}"))?;
                for (seq, turn) in thread.turns.iter().enumerate() {
                    let json = serde_json::to_string(turn).map_err(|e| e.to_string())?;
                    ins.execute(params![&thread.id, seq as i64, json])
                        .map_err(|e| format!("sqlite exec turn: {e}"))?;
                }
            }
        }

        // Serializar metadatos del hilo sin turns embebidos.
        let saved_turns = std::mem::take(&mut thread.turns);
        let meta_json = serde_json::to_string(&*thread).map_err(|e| e.to_string())?;
        thread.turns = saved_turns;
        thread.turns.clear();

        tx.execute(
            "INSERT INTO threads(id, ord, meta_json, turn_count, turns_hash)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
               ord = excluded.ord,
               meta_json = excluded.meta_json,
               turn_count = excluded.turn_count,
               turns_hash = excluded.turns_hash",
            params![
                &thread.id,
                ord as i64,
                meta_json,
                new_len as i64,
                full_hash as i64
            ],
        )
        .map_err(|e| format!("sqlite upsert thread: {e}"))?;
    }

    // Borrar hilos eliminados del workspace.
    for old_id in existing.keys() {
        if !active_ids.contains(old_id) {
            tx.execute("DELETE FROM turns WHERE thread_id = ?1", params![old_id])
                .map_err(|e| format!("sqlite prune turns: {e}"))?;
            tx.execute("DELETE FROM threads WHERE id = ?1", params![old_id])
                .map_err(|e| format!("sqlite prune thread: {e}"))?;
        }
    }

    // Guardar metadatos globales (con `threads` vacío).
    compacted.threads.clear();
    let meta_json = serde_json::to_string(&compacted).map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO workspace_meta(key, value_json) VALUES ('state', ?1)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
        params![meta_json],
    )
    .map_err(|e| format!("sqlite upsert meta: {e}"))?;

    tx.commit().map_err(|e| format!("sqlite commit: {e}"))?;
    Ok(())
}

/// Carga el estado completo del espacio de trabajo desde `workspace.db` (SQLite WAL).
pub fn load_workspace_sqlite_in(base_dir: &Path) -> Option<SavedWorkspaceState> {
    let db_path = workspace_db_path_in(base_dir);
    if !db_path.is_file() {
        return None;
    }
    let conn = Connection::open(&db_path).ok()?;
    let _ = conn.execute_batch("PRAGMA busy_timeout = 3000;");
    let meta_json: String = conn
        .query_row(
            "SELECT value_json FROM workspace_meta WHERE key = 'state'",
            [],
            |r| r.get(0),
        )
        .optional()
        .ok()??;
    let mut state: SavedWorkspaceState = serde_json::from_str(&meta_json).ok()?;

    let mut stmt = conn
        .prepare("SELECT id, meta_json FROM threads ORDER BY ord ASC")
        .ok()?;
    let thread_rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .ok()?;
    let mut threads = Vec::new();
    let mut turn_stmt = conn
        .prepare("SELECT turn_json FROM turns WHERE thread_id = ?1 ORDER BY seq ASC")
        .ok()?;
    for row in thread_rows.flatten() {
        let (tid, tmeta) = row;
        let Ok(mut thread) = serde_json::from_str::<SavedThread>(&tmeta) else {
            continue;
        };
        let t_rows = turn_stmt
            .query_map(params![&tid], |r| r.get::<_, String>(0))
            .ok();
        if let Some(iter) = t_rows {
            thread.turns = iter
                .flatten()
                .filter_map(|raw| serde_json::from_str::<SavedTurn>(&raw).ok())
                .collect();
        }
        threads.push(thread);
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
    let _ = conn.execute_batch("PRAGMA busy_timeout = 3000;");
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
    let rows = stmt
        .query_map(params![thread_id, lim, off], |r| r.get::<_, String>(0))
        .map_err(|e| format!("sqlite page query: {e}"))?;
    let turns = rows
        .flatten()
        .filter_map(|raw| serde_json::from_str::<SavedTurn>(&raw).ok())
        .collect();
    Ok((turns, total.max(0) as usize))
}
