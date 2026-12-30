//! Cerebro persistente SQLite + FTS5 (0 MB vector DB, multiplataforma Win/Linux/macOS):
//!
//! 1. **Memoria persistente dual (`memories` + `memories_fts`):**
//!    - `global`: preferencias, estilo y contexto personal (ideal para Modo Simple).
//!    - `project:<ruta>`: decisiones técnicas y convenciones por repositorio (Modo Pro).
//! 2. **Índice FTS5 de hilos (`thread_turns_fts`):**
//!    - Búsqueda full-text instantánea BM25 en miles de turnos sin cargar todo en RAM.
// cockpit-size: Memory queries, FTS migrations, and compaction use the same connection initialization and schema invariants.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: i64,
    pub scope: String,
    pub category: String,
    pub title: String,
    pub content: String,
    pub tags: String,
    pub updated_at_utc: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreadSearchHit {
    pub thread_id: String,
    pub turn_idx: usize,
    pub title: String,
    pub project: String,
    pub role: String,
    pub snippet: String,
}

pub fn default_db_path() -> PathBuf {
    app_data_dir().join("cockpit_brain.db")
}

pub fn normalize_project_scope(project_root: &Path) -> String {
    let norm = project_root
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    format!("project:{norm}")
}

fn open_db(path: &Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let already_non_empty = std::fs::metadata(path).is_ok_and(|m| m.len() > 0);
    let conn =
        Connection::open(path).map_err(|e| format!("No se pudo abrir SQLite `{}`: {e}", path.display()))?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(1500));
    let _ = conn.execute_batch(
        "PRAGMA synchronous = NORMAL;\nPRAGMA temp_store = MEMORY;\nPRAGMA cache_size = -4000;\nPRAGMA journal_size_limit = 8388608;",
    );
    static INITIALIZED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> =
        std::sync::OnceLock::new();
    let set = INITIALIZED.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    let needs_init = !already_non_empty
        || set
            .lock()
            .map(|guard| !guard.contains(path))
            .unwrap_or(true);
    if needs_init {
        init_schema(&conn)?;
        if let Ok(mut guard) = set.lock() {
            guard.insert(path.to_path_buf());
        }
    }
    Ok(conn)
}

fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        PRAGMA auto_vacuum = INCREMENTAL;
        PRAGMA journal_mode = WAL;

        CREATE TABLE IF NOT EXISTS memories (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            scope TEXT NOT NULL,
            category TEXT NOT NULL,
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            tags TEXT NOT NULL DEFAULT '',
            created_at_utc INTEGER NOT NULL,
            updated_at_utc INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_memories_scope ON memories(scope, updated_at_utc DESC);

        CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
            title,
            content,
            tags,
            content='memories',
            content_rowid='id',
            tokenize='unicode61 remove_diacritics 2'
        );

        CREATE TRIGGER IF NOT EXISTS memories_ai AFTER INSERT ON memories BEGIN
            INSERT INTO memories_fts(rowid, title, content, tags)
            VALUES (new.id, new.title, new.content, new.tags);
        END;
        CREATE TRIGGER IF NOT EXISTS memories_ad AFTER DELETE ON memories BEGIN
            INSERT INTO memories_fts(memories_fts, rowid, title, content, tags)
            VALUES ('delete', old.id, old.title, old.content, old.tags);
        END;
        CREATE TRIGGER IF NOT EXISTS memories_au AFTER UPDATE ON memories BEGIN
            INSERT INTO memories_fts(memories_fts, rowid, title, content, tags)
            VALUES ('delete', old.id, old.title, old.content, old.tags);
            INSERT INTO memories_fts(rowid, title, content, tags)
            VALUES (new.id, new.title, new.content, new.tags);
        END;

        CREATE VIRTUAL TABLE IF NOT EXISTS thread_turns_fts USING fts5(
            thread_id UNINDEXED,
            turn_idx UNINDEXED,
            role UNINDEXED,
            title,
            project,
            body,
            tokenize='unicode61 remove_diacritics 2',
            detail=column
        );
        "#,
    )
    .map_err(|e| format!("Error inicializando esquema SQLite FTS5: {e}"))?;
    init_thread_turns_index(conn).map_err(|e| format!("Error inicializando índice de turnos: {e}"))?;
    crate::memory_semantic::init_semantic_tables(conn)?;
    // Migraciones ACE/Graphiti (compatibles con bases SQLite existentes).
    for ddl in [
        "ALTER TABLE memories ADD COLUMN hit_count INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE memories ADD COLUMN strength REAL NOT NULL DEFAULT 1.0",
        "ALTER TABLE memories ADD COLUMN superseded_by INTEGER",
        "ALTER TABLE memories ADD COLUMN last_recalled_utc INTEGER NOT NULL DEFAULT 0",
    ] {
        let _ = conn.execute(ddl, []);
    }
    Ok(())
}

