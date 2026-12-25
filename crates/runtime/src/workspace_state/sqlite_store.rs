//! Almacenamiento SQLite WAL (`workspace.db`) con upserts incrementales y paginación nativa.
//!
//! Diseñado para Escritorio (Windows/macOS/Linux) y API móvil (`/v1/*` iOS/Android):
//! - `PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;` -> commits en microsegundos, seguros ante apagones.
//! - Solo escribe filas `turns` de hilos cuyo hash de turnos cambió (con ruta rápida append-only).
//! - Paginación nativa `LIMIT/OFFSET` para carga perezosa y clientes remotos.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

use super::io::{
    compact_cow, hash_turns, write_thread_meta_json, write_workspace_meta_json,
};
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
        let _ = conn.execute_batch(
            "PRAGMA busy_timeout = 1500;
             PRAGMA wal_checkpoint(TRUNCATE);
             PRAGMA incremental_vacuum(128);
             PRAGMA optimize;
             PRAGMA shrink_memory;",
        );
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
         PRAGMA cache_size = -1024;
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

/// Conexión SQLite WAL persistente reutilizada por el hilo `cockpit-persist` para evitar
/// `Connection::open` + PRAGMA + DDL en cada guardado, con reconexión automática segura
/// si cambia la ruta, desaparece el archivo o ocurre algún error de SQLite.
pub(super) struct PersistentWorkspaceDb {
    base_dir: PathBuf,
    db_path: PathBuf,
    conn: Option<Connection>,
    open_count: usize,
    save_count: usize,
}

impl PersistentWorkspaceDb {
    pub(super) fn new() -> Self {
        Self {
            base_dir: PathBuf::new(),
            db_path: PathBuf::new(),
            conn: None,
            open_count: 0,
            save_count: 0,
        }
    }

    fn reconnect(&mut self, base_dir: &Path) -> Result<&mut Connection, String> {
        self.conn = None;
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

    pub(super) fn save_precompacted(
        &mut self,
        base_dir: &Path,
        state: &SavedWorkspaceState,
        turn_hashes: &[u64],
        edited: Option<&str>,
    ) -> Result<(), String> {
        let had_conn = self.conn.is_some();
        let first = self.ensure_conn(base_dir).and_then(|conn| {
            save_workspace_sqlite_with_conn(conn, state, Some(turn_hashes), edited)
        });
        let res = if first.is_ok() || !had_conn {
            first
        } else {
            // Fallback seguro de reconexión si la conexión persistente falló (DB reemplazada/bloqueada).
            let conn = self.reconnect(base_dir)?;
            save_workspace_sqlite_with_conn(conn, state, Some(turn_hashes), edited)
        };
        if res.is_ok() {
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
    pub(super) fn open_count(&self) -> usize {
        self.open_count
    }
}

fn save_workspace_sqlite_with_conn(
    conn: &mut Connection,
    state: &SavedWorkspaceState,
    precomputed_hashes: Option<&[u64]>,
    edited: Option<&str>,
) -> Result<(), String> {
    let tx = conn.transaction().map_err(|e| format!("sqlite tx: {e}"))?;

    // Leer estado previo de hashes/longitudes por hilo para upsert incremental.
    let mut existing: HashMap<String, (usize, u64)> = HashMap::new();
    {
        let mut stmt = tx
            .prepare_cached("SELECT id, turn_count, turns_hash FROM threads")
            .map_err(|e| format!("sqlite prep threads: {e}"))?;
        let mut rows = stmt
            .query([])
            .map_err(|e| format!("sqlite query threads: {e}"))?;
        while let Some(r) = rows
            .next()
            .map_err(|e| format!("sqlite next threads: {e}"))?
        {
            if let Some(id) = row_str(r, 0) {
                let cnt: i64 = r.get(1).unwrap_or(0);
                let hash: i64 = r.get(2).unwrap_or(0);
                existing.insert(id.to_owned(), (cnt.max(0) as usize, hash as u64));
            }
        }
    }

    let mut active_ids = HashSet::<&str>::with_capacity(state.threads.len());
    let mut json_buf: Vec<u8> = Vec::with_capacity(2048);

    for (ord, thread) in state.threads.iter().enumerate() {
        active_ids.insert(thread.id.as_str());
        let new_len = thread.turns.len();
        let full_hash = precomputed_hashes
            .and_then(|hashes| hashes.get(ord).copied())
            .unwrap_or_else(|| hash_turns(&thread.turns));
        let is_edited = edited == Some(thread.id.as_str());
        let prev = existing.get(&thread.id).copied();

        // Guardia anti-borrado equivalente a `split_store`: un snapshot ordinario (no `edited`)
        // con 0 turnos nunca debe vaciar un hilo que ya tenía turnos válidos persistidos.
        let veto_empty_wipe = !is_edited && new_len == 0 && prev.is_some_and(|(pl, _)| pl > 0);
        let unchanged = !is_edited
            && (veto_empty_wipe || prev.is_some_and(|(pl, ph)| pl == new_len && ph == full_hash));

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
                    json_buf.clear();
                    serde_json::to_writer(&mut json_buf, turn).map_err(|e| e.to_string())?;
                    let json = std::str::from_utf8(&json_buf).map_err(|e| e.to_string())?;
                    ins.execute(params![&thread.id, seq, json])
                        .map_err(|e| format!("sqlite exec turn: {e}"))?;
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
                for (seq, turn) in thread.turns.iter().enumerate() {
                    json_buf.clear();
                    serde_json::to_writer(&mut json_buf, turn).map_err(|e| e.to_string())?;
                    let json = std::str::from_utf8(&json_buf).map_err(|e| e.to_string())?;
                    ins.execute(params![&thread.id, seq as i64, json])
                        .map_err(|e| format!("sqlite exec turn: {e}"))?;
                }
            }
        }

        let (stored_len, stored_hash) = if veto_empty_wipe {
            prev.unwrap_or((new_len, full_hash))
        } else {
            (new_len, full_hash)
        };

        // Serializar metadatos del hilo sin turns embebidos y sin clonar ni mutar `thread`.
        json_buf.clear();
        write_thread_meta_json(&mut json_buf, thread)?;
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
        }
    }

