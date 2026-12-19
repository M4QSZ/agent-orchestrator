//! Tipos base (`HistoryTurn`, `Capsule`), limpieza de ruido, recorte estructurado y micro-diffs Git.

use std::collections::HashSet;
use std::path::Path;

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

fn is_conversational_filler_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.len() > 72 {
        return false;
    }
    let low = trimmed.to_lowercase();
    [
        "claro,",
        "claro!",
        "claro.",
        "perfecto,",
        "perfecto!",
        "perfecto.",
        "entendido,",
        "entendido.",
        "¡listo!",
        "listo,",
        "por supuesto,",
        "por supuesto.",
        "sure,",
        "sure!",
        "certainly,",
        "got it,",
        "of course,",
        "here is ",
        "aquí tienes",
        "aqui tienes",
    ]
    .iter()
    .any(|p| low.starts_with(p))
}

fn count_fences(s: &str) -> usize {
    s.lines()
        .filter(|l| l.trim_start().starts_with("```"))
        .count()
}

fn trim_unclosed_head_fence(head: &str) -> &str {
    if count_fences(head).is_multiple_of(2) {
        return head.trim_end();
    }
    // Recorta antes de la última apertura de bloque ``` sin cerrar.
    if let Some(pos) = head.rfind("\n```") {
        return head[..pos].trim_end();
    }
    if head.trim_start().starts_with("```") {
        return "";
    }
    head.trim_end()
}

fn trim_unmatched_tail_fence(tail: &str) -> &str {
    if count_fences(tail).is_multiple_of(2) {
        return tail.trim_start();
    }
    // Si el tail empieza dentro de un bloque ``` y solo tiene el cierre, salta más allá del cierre.
    if let Some(pos) = tail.find("```") {
        let after = &tail[pos + 3..];
        let next_nl = after.find('\n').map_or(after.len(), |n| n + 1);
        let candidate = after[next_nl..].trim_start();
        if !candidate.is_empty() {
            return candidate;
        }
    }
    tail.trim_start()
}

fn is_high_signal_line(line: &str) -> bool {
    let t = line.trim();
    if t.len() < 6 || t.len() > 180 || t.starts_with("```") {
        return false;
    }
    let low = t.to_lowercase();
    t.starts_with("- [ ]")
        || t.starts_with("* [ ]")
        || t.starts_with("- [x]")
        || low.contains("todo:")
        || low.contains("pendiente")
        || low.contains("error:")
        || low.contains("falló")
        || low.contains("failed")
        || low.contains("cargo test")
        || low.contains("cargo check")
}

/// Recorte consciente de estructura para respuestas del asistente (`DONE` / `PREV_DONE`):
/// - Elimina preámbulos conversacionales cortos si excede el presupuesto.
/// - Sesgo **1/3 inicio + 2/3 final** (las conclusiones, veredictos y listas viven al final).
/// - Nunca deja bloques de código ```` ``` ```` partidos a la mitad.
/// - Preserva 1–2 líneas de alta señal del tramo omitido (checklists/errores/verificaciones) si caben.
pub(super) fn excerpt_structured(text: &str, limit: usize) -> String {
    let cleaned = strip_html_noise(&strip_attachment_noise(text));
    if cleaned.len() <= limit {
        return cleaned;
    }

    // Quitar preámbulo conversacional inicial cuando vamos a recortar.
    let mut lines_iter = cleaned.lines().peekable();
    let mut skipped_prefix = false;
    while let Some(&first) = lines_iter.peek() {
        if first.trim().is_empty() || is_conversational_filler_line(first) {
            lines_iter.next();
            skipped_prefix = true;
        } else {
            break;
        }
    }
    let stripped = if skipped_prefix {
        let joined: String = lines_iter.collect::<Vec<_>>().join("\n");
        if joined.trim().is_empty() {
            cleaned
        } else {
            joined
        }
    } else {
        cleaned
    };

    let src = stripped.as_str();
    if src.len() <= limit {
        return stripped;
    }

    let separator = "\n[…]\n";
    let available = limit.saturating_sub(separator.len());
    if available < 40 {
        return excerpt(src, limit);
    }

    // 1/3 inicio + 2/3 final.
    let head_budget = available / 3;
    let tail_budget = available.saturating_sub(head_budget);

    let head_idx = snap_head_word(src, head_budget);
    let tail_raw = src.len().saturating_sub(tail_budget);
    let tail_idx = snap_tail_word(src, tail_raw).max(head_idx);

    let head_clean = trim_unclosed_head_fence(&src[..head_idx]);
    let tail_clean = trim_unmatched_tail_fence(&src[tail_idx..]);

    // Buscar hasta 2 líneas de alta señal en el tramo medio omitido si sobra presupuesto.
    let middle = &src[head_idx..tail_idx];
    let used = head_clean.len() + tail_clean.len() + separator.len();
    let spare = limit.saturating_sub(used);
    let mut highlights = String::new();
    if spare >= 48 && !middle.is_empty() {
        let mut count = 0usize;
        for line in middle.lines() {
            if !is_high_signal_line(line) {
                continue;
            }
            let item = line.trim();
            if head_clean.contains(item) || tail_clean.contains(item) {
                continue;
            }
            let add_len = item.len() + 1;
            if highlights.len() + add_len + 6 > spare {
                break;
            }
            if !highlights.is_empty() {
                highlights.push('\n');
            }
            highlights.push_str(item);
            count += 1;
            if count >= 2 {
                break;
            }
        }
    }

    if head_clean.is_empty() {
        return tail_clean.to_owned();
    }
    if tail_clean.is_empty() {
        return head_clean.to_owned();
    }
    if highlights.is_empty() {
        format!("{head_clean}{separator}{tail_clean}")
    } else {
        format!("{head_clean}\n[…]\n{highlights}\n[…]\n{tail_clean}")
    }
}

