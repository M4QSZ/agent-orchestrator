//! Cerebro persistente SQLite + FTS5 (0 MB vector DB, multiplataforma Win/Linux/macOS):
//!
//! 1. **Memoria persistente dual (`memories` + `memories_fts`):**
//!    - `global`: preferencias, estilo y contexto personal (ideal para Modo Simple).
//!    - `project:<ruta>`: decisiones técnicas y convenciones por repositorio (Modo Pro).
//! 2. **Índice FTS5 de hilos (`thread_turns_fts`):**
//!    - Búsqueda full-text instantánea BM25 en miles de turnos sin cargar todo en RAM.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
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
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA temp_store = MEMORY;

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
            tokenize='unicode61 remove_diacritics 2'
        );
        "#,
    )
    .map_err(|e| format!("Error inicializando esquema SQLite FTS5: {e}"))?;
    crate::memory_semantic::init_semantic_tables(conn)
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

    // Deduplicación por (scope, title): actualiza si ya existe mismo título en ese ámbito.
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM memories WHERE scope = ?1 AND lower(title) = lower(?2) LIMIT 1",
            params![scope, title],
            |row| row.get(0),
        )
        .ok();

    let id = if let Some(eid) = existing {
        conn.execute(
            "UPDATE memories SET category = ?1, content = ?2, tags = ?3, updated_at_utc = ?4 WHERE id = ?5",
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

    let mut out = Vec::new();
    let sql = if proj_scope.is_some() {
        "SELECT m.id, m.scope, m.category, m.title, m.content, m.tags, m.updated_at_utc
         FROM memories_fts f
         JOIN memories m ON m.id = f.rowid
         WHERE memories_fts MATCH ?1 AND (m.scope = 'global' OR m.scope = ?2)
         ORDER BY bm25(memories_fts) ASC, m.updated_at_utc DESC
         LIMIT ?3"
    } else {
        "SELECT m.id, m.scope, m.category, m.title, m.content, m.tags, m.updated_at_utc
         FROM memories_fts f
         JOIN memories m ON m.id = f.rowid
         WHERE memories_fts MATCH ?1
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

    // Fusión híbrida RRF: complementa FTS5 BM25 con similitud coseno local (256 dims ES/EN).
    let q_vec = crate::memory_semantic::embed_text(query);
    let mut by_id: std::collections::HashMap<i64, MemoryEntry> =
        out.iter().cloned().map(|m| (m.id, m)).collect();
    let bm25_ids: Vec<i64> = out.iter().map(|m| m.id).collect();
    let cand_sql = if proj_scope.is_some() {
        "SELECT m.id, m.scope, m.category, m.title, m.content, m.tags, m.updated_at_utc, v.vec
         FROM memories m LEFT JOIN memory_vectors v ON v.memory_id = m.id
         WHERE m.scope = 'global' OR m.scope = ?1
         ORDER BY m.updated_at_utc DESC LIMIT 200"
    } else {
        "SELECT m.id, m.scope, m.category, m.title, m.content, m.tags, m.updated_at_utc, v.vec
         FROM memories m LEFT JOIN memory_vectors v ON v.memory_id = m.id
         ORDER BY m.updated_at_utc DESC LIMIT 200"
    };
    let mut sem_scored: Vec<(i64, f32)> = Vec::new();
    if let Ok(mut cstmt) = conn.prepare(cand_sql) {
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<(MemoryEntry, Option<Vec<u8>>)> {
            Ok((map_memory_row(row)?, row.get(7)?))
        };
        let iter = if let Some(ref ps) = proj_scope {
            cstmt.query_map(params![ps], map_row)
        } else {
            cstmt.query_map([], map_row)
        };
        if let Ok(mapped) = iter {
            for (entry, blob) in mapped.flatten() {
                let ev = match blob {
                    Some(b) if !b.is_empty() => crate::memory_semantic::decode_vec(&b),
                    _ => crate::memory_semantic::embed_text(&format!(
                        "{} {} {}",
                        entry.title, entry.content, entry.tags
                    )),
                };
                let sim = crate::memory_semantic::cosine_similarity(&q_vec, &ev);
                if sim >= 0.22 {
                    sem_scored.push((entry.id, sim));
                    by_id.entry(entry.id).or_insert(entry);
                }
            }
        }
    }
    if sem_scored.is_empty() {
        return Ok(out);
    }
    sem_scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let sem_ids: Vec<i64> = sem_scored.into_iter().map(|(id, _)| id).collect();
    let fused_ids = crate::memory_semantic::rrf_fuse(&bm25_ids, &sem_ids, limit.clamp(1, 50));
    Ok(fused_ids
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect())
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
                 FROM memories WHERE scope = 'global' OR scope = ?1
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
                 FROM memories ORDER BY updated_at_utc DESC LIMIT ?1",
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
    let mut out = String::from("[Cockpit Memory (SQLite FTS5)]\n");
    for m in items {
        let tag = if m.scope == "global" { "global" } else { "project" };
        let line = format!("- [{tag}/{}] {}: {}\n", m.category, m.title, m.content);
        if out.len() + line.len() > max_chars.max(256) {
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
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM thread_turns_fts WHERE thread_id = ?1",
        params![thread_id],
    )
    .map_err(|e| e.to_string())?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO thread_turns_fts(thread_id, turn_idx, role, title, project, body)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(|e| e.to_string())?;
        for (idx, role, body) in turns {
            let trimmed: String = body.chars().take(8_000).collect();
            if trimmed.trim().is_empty() {
                continue;
            }
            stmt.execute(params![
                thread_id,
                *idx as i64,
                role,
                title,
                project,
                trimmed
            ])
            .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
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
    let mut stmt = conn
        .prepare(
            "SELECT thread_id, turn_idx, title, project, role,
                    snippet(thread_turns_fts, 5, '', '', '…', 20)
             FROM thread_turns_fts
             WHERE thread_turns_fts MATCH ?1
             ORDER BY bm25(thread_turns_fts) ASC
             LIMIT ?2",
        )
        .map_err(|e| format!("Error preparando búsqueda FTS5 de hilos: {e}"))?;
    let rows = stmt
        .query_map(params![fts_q, lim], |row| {
            let turn_idx_i64: i64 = row.get(1)?;
            Ok(ThreadSearchHit {
                thread_id: row.get(0)?,
                turn_idx: turn_idx_i64.max(0) as usize,
                title: row.get(2)?,
                project: row.get(3)?,
                role: row.get(4)?,
                snippet: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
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
}
