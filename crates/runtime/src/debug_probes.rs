//! Debug Probes: Auto-Instrumentation (`__COCKPIT_PROBE__`) & Atomic Auto-Cleanup.
//!
//! Inserts language-appropriate temporary diagnostic probes tagged with `__COCKPIT_PROBE__`
//! (Rust, Python, Luau/Lua, TypeScript/JavaScript), lists all active probes across a repo,
//! and removes every probe cleanly once the bug fix is verified.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const PROBE_MARKER: &str = "__COCKPIT_PROBE__";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeLocation {
    pub file: String,
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanReport {
    pub files_cleaned: usize,
    pub probes_removed: usize,
    pub touched_files: Vec<String>,
}

/// Formats a single language-aware probe line carrying the `__COCKPIT_PROBE__` marker.
pub fn format_probe_line(path: &Path, indent: &str, tag: &str, expr: &str) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let safe_tag = tag.trim().replace('"', "'");
    let safe_expr = expr.trim();
    match ext.as_str() {
        "rs" => {
            if safe_expr.is_empty() {
                format!("{indent}eprintln!(\"[COCKPIT_PROBE:{safe_tag}]\"); // {PROBE_MARKER}")
            } else {
                format!(
                    "{indent}eprintln!(\"[COCKPIT_PROBE:{safe_tag}] {{:?}}\", ({safe_expr})); // {PROBE_MARKER}"
                )
            }
        }
        "py" => {
            if safe_expr.is_empty() {
                format!("{indent}print(\"[COCKPIT_PROBE:{safe_tag}]\", flush=True)  # {PROBE_MARKER}")
            } else {
                format!(
                    "{indent}print(f\"[COCKPIT_PROBE:{safe_tag}] {{{safe_expr}!r}}\", flush=True)  # {PROBE_MARKER}"
                )
            }
        }
        "lua" | "luau" => {
            if safe_expr.is_empty() {
                format!("{indent}print(\"[COCKPIT_PROBE:{safe_tag}]\") -- {PROBE_MARKER}")
            } else {
                format!("{indent}print(\"[COCKPIT_PROBE:{safe_tag}]\", {safe_expr}) -- {PROBE_MARKER}")
            }
        }
        _ => {
            if safe_expr.is_empty() {
                format!("{indent}console.error(\"[COCKPIT_PROBE:{safe_tag}]\"); // {PROBE_MARKER}")
            } else {
                format!(
                    "{indent}console.error(\"[COCKPIT_PROBE:{safe_tag}]\", {safe_expr}); // {PROBE_MARKER}"
                )
            }
        }
    }
}

/// Injects a `__COCKPIT_PROBE__` line before or after `line_number` (1-based) in `path`.
pub fn inject_probe(
    path: &Path,
    line_number: usize,
    tag: &str,
    expr: &str,
    after: bool,
) -> Result<(usize, String), String> {
    if crate::hooks::is_sensitive_path(path) {
        return Err("Probe blocked on sensitive file.".into());
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Cannot read `{}`: {e}", path.display()))?;
    let crlf = raw.contains("\r\n");
    let normalized = raw.replace("\r\n", "\n");
    let mut lines: Vec<String> = normalized.lines().map(str::to_string).collect();
    if lines.is_empty() || line_number == 0 || line_number > lines.len() {
        return Err(format!(
            "line_number {line_number} out of bounds (file has {} lines).",
            lines.len()
        ));
    }
    let ref_line = &lines[line_number - 1];
    let indent: String = ref_line
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let probe_line = format_probe_line(path, &indent, tag, expr);
    let insert_idx = if after { line_number } else { line_number - 1 };
    lines.insert(insert_idx, probe_line.clone());

    let mut out = lines.join("\n");
    if normalized.ends_with('\n') {
        out.push('\n');
    }
    if crlf {
        out = out.replace('\n', "\r\n");
    }
    std::fs::write(path, out).map_err(|e| format!("Failed writing `{}`: {e}", path.display()))?;
    Ok((insert_idx + 1, probe_line))
}

fn collect_source_files(root: &Path, dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 6 || out.len() >= 2_500 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= 2_500 {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(
            name.as_str(),
            ".git" | "target" | "node_modules" | "__pycache__" | ".venv" | "dist" | "build" | ".cockpit"
        ) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_source_files(root, &path, depth + 1, out);
        } else if path.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "rs" | "py" | "lua" | "luau" | "ts" | "tsx" | "js" | "jsx" | "kt" | "java" | "go")
                && entry.metadata().map_or(false, |m| m.len() > 0 && m.len() < 800_000)
            {
                out.push(path);
            }
        }
    }
}