/// Convierte rutas absolutas dentro de `cwd` en rutas relativas limpias con `/` para ahorrar tokens.
pub fn relativize_path(path: &str, cwd: Option<&Path>) -> String {
    let trimmed = path.trim();
    if let Some(dir) = cwd {
        let dir_s = dir.to_string_lossy().replace('\\', "/");
        let dir_clean = dir_s.trim_end_matches('/');
        let path_norm = trimmed.replace('\\', "/");
        let dir_low = dir_clean.to_ascii_lowercase();
        let path_low = path_norm.to_ascii_lowercase();
        if !dir_low.is_empty()
            && path_low.starts_with(&dir_low)
            && let Some(rest) = path_norm
                .get(dir_clean.len()..)
                .map(|s| s.trim_start_matches('/'))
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
        "workspace routing discovery",
        "stream disconnected",
        "bad gateway",
        "gateway timeout",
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

pub(super) fn append_structured_within(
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
    out.push_str(&excerpt_structured(value, limit.min(available)));
    out.push('\n');
}

/// Captura el SHA actual de `HEAD` en un repositorio Git sin abrir ventanas en Windows.
pub fn current_git_head_sha(cwd: &Path) -> Option<String> {
    if !cwd.ancestors().any(|p| p.join(".git").exists()) {
        return None;
    }
    let mut cmd = std::process::Command::new("git");
    cmd.args(["rev-parse", "--short=12", "HEAD"])
        .current_dir(cwd);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!sha.is_empty()).then_some(sha)
}

fn run_git_diff(cwd: &Path, base_sha: Option<&str>, files: &[&str]) -> String {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("diff").arg("--unified=0").arg("--no-color");
    if let Some(sha) = base_sha.filter(|s| !s.trim().is_empty()) {
        cmd.arg(format!("{sha}..HEAD"));
    }
    cmd.arg("--").args(files).current_dir(cwd);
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
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn is_signature_line(trimmed: &str) -> bool {
    [
        "pub fn ",
        "pub(crate) fn ",
        "pub(super) fn ",
        "pub(in ",
        "pub async fn ",
        "async fn ",
        "fn ",
        "pub struct ",
        "struct ",
        "pub enum ",
        "enum ",
        "pub trait ",
        "trait ",
        "impl ",
        "impl<",
        "pub type ",
        "type ",
        "pub const ",
        "class ",
        "def ",
        "async def ",
        "export ",
        "function ",
        "interface ",
    ]
    .iter()
    .any(|p| trimmed.starts_with(p))
}

fn is_import_noise_line(trimmed: &str) -> bool {
    trimmed.starts_with("use ")
        || trimmed.starts_with("import ")
        || trimmed.starts_with("from ")
        || trimmed.starts_with("#include")
}

fn line_priority(trimmed: &str) -> u8 {
    if is_signature_line(trimmed) {
        2
    } else if is_import_noise_line(trimmed) {
        0
    } else {
        1
    }
}

fn untracked_file_summary(cwd: &Path, raw_path: &str, max_bytes: usize) -> Option<String> {
    if max_bytes < 48 {
        return None;
    }
    let candidate = Path::new(raw_path);
    let abs = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        cwd.join(candidate)
    };
    if !abs.is_file() {
        return None;
    }
    let meta = std::fs::metadata(&abs).ok()?;
    if meta.len() == 0 || meta.len() > 256 * 1024 {
        return None;
    }
    let text = std::fs::read_to_string(&abs).ok()?;
    let rel = relativize_path(raw_path, Some(cwd));
    let mut out = format!("* {rel} (new)");
    let mut picked = 0usize;
    for line in text.lines().take(80) {
        let trimmed = line.trim();
        if trimmed.is_empty() || !is_signature_line(trimmed) {
            continue;
        }
        let body: String = trimmed.chars().take(88).collect();
        let entry = format!("\n  +{body}");
        if out.len() + entry.len() > max_bytes {
            break;
        }
        out.push_str(&entry);
        picked += 1;
        if picked >= 3 {
            break;
        }
    }
    if picked == 0 {
        for line in text.lines().take(20) {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("//")
                || trimmed.starts_with('#')
                || is_import_noise_line(trimmed)
            {
                continue;
            }
            let body: String = trimmed.chars().take(88).collect();
            let entry = format!("\n  +{body}");
            if out.len() + entry.len() <= max_bytes {
                out.push_str(&entry);
            }
            break;
        }
    }
    Some(out)
}

/// Extrae un micro-diff estructural compacto (`@@` + hasta 3 líneas cambiadas priorizando firmas)
/// vía `git diff`.
pub fn structural_micro_diff(cwd: &Path, edited_files: &[&str], max_bytes: usize) -> String {
    structural_micro_diff_with_base(cwd, edited_files, None, max_bytes)
}

/// Variante de `structural_micro_diff` que además cubre commits intermedios (`epoch_base_sha..HEAD`)
/// y archivos nuevos *untracked* (resumen de firmas) cuando el working tree está limpio.
pub fn structural_micro_diff_with_base(
    cwd: &Path,
    edited_files: &[&str],
    epoch_base_sha: Option<&str>,
    max_bytes: usize,
) -> String {
    if edited_files.is_empty() || max_bytes < 64 {
        return String::new();
    }
    let is_git = cwd.ancestors().any(|p| p.join(".git").exists());
    let mut out = String::new();
    let mut covered_rel: HashSet<String> = HashSet::new();

    if is_git {
        let raw_wt = run_git_diff(cwd, None, edited_files);
        if !raw_wt.is_empty() {
            for line in raw_wt.lines() {
                if let Some(rest) = line.strip_prefix("diff --git ")
                    && let Some(file) = rest.split_whitespace().last()
                {
                    covered_rel.insert(file.trim_start_matches("b/").to_owned());
                }
            }
            out = filter_structural_diff_output(&raw_wt, max_bytes);
        }

        // Si hubo commits durante la sesión y faltan archivos en working tree diff, consultar base_sha..HEAD.
        if let Some(sha) = epoch_base_sha.filter(|s| !s.trim().is_empty())
            && out.len() + 64 < max_bytes
        {
            let missing: Vec<&str> = edited_files
                .iter()
                .copied()
                .filter(|f| !covered_rel.contains(&relativize_path(f, Some(cwd))))
                .collect();
            if !missing.is_empty() {
                let raw_committed = run_git_diff(cwd, Some(sha), &missing);
                if !raw_committed.is_empty() {
                    for line in raw_committed.lines() {
                        if let Some(rest) = line.strip_prefix("diff --git ")
                            && let Some(file) = rest.split_whitespace().last()
                        {
                            covered_rel.insert(file.trim_start_matches("b/").to_owned());
                        }
                    }
                    let rem = max_bytes.saturating_sub(out.len() + usize::from(!out.is_empty()));
                    let extra = filter_structural_diff_output(&raw_committed, rem);
                    if !extra.is_empty() {
                        if !out.is_empty() {
                            out.push('\n');
                        }
                        out.push_str(&extra);
                    }
                }
            }
        }
    }

    // Cubrir archivos nuevos untracked (no aparecen en `git diff` sin `git add`).
    for &raw_file in edited_files {
        let rel = relativize_path(raw_file, Some(cwd));
        if covered_rel.contains(&rel) {
            continue;
        }
        let rem = max_bytes.saturating_sub(out.len() + usize::from(!out.is_empty()));
        if rem < 48 {
            break;
        }
        if let Some(summary) = untracked_file_summary(cwd, raw_file, rem) {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&summary);
            covered_rel.insert(rel);
        }
    }

    out
}

