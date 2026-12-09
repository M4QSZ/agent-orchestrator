//! Snapshots pre-compactación en disco con índice TOC (rangos de líneas) para compactación reversible (`$0`).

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

fn toc_preview(text: &str) -> String {
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let compact: String = first.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = compact.chars().take(68).collect();
    if compact.chars().count() > 68 {
        out.push('…');
    }
    out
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

    let mut header = String::with_capacity(512);
    header.push_str("# Cockpit Pre-Compaction Transcript\n");
    if !title.trim().is_empty() {
        header.push_str(&format!("- Thread: {} (#{thread_id})\n", title.trim()));
    } else {
        header.push_str(&format!("- Thread: #{thread_id}\n"));
    }
    if let Some(work_dir) = cwd {
        header.push_str(&format!(
            "- WorkingDir: {}\n",
            work_dir.to_string_lossy().replace('\\', "/")
        ));
    }
    header.push_str(&format!("- Turns: {}\n", turns.len()));
    header.push_str(&format!(
        "- CapturedAtUTC: {}\n\n",
        chrono::Utc::now().to_rfc3339()
    ));

    // Construir bloques de turnos primero para calcular el rango exacto de líneas de cada turno en el TOC.
    let mut turn_blocks: Vec<String> = Vec::with_capacity(turns.len());
    for (idx, turn) in turns.iter().enumerate() {
        let role = if turn.user { "USER" } else { "ASSISTANT" };
        let mut block = String::new();
        block.push_str(&format!("## Turn {} [{role}]\n", idx + 1));
        if let Some(file) = turn.edited_file.filter(|f| !f.trim().is_empty()) {
            block.push_str(&format!("_Edited:_ `{}`\n\n", relativize_path(file, cwd)));
        }
        let body = turn.text.trim();
        if !body.is_empty() {
            block.push_str(body);
            block.push_str("\n\n");
        }
        if let Some(err) = turn.error.map(str::trim).filter(|e| !e.is_empty()) {
            block.push_str(&format!("**Error:** {err}\n\n"));
        }
        turn_blocks.push(block);
    }

    // `header` + "## Index (TOC)\n" + 1 línea por turno + "\n" en blanco antes del primer turno.
    let header_lines = header.lines().count();
    let toc_lines = 1 + turns.len() + 1;
    let mut cursor_line = header_lines + toc_lines + 1;

    let mut toc = String::with_capacity(turns.len() * 80 + 32);
    toc.push_str("## Index (TOC)\n");
    for (idx, (turn, block)) in turns.iter().zip(turn_blocks.iter()).enumerate() {
        let block_lines = block.lines().count().max(1);
        let start_line = cursor_line;
        let end_line = cursor_line + block_lines.saturating_sub(1);
        cursor_line += block_lines;

        let role = if turn.user { "USER" } else { "ASSISTANT" };
        let preview = toc_preview(turn.text);
        let mut meta = String::new();
        if let Some(file) = turn.edited_file.filter(|f| !f.trim().is_empty()) {
            meta.push_str(&format!(" [file: {}]", relativize_path(file, cwd)));
        }
        if turn.error.map(str::trim).is_some_and(|e| !e.is_empty()) {
            meta.push_str(" [ERROR]");
        }
        toc.push_str(&format!(
            "- Turn {} [{role}] (L{start_line}-L{end_line}): {preview}{meta}\n",
            idx + 1
        ));
    }
    toc.push('\n');

    let total_len =
        header.len() + toc.len() + turn_blocks.iter().map(String::len).sum::<usize>();
    let mut content = String::with_capacity(total_len);
    content.push_str(&header);
    content.push_str(&toc);
    for block in turn_blocks {
        content.push_str(&block);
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
