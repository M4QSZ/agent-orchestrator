//! Motor de búsqueda híbrida semántica + léxica (0 MB de modelos ONNX, 100% Rust puro):
//! - Vectores densos L2-normalizados de 256 dimensiones con expansión conceptual bilingüe (ES/EN)
//!   y trigramas de subpalabras para encontrar decisiones/código aunque no coincidan palabras exactas.
//! - Fusión Reciprocal Rank Fusion (RRF) entre SQLite FTS5 BM25 y similitud coseno.
//! - Índice incremental de símbolos de código (`code_chunks`) en SQLite para búsqueda conceptual a `$0`.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

pub const EMBED_DIM: usize = 256;

/// Grupos conceptuales bilingües ES/EN para recuperación semántica sin dependencias externas.
const CONCEPT_GROUPS: &[(&str, &[&str])] = &[
    ("auth", &["auth", "login", "oauth", "token", "jwt", "session", "sesion", "credencial", "clave", "password", "sso", "cookie"]),
    ("memory", &["memory", "memoria", "ram", "vram", "cache", "leak", "fuga", "heap", "sqlite", "brain", "cerebro"]),
    ("ui", &["ui", "theme", "tema", "color", "contrast", "contraste", "dark", "light", "claro", "oscuro", "gpui", "modal", "sidebar", "composer", "layout", "css", "render"]),
    ("db", &["db", "database", "sqlite", "sql", "query", "consulta", "fts", "fts5", "index", "indice", "tabla", "table", "migration", "supabase"]),
    ("bug", &["bug", "error", "crash", "panic", "fail", "fallo", "fix", "arreglar", "corregir", "hang", "freeze", "deadlock", "timeout"]),
    ("perf", &["perf", "performance", "rendimiento", "fast", "rapido", "slow", "lento", "lag", "latency", "latencia", "fps", "optimize", "optimizar"]),
    ("git", &["git", "diff", "branch", "rama", "commit", "merge", "worktree", "pr", "pull", "patch", "hunk", "checkpoint", "undo"]),
    ("security", &["security", "seguridad", "trust", "confianza", "sandbox", "hook", "hooks", "secret", "secreto", "taint", "guard", "permission", "permiso"]),
    ("voice", &["voice", "voz", "audio", "mic", "microfono", "pcm", "cpal", "live", "tts", "whisper", "transcripcion"]),
    ("video", &["video", "frame", "keyframe", "ffmpeg", "subtitle", "subtitulo", "cut", "clip", "render"]),
    ("roblox", &["roblox", "luau", "lua", "studio", "part", "meshpart", "remote", "playtest", "gui", "hud"]),
    ("blender", &["blender", "mesh", "malla", "glb", "fbx", "pbr", "texture", "textura", "rig", "ik", "lod", "3d"]),
    ("protocol", &["mcp", "acp", "rpc", "jsonrpc", "http", "stdio", "websocket", "ws", "bridge", "puente", "stream", "tool"]),
    ("test", &["test", "tests", "prueba", "pruebas", "assert", "spec", "ci", "cargo", "check", "verify", "verificar"]),
    ("tokens", &["token", "tokens", "compact", "compactar", "context", "contexto", "prompt", "skeleton", "esqueleto", "dedup", "ahorro"]),
];

/// Resultado de búsqueda semántica de símbolos dentro de un repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeChunkHit {
    pub file_path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub signature: String,
    pub score: f32,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn fold_ascii_token(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => 'a',
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
            'ñ' | 'Ñ' => 'n',
            other => other.to_ascii_lowercase(),
        })
        .collect()
}

fn add_feature(vec: &mut [f32; EMBED_DIM], key: &[u8], weight: f32) {
    let h = fnv1a_64(key);
    let idx = (h as usize) % EMBED_DIM;
    let sign = if ((h >> 32) & 1) == 0 { 1.0 } else { -1.0 };
    vec[idx] += sign * weight;
}