/// Lists all active `__COCKPIT_PROBE__` lines under `root`.
pub fn list_probes(root: &Path) -> Vec<ProbeLocation> {
    let mut files = Vec::new();
    collect_source_files(root, root, 0, &mut files);
    let mut found = Vec::new();
    for file in files {
        let Ok(content) = std::fs::read_to_string(&file) else {
            continue;
        };
        if !content.contains(PROBE_MARKER) {
            continue;
        }
        let rel = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        for (idx, line) in content.lines().enumerate() {
            if is_probe_line(line) {
                found.push(ProbeLocation {
                    file: rel.clone(),
                    line: idx + 1,
                    text: line.trim().chars().take(120).collect(),
                });
            }
        }
    }
    found
}

fn is_probe_line(line: &str) -> bool {
    let trimmed = line.trim_end();
    trimmed.ends_with(&format!("// {PROBE_MARKER}"))
        || trimmed.ends_with(&format!("# {PROBE_MARKER}"))
        || trimmed.ends_with(&format!("-- {PROBE_MARKER}"))
}

/// Removes all `__COCKPIT_PROBE__` lines across `root`, preserving line endings (CRLF/LF).
pub fn clean_probes(root: &Path) -> Result<CleanReport, String> {
    let mut files = Vec::new();
    collect_source_files(root, root, 0, &mut files);
    let mut report = CleanReport {
        files_cleaned: 0,
        probes_removed: 0,
        touched_files: Vec::new(),
    };
    for file in files {
        let Ok(raw) = std::fs::read_to_string(&file) else {
            continue;
        };
        if !raw.contains(PROBE_MARKER) {
            continue;
        }
        let crlf = raw.contains("\r\n");
        let normalized = raw.replace("\r\n", "\n");
        let had_trailing_nl = normalized.ends_with('\n');
        let mut kept = Vec::new();
        let mut removed_here = 0usize;
        for line in normalized.lines() {
            if is_probe_line(line) {
                removed_here += 1;
            } else {
                kept.push(line);
            }
        }
        if removed_here > 0 {
            let mut next = kept.join("\n");
            if had_trailing_nl && !next.is_empty() {
                next.push('\n');
            }
            if crlf {
                next = next.replace('\n', "\r\n");
            }
            std::fs::write(&file, next)
                .map_err(|e| format!("Failed cleaning `{}`: {e}", file.display()))?;
            report.files_cleaned += 1;
            report.probes_removed += removed_here;
            report.touched_files.push(
                file.strip_prefix(root)
                    .unwrap_or(&file)
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_lists_and_cleans_probes_across_rust_and_luau() {
        let dir = tempfile::tempdir().expect("tempdir");
        let rs_file = dir.path().join("demo.rs");
        let luau_file = dir.path().join("weapon.luau");
        let rs_orig = "fn step(x: i32) -> i32 {\n    let y = x + 1;\n    y\n}\n";
        let luau_orig = "local function hit(dmg)\n    return dmg * 2\nend\n";
        std::fs::write(&rs_file, rs_orig).unwrap();
        std::fs::write(&luau_file, luau_orig).unwrap();

        let (l1, _) = inject_probe(&rs_file, 2, "step_y", "y", true).unwrap();
        assert_eq!(l1, 3);
        let (l2, _) = inject_probe(&luau_file, 2, "hit_dmg", "dmg", false).unwrap();
        assert_eq!(l2, 2);

        let listed = list_probes(dir.path());
        assert_eq!(listed.len(), 2);

        let cleaned = clean_probes(dir.path()).unwrap();
        assert_eq!(cleaned.files_cleaned, 2);
        assert_eq!(cleaned.probes_removed, 2);
        assert_eq!(std::fs::read_to_string(&rs_file).unwrap(), rs_orig);
        assert_eq!(std::fs::read_to_string(&luau_file).unwrap(), luau_orig);
    }
}