    // Guardar metadatos globales (con `threads` vacío) sin clonar ni mutar `state`.
    json_buf.clear();
    write_workspace_meta_json(&mut json_buf, state)?;
    let meta_json = std::str::from_utf8(&json_buf).map_err(|e| e.to_string())?;
    {
        let mut upsert_meta = tx
            .prepare_cached(
                "INSERT INTO workspace_meta(key, value_json) VALUES ('state', ?1)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            )
            .map_err(|e| format!("sqlite prep upsert meta: {e}"))?;
        upsert_meta
            .execute(params![meta_json])
            .map_err(|e| format!("sqlite upsert meta: {e}"))?;
    }

    tx.commit().map_err(|e| format!("sqlite commit: {e}"))?;
    Ok(())
}

/// Persiste un estado ya compactado con hashes precomputados abriendo una conexión puntual.
pub(super) fn save_workspace_sqlite_precompacted_in(
    base_dir: &Path,
    state: &SavedWorkspaceState,
    turn_hashes: &[u64],
    edited: Option<&str>,
) -> Result<(), String> {
    let mut conn = open_workspace_db(base_dir)?;
    save_workspace_sqlite_with_conn(&mut conn, state, Some(turn_hashes), edited)
}

/// Persiste el espacio de trabajo en `workspace.db` (SQLite WAL) dentro de una única transacción.
/// Solo reescribe turnos de los hilos modificados (o hace append de turnos nuevos).
pub fn save_workspace_sqlite_in(
    base_dir: &Path,
    state: &SavedWorkspaceState,
    edited: Option<&str>,
) -> Result<(), String> {
    let compacted = compact_cow(state);
    let mut conn = open_workspace_db(base_dir)?;
    save_workspace_sqlite_with_conn(&mut conn, &compacted, None, edited)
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
pub fn load_workspace_sqlite_in(base_dir: &Path) -> Option<SavedWorkspaceState> {
    let db_path = workspace_db_path_in(base_dir);
    if !db_path.is_file() {
        return None;
    }
    let conn = Connection::open(&db_path).ok()?;
    let _ = conn.execute_batch("PRAGMA busy_timeout = 3000; PRAGMA temp_store = MEMORY;");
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
    let mut thread_index: HashMap<String, usize> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, meta_json, turn_count FROM threads ORDER BY ord ASC")
            .ok()?;
        let mut rows = stmt.query([]).ok()?;
        while let Ok(Some(row)) = rows.next() {
            let Some(tid) = row_str(row, 0) else {
                continue;
            };
            let Some(tmeta) = row_str(row, 1) else {
                continue;
            };
            let Ok(mut thread) = serde_json::from_str::<SavedThread>(tmeta) else {
                continue;
            };
            let cnt = row.get::<_, i64>(2).unwrap_or(0).max(0) as usize;
            if cnt > 0 {
                thread.turns = Vec::with_capacity(cnt);
            }
            let ix = threads.len();
            thread_index.insert(tid.to_owned(), ix);
            threads.push(thread);
        }
    }

    if !threads.is_empty() {
        if let Ok(mut turn_stmt) =
            conn.prepare("SELECT thread_id, turn_json FROM turns ORDER BY thread_id ASC, seq ASC")
        {
            if let Ok(mut rows) = turn_stmt.query([]) {
                while let Ok(Some(row)) = rows.next() {
                    let Some(tid) = row_str(row, 0) else {
                        continue;
                    };
                    let Some(&ix) = thread_index.get(tid) else {
                        continue;
                    };
                    let Some(raw) = row_str(row, 1) else {
                        continue;
                    };
                    if let Ok(turn) = serde_json::from_str::<SavedTurn>(raw) {
                        threads[ix].turns.push(turn);
                    }
                }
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
    let _ = conn.execute_batch("PRAGMA busy_timeout = 3000; PRAGMA temp_store = MEMORY;");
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
        FNV1A_OFFSET_BASIS, FNV1A_PRIME, compact_state_for_disk, fnv1a_64,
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