/// Genera un vector L2-normalizado de 256 dims combinando palabras, conceptos ES/EN y trigramas.
pub fn embed_text(text: &str) -> Vec<f32> {
    let mut acc = [0.0f32; EMBED_DIM];
    let folded = fold_ascii_token(text);
    for raw_tok in folded.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        // Divide camelCase/snake_case también en subtokens.
        for sub in raw_tok.split('_').filter(|s| s.len() >= 2) {
            add_feature(&mut acc, format!("w:{sub}").as_bytes(), 1.5);
            for (concept, aliases) in CONCEPT_GROUPS {
                if aliases.iter().any(|a| *a == sub || (sub.len() >= 4 && sub.starts_with(a))) {
                    add_feature(&mut acc, format!("c:{concept}").as_bytes(), 2.2);
                }
            }
            let bytes = sub.as_bytes();
            if bytes.len() >= 3 {
                for win in bytes.windows(3).take(12) {
                    let key = [b'g', b':', win[0], win[1], win[2]];
                    add_feature(&mut acc, &key, 0.45);
                }
            }
        }
    }
    let norm = acc.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 1e-6 {
        for v in &mut acc {
            *v /= norm;
        }
    }
    acc.to_vec()
}

pub fn encode_vec(vec: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vec.len() * 4);
    for &f in vec {
        out.extend_from_slice(&f.to_le_bytes());
    }
    out
}

pub fn decode_vec(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

/// Fusión Reciprocal Rank Fusion (RRF) de dos rankings de IDs (`k = 60`).
pub fn rrf_fuse(bm25_ids: &[i64], semantic_ids: &[i64], limit: usize) -> Vec<i64> {
    let mut scores: HashMap<i64, f32> = HashMap::new();
    for (rank, &id) in bm25_ids.iter().enumerate() {
        *scores.entry(id).or_insert(0.0) += 1.0 / (60.0 + (rank as f32) + 1.0);
    }
    for (rank, &id) in semantic_ids.iter().enumerate() {
        *scores.entry(id).or_insert(0.0) += 1.0 / (60.0 + (rank as f32) + 1.0);
    }
    let mut ranked: Vec<(i64, f32)> = scores.into_iter().collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    ranked.into_iter().take(limit).map(|(id, _)| id).collect()
}

/// Inicializa las tablas auxiliares de vectores (`memory_vectors` y `code_chunks`).
pub fn init_semantic_tables(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS memory_vectors (
            memory_id INTEGER PRIMARY KEY,
            dim INTEGER NOT NULL,
            vec BLOB NOT NULL,
            provider TEXT NOT NULL DEFAULT 'local-hybrid-256'
        );
        CREATE TABLE IF NOT EXISTS code_chunks (
            project_scope TEXT NOT NULL,
            file_path TEXT NOT NULL,
            mtime INTEGER NOT NULL,
            start_line INTEGER NOT NULL,
            end_line INTEGER NOT NULL,
            signature TEXT NOT NULL,
            vec BLOB NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_code_chunks_scope ON code_chunks(project_scope, file_path);
        "#,
    )
    .map_err(|e| format!("Error inicializando tablas semánticas SQLite: {e}"))
}

/// Indexa incrementalmente símbolos del proyecto en `code_chunks` y busca los más cercanos a `query`.
pub fn search_code_chunks_in(
    conn: &mut Connection,
    project_root: &Path,
    project_scope: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<CodeChunkHit>, String> {
    init_semantic_tables(conn)?;
    index_project_files(conn, project_root, project_scope)?;
    let q_vec = embed_text(query);
    let q_low = fold_ascii_token(query);
    let q_terms: Vec<&str> = q_low
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 2)
        .collect();

    let mut stmt = conn
        .prepare(
            "SELECT file_path, start_line, end_line, signature, vec FROM code_chunks WHERE project_scope = ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![project_scope], |r| {
            let fp: String = r.get(0)?;
            let sl: i64 = r.get(1)?;
            let el: i64 = r.get(2)?;
            let sig: String = r.get(3)?;
            let blob: Vec<u8> = r.get(4)?;
            Ok((fp, sl.max(1) as usize, el.max(1) as usize, sig, blob))
        })
        .map_err(|e| e.to_string())?;

    let mut hits = Vec::new();
    for row in rows.flatten() {
        let (fp, sl, el, sig, blob) = row;
        let vec = decode_vec(&blob);
        let mut score = cosine_similarity(&q_vec, &vec);
        let hay = fold_ascii_token(&format!("{fp} {sig}"));
        let lex_hits = q_terms.iter().filter(|t| hay.contains(**t)).count();
        if lex_hits > 0 {
            score += 0.25 * (lex_hits as f32);
        }
        if score >= 0.14 {
            hits.push(CodeChunkHit {
                file_path: fp,
                start_line: sl,
                end_line: el,
                signature: sig,
                score,
            });
        }
    }
    hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    hits.truncate(limit.clamp(1, 40));
    Ok(hits)
}

