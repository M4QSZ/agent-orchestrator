use super::*;

fn extract_symbol_ident(signature: &str) -> Option<String> {
    let mut s = signature.trim();
    if s.is_empty() {
        return None;
    }
    // Trim visibility qualifiers with parens like `pub(crate) `, `pub(super) `.
    loop {
        if let Some(rest) = s.strip_prefix("pub(")
            && let Some(close) = rest.find(')')
        {
            s = rest[close + 1..].trim_start();
            continue;
        }
        let mut stripped = false;
        for kw in [
            "pub ",
            "async ",
            "unsafe ",
            "extern ",
            "export ",
            "default ",
            "declare ",
            "abstract ",
            "static ",
            "private ",
            "protected ",
            "public ",
            "internal ",
            "final ",
            "override ",
            "virtual ",
            "local ",
            "inline ",
            "const ",
        ] {
            if let Some(rest) = s.strip_prefix(kw) {
                s = rest.trim_start();
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }

    // Handle `impl<T> Trait for TypeName` or `impl<T> TypeName`.
    if let Some(rest) = s.strip_prefix("impl")
        && (rest.starts_with(char::is_whitespace) || rest.starts_with('<'))
    {
        let body = rest.trim_start();
        let after_generics = skip_balanced_angles(body).trim_start();
        let target = if let Some(pos) = after_generics.find(" for ") {
            after_generics[pos + 5..].trim_start()
        } else {
            after_generics
        };
        return take_leading_ident(target);
    }

    // Handle Go method receiver `func (s *Server) Handle(...)`.
    if let Some(rest) = s.strip_prefix("func ") {
        let body = rest.trim_start();
        if let Some(after_lparen) = body.strip_prefix('(')
            && let Some(close) = after_lparen.find(')')
        {
            return take_leading_ident(after_lparen[close + 1..].trim_start());
        }
        return take_leading_ident(body);
    }

    // Standard declaration keywords across Rust, TS/JS, Python, C#, Java, Kotlin, Swift, Lua/Luau.
    for kw in [
        "fn ",
        "function ",
        "def ",
        "struct ",
        "enum ",
        "trait ",
        "class ",
        "interface ",
        "type ",
        "mod ",
        "protocol ",
        "actor ",
        "object ",
        "let ",
        "var ",
    ] {
        if let Some(rest) = s.strip_prefix(kw) {
            let trimmed = rest.trim_start();
            // Handle Lua `function Mod:Update(...)` or `function Mod.Update(...)`.
            let candidate = trimmed
                .split(['(', '<', '{', '=', ':'])
                .next()
                .unwrap_or(trimmed)
                .trim();
            if let Some(after_dot) = candidate.rsplit('.').next()
                && let Some(ident) = take_leading_ident(after_dot)
            {
                return Some(ident);
            }
            return take_leading_ident(trimmed);
        }
    }

    // Fallback: Rust `pub const FOO: ...` where `const ` was already stripped above, or C-like `RetType func_name(`.
    if let Some(paren_pos) = s.find('(') {
        let before = s[..paren_pos].trim_end();
        let last_tok = before
            .split(|c: char| c.is_whitespace() || matches!(c, '*' | '&' | ':' | '.'))
            .rfind(|t| !t.is_empty());
        if let Some(tok) = last_tok
            && let Some(ident) = take_leading_ident(tok)
        {
            return Some(ident);
        }
    }

    take_leading_ident(s)
}

fn skip_balanced_angles(s: &str) -> &str {
    if !s.starts_with('<') {
        return s;
    }
    let mut depth = 0i32;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return &s[idx + 1..];
                }
            }
            _ => {}
        }
    }
    s
}

