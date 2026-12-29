//! Extracción en tiempo real de archivos, símbolos, comandos y vocabulario vivo desde
//! la conversación activa (turnos del asistente, `tools`, adjuntos y mensajes del usuario) (`$0`, `<0.2 ms`).

use std::collections::{HashMap, HashSet};

use crate::autocomplete_usage::{clean_word_token_pub, fold_spanish, is_stopword_pub};

const MAX_EXTRACTED_FILES: usize = 32;
const MAX_EXTRACTED_SYMBOLS: usize = 64;

const SOURCE_FILE_EXTS: &[&str] = &[
    ".rs", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py", ".go", ".lua", ".luau", ".toml",
    ".json", ".jsonc", ".yaml", ".yml", ".md", ".kt", ".kts", ".swift", ".sql", ".css", ".scss",
    ".html", ".wgsl", ".glsl", ".hlsl", ".cs", ".cpp", ".cc", ".c", ".h", ".hpp", ".java", ".sh",
    ".ps1", ".txt", ".csv", ".xml", ".rbxl", ".rbxm", ".blend", ".proto", ".graphql",
];

fn has_source_extension(path_low: &str) -> bool {
    SOURCE_FILE_EXTS.iter().any(|ext| path_low.ends_with(ext))
}

fn clean_file_candidate(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_start_matches("file:///")
        .trim_start_matches("file://")
        .trim_start_matches('@')
        .trim_matches(|c: char| {
            matches!(
                c,
                '`' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | ',' | ';' | ':'
                    | '*' | '!' | '?'
            )
        });
    let no_anchor = trimmed.split('#').next().unwrap_or(trimmed);
    let no_line = match no_anchor.rfind(':') {
        Some(idx)
            if idx > 2
                && no_anchor[idx + 1..]
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '-') =>
        {
            &no_anchor[..idx]
        }
        _ => no_anchor,
    };
    let norm = no_line.replace('\\', "/");
    if norm.len() < 4 || norm.len() > 220 || norm.contains("://") || norm.contains('@') {
        return None;
    }
    if norm.chars().any(char::is_whitespace) {
        return None;
    }
    let low = norm.to_ascii_lowercase();
    if !has_source_extension(&low) {
        return None;
    }
    let base = norm.rsplit('/').next().unwrap_or(&norm);
    if base.len() < 4 || base.starts_with('.') || base.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    // Strip Windows drive/repo prefix if it's an absolute workspace path containing `crates/` or `src/`.
    let compact = if let Some(idx) = low.find("/crates/") {
        &norm[idx + 1..]
    } else if let Some(idx) = low.find("/src/") {
        &norm[idx + 1..]
    } else {
        norm.as_str()
    };
    Some(compact.to_string())
}

fn push_file_if_new(raw: &str, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    if out.len() >= MAX_EXTRACTED_FILES {
        return;
    }
    if let Some(norm) = clean_file_candidate(raw) {
        let key = norm.to_ascii_lowercase();
        let base_key = norm.rsplit('/').next().unwrap_or(&norm).to_ascii_lowercase();
        if seen.insert(key) {
            // Avoid adding bare `foo.rs` if `crates/.../foo.rs` was already added, and vice versa.
            if !norm.contains('/') && seen.contains(&format!("base:{base_key}")) {
                return;
            }
            seen.insert(format!("base:{base_key}"));
            out.push(norm);
        }
    }
}

#[inline]
fn is_file_scan_delim(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\t' | b'\n' | b'\r' | b'(' | b')' | b'[' | b']' | b'{' | b'}' | b'"' | b'\''
            | b'`' | b',' | b';'
    )
}

fn scan_text_for_files(text: &str, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    let mut i = 0usize;
    let bytes = text.as_bytes();
    while i < bytes.len() && out.len() < MAX_EXTRACTED_FILES {
        while i < bytes.len() && is_file_scan_delim(bytes[i]) {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && !is_file_scan_delim(bytes[i]) {
            i += 1;
        }
        if i > start {
            let tok = &text[start..i];
            if tok.contains('.') {
                push_file_if_new(tok, out, seen);
            }
        }
    }
}

fn tail_window(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut start = text.len() - max_bytes;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

/// Extrae archivos mencionados o tocados en tiempo real: `tools`, adjuntos, últimos turnos del usuario y markdown.
pub fn extract_live_conversation_files(
    tool_activities: &[(String, String)],
    attachment_paths: &[String],
    recent_user_texts: &[String],
    last_ai_markdown: &str,
    extra_ai_markdowns: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    // 1. Live tool activities (newest first: `fs_patch`, `fs_read_range`, `edit_file`, etc.).
    for (_, summary) in tool_activities.iter().rev().take(32) {
        scan_text_for_files(summary, &mut out, &mut seen);
    }
    // 2. Attachments attached in current/recent turns.
    for att in attachment_paths.iter().take(16) {
        push_file_if_new(att, &mut out, &mut seen);
    }
    // 3. Files explicitly mentioned by the user in recent messages.
    for u in recent_user_texts.iter().take(6) {
        scan_text_for_files(u, &mut out, &mut seen);
    }
    // 4. Files referenced in latest assistant reply & previous turns.
    scan_text_for_files(tail_window(last_ai_markdown, 8_192), &mut out, &mut seen);
    for extra in extra_ai_markdowns.iter().take(3) {
        scan_text_for_files(tail_window(extra, 3_072), &mut out, &mut seen);
    }
    out
}

fn is_noise_symbol(low: &str) -> bool {
    matches!(
        low,
        "true" | "false" | "none" | "null" | "some" | "self" | "this" | "todo" | "string"
            | "option" | "result" | "usize" | "isize" | "bool" | "char" | "return" | "const"
            | "static" | "async" | "await" | "match" | "where" | "impl" | "crate" | "super"
    )
}

fn looks_like_code_ident(tok: &str) -> bool {
    let char_len = tok.chars().count();
    if !(4..=48).contains(&char_len) {
        return false;
    }
    if tok.contains('/') || tok.contains('\\') || tok.contains('.') {
        return false;
    }
    if !tok.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':') {
        return false;
    }
    let has_underscore = tok.contains('_');
    let has_path = tok.contains("::");
    let has_camel =
        tok.chars().skip(1).any(char::is_uppercase) && tok.chars().any(char::is_lowercase);
    has_underscore || has_path || has_camel
}

fn push_symbol(tok: &str, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    if out.len() >= MAX_EXTRACTED_SYMBOLS {
        return;
    }
    let clean = tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != ':');
    let low = clean.to_ascii_lowercase();
    if looks_like_code_ident(clean) && !is_noise_symbol(&low) && seen.insert(low) {
        out.push(clean.to_string());
    }
}