fn index_project_files(
    conn: &mut Connection,
    project_root: &Path,
    project_scope: &str,
) -> Result<(), String> {
    let mut existing_mtimes: HashMap<String, i64> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT DISTINCT file_path, mtime FROM code_chunks WHERE project_scope = ?1")
            .map_err(|e| e.to_string())?;
        if let Ok(rows) = stmt.query_map(params![project_scope], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        }) {
            for (fp, mt) in rows.flatten() {
                existing_mtimes.insert(fp, mt);
            }
        }
    }
    let mut files = Vec::new();
    collect_source_files(project_root, project_root, &mut files, 400);
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    for abs in files {
        let rel = abs
            .strip_prefix(project_root)
            .unwrap_or(&abs)
            .to_string_lossy()
            .replace('\\', "/");
        let mtime = std::fs::metadata(&abs)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if existing_mtimes.get(&rel) == Some(&mtime) {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(&abs) else {
            continue;
        };
        let spans = crate::code_intel::symbol_ranges_for_file(&abs, &src);
        let _ = tx.execute(
            "DELETE FROM code_chunks WHERE project_scope = ?1 AND file_path = ?2",
            params![project_scope, &rel],
        );
        for sp in spans.into_iter().take(60) {
            let blob = encode_vec(&embed_text(&format!("{rel} {}", sp.signature)));
            let _ = tx.execute(
                "INSERT INTO code_chunks(project_scope, file_path, mtime, start_line, end_line, signature, vec) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![project_scope, &rel, mtime, sp.start_line as i64, sp.end_line as i64, sp.signature, blob],
            );
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

/// Prunes stale `code_chunks` entries whose source files or project roots no longer exist on disk.
pub(crate) fn prune_missing_code_chunks(conn: &Connection) -> usize {
    let mut stale: Vec<(String, String)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT DISTINCT project_scope, file_path FROM code_chunks")
        && let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
    {
        for (scope, rel) in rows.flatten() {
            let root = scope.strip_prefix("project:").unwrap_or(&scope);
            let root_path = Path::new(root);
            if !root_path.is_dir() || !root_path.join(&rel).is_file() {
                stale.push((scope, rel));
            }
        }
    }
    let mut removed = 0usize;
    for (scope, rel) in stale {
        if let Ok(n) = conn.execute(
            "DELETE FROM code_chunks WHERE project_scope = ?1 AND file_path = ?2",
            params![scope, rel],
        ) {
            removed += n;
        }
    }
    removed
}

fn collect_source_files(root: &Path, dir: &Path, out: &mut Vec<std::path::PathBuf>, cap: usize) {
    if out.len() >= cap {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= cap {
            return;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if matches!(
                name.as_str(),
                ".git" | "target" | "node_modules" | "dist" | "build" | ".next" | ".venv" | "venv"
            ) || name.starts_with('.')
            {
                continue;
            }
            collect_source_files(root, &path, out, cap);
        } else if crate::code_intel::is_skeleton_supported(&path)
            && std::fs::metadata(&path).map(|m| m.len() <= 250_000).unwrap_or(false)
        {
            out.push(path);
        }
    }
}
