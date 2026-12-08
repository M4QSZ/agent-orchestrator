//! Tipos base (`HistoryTurn`, `Capsule`), limpieza de ruido, recorte inteligente y micro-diffs Git.

use super::CAPSULE_BYTES;

/// Turno histórico mínimo usado como entrada para compactación y handoffs.
pub struct HistoryTurn<'a> {
    pub user: bool,
    pub text: &'a str,
    pub error: Option<&'a str>,
    pub edited_file: Option<&'a str>,
}

/// Cápsula compactada de contexto previo junto con los bytes originales resumidos.
#[derive(Default)]
pub struct Capsule {
    pub text: String,
    pub original_bytes: usize,
}

impl Capsule {
    /// Estimación rápida de tokens (~3 bytes por token).
    pub fn estimated_tokens(&self) -> usize {
        self.text.len().div_ceil(3)
    }

    /// Combina la cápsula con la petición actual del usuario sin alterar esta última.
    pub fn combine(self, request: String) -> String {
        if self.text.is_empty() {
            request
        } else {
            format!("{}\n[Current request]\n{request}", self.text)
        }
    }
}

pub(super) fn strip_html_noise(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    if let Some(start) = lower.find("<html")
        && let Some(before) = text.get(..start).map(str::trim_end)
    {
        let after = lower
            .get(start..)
            .and_then(|s| s.find("</html>"))
            .and_then(|rel| text.get(start + rel + 7..))
            .map(str::trim_start)
            .unwrap_or("");
        if after.is_empty() {
            return format!("{before} [HTML omitted]").trim().to_owned();
        }
        return format!("{before} [HTML omitted] {after}").trim().to_owned();
    }
    text.trim().to_owned()
}

