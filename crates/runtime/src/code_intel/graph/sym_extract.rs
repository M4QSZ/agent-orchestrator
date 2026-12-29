//! Extracción de nombres de símbolo e identificadores referenciados en cuerpos de función/tipo.

use std::collections::HashSet;

use super::super::symbols::is_ident_char;

const DECL_KEYWORDS: &[&str] = &[
    "fn ", "func ", "fun ", "def ", "function ", "struct ", "enum ", "trait ", "class ",
    "interface ", "protocol ", "actor ", "record ", "type ", "const ", "static ",
];

const CONTROL_WORDS: &[&str] = &[
    "if", "else", "for", "while", "loop", "match", "switch", "case", "catch", "try", "return",
    "yield", "await", "async", "break", "continue", "throw", "raise", "assert", "sizeof",
    "typeof", "new", "delete", "super", "crate", "self", "Self", "this", "pub", "let", "mut",
    "var", "val", "const", "static", "fn", "func", "fun", "def", "function", "struct", "enum",
    "trait", "impl", "class", "interface", "type", "mod", "use", "import", "export", "from",
    "as", "in", "is", "not", "and", "or", "true", "false", "null", "nil", "None", "Some", "Ok",
    "Err", "void", "bool", "str", "int", "float", "usize", "isize", "u8", "u16", "u32", "u64",
    "i32", "i64", "f32", "f64", "String", "Vec", "Option", "Result", "Box", "Arc", "Rc", "HashMap",
    "BTreeMap", "HashSet", "BTreeSet", "Path", "PathBuf", "where", "local", "then", "end", "do",
    "pass", "def", "elif", "lambda", "with", "finally", "public", "private", "protected",
    "internal", "override", "virtual", "final", "readonly", "undefined", "number", "string",
    "boolean", "any", "unknown", "never", "object", "Promise", "Array",
];

fn take_ident(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    let first = *bytes.first()?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let end = bytes
        .iter()
        .position(|&b| !is_ident_char(b))
        .unwrap_or(bytes.len());
    let ident = &s[..end];
    if ident.len() >= 2 && !CONTROL_WORDS.contains(&ident) {
        Some(ident)
    } else {
        None
    }
}

/// Extrae el identificador principal definido por una firma generada por `extract_skeleton`.
pub(super) fn extract_symbol_name(signature: &str) -> Option<String> {
    let trimmed = signature.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("impl ")
        || trimmed.starts_with("impl<")
        || trimmed.starts_with("mod ")
        || trimmed.starts_with("pub mod ")
    {
        return None;
    }

    for kw in DECL_KEYWORDS {
        if let Some(idx) = trimmed.find(kw) {
            let before_ok = idx == 0 || !is_ident_char(trimmed.as_bytes()[idx - 1]);
            if !before_ok {
                continue;
            }
            let mut rest = trimmed[idx + kw.len()..].trim_start();
            // Go method receiver: `func (r *Srv) Handle(...)`
            if *kw == "func " && rest.starts_with('(') {
                if let Some(close) = rest.find(')') {
                    rest = rest[close + 1..].trim_start();
                }
            }
            // Lua/Luau qualified method: `function Mod:method(` or `function Mod.method(`
            if *kw == "function " {
                let head = rest.split('(').next().unwrap_or(rest).trim();
                let leaf = head.rsplit([':', '.']).next().unwrap_or(head).trim();
                if let Some(id) = take_ident(leaf) {
                    return Some(id.to_string());
                }
            }
            if let Some(id) = take_ident(rest) {
                return Some(id.to_string());
            }
        }
    }

    // Class/object method without explicit fn/def keyword (TS/JS/Java/C++/C#): identifier before `(`.
    if let Some(paren) = trimmed.find('(') {
        let before = trimmed[..paren].trim_end();
        let before = before
            .rsplit_once('<')
            .filter(|(_, tail)| !tail.contains(' '))
            .map(|(head, _)| head.trim_end())
            .unwrap_or(before);
        let token = before
            .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .next()
            .unwrap_or("");
        if let Some(id) = take_ident(token) {
            return Some(id.to_string());
        }
    }
    None
}

/// Extrae identificadores referenciados dentro del rango `[start_line..=end_line]` (base 1),
/// ignorando comentarios y cadenas literales para evitar aristas falsas en el grafo.
pub(super) fn extract_body_idents(
    lines: &[&str],
    start_line: usize,
    end_line: usize,
    is_hash_comment: bool,
    is_lua_comment: bool,
) -> HashSet<String> {
    let mut idents = HashSet::new();
    if start_line == 0 || start_line > lines.len() {
        return idents;
    }
    let slice = &lines[(start_line - 1)..end_line.min(lines.len())];
    let mut in_block_comment = false;

    for line in slice {
        let b = line.as_bytes();
        let mut i = 0usize;
        let mut in_str: u8 = 0;
        let mut prev: u8 = 0;
        while i < b.len() {
            let c = b[i];
            if in_block_comment {
                if c == b'*' && i + 1 < b.len() && b[i + 1] == b'/' {
                    in_block_comment = false;
                    i += 2;
                    prev = b'/';
                    continue;
                }
                prev = c;
                i += 1;
                continue;
            }
            if in_str != 0 {
                if c == in_str && prev != b'\\' {
                    in_str = 0;
                }
                prev = if prev == b'\\' && c == b'\\' { 0 } else { c };
                i += 1;
                continue;
            }
            if c == b'/' && i + 1 < b.len() {
                if b[i + 1] == b'/' {
                    break;
                }
                if b[i + 1] == b'*' {
                    in_block_comment = true;
                    i += 2;
                    prev = b'*';
                    continue;
                }
            }
            if is_hash_comment && c == b'#' {
                break;
            }
            if is_lua_comment && c == b'-' && i + 1 < b.len() && b[i + 1] == b'-' {
                break;
            }
            if c == b'"' || c == b'`' {
                in_str = c;
                prev = c;
                i += 1;
                continue;
            }
            if c == b'\'' {
                // Skip Rust lifetimes (`'a`, `'static`); enter string/char literal otherwise.
                let is_lifetime = i + 1 < b.len()
                    && (b[i + 1].is_ascii_alphabetic() || b[i + 1] == b'_')
                    && !(i + 2 < b.len() && b[i + 2] == b'\'');
                if !is_lifetime {
                    in_str = b'\'';
                }
                prev = c;
                i += 1;
                continue;
            }
            if c.is_ascii_alphabetic() || c == b'_' {
                let start = i;
                while i < b.len() && is_ident_char(b[i]) {
                    i += 1;
                }
                if let Ok(tok) = std::str::from_utf8(&b[start..i])
                    && tok.len() >= 2
                    && !CONTROL_WORDS.contains(&tok)
                {
                    idents.insert(tok.to_string());
                }
                prev = b[i - 1];
                continue;
            }
            prev = c;
            i += 1;
        }
    }
    idents
}
