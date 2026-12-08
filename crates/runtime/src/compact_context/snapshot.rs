//! Snapshots pre-compactación en disco para compactación reversible (`$0`).

use std::path::{Path, PathBuf};

use super::text::{HistoryTurn, relativize_path};

const MAX_KEPT_SNAPSHOTS: usize = 40;

/// Directorio persistente donde Cockpit guarda los transcripts pre-compactados.
pub fn snapshots_dir() -> PathBuf {
    crate::skills::app_data_dir().join("compaction-snapshots")
}

/// Guarda el transcript completo pre-compactado en el directorio de datos de Cockpit
/// y devuelve su ruta para referenciarla en el handoff (~1 línea).
pub fn write_pre_compact_snapshot(
    thread_id: &str,
    title: &str,
    cwd: Option<&Path>,
    turns: &[HistoryTurn<'_>],
) -> Option<PathBuf> {
    write_pre_compact_snapshot_in(&snapshots_dir(), thread_id, title, cwd, turns)
}

/// Variante parametrizable por directorio (útil en tests y sandboxes).
pub fn write_pre_compact_snapshot_in(
    dir: &Path,
    thread_id: &str,
    title: &str,
    cwd: Option<&Path>,
    turns: &[HistoryTurn<'_>],
) -> Option<PathBuf> {
    if turns.is_empty() {
        return None;
    }
    std::fs::create_dir_all(dir).ok()?;

    let safe_id: String = thread_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(36)
        .collect();
    let safe_id = if safe_id.is_empty() {
        "thread".to_owned()
    } else {
        safe_id
    };
    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f");
    let filename = format!("thread-{safe_id}-{ts}.md");
    let path = dir.join(filename);

    let mut content = String::with_capacity(4096);
    content.push_str("# Cockpit Pre-Compaction Transcript\n");
    if !title.trim().is_empty() {
        content.push_str(&format!("- Thread: {} (#{thread_id})\n", title.trim()));
    } else {
        content.push_str(&format!("- Thread: #{thread_id}\n"));
    }
    if let Some(work_dir) = cwd {
        content.push_str(&format!(
            "- WorkingDir: {}\n",
            work_dir.to_string_lossy().replace('\\', "/")
        ));
    }
    content.push_str(&format!("- Turns: {}\n", turns.len()));
    content.push_str(&format!("- CapturedAtUTC: {}\n\n", chrono::Utc::now().to_rfc3339()));

    for (idx, turn) in turns.iter().enumerate() {
        let role = if turn.user { "USER" } else { "ASSISTANT" };
        content.push_str(&format!("## Turn {} [{role}]\n", idx + 1));
        if let Some(file) = turn.edited_file.filter(|f| !f.trim().is_empty()) {
            content.push_str(&format!("_Edited:_ `{}`\n\n", relativize_path(file, cwd)));
        }
        let body = turn.text.trim();
        if !body.is_empty() {
            content.push_str(body);
            content.push_str("\n\n");
        }
        if let Some(err) = turn.error.map(str::trim).filter(|e| !e.is_empty()) {
            content.push_str(&format!("**Error:** {err}\n\n"));
        }
    }

    std::fs::write(&path, content).ok()?;
    prune_old_snapshots(dir);
    Some(path)
}

fn prune_old_snapshots(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
        .filter_map(|p| {
            let mtime = p
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            Some((mtime, p))
        })
        .collect();
    if files.len() <= MAX_KEPT_SNAPSHOTS {
        return;
    }
    files.sort_by_key(|(mtime, _)| *mtime);
    let to_remove = files.len().saturating_sub(MAX_KEPT_SNAPSHOTS);
    for (_, old_path) in files.into_iter().take(to_remove) {
        let _ = std::fs::remove_file(old_path);
    }
}