pub(super) fn strip_attachment_noise(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("[Adjuntos:") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        if let Some(end) = after.find(']') {
            rest = &after[end + 1..];
        } else {
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

fn snap_head_word(text: &str, idx: usize) -> usize {
    let bound = text.floor_char_boundary(idx.min(text.len()));
    if bound == text.len() || bound == 0 {
        return bound;
    }
    let window_start = text.floor_char_boundary(bound.saturating_sub(24));
    text[window_start..bound]
        .rfind(|ch: char| ch.is_whitespace())
        .map(|rel| window_start + rel)
        .filter(|pos| *pos > window_start)
        .unwrap_or(bound)
}

fn snap_tail_word(text: &str, idx: usize) -> usize {
    let bound = text.ceil_char_boundary(idx.min(text.len()));
    if bound == 0 || bound >= text.len() {
        return bound;
    }
    let window_end = text.ceil_char_boundary((bound + 24).min(text.len()));
    text[bound..window_end]
        .find(|ch: char| ch.is_whitespace())
        .map(|rel| (bound + rel + 1).min(text.len()))
        .unwrap_or(bound)
}

pub(super) fn excerpt(text: &str, limit: usize) -> String {
    let cleaned = strip_html_noise(&strip_attachment_noise(text));
    let text = cleaned.as_str();
    if text.len() <= limit {
        return text.to_owned();
    }
    let separator = "\n[…]\n";
    let available = limit.saturating_sub(separator.len());
    let head = snap_head_word(text, available * 2 / 3);
    let tail_raw = text.len().saturating_sub(available.saturating_sub(head));
    let tail = snap_tail_word(text, tail_raw).max(head);
    format!(
        "{}{separator}{}",
        text[..head].trim_end(),
        text[tail..].trim_start()
    )
}

/// Convierte rutas absolutas dentro de `cwd` en rutas relativas limpias con `/` para ahorrar tokens.
pub fn relativize_path(path: &str, cwd: Option<&std::path::Path>) -> String {
    let trimmed = path.trim();
    if let Some(dir) = cwd {
        let dir_s = dir.to_string_lossy().replace('\\', "/");
        let dir_clean = dir_s.trim_end_matches('/');
        let path_norm = trimmed.replace('\\', "/");
        let dir_low = dir_clean.to_ascii_lowercase();
        let path_low = path_norm.to_ascii_lowercase();
        if !dir_low.is_empty()
            && path_low.starts_with(&dir_low)
            && let Some(rest) = path_norm.get(dir_clean.len()..).map(|s| s.trim_start_matches('/'))
            && !rest.is_empty()
        {
            return rest.to_owned();
        }
    }
    trimmed.replace('\\', "/")
}

pub(super) fn is_transient_provider_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    [
        "high demand",
        "spikes in demand",
        "try again later",
        "rate limit",
        "too many requests",
        "overloaded",
        "http 429",
        "http 503",
        "temporarily unavailable",
        "connection reset",
    ]
    .iter()
    .any(|needle| low.contains(needle))
}

pub(super) fn join_files_within(files: &[String], max_bytes: usize) -> String {
    let mut out = String::new();
    for file in files {
        let sep = if out.is_empty() { "" } else { ", " };
        if out.len() + sep.len() + file.len() > max_bytes {
            if out.is_empty() {
                out.push_str(&file[..file.floor_char_boundary(max_bytes)]);
            }
            break;
        }
        out.push_str(sep);
        out.push_str(file);
    }
    out
}

pub(super) fn append(out: &mut String, label: &str, value: &str, limit: usize) {
    append_within(out, label, value, limit, CAPSULE_BYTES);
}

pub(super) fn append_within(
    out: &mut String,
    label: &str,
    value: &str,
    limit: usize,
    max_total_bytes: usize,
) {
    if value.trim().is_empty() {
        return;
    }
    let available = max_total_bytes.saturating_sub(out.len() + label.len() + 3);
    if available < 32 {
        return;
    }
    out.push_str(label);
    out.push_str(": ");
    out.push_str(&excerpt(value, limit.min(available)));
    out.push('\n');
}

/// Extrae un micro-diff estructural compacto (`@@` + hasta 3 líneas cambiadas por hunk) vía `git diff`.
pub fn structural_micro_diff(
    cwd: &std::path::Path,
    edited_files: &[&str],
    max_bytes: usize,
) -> String {
    if edited_files.is_empty() || max_bytes < 64 {
        return String::new();
    }
    if !cwd.ancestors().any(|p| p.join(".git").exists()) {
        return String::new();
    }
    let mut cmd = std::process::Command::new("git");
    cmd.args(["diff", "--unified=0", "--no-color", "--"])
        .args(edited_files)
        .current_dir(cwd);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else {
        return String::new();
    };
    if !out.status.success() {
        return String::new();
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    filter_structural_diff_output(&raw, max_bytes)
}

pub(super) fn filter_structural_diff_output(raw: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    let mut hunk_lines = 0usize;
    for line in raw.lines() {
        let keep = if let Some(rest) = line.strip_prefix("diff --git ") {
            hunk_lines = 0;
            let file = rest
                .split_whitespace()
                .last()
                .unwrap_or(rest)
                .trim_start_matches("b/");
            Some(format!("* {file}"))
        } else if line.starts_with("@@ ") {
            hunk_lines = 0;
            Some(line.chars().take(120).collect::<String>())
        } else if (line.starts_with('+') || line.starts_with('-'))
            && !line.starts_with("+++")
            && !line.starts_with("---")
            && hunk_lines < 3
        {
            let trimmed = line[1..].trim();
            if trimmed.is_empty() {
                None
            } else {
                hunk_lines += 1;
                let sign = &line[..1];
                let body: String = trimmed.chars().take(90).collect();
                Some(format!("  {sign}{body}"))
            }
        } else {
            None
        };
        if let Some(entry) = keep {
            let need = entry.len() + usize::from(!out.is_empty());
            if out.len() + need > max_bytes {
                break;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&entry);
        }
    }
    out
}