fn init_thread_turns_index(conn: &Connection) -> rusqlite::Result<()> {
    let tx = rusqlite::Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS thread_turns_index (
             thread_id TEXT NOT NULL,
             turn_idx INTEGER NOT NULL,
             fts_rowid INTEGER NOT NULL,
             PRIMARY KEY(thread_id, turn_idx)
         );
         CREATE INDEX IF NOT EXISTS idx_tti_tid ON thread_turns_index(thread_id);
         CREATE TABLE IF NOT EXISTS thread_turns_legacy_duplicates (
             thread_id TEXT NOT NULL,
             fts_rowid INTEGER NOT NULL,
             PRIMARY KEY(thread_id, fts_rowid)
         );",
    )?;
    let needs_backfill = tx.query_row(
        "SELECT NOT EXISTS (SELECT 1 FROM thread_turns_index)
             AND EXISTS (SELECT 1 FROM thread_turns_fts)",
        [],
        |row| row.get::<_, bool>(0),
    )?;
    if needs_backfill {
        // Older writers could race and insert multiple rows for the same turn.
        // Track every row without removing legacy search results during migration.
        tx.execute_batch(
            "INSERT INTO thread_turns_index(thread_id, turn_idx, fts_rowid)
             SELECT thread_id, CAST(turn_idx AS INTEGER), MIN(rowid)
             FROM thread_turns_fts
             GROUP BY thread_id, CAST(turn_idx AS INTEGER);
             INSERT OR IGNORE INTO thread_turns_legacy_duplicates(thread_id, fts_rowid)
             SELECT f.thread_id, f.rowid
             FROM thread_turns_fts AS f
             JOIN thread_turns_index AS i
               ON i.thread_id = f.thread_id AND i.turn_idx = CAST(f.turn_idx AS INTEGER)
             WHERE f.rowid <> i.fts_rowid;",
        )?;
    }
    tx.commit()
}

/// Factor acotado de decaimiento temporal y refuerzo por uso (`0.30` piso .. `1.50` techo),
/// inspirado en *New Theory of Disuse* / Mem0 v3+.
pub fn compute_decay_multiplier(
    updated_at_utc: i64,
    last_recalled_utc: i64,
    hit_count: i64,
    now_utc: i64,
) -> f32 {
    let freshest = updated_at_utc.max(last_recalled_utc);
    let age_days = (now_utc.saturating_sub(freshest).max(0) as f32) / 86_400.0;
    let recency = (1.0 / (1.0 + age_days / 30.0)).max(0.30);
    let reinforcement = 1.0 + (hit_count.max(0) as f32).ln_1p() * 0.20;
    (recency * reinforcement).clamp(0.30, 1.50)
}

/// Marca una memoria como obsoleta/reemplazada (`superseded_by`) sin borrarla físicamente:
/// conserva trazabilidad histórica pero nunca vuelve a inyectarse en prompts.
pub fn supersede_in(
    db_path: &Path,
    old_id: i64,
    replaced_by_id: Option<i64>,
) -> Result<bool, String> {
    let conn = open_db(db_path)?;
    let now = chrono::Utc::now().timestamp();
    let marker = replaced_by_id.unwrap_or(0);
    let n = conn
        .execute(
            "UPDATE memories SET superseded_by = ?1, updated_at_utc = ?2 WHERE id = ?3",
            params![marker, now, old_id],
        )
        .map_err(|e| format!("Error marcando memoria #{old_id} como superseded: {e}"))?;
    Ok(n > 0)
}

pub fn supersede(old_id: i64, replaced_by_id: Option<i64>) -> Result<bool, String> {
    supersede_in(&default_db_path(), old_id, replaced_by_id)
}

/// Refuerza una memoria confirmada por evidencia/uso exitoso (`hit_count += 1`).
pub fn reinforce_in(db_path: &Path, id: i64) -> Result<bool, String> {
    let conn = open_db(db_path)?;
    let now = chrono::Utc::now().timestamp();
    let n = conn
        .execute(
            "UPDATE memories SET hit_count = hit_count + 1, last_recalled_utc = ?1, strength = MIN(1.5, strength + 0.1) WHERE id = ?2 AND superseded_by IS NULL",
            params![now, id],
        )
        .map_err(|e| format!("Error reforzando memoria #{id}: {e}"))?;
    Ok(n > 0)
}