fn take_leading_ident(s: &str) -> Option<String> {
    let trimmed = s.trim_start_matches(['*', '&', ' ']);
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let mut ident = String::new();
    ident.push(first);
    for c in chars {
        if c.is_ascii_alphanumeric() || c == '_' {
            ident.push(c);
        } else {
            break;
        }
    }
    if ident.len() < 3 {
        return None;
    }
    let low = ident.to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "pub"
            | "for"
            | "let"
            | "var"
            | "def"
            | "end"
            | "self"
            | "impl"
            | "type"
            | "struct"
            | "enum"
            | "trait"
            | "class"
            | "async"
            | "const"
            | "static"
            | "return"
            | "import"
            | "export"
            | "default"
            | "function"
            | "module"
            | "interface"
    ) {
        return None;
    }
    Some(ident)
}

type SymbolSignatureExtractor = fn(&Path, &str) -> Option<Vec<String>>;
static SYMBOL_SIGNATURE_EXTRACTOR: std::sync::OnceLock<SymbolSignatureExtractor> =
    std::sync::OnceLock::new();

/// Registra un extractor enriquecido de firmas de símbolos (p. ej. `code_intel` desde `orchestrator-runtime`).
pub fn register_symbol_signature_extractor(extractor: SymbolSignatureExtractor) {
    let _ = SYMBOL_SIGNATURE_EXTRACTOR.set(extractor);
}

fn fallback_supported_source_ext(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "py" | "go" | "cs" | "swift" | "kt" | "java" | "lua" | "luau" | "c" | "cpp" | "h" | "hpp")
    )
}

fn fallback_extract_signatures(path: &Path, source: &str) -> Option<Vec<String>> {
    if !fallback_supported_source_ext(path) {
        return None;
    }
    let mut sigs = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') {
            continue;
        }
        if extract_symbol_ident(trimmed).is_some() {
            sigs.push(trimmed.to_string());
        }
    }
    Some(sigs)
}

impl WorkspaceEntityIndex {
    /// Extrae símbolos top-level recientes desde `rel_files` usando el extractor registrado (o fallback local).
    pub fn extract_recent_symbols(
        root: &Path,
        rel_files: &[String],
        max_files: usize,
    ) -> Vec<MentionEntity> {
        let mut out: Vec<MentionEntity> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for (file_idx, raw_rel) in rel_files.iter().take(max_files).enumerate() {
            if out.len() >= MAX_TOTAL_SYMBOLS {
                break;
            }
            let rel_norm = raw_rel.trim().replace('\\', "/");
            if rel_norm.is_empty() {
                continue;
            }
            let rel_path = Path::new(&rel_norm);
            let full_path: PathBuf = if rel_path.is_absolute() {
                rel_path.to_path_buf()
            } else {
                root.join(rel_path)
            };
            let Ok(meta) = std::fs::metadata(&full_path) else {
                continue;
            };
            if !meta.is_file() || meta.len() > MAX_SYMBOL_FILE_BYTES {
                continue;
            }
            let Ok(source) = std::fs::read_to_string(&full_path) else {
                continue;
            };
            let Some(signatures) = (match SYMBOL_SIGNATURE_EXTRACTOR.get() {
                Some(extractor) => extractor(&full_path, &source),
                None => fallback_extract_signatures(&full_path, &source),
            }) else {
                continue;
            };
            let mut per_file = 0usize;
            for signature in signatures {
                if per_file >= MAX_SYMBOLS_PER_FILE || out.len() >= MAX_TOTAL_SYMBOLS {
                    break;
                }
                let Some(ident) = extract_symbol_ident(&signature) else {
                    continue;
                };
                let key = format!("{}::{}", ident.to_ascii_lowercase(), rel_norm.to_ascii_lowercase());
                if !seen.insert(key) {
                    continue;
                }
                let boost = (14 - file_idx.min(10) as i32).max(2);
                out.push(MentionEntity {
                    kind: EntityKind::Symbol,
                    id: ident.clone(),
                    label: ident.clone(),
                    detail: rel_norm.clone(),
                    path_or_ref: format!("{rel_norm}#{ident}"),
                    aliases: Vec::new(),
                    boost,
                });
                per_file += 1;
            }
        }

        out
    }
}