fn extract_symbols_from_fenced_and_prose(text: &str, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    let mut in_fence = false;
    for line in text.lines() {
        if out.len() >= MAX_EXTRACTED_SYMBOLS {
            return;
        }
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            // Extract declared fn/struct/enum/trait/class/def/interface/type identifiers from code blocks.
            for kw in [
                "fn ", "struct ", "enum ", "trait ", "class ", "def ", "function ", "interface ",
                "type ", "const ",
            ] {
                if let Some(pos) = trimmed.find(kw) {
                    let rest = &trimmed[pos + kw.len()..];
                    let ident: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    push_symbol(&ident, out, seen);
                }
            }
            continue;
        }
        // Inline backticks + explicit snake_case / camelCase tokens in conversation prose.
        for tok in trimmed.split_whitespace() {
            if tok.contains('`') || tok.contains('_') || tok.contains("::") {
                push_symbol(tok, out, seen);
            }
        }
    }
}

/// Extrae símbolos de código vivos desde `tools`, turnos de usuario, backticks y bloques cercados.
pub fn extract_live_conversation_symbols(
    tool_activities: &[(String, String)],
    recent_user_texts: &[String],
    primary_md: &str,
    extra_mds: &[String],
    existing: &mut Vec<String>,
) {
    let mut seen: HashSet<String> = existing.iter().map(|s| s.to_ascii_lowercase()).collect();
    for (_, summary) in tool_activities.iter().rev().take(24) {
        // Split on whitespace/delimiters while keeping `.` and `/` intact so file paths like
        // `crates/.../lang_guard.rs` are never sliced into fake symbol names (`lang_guard`).
        for tok in summary.split(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    '(' | ')' | '[' | ']' | '{' | '}' | '"' | '\'' | '`' | ',' | ';' | '='
                )
        }) {
            if tok.contains('/') || tok.contains('\\') || tok.contains('.') {
                continue;
            }
            push_symbol(tok, existing, &mut seen);
        }
    }
    for u in recent_user_texts.iter().take(6) {
        for tok in u.split_whitespace() {
            push_symbol(tok, existing, &mut seen);
        }
    }
    extract_symbols_from_fenced_and_prose(primary_md, existing, &mut seen);
    for extra in extra_mds.iter().take(2) {
        extract_symbols_from_fenced_and_prose(extra, existing, &mut seen);
    }
}

/// Extrae el último comando técnico detectado dentro de `tool_activities` (ej. `run_command`).
pub fn extract_last_tool_command(tool_activities: &[(String, String)]) -> Option<String> {
    const CMD_PREFIXES: &[&str] = &[
        "cargo test", "cargo check", "cargo clippy", "cargo build", "cargo run", "cargo fmt",
        "npm run ", "npm test", "pnpm build", "pnpm test", "bun test", "pytest", "git status",
        "git diff", "git push", "git commit", "uv run",
    ];
    for (tool_name, summary) in tool_activities.iter().rev().take(20) {
        let name_low = tool_name.to_ascii_lowercase();
        if !name_low.contains("command")
            && !name_low.contains("shell")
            && !name_low.contains("terminal")
            && !name_low.contains("rebuild")
            && !name_low.contains("rts")
        {
            continue;
        }
        let low = summary.to_ascii_lowercase();
        for &pref in CMD_PREFIXES {
            if let Some(pos) = low.find(pref) {
                let slice = &summary[pos..];
                let cmd: String = slice
                    .split(['\n', ';', '|', '`', '"', '\''])
                    .next()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(56)
                    .collect();
                if cmd.len() >= 6 {
                    return Some(cmd);
                }
            }
        }
    }
    None
}

/// Acumula vocabulario de dominio de los turnos recientes del usuario (peso alto) para reforzar
/// las palabras clave del hilo activo sin mezclar código ni stopwords.
pub fn accumulate_user_domain_words(
    recent_user_texts: &[String],
    counts: &mut HashMap<String, (u32, String)>,
) {
    for (idx, text) in recent_user_texts.iter().take(6).enumerate() {
        let weight = if idx < 2 { 3 } else { 2 };
        for tok in text.split_whitespace().take(120) {
            let w = clean_word_token_pub(tok);
            let w_chars = w.chars().count();
            if !(4..=28).contains(&w_chars) || !w.chars().all(char::is_alphabetic) {
                continue;
            }
            let fw = fold_spanish(w);
            if is_stopword_pub(&fw) {
                continue;
            }
            let lower_display = w.to_lowercase();
            let entry = counts
                .entry(fw)
                .or_insert_with(|| (0, lower_display.clone()));
            entry.0 += weight;
            if lower_display.chars().any(|c| !c.is_ascii()) {
                entry.1 = lower_display;
            }
        }
    }
}