pub fn reinforce(id: i64) -> Result<bool, String> {
    reinforce_in(&default_db_path(), id)
}

fn build_fts_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::trim)
        .filter(|t| t.chars().count() >= 2)
        .take(10)
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" OR "))
    }
}

pub fn remember_in(
    db_path: &Path,
    scope: &str,
    category: &str,
    title: &str,
    content: &str,
    tags: &str,
) -> Result<MemoryEntry, String> {
    let title = title.trim();
    let content = content.trim();
    if title.is_empty() || content.is_empty() {
        return Err("`title` y `content` son obligatorios para guardar memoria.".into());
    }
    let scope = if scope.trim().is_empty() { "global" } else { scope.trim() };
    let category = if category.trim().is_empty() { "fact" } else { category.trim() };
    let now = chrono::Utc::now().timestamp();
    let conn = open_db(db_path)?;

    // Deduplicación por (scope, title) activa: actualiza in-place y reactiva fuerza si ya existe.
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM memories WHERE scope = ?1 AND lower(title) = lower(?2) AND superseded_by IS NULL LIMIT 1",
            params![scope, title],
            |row| row.get(0),
        )
        .ok();

    let id = if let Some(eid) = existing {
        conn.execute(
            "UPDATE memories SET category = ?1, content = ?2, tags = ?3, updated_at_utc = ?4, strength = MIN(1.5, strength + 0.15) WHERE id = ?5",
            params![category, content, tags.trim(), now, eid],
        )
        .map_err(|e| format!("Error actualizando memoria: {e}"))?;
        eid
    } else {
        conn.execute(
            "INSERT INTO memories(scope, category, title, content, tags, created_at_utc, updated_at_utc) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![scope, category, title, content, tags.trim(), now],
        )
        .map_err(|e| format!("Error insertando memoria: {e}"))?;
        conn.last_insert_rowid()
    };

    let vec_blob = crate::memory_semantic::encode_vec(&crate::memory_semantic::embed_text(&format!(
        "{title} {content} {}",
        tags.trim()
    )));
    let _ = conn.execute(
        "INSERT OR REPLACE INTO memory_vectors(memory_id, dim, vec, provider) VALUES (?1, ?2, ?3, 'local-hybrid-256')",
        params![id, crate::memory_semantic::EMBED_DIM as i64, vec_blob],
    );

    Ok(MemoryEntry {
        id,
        scope: scope.to_string(),
        category: category.to_string(),
        title: title.to_string(),
        content: content.to_string(),
        tags: tags.trim().to_string(),
        updated_at_utc: now,
    })
}

pub fn remember(
    scope: &str,
    category: &str,
    title: &str,
    content: &str,
    tags: &str,
) -> Result<MemoryEntry, String> {
    remember_in(&default_db_path(), scope, category, title, content, tags)
}

