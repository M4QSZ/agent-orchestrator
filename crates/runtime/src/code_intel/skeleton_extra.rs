//! Extractores estructurales avanzados para lenguajes adicionales:
//! Lua/Luau (Roblox), Go, C/C++, C#, Swift, Markdown, TOML/YAML/JSON, SQL, CSS y Shell.

use super::skeleton_brace::brace_delta;

/// Extrae esqueletos `[Lstart-Lend]` para Lua / Luau (Roblox) balanceando bloques `function..end`.
pub(super) fn skeleton_luau(lines: &[&str], include_docstrings: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut requires = 0usize;
    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        let line_no = i + 1;
        if trimmed.is_empty() || trimmed.starts_with("--") {
            i += 1;
            continue;
        }
        if trimmed.contains("= require(") || trimmed.contains("game:GetService(") {
            requires += 1;
            if requires <= 10 {
                out.push(trimmed.to_string());
            }
            i += 1;
            continue;
        }
        if trimmed.starts_with("export type ") || trimmed.starts_with("type ") {
            let mut end = i;
            if trimmed.contains('{') && !trimmed.contains('}') {
                let mut b = brace_delta(trimmed);
                while end + 1 < lines.len() && b > 0 {
                    end += 1;
                    b += brace_delta(lines[end]);
                }
            }
            out.push(format!("[L{line_no}-L{}] {trimmed}", end + 1));
            i = end + 1;
            continue;
        }
        let is_fn = trimmed.starts_with("local function ")
            || trimmed.starts_with("function ")
            || (trimmed.contains("= function(") && !trimmed.starts_with("return "));
        if is_fn {
            if include_docstrings && i > 0 {
                let prev = lines[i - 1].trim();
                if prev.starts_with("--") {
                    out.push(prev.to_string());
                }
            }
            let end = find_luau_block_end(lines, i);
            let indent = if lines[i].starts_with("  ") || lines[i].starts_with('\t') {
                "  "
            } else {
                ""
            };
            out.push(format!("{indent}[L{line_no}-L{}] {trimmed}", end + 1));
            i = end + 1;
            continue;
        }
        i += 1;
    }
    if requires > 10 {
        out.insert(0, format!("-- ... ({requires} services/requires totales)"));
    }
    out
}

fn find_luau_block_end(lines: &[&str], start: usize) -> usize {
    let mut depth = 0i32;
    let mut i = start;
    while i < lines.len() {
        let code = strip_luau_line_comment(lines[i]);
        for tok in luau_keywords(code) {
            match tok {
                "function" | "if" | "for" | "while" | "repeat" => depth += 1,
                "end" | "until" => depth -= 1,
                _ => {}
            }
        }
        if depth <= 0 && i >= start {
            return i;
        }
        i += 1;
    }
    lines.len().saturating_sub(1)
}

fn strip_luau_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut q = b'\0';
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if !in_str && b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            return &line[..i];
        }
        if !in_str && (b == b'"' || b == b'\'') {
            in_str = true;
            q = b;
        } else if in_str && b == q && (i == 0 || bytes[i - 1] != b'\\') {
            in_str = false;
        }
        i += 1;
    }
    line
}

fn luau_keywords(code: &str) -> Vec<&str> {
    let mut toks = Vec::new();
    let bytes = code.as_bytes();
    let mut in_str = false;
    let mut q = b'\0';
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if !in_str && (b == b'"' || b == b'\'') {
            in_str = true;
            q = b;
            i += 1;
            continue;
        }
        if in_str {
            if b == q && (i == 0 || bytes[i - 1] != b'\\') {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &code[start..i];
            if matches!(word, "function" | "if" | "for" | "while" | "repeat" | "end" | "until") {
                // Ignore `elseif` (not matched) and `then`/`do` (already counted by if/for/while).
                toks.push(word);
            }
        } else {
            i += 1;
        }
    }
    toks
}

/// Extractor estructural para Markdown (encabezados `#`, `##`, `###`).
pub(super) fn skeleton_markdown(lines: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_fence = false;
    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && t.starts_with('#') && t.chars().take_while(|&c| c == '#').count() <= 4 {
            out.push(format!("[L{}] {t}", idx + 1));
        }
    }
    out
}

/// Extractor para archivos de configuración estructurados (TOML, YAML, JSON).
pub(super) fn skeleton_config(lines: &[&str], ext: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with("//") {
            continue;
        }
        let keep = match ext {
            "toml" => t.starts_with('[') && t.ends_with(']'),
            "yaml" | "yml" => {
                !line.starts_with(' ') && !line.starts_with('\t') && t.contains(':')
            }
            "json" => {
                let indent = line.len() - line.trim_start().len();
                indent <= 2 && t.starts_with('"') && t.contains("\":")
            }
            _ => false,
        };
        if keep {
            let preview: String = t.chars().take(90).collect();
            out.push(format!("[L{}] {preview}", idx + 1));
        }
    }
    out
}

/// Extractor estructural para SQL (`CREATE TABLE/VIEW/FUNCTION/INDEX/POLICY`).
pub(super) fn skeleton_sql(lines: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        let up = t.to_ascii_uppercase();
        if up.starts_with("CREATE ")
            || up.starts_with("ALTER TABLE ")
            || up.starts_with("DROP ")
        {
            let preview: String = t.chars().take(100).collect();
            out.push(format!("[L{}] {preview}", idx + 1));
        }
    }
    out
}

/// Extractor estructural para CSS/SCSS (reglas de primer nivel y `@media`/`@keyframes`).
pub(super) fn skeleton_css(lines: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        if depth == 0 && t.ends_with('{') && !t.starts_with("/*") {
            let mut end = idx;
            let mut b = brace_delta(t);
            while end + 1 < lines.len() && b > 0 {
                end += 1;
                b += brace_delta(lines[end]);
            }
            let sel = t.trim_end_matches('{').trim();
            out.push(format!("[L{}-L{}] {sel} {{ /* ... */ }}", idx + 1, end + 1));
        }
        depth += brace_delta(t);
        if depth < 0 {
            depth = 0;
        }
    }
    out
}

/// Extractor estructural para Bash / Sh / PowerShell (`function ...` o `name() {`).
pub(super) fn skeleton_shell(lines: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let t = lines[i].trim();
        let is_fn = t.starts_with("function ")
            || t.starts_with("Function ")
            || (t.contains("()") && t.ends_with('{') && !t.starts_with('#'));
        if is_fn {
            let mut end = i;
            let mut b = brace_delta(t);
            while end + 1 < lines.len() && (b > 0 || (end == i && !t.contains('{'))) {
                end += 1;
                b += brace_delta(lines[end]);
                if b <= 0 && lines[end].contains('}') {
                    break;
                }
            }
            out.push(format!("[L{}-L{}] {t}", i + 1, end + 1));
            i = end + 1;
            continue;
        }
        i += 1;
    }
    out
}