fn flush_hunk_lines(out: &mut String, pending: &mut Vec<(u8, usize, String)>, max_bytes: usize) {
    if pending.is_empty() {
        return;
    }
    // Ordenar por prioridad descendente y posición ascendente, tomar top 3 y restaurar orden original.
    pending.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    pending.truncate(3);
    pending.sort_by_key(|(_, idx, _)| *idx);
    for (_, _, entry) in pending.drain(..) {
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

pub(super) fn filter_structural_diff_output(raw: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    let mut pending: Vec<(u8, usize, String)> = Vec::new();
    let mut seq = 0usize;

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            flush_hunk_lines(&mut out, &mut pending, max_bytes);
            let file = rest
                .split_whitespace()
                .last()
                .unwrap_or(rest)
                .trim_start_matches("b/");
            let entry = format!("* {file}");
            let need = entry.len() + usize::from(!out.is_empty());
            if out.len() + need > max_bytes {
                break;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&entry);
        } else if line.starts_with("@@ ") {
            flush_hunk_lines(&mut out, &mut pending, max_bytes);
            let entry: String = line.chars().take(120).collect();
            let need = entry.len() + usize::from(!out.is_empty());
            if out.len() + need > max_bytes {
                break;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&entry);
        } else if (line.starts_with('+') || line.starts_with('-'))
            && !line.starts_with("+++")
            && !line.starts_with("---")
        {
            let trimmed = line[1..].trim();
            if !trimmed.is_empty() {
                let prio = line_priority(trimmed);
                let sign = &line[..1];
                let body: String = trimmed.chars().take(90).collect();
                pending.push((prio, seq, format!("  {sign}{body}")));
                seq += 1;
            }
        }
    }
    flush_hunk_lines(&mut out, &mut pending, max_bytes);
    out
}