pub fn recall_in(
    db_path: &Path,
    query: &str,
    project_root: Option<&Path>,
    limit: usize,
) -> Result<Vec<MemoryEntry>, String> {
    let conn = open_db(db_path)?;
    let lim = limit.clamp(1, 50) as i64;
    let proj_scope = project_root.map(normalize_project_scope);

    let Some(fts_q) = build_fts_query(query) else {
        return list_memories_in(db_path, proj_scope.as_deref(), limit);
    };

    let now_utc = chrono::Utc::now().timestamp();
    let mut out = Vec::new();
    let sql = if proj_scope.is_some() {
        "SELECT m.id, m.scope, m.category, m.title, m.content, m.tags, m.updated_at_utc
         FROM memories_fts f
         JOIN memories m ON m.id = f.rowid
         WHERE memories_fts MATCH ?1 AND m.superseded_by IS NULL AND (m.scope = 'global' OR m.scope = ?2)
         ORDER BY bm25(memories_fts) ASC, m.updated_at_utc DESC
         LIMIT ?3"
    } else {
        "SELECT m.id, m.scope, m.category, m.title, m.content, m.tags, m.updated_at_utc
         FROM memories_fts f
         JOIN memories m ON m.id = f.rowid
         WHERE memories_fts MATCH ?1 AND m.superseded_by IS NULL
         ORDER BY bm25(memories_fts) ASC, m.updated_at_utc DESC
         LIMIT ?2"
    };

    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("Error preparando recall FTS5: {e}"))?;
    let rows = if let Some(ref ps) = proj_scope {
        stmt.query_map(params![fts_q, ps, lim], map_memory_row)
    } else {
        stmt.query_map(params![fts_q, lim], map_memory_row)
    }
    .map_err(|e| format!("Error ejecutando recall FTS5: {e}"))?;

    for row in rows.flatten() {
        out.push(row);
    }

    // Fusión híbrida RRF + decay acotado (0.3×–1.5×) filtrando memorias `superseded`.
    let q_vec = crate::memory_semantic::embed_text(query);
    let mut by_id: std::collections::HashMap<i64, MemoryEntry> =
        out.iter().cloned().map(|m| (m.id, m)).collect();
    let mut decay_by_id: std::collections::HashMap<i64, f32> = std::collections::HashMap::new();
    let bm25_ids: Vec<i64> = out.iter().map(|m| m.id).collect();
    let cand_sql = if proj_scope.is_some() {
        "SELECT m.id, m.scope, m.category, m.title, m.content, m.tags, m.updated_at_utc, v.vec, m.hit_count, m.last_recalled_utc
         FROM memories m LEFT JOIN memory_vectors v ON v.memory_id = m.id
         WHERE m.superseded_by IS NULL AND (m.scope = 'global' OR m.scope = ?1)
         ORDER BY m.updated_at_utc DESC LIMIT 200"
    } else {
        "SELECT m.id, m.scope, m.category, m.title, m.content, m.tags, m.updated_at_utc, v.vec, m.hit_count, m.last_recalled_utc
         FROM memories m LEFT JOIN memory_vectors v ON v.memory_id = m.id
         WHERE m.superseded_by IS NULL
         ORDER BY m.updated_at_utc DESC LIMIT 200"
    };
    let mut sem_scored: Vec<(i64, f32)> = Vec::new();
    if let Ok(mut cstmt) = conn.prepare(cand_sql) {
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<(MemoryEntry, Option<Vec<u8>>, i64, i64)> {
            Ok((map_memory_row(row)?, row.get(7)?, row.get(8)?, row.get(9)?))
        };
        let iter = if let Some(ref ps) = proj_scope {
            cstmt.query_map(params![ps], map_row)
        } else {
            cstmt.query_map([], map_row)
        };
        if let Ok(mapped) = iter {
            for (entry, blob, hit_count, last_recalled) in mapped.flatten() {
                let decay = compute_decay_multiplier(
                    entry.updated_at_utc,
                    last_recalled,
                    hit_count,
                    now_utc,
                );
                decay_by_id.insert(entry.id, decay);
                let ev = match blob {
                    Some(b) if !b.is_empty() => crate::memory_semantic::decode_vec(&b),
                    _ => crate::memory_semantic::embed_text(&format!(
                        "{} {} {}",
                        entry.title, entry.content, entry.tags
                    )),
                };
                let sim = crate::memory_semantic::cosine_similarity(&q_vec, &ev);
                if sim >= 0.22 {
                    sem_scored.push((entry.id, sim * decay));
                    by_id.entry(entry.id).or_insert(entry);
                }
            }
        }
    }
    let final_entries: Vec<MemoryEntry> = if sem_scored.is_empty() {
        out.sort_by(|a, b| {
            let da = decay_by_id.get(&a.id).copied().unwrap_or(1.0);
            let db = decay_by_id.get(&b.id).copied().unwrap_or(1.0);
            db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    } else {
        sem_scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let sem_ids: Vec<i64> = sem_scored.into_iter().map(|(id, _)| id).collect();
        let fused_ids = crate::memory_semantic::rrf_fuse(&bm25_ids, &sem_ids, limit.clamp(1, 50));
        let mut ranked: Vec<(f32, MemoryEntry)> = fused_ids
            .into_iter()
            .enumerate()
            .filter_map(|(rank, id)| {
                let entry = by_id.remove(&id)?;
                let decay = decay_by_id.get(&id).copied().unwrap_or(1.0);
                let score = (1.0 / (rank as f32 + 1.0)) * decay;
                Some((score, entry))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        ranked.into_iter().map(|(_, e)| e).collect()
    };

    for m in final_entries.iter().take(3) {
        let _ = conn.execute(
            "UPDATE memories SET hit_count = hit_count + 1, last_recalled_utc = ?1 WHERE id = ?2",
            params![now_utc, m.id],
        );
    }
    Ok(final_entries)
}

pub fn search_code_semantic(
    project_root: &Path,
    query: &str,
    limit: usize,
) -> Result<Vec<crate::memory_semantic::CodeChunkHit>, String> {
    let mut conn = open_db(&default_db_path())?;
    let scope = normalize_project_scope(project_root);
    crate::memory_semantic::search_code_chunks_in(&mut conn, project_root, &scope, query, limit)
}

pub fn recall(
    query: &str,
    project_root: Option<&Path>,
    limit: usize,
) -> Result<Vec<MemoryEntry>, String> {
    recall_in(&default_db_path(), query, project_root, limit)
}

pub fn list_memories_in(
    db_path: &Path,
    scope: Option<&str>,
    limit: usize,
) -> Result<Vec<MemoryEntry>, String> {
    let conn = open_db(db_path)?;
    let lim = limit.clamp(1, 100) as i64;
    let mut out = Vec::new();
    if let Some(sc) = scope.filter(|s| !s.trim().is_empty()) {
        let mut stmt = conn
            .prepare(
                "SELECT id, scope, category, title, content, tags, updated_at_utc
                 FROM memories WHERE superseded_by IS NULL AND (scope = 'global' OR scope = ?1)
                 ORDER BY updated_at_utc DESC LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![sc, lim], map_memory_row)
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            out.push(r);
        }
    } else {
        let mut stmt = conn
            .prepare(
                "SELECT id, scope, category, title, content, tags, updated_at_utc
                 FROM memories WHERE superseded_by IS NULL
                 ORDER BY updated_at_utc DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![lim], map_memory_row)
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            out.push(r);
        }
    }
    Ok(out)
}

pub fn list_memories(scope: Option<&str>, limit: usize) -> Result<Vec<MemoryEntry>, String> {
    list_memories_in(&default_db_path(), scope, limit)
}

pub fn forget_in(db_path: &Path, id: i64) -> Result<bool, String> {
    let conn = open_db(db_path)?;
    let _ = conn.execute("DELETE FROM memory_vectors WHERE memory_id = ?1", params![id]);
    let n = conn
        .execute("DELETE FROM memories WHERE id = ?1", params![id])
        .map_err(|e| format!("Error eliminando memoria #{id}: {e}"))?;
    Ok(n > 0)
}

pub fn forget(id: i64) -> Result<bool, String> {
    forget_in(&default_db_path(), id)
}

/// Construye un bloque compacto (`$0` tokens) de memorias relevantes (global + proyecto) para inyectar en prompts.
pub fn format_prompt_context(
    query: &str,
    project_root: Option<&Path>,
    max_chars: usize,
) -> String {
    let Ok(items) = recall(query, project_root, 6) else {
        return String::new();
    };
    if items.is_empty() {
        return String::new();
    }
    let budget = max_chars.clamp(256, 4_500);
    let mut out = String::from("[Cockpit Memory (SQLite FTS5 + ACE Decay)]\n");
    for m in items {
        let tag = if m.scope == "global" { "global" } else { "project" };
        let line = format!("- [{tag}/{}] {}: {}\n", m.category, m.title, m.content);
        if out.len() + line.len() > budget {
            break;
        }
        out.push_str(&line);
    }
    out
}

/// Sincroniza los turnos de un hilo dentro del índice FTS5 para búsqueda instantánea (`Ctrl+K`).
pub fn sync_thread_turns_in(
    db_path: &Path,
    thread_id: &str,
    title: &str,
    project: &str,
    turns: &[(usize, String, String)],
) -> Result<(), String> {
    let mut conn = open_db(db_path)?;
    let non_empty_turns: Vec<(usize, &str, String)> = turns
        .iter()
        .filter_map(|(idx, role, body)| {
            let trimmed: String = body.chars().take(8_000).collect();
            (!trimmed.trim().is_empty()).then_some((*idx, role.as_str(), trimmed))
        })
        .collect();
    // Keep the read and both writes under the same lock so concurrent syncs cannot
    // decide to append against a stale count or commit only half of the index.
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let (existing_max, existing_count, has_duplicates): (Option<i64>, usize, bool) = tx
        .query_row(
            "SELECT MAX(turn_idx), COUNT(*),
                    EXISTS (SELECT 1 FROM thread_turns_legacy_duplicates WHERE thread_id = ?1)
             FROM thread_turns_index WHERE thread_id = ?1",
            params![thread_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|e| e.to_string())?;
    let append_only_start = existing_max.and_then(|max_idx| {
        if !has_duplicates && non_empty_turns.len() >= existing_count {
            let split = non_empty_turns
                .iter()
                .position(|(idx, _, _)| (*idx as i64) > max_idx)
                .unwrap_or(non_empty_turns.len());
            (split == existing_count).then_some(split)
        } else {
            None
        }
    });
    if append_only_start == Some(non_empty_turns.len()) {
        return Ok(());
    }
    if append_only_start.is_none() && existing_count > 0 {
        delete_indexed_thread(&tx, thread_id).map_err(|e| e.to_string())?;
    }
    {
        let mut fts = tx
            .prepare(
                "INSERT INTO thread_turns_fts(thread_id, turn_idx, role, title, project, body)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(|e| e.to_string())?;
        let mut index = tx
            .prepare(
                "INSERT INTO thread_turns_index(thread_id, turn_idx, fts_rowid)
                 VALUES (?1, ?2, ?3)",
            )
            .map_err(|e| e.to_string())?;
        for (idx, role, trimmed) in &non_empty_turns[append_only_start.unwrap_or(0)..] {
            let idx = *idx as i64;
            let rowid = fts
                .insert(params![thread_id, idx, role, title, project, trimmed])
                .map_err(|e| e.to_string())?;
            index
                .execute(params![thread_id, idx, rowid])
                .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    let _ = conn.execute_batch("PRAGMA shrink_memory;");
    Ok(())
}

fn delete_indexed_thread(tx: &rusqlite::Transaction<'_>, thread_id: &str) -> rusqlite::Result<()> {
    tx.execute(
        "DELETE FROM thread_turns_fts WHERE rowid IN (
             SELECT fts_rowid FROM thread_turns_index WHERE thread_id = ?1
             UNION ALL
             SELECT fts_rowid FROM thread_turns_legacy_duplicates WHERE thread_id = ?1
         )",
        params![thread_id],
    )?;
    tx.execute("DELETE FROM thread_turns_index WHERE thread_id = ?1", params![thread_id])?;
    tx.execute("DELETE FROM thread_turns_legacy_duplicates WHERE thread_id = ?1", params![thread_id])?;
    Ok(())
}

pub fn sync_thread_turns(
    thread_id: &str,
    title: &str,
    project: &str,
    turns: &[(usize, String, String)],
) -> Result<(), String> {
    sync_thread_turns_in(&default_db_path(), thread_id, title, project, turns)
}

/// Busca mensajes y títulos en todos los hilos indexados en `<2 ms` usando BM25 FTS5.
pub fn search_threads_in(
    db_path: &Path,
    query: &str,
    limit: usize,
) -> Result<Vec<ThreadSearchHit>, String> {
    let Some(fts_q) = build_fts_query(query) else {
        return Ok(Vec::new());
    };
    let conn = open_db(db_path)?;
    let lim = limit.clamp(1, 60) as i64;
    match query_thread_hits(&conn, &fts_q, lim) {
        Err(rusqlite::Error::SqliteFailure(_, Some(message)))
            if message.contains("phrase queries are not supported") =>
        {
            // unicode61 can split a quoted token such as "foo_bar". Use a temporary
            // positional index for those queries to retain their matches, ranking and snippets.
            conn.execute_batch(
                "CREATE VIRTUAL TABLE temp.thread_turns_fts USING fts5(
                     thread_id UNINDEXED, turn_idx UNINDEXED, role UNINDEXED,
                     title, project, body, tokenize='unicode61 remove_diacritics 2'
                 );
                 INSERT INTO temp.thread_turns_fts(rowid, thread_id, turn_idx, role, title, project, body)
                 SELECT rowid, thread_id, turn_idx, role, title, project, body FROM main.thread_turns_fts;",
            )
            .map_err(|e| e.to_string())?;
            query_thread_hits(&conn, &fts_q, lim).map_err(|e| e.to_string())
        }
        result => result.map_err(|e| e.to_string()),
    }
}

fn query_thread_hits(
    conn: &Connection,
    fts_q: &str,
    limit: i64,
) -> rusqlite::Result<Vec<ThreadSearchHit>> {
    let mut stmt = conn.prepare(
        "SELECT thread_id, turn_idx, title, project, role,
                snippet(thread_turns_fts, 5, '', '', '…', 20)
         FROM thread_turns_fts
         WHERE thread_turns_fts MATCH ?1
         ORDER BY bm25(thread_turns_fts) ASC
         LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![fts_q, limit], |row| {
            let turn_idx_i64: i64 = row.get(1)?;
            Ok(ThreadSearchHit {
                thread_id: row.get(0)?,
                turn_idx: turn_idx_i64.max(0) as usize,
                title: row.get(2)?,
                project: row.get(3)?,
                role: row.get(4)?,
                snippet: row.get(5)?,
            })
        })?;
    rows.collect()
}

pub fn search_threads(query: &str, limit: usize) -> Result<Vec<ThreadSearchHit>, String> {
    search_threads_in(&default_db_path(), query, limit)
}

fn map_memory_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryEntry> {
    Ok(MemoryEntry {
        id: row.get(0)?,
        scope: row.get(1)?,
        category: row.get(2)?,
        title: row.get(3)?,
        content: row.get(4)?,
        tags: row.get(5)?,
        updated_at_utc: row.get(6)?,
    })
}

/// Compacta `cockpit_brain.db` fuera del hilo UI: purga filas huérfanas de `thread_turns_fts`
/// (hilos eliminados) y `code_chunks` inexistentes, trunca WAL y devuelve páginas libres al SO.
pub fn compact_brain_db_in(
    app_dir: &Path,
    active_thread_ids: Option<&std::collections::HashSet<String>>,
) {
    let path = app_dir.join("cockpit_brain.db");
    if !path.is_file() {
        return;
    }
    let Ok(mut conn) = open_db(&path) else {
        return;
    };
    if let Some(active) = active_thread_ids.filter(|ids| !ids.is_empty()) {
        let _ = prune_indexed_threads(&mut conn, active);
    }
    let _ = crate::memory_semantic::prune_missing_code_chunks(&conn);
    let _ = migrate_fts_to_detail_column(&mut conn);
    let _ = conn.execute("INSERT INTO thread_turns_fts(thread_turns_fts) VALUES('optimize')", []);
    let _ = conn.execute("INSERT INTO memories_fts(memories_fts) VALUES('optimize')", []);
    if matches!(conn.pragma_query_value(None, "auto_vacuum", |r| r.get::<_, i64>(0)), Ok(0)) {
        let _ = conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM;");
    }
    let _ = conn.execute_batch("PRAGMA incremental_vacuum;");
    let _ = conn.execute_batch("PRAGMA optimize;");
    let _ = conn.pragma(None, "wal_checkpoint", "TRUNCATE", |_| Ok(()));
}

/// Migra tablas legacy `thread_turns_fts` creadas sin `detail=column` (hasta ~4× más pesadas
/// porque guardan offsets por token que ninguna consulta de Cockpit usa) y reclama páginas.
fn migrate_fts_to_detail_column(conn: &mut Connection) -> rusqlite::Result<bool> {
    let sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'thread_turns_fts'",
            [],
            |r| r.get(0),
        )
        .ok();
    let Some(ddl) = sql else {
        return Ok(false);
    };
    if ddl.to_ascii_lowercase().contains("detail=column") {
        return Ok(false);
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "CREATE VIRTUAL TABLE thread_turns_fts_new USING fts5(
             thread_id UNINDEXED,
             turn_idx UNINDEXED,
             role UNINDEXED,
             title,
             project,
             body,
             tokenize='unicode61 remove_diacritics 2',
             detail=column
         );
         INSERT INTO thread_turns_fts_new(thread_id, turn_idx, role, title, project, body)
         SELECT thread_id, turn_idx, role, title, project, body FROM thread_turns_fts;
         DROP TABLE thread_turns_fts;
         ALTER TABLE thread_turns_fts_new RENAME TO thread_turns_fts;
         DELETE FROM thread_turns_index;
         DELETE FROM thread_turns_legacy_duplicates;
         INSERT OR IGNORE INTO thread_turns_index(thread_id, turn_idx, fts_rowid)
         SELECT thread_id, CAST(turn_idx AS INTEGER), MIN(rowid)
         FROM thread_turns_fts
         GROUP BY thread_id, CAST(turn_idx AS INTEGER);
         INSERT INTO thread_turns_fts(thread_turns_fts) VALUES('optimize');",
    )?;
    tx.commit()?;
    let _ = conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM;");
    Ok(true)
}

fn prune_indexed_threads(
    conn: &mut Connection,
    active: &std::collections::HashSet<String>,
) -> rusqlite::Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let orphans = {
        let mut stmt = tx.prepare("SELECT DISTINCT thread_id FROM thread_turns_index")?;
        let ids = stmt.query_map([], |r| r.get::<_, String>(0))?;
        ids.filter(|id| id.as_ref().map_or(true, |id| !active.contains(id)))
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for id in orphans {
        delete_indexed_thread(&tx, &id)?;
    }
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_recalls_and_forgets_global_and_project_memories() {
        let tmp = std::env::temp_dir().join(format!(
            "cockpit_brain_test_{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);
        let proj = Path::new("/tmp/my-game-repo");
        let pscope = normalize_project_scope(proj);

        let g = remember_in(
            &tmp,
            "global",
            "preference",
            "Idioma preferido",
            "Responder siempre en español conciso.",
            "style,es",
        )
        .unwrap();
        let p = remember_in(
            &tmp,
            &pscope,
            "decision",
            "Arquitectura GPUI",
            "Usar gpui-ce 0.3.0 nativo en Rust sin Electron.",
            "rust,ui",
        )
        .unwrap();
        let _other = remember_in(
            &tmp,
            "project:/tmp/other-repo",
            "decision",
            "GPUI otro repo",
            "No debe salir en my-game-repo.",
            "other",
        )
        .unwrap();

        let hits = recall_in(&tmp, "GPUI español", Some(proj), 10).unwrap();
        assert!(hits.iter().any(|m| m.id == g.id));
        assert!(hits.iter().any(|m| m.id == p.id));
        assert!(!hits.iter().any(|m| m.scope == "project:/tmp/other-repo"));

        assert!(forget_in(&tmp, g.id).unwrap());
        let after = recall_in(&tmp, "español", Some(proj), 10).unwrap();
        assert!(after.is_empty());
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn indexes_and_searches_threads_via_fts5() {
        let tmp = std::env::temp_dir().join(format!(
            "cockpit_threads_fts_{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);
        sync_thread_turns_in(
            &tmp,
            "thread-42",
            "Optimización de shaders Vulkan",
            "agent-orchestrator-beta",
            &[
                (0, "Tú".into(), "Revisar memoria VRAM en RX 570".into()),
                (1, "Claude".into(), "Implementamos caché FTS5 en SQLite para bajar RAM.".into()),
            ],
        )
        .unwrap();

        let hits = search_threads_in(&tmp, "SQLite VRAM", 10).unwrap();
        assert!(!hits.is_empty());
        assert_eq!(hits[0].thread_id, "thread-42");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn hybrid_semantic_recall_matches_conceptual_bilingual_queries_without_exact_words() {
        let tmp = std::env::temp_dir().join(format!(
            "cockpit_hybrid_sem_{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);
        let entry = remember_in(
            &tmp,
            "global",
            "architecture",
            "OAuth JWT login flow",
            "Use PKCE tokens and short-lived cookies for user authentication.",
            "sso,auth",
        )
        .unwrap();

        // Query in Spanish with zero exact words from title/content/tags.
        let hits = recall_in(&tmp, "inicio sesion credenciales clave", None, 5).unwrap();
        assert!(
            hits.iter().any(|m| m.id == entry.id),
            "expected conceptual hybrid match, got={hits:?}"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn ace_decay_multiplier_and_supersession_prevent_stale_memory_injection() {
        let now = chrono::Utc::now().timestamp();
        let fresh = compute_decay_multiplier(now, now, 5, now);
        let stale = compute_decay_multiplier(now - 365 * 86_400, 0, 0, now);
        assert!(fresh >= 1.2 && fresh <= 1.5, "fresh={fresh}");
        assert!((stale - 0.30).abs() < 0.05, "stale={stale}");

        let tmp = std::env::temp_dir().join(format!(
            "cockpit_ace_supersede_{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);
        let old = remember_in(
            &tmp,
            "global",
            "rule",
            "Legacy Blender Engine",
            "Usar BLENDER_EEVEE en Blender 3.6.",
            "blender",
        )
        .unwrap();
        let newer = remember_in(
            &tmp,
            "global",
            "rule",
            "Modern Blender Engine",
            "Usar BLENDER_EEVEE_NEXT en Blender 5.x.",
            "blender",
        )
        .unwrap();
        assert!(supersede_in(&tmp, old.id, Some(newer.id)).unwrap());
        assert!(reinforce_in(&tmp, newer.id).unwrap());

        let hits = recall_in(&tmp, "Blender BLENDER_EEVEE", None, 10).unwrap();
        assert!(hits.iter().any(|m| m.id == newer.id));
        assert!(
            !hits.iter().any(|m| m.id == old.id),
            "La memoria superseded nunca debe volver a inyectarse"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn compact_brain_db_migrates_legacy_fts_to_detail_column_and_preserves_search() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("cockpit_brain.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE VIRTUAL TABLE thread_turns_fts USING fts5(
                     thread_id UNINDEXED, turn_idx UNINDEXED, role UNINDEXED,
                     title, project, body, tokenize='unicode61 remove_diacritics 2'
                 );
                 INSERT INTO thread_turns_fts(thread_id, turn_idx, role, title, project, body)
                 VALUES ('t-legacy', 0, 'Tú', 'Migración FTS5', 'cockpit', 'Texto buscable tras migrar a detail column.');",
            )
            .unwrap();
        }
        let mut active = std::collections::HashSet::new();
        active.insert("t-legacy".to_string());
        compact_brain_db_in(dir.path(), Some(&active));

        let conn = Connection::open(&db_path).unwrap();
        let ddl: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'thread_turns_fts'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            ddl.to_ascii_lowercase().contains("detail=column"),
            "expected migrated FTS5 schema with detail=column, got: {ddl}"
        );
        let hits = search_threads_in(&db_path, "Migración buscable", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].thread_id, "t-legacy");
    }
}
