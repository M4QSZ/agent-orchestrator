//! Punto de entrada de extracción de esqueletos (`extract_skeleton`, `extract_skeleton_focused`),
//! filtrado por `focus_query` y extractor de Python/fallback.

use std::path::Path;

use super::skeleton_brace::{BraceLang, skeleton_brace_lang};
use super::skeleton_extra::{
    skeleton_config, skeleton_css, skeleton_luau, skeleton_markdown, skeleton_shell, skeleton_sql,
};

/// Extrae un esqueleto estructural compacto con rangos `[Lstart-Lend]` para `.rs`,
/// `.ts`/`.tsx`/`.js`/`.jsx`, `.py` y `.kt` para apuntar `fs_read_range` sin leer todo el archivo.
pub fn extract_skeleton(
    path: &Path,
    source: &str,
    include_docstrings: bool,
    max_lines: Option<usize>,
) -> String {
    extract_skeleton_focused(path, source, include_docstrings, max_lines, None)
}

/// Igual que `extract_skeleton`, añadiendo un `focus_query` opcional (palabras separadas por
/// espacio o `|`, sin distinguir mayúsculas) que filtra el esqueleto conservando cabeceras
/// `impl`/`trait`/`class`/`mod` envolventes antes de aplicar `max_lines`.
pub fn extract_skeleton_focused(
    path: &Path,
    source: &str,
    include_docstrings: bool,
    max_lines: Option<usize>,
    focus_query: Option<&str>,
) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let lines: Vec<&str> = source.lines().collect();
    if lines.is_empty() {
        return String::new();
    }

    let mut out = match ext.as_str() {
        "py" | "pyi" => skeleton_python(&lines, include_docstrings),
        "rs" => skeleton_brace_lang(&lines, BraceLang::Rust, include_docstrings),
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => {
            skeleton_brace_lang(&lines, BraceLang::TsJs, include_docstrings)
        }
        "kt" | "kts" | "java" => {
            skeleton_brace_lang(&lines, BraceLang::KotlinJava, include_docstrings)
        }
        "go" => skeleton_brace_lang(&lines, BraceLang::Go, include_docstrings),
        "c" | "h" | "cc" | "cpp" | "hpp" | "cxx" | "cs" | "swift" => {
            skeleton_brace_lang(&lines, BraceLang::CFamily, include_docstrings)
        }
        "lua" | "luau" => skeleton_luau(&lines, include_docstrings),
        "md" | "markdown" => skeleton_markdown(&lines),
        "toml" | "yaml" | "yml" | "json" => skeleton_config(&lines, &ext),
        "sql" => skeleton_sql(&lines),
        "css" | "scss" => skeleton_css(&lines),
        "sh" | "bash" | "zsh" | "ps1" => skeleton_shell(&lines),
        _ => skeleton_fallback(&lines),
    };

    if let Some(raw_q) = focus_query.map(str::trim).filter(|q| !q.is_empty()) {
        out = apply_focus_filter(out, raw_q);
    }

    if let Some(limit) = max_lines
        && out.len() > limit
    {
        let omitted = out.len() - limit;
        out.truncate(limit);
        out.push(format!("... [{omitted} líneas de esqueleto omitidas]"));
    }
    out.join("\n")
}

fn apply_focus_filter(out: Vec<String>, raw_q: &str) -> Vec<String> {
    let terms: Vec<String> = raw_q
        .split(|c: char| c.is_whitespace() || c == '|')
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if terms.is_empty() {
        return out;
    }

    let total_before = out.len();
    let mut filtered = Vec::new();
    let mut pending_container: Option<String> = None;
    let mut container_emitted = false;
    for line in &out {
        let is_indented = line.starts_with("  ");
        let lower = line.to_ascii_lowercase();
        let matches = terms.iter().any(|t| lower.contains(t));
        if !is_indented {
            let looks_container = line.contains("impl ")
                || line.contains("impl<")
                || line.contains("trait ")
                || line.contains("class ")
                || line.contains("mod ");
            if matches {
                filtered.push(line.clone());
                pending_container = None;
                container_emitted = true;
            } else if looks_container {
                pending_container = Some(line.clone());
                container_emitted = false;
            } else {
                pending_container = None;
                container_emitted = false;
            }
        } else if matches {
            if !container_emitted
                && let Some(header) = pending_container.take()
            {
                filtered.push(header);
                container_emitted = true;
            }
            filtered.push(line.clone());
        }
    }

    if !filtered.is_empty() {
        let omitted = total_before.saturating_sub(filtered.len());
        if omitted > 0 {
            filtered.push(format!(
                "... [{omitted} símbolos sin relación con focus_query `{raw_q}` omitidos]"
            ));
        }
        filtered
    } else {
        let preview: Vec<String> = out.into_iter().take(20).collect();
        let mut fallback = vec![format!(
            "// [focus_query `{raw_q}` sin coincidencias directas; mostrando primeros {} símbolos]",
            preview.len()
        )];
        fallback.extend(preview);
        fallback
    }
}

fn skeleton_python(lines: &[&str], include_docstrings: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut imports = 0usize;
    let mut i = 0usize;
    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        let indent = raw.len() - raw.trim_start().len();
        if trimmed.starts_with("import ") || trimmed.starts_with("from ") {
            imports += 1;
            if imports <= 8 {
                out.push(trimmed.to_string());
            }
            i += 1;
            continue;
        }
        if trimmed.starts_with("def ")
            || trimmed.starts_with("async def ")
            || trimmed.starts_with("class ")
        {
            let start = i + 1;
            let mut end = i;
            while end + 1 < lines.len() {
                let next = lines[end + 1];
                let next_t = next.trim();
                if !next_t.is_empty() && (next.len() - next.trim_start().len()) <= indent {
                    break;
                }
                end += 1;
            }
            let prefix = " ".repeat(indent.min(4));
            out.push(format!("{prefix}[L{start}-L{}] {trimmed}", end + 1));
            if include_docstrings && i + 1 <= end {
                let doc = lines[i + 1].trim();
                if doc.starts_with("\"\"\"") || doc.starts_with("'''") {
                    out.push(format!("{prefix}  {doc}"));
                }
            }
            i = if trimmed.starts_with("class ") { i + 1 } else { end + 1 };
            continue;
        }
        i += 1;
    }
    if imports > 8 {
        out.insert(0, format!("# ... ({imports} imports totales)"));
    }
    out
}

fn skeleton_fallback(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .enumerate()
        .take(40)
        .map(|(idx, line)| format!("L{}: {line}", idx + 1))
        .collect()
}
