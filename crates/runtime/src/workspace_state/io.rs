//! Rutas de persistencia, escritura atómica segura, compactación en disco y borradores.

use std::path::{Path, PathBuf};

use crate::skills::app_data_dir;

use super::types::{SavedTurn, SavedWorkspaceState};

/// Ruta del archivo monolítico heredado `workspace_state.json`.
pub fn workspace_state_path() -> PathBuf {
    app_data_dir().join("workspace_state.json")
}

/// Ruta del índice ligero actual `workspace_index.json`.
pub fn workspace_index_path() -> PathBuf {
    app_data_dir().join("workspace_index.json")
}

/// Ruta del respaldo verificado `workspace_index.json.bak` dentro de `base`.
pub fn workspace_index_bak_path_in(base: &Path) -> PathBuf {
    base.join("workspace_index.json.bak")
}

/// Directorio de instantáneas rotativas del índice dentro de `base`.
pub fn backups_dir_in(base: &Path) -> PathBuf {
    base.join("backups")
}

/// Directorio de transcripciones JSONL por hilo dentro de `base`.
pub fn sessions_dir_in(base: &Path) -> PathBuf {
    base.join("sessions")
}

/// Papelera de sesiones eliminadas del índice dentro de `base`.
pub fn sessions_trash_dir_in(base: &Path) -> PathBuf {
    sessions_dir_in(base).join("trash")
}

/// Directorio de espejos replicados desde otros equipos dentro de `base`.
pub fn peer_mirrors_dir_in(base: &Path) -> PathBuf {
    base.join("peer_mirrors")
}

/// Ruta del borrador inmediato del compositor (`composer_draft.txt`).
pub fn composer_draft_path() -> PathBuf {
    app_data_dir().join("composer_draft.txt")
}

pub(super) fn safe_file_stem(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "peer".into()
    } else {
        s
    }
}

pub(super) fn session_jsonl_path_in(base: &Path, thread_id: &str) -> PathBuf {
    let safe: String = thread_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    sessions_dir_in(base).join(format!("{safe}.jsonl"))
}

pub(super) fn session_jsonl_bak_path_in(base: &Path, thread_id: &str) -> PathBuf {
    let safe: String = thread_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    sessions_dir_in(base).join(format!("{safe}.jsonl.bak"))
}

pub(super) fn session_jsonl_restore_path_in(base: &Path, thread_id: &str) -> PathBuf {
    let safe: String = thread_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    sessions_dir_in(base).join(format!("{safe}.jsonl.restore"))
}

pub(super) fn atomic_write_bytes_inner(
    path: &Path,
    bytes: &[u8],
    durable: bool,
) -> Result<(), String> {
    use std::io::Write as _;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let result = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(bytes)?;
        if durable {
            tmp.as_file().sync_all()?;
        }
        // En Windows otro proceso puede estar leyendo el archivo justo al reemplazarlo;
        // reintentar brevemente evita perder la actualización.
        let mut attempt = 0;
        loop {
            match tmp.persist(path) {
                Ok(_) => break,
                Err(e) if attempt < 10 && e.error.kind() != std::io::ErrorKind::NotFound => {
                    tmp = e.file;
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                Err(e) => return Err(e.error),
            }
        }
        #[cfg(unix)]
        if durable {
            std::fs::File::open(parent)?.sync_all()?;
        }
        Ok(())
    })();
    result.map_err(|e| e.to_string())
}

/// Reemplazo atómico rápido (archivo temporal + renombrado) sin bloquear en `sync_all()`.
/// Ideal para escrituras frecuentes en segundo plano con SSDs casi llenos.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic_write_bytes_inner(path, bytes, false)
}

/// Reemplazo atómico durable con `sync_all()` explícito para cierres limpios y puntos críticos.
pub fn atomic_write_bytes_durable(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic_write_bytes_inner(path, bytes, true)
}

pub(super) fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub(super) fn hash_turns(turns: &[SavedTurn]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for t in turns {
        if let Ok(b) = serde_json::to_vec(t) {
            h ^= fnv1a_64(&b);
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

pub(super) fn truncate_chars_in_place(s: &mut String, max_chars: usize) {
    if s.len() <= max_chars {
        return;
    }
    if let Some((byte_idx, _)) = s.char_indices().nth(max_chars) {
        s.truncate(byte_idx);
        s.push('…');
    }
}

/// Recorta metadatos históricos voluminosos (razonamiento, diffs, logs de herramientas) en
/// turnos antiguos ya finalizados, manteniendo intactos los últimos 4 turnos y todo el Markdown.
pub fn compact_state_for_disk(state: &mut SavedWorkspaceState) {
    const KEEP_FULL_RECENT_TURNS: usize = 4;
    const MAX_OLD_THINKING_CHARS: usize = 2_000;
    const MAX_OLD_SNIPPET_CHARS: usize = 600;
    const MAX_OLD_TOOLS: usize = 20;

    for thread in &mut state.threads {
        let keep_from = thread.turns.len().saturating_sub(KEEP_FULL_RECENT_TURNS);
        for turn in thread.turns.iter_mut().take(keep_from) {
            if turn.was_active {
                continue;
            }
            truncate_chars_in_place(&mut turn.thinking_text, MAX_OLD_THINKING_CHARS);
            for mf in &mut turn.modified_files {
                if let Some(snippet) = mf.snippet.as_mut() {
                    truncate_chars_in_place(snippet, MAX_OLD_SNIPPET_CHARS);
                }
            }
            if turn.tools.len() > MAX_OLD_TOOLS {
                let drop_n = turn.tools.len() - MAX_OLD_TOOLS;
                turn.tools.drain(..drop_n);
            }
        }
    }
}

/// Carga el borrador del compositor desde una ruta específica.
pub fn load_composer_draft_from(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Guarda el borrador del compositor de forma atómica en una ruta específica.
pub fn save_composer_draft_to(path: &Path, text: &str) {
    let _ = atomic_write_bytes(path, text.as_bytes());
}

/// Carga el borrador del compositor desde `app_data_dir()`.
pub fn load_composer_draft() -> String {
    load_composer_draft_from(&composer_draft_path())
}

/// Guarda el borrador del compositor en `app_data_dir()`.
pub fn save_composer_draft(text: &str) {
    save_composer_draft_to(&composer_draft_path(), text);
}

/// Lee un archivo JSON de estado del espacio de trabajo desde la ruta indicada.
pub fn load_workspace_state_from(path: &Path) -> Option<SavedWorkspaceState> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn serialize_workspace_state(state: &SavedWorkspaceState) -> Result<Vec<u8>, String> {
    let mut compacted = state.clone();
    compact_state_for_disk(&mut compacted);
    serde_json::to_vec(&compacted).map_err(|e| e.to_string())
}

/// Serializa y guarda de forma atómica el estado monolítico en la ruta indicada.
pub fn save_workspace_state_to(path: &Path, state: &SavedWorkspaceState) -> Result<(), String> {
    let json = serialize_workspace_state(state)?;
    atomic_write_bytes(path, &json)
}
