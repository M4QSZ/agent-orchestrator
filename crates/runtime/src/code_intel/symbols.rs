//! Utilidades de símbolos, rangos de líneas, balance de delimitadores y hashing FNV-1a.

use std::path::Path;

use super::skeleton::extract_skeleton;

/// Devuelve `true` cuando `path` tiene una extensión soportada por el extractor de esqueletos.
pub fn is_skeleton_supported(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "rs" | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "py"
            | "kt"
            | "kts"
            | "java"
            | "swift"
            | "go"
            | "c"
            | "cc"
            | "cpp"
            | "h"
            | "hpp"
            | "cs"
            | "luau"
            | "lua"
    )
}

/// Rango de líneas `[start_line, end_line]` y firma resumida de un símbolo en un archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolSpan {
    pub start_line: usize,
    pub end_line: usize,
    pub signature: String,
}

/// Extrae los rangos `[start_line, end_line]` de símbolos reutilizando `extract_skeleton`.
pub fn symbol_ranges_for_file(path: &Path, source: &str) -> Vec<SymbolSpan> {
    if !is_skeleton_supported(path) {
        return Vec::new();
    }
    let skel = extract_skeleton(path, source, false, None);
    let mut spans = Vec::new();
    for line in skel.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("[L") else {
            continue;
        };
        let Some((range_part, after)) = rest.split_once("] ") else {
            continue;
        };
        let Some((s_str, e_str)) = range_part.split_once("-L") else {
            continue;
        };
        let (Ok(start_line), Ok(end_line)) = (s_str.parse::<usize>(), e_str.parse::<usize>()) else {
            continue;
        };
        let sig_raw = after.split(" { /*").next().unwrap_or(after).trim();
        let sig: String = sig_raw.chars().take(72).collect();
        if !sig.is_empty() && end_line >= start_line {
            spans.push(SymbolSpan {
                start_line,
                end_line,
                signature: sig,
            });
        }
    }
    spans
}

/// Encuentra el símbolo más interno que encierra la línea `line_no` (base 1).
pub fn enclosing_symbol(spans: &[SymbolSpan], line_no: usize) -> Option<&SymbolSpan> {
    spans
        .iter()
        .filter(|s| line_no >= s.start_line && line_no <= s.end_line)
        .min_by_key(|s| s.end_line.saturating_sub(s.start_line))
}

/// Balance neto de llaves `{}` y paréntesis `()` de un fragmento fuente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DelimiterBalance {
    pub brace_diff: i32,
    pub paren_diff: i32,
}

/// Calcula el balance neto de `{}` y `()` ignorando comentarios, cadenas y lifetimes `'a` de Rust.
pub fn check_delimiter_balance(source: &str) -> DelimiterBalance {
    let mut brace_diff = 0i32;
    let mut paren_diff = 0i32;
    let mut in_block_comment = false;
    for line in source.lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut in_str = false;
        let mut quote = '\0';
        let mut prev = '\0';
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if in_block_comment {
                if c == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    in_block_comment = false;
                    i += 2;
                    prev = '/';
                    continue;
                }
                prev = c;
                i += 1;
                continue;
            }
            if !in_str && c == '/' && i + 1 < chars.len() {
                if chars[i + 1] == '/' {
                    break;
                }
                if chars[i + 1] == '*' {
                    in_block_comment = true;
                    i += 2;
                    prev = '*';
                    continue;
                }
            }
            if !in_str && (c == '"' || c == '\'') {
                if c == '\'' {
                    // Distingue literales char ('x', '\n') de lifetimes de Rust ('a, 'static).
                    let is_char_lit = (i + 2 < chars.len() && chars[i + 2] == '\'')
                        || (i + 3 < chars.len() && chars[i + 1] == '\\' && chars[i + 3] == '\'');
                    if !is_char_lit {
                        i += 1;
                        prev = c;
                        continue;
                    }
                }
                in_str = true;
                quote = c;
            } else if in_str && c == quote && prev != '\\' {
                in_str = false;
            } else if !in_str {
                match c {
                    '{' => brace_diff += 1,
                    '}' => brace_diff -= 1,
                    '(' => paren_diff += 1,
                    ')' => paren_diff -= 1,
                    _ => {}
                }
            }
            prev = c;
            i += 1;
        }
    }
    DelimiterBalance {
        brace_diff,
        paren_diff,
    }
}

pub(super) fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub(super) fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Comprueba si `line` contiene `symbol` respetando límites de identificador.
pub(super) fn contains_symbol_word(line: &str, symbol: &str) -> bool {
    if symbol.is_empty() {
        return false;
    }
    let bytes = line.as_bytes();
    let sym_len = symbol.len();
    let mut start = 0usize;
    while let Some(pos) = line[start..].find(symbol) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_char(bytes[abs - 1]);
        let after_idx = abs + sym_len;
        let after_ok = after_idx >= bytes.len() || !is_ident_char(bytes[after_idx]);
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
        if start >= line.len() {
            break;
        }
    }
    false
}

/// Determina si una línea recortada corresponde a la declaración/definición de `symbol`.
pub(super) fn is_symbol_definition_line(trimmed: &str, symbol: &str) -> bool {
    let decl_markers = [
        "fn ",
        "func ",
        "fun ",
        "struct ",
        "enum ",
        "trait ",
        "protocol ",
        "actor ",
        "record ",
        "type ",
        "const ",
        "static ",
        "mod ",
        "class ",
        "def ",
        "function ",
        "interface ",
    ];
    decl_markers.iter().any(|kw| {
        let pat = format!("{kw}{symbol}");
        if let Some(idx) = trimmed.find(&pat) {
            let after = idx + pat.len();
            let after_ok = after >= trimmed.len() || !is_ident_char(trimmed.as_bytes()[after]);
            let before_ok = idx == 0 || !is_ident_char(trimmed.as_bytes()[idx - 1]);
            before_ok && after_ok
        } else {
            false
        }
    })
}
