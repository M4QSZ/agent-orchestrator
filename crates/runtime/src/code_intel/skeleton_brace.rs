//! Extractor de esqueletos estructurales para lenguajes basados en llaves
//! (Rust, TypeScript/JavaScript, Kotlin/Java, Go, C/C++, C# y Swift).

#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) enum BraceLang {
    Rust,
    TsJs,
    KotlinJava,
    Go,
    CFamily,
}

fn is_decl_start(trimmed: &str, lang: BraceLang) -> bool {
    match lang {
        BraceLang::Rust => {
            trimmed.starts_with("pub ")
                || trimmed.starts_with("pub(")
                || trimmed.starts_with("fn ")
                || trimmed.starts_with("async fn ")
                || trimmed.starts_with("const fn ")
                || trimmed.starts_with("unsafe fn ")
                || trimmed.starts_with("struct ")
                || trimmed.starts_with("enum ")
                || trimmed.starts_with("trait ")
                || trimmed.starts_with("impl")
                || trimmed.starts_with("type ")
                || trimmed.starts_with("const ")
                || trimmed.starts_with("static ")
                || trimmed.starts_with("mod ")
                || trimmed.starts_with("macro_rules!")
        }
        BraceLang::TsJs => {
            trimmed.starts_with("export ")
                || trimmed.starts_with("function ")
                || trimmed.starts_with("async function ")
                || trimmed.starts_with("class ")
                || trimmed.starts_with("interface ")
                || trimmed.starts_with("type ")
                || trimmed.starts_with("enum ")
                || (trimmed.starts_with("const ")
                    && (trimmed.contains("=>") || trimmed.contains("function")))
        }
        BraceLang::KotlinJava => {
            trimmed.starts_with("class ")
                || trimmed.starts_with("data class ")
                || trimmed.starts_with("sealed ")
                || trimmed.starts_with("object ")
                || trimmed.starts_with("interface ")
                || trimmed.starts_with("fun ")
                || trimmed.starts_with("private fun ")
                || trimmed.starts_with("internal fun ")
                || trimmed.starts_with("override fun ")
                || trimmed.starts_with("suspend fun ")
                || trimmed.starts_with("public ")
        }
        BraceLang::Go => {
            trimmed.starts_with("func ")
                || trimmed.starts_with("type ")
                || trimmed.starts_with("const ")
                || trimmed.starts_with("var ")
        }
        BraceLang::CFamily => {
            trimmed.starts_with("namespace ")
                || trimmed.starts_with("class ")
                || trimmed.starts_with("struct ")
                || trimmed.starts_with("enum ")
                || trimmed.starts_with("interface ")
                || trimmed.starts_with("protocol ")
                || trimmed.starts_with("extension ")
                || trimmed.starts_with("actor ")
                || trimmed.starts_with("record ")
                || trimmed.starts_with("func ")
                || trimmed.starts_with("public ")
                || trimmed.starts_with("private ")
                || trimmed.starts_with("protected ")
                || trimmed.starts_with("internal ")
                || trimmed.starts_with("static ")
                || trimmed.starts_with("virtual ")
                || trimmed.starts_with("template")
                || (trimmed.contains('(')
                    && trimmed.ends_with('{')
                    && !trimmed.starts_with("if")
                    && !trimmed.starts_with("for")
                    && !trimmed.starts_with("while")
                    && !trimmed.starts_with("switch")
                    && !trimmed.starts_with("catch"))
        }
    }
}

fn is_import_line(trimmed: &str, lang: BraceLang) -> bool {
    match lang {
        BraceLang::Rust => trimmed.starts_with("use ") || trimmed.starts_with("extern crate "),
        BraceLang::TsJs => {
            trimmed.starts_with("import ") || trimmed.starts_with("export * from ")
        }
        BraceLang::KotlinJava => trimmed.starts_with("import ") || trimmed.starts_with("package "),
        BraceLang::Go => trimmed.starts_with("package ") || trimmed.starts_with("import "),
        BraceLang::CFamily => {
            trimmed.starts_with("#include ")
                || trimmed.starts_with("using ")
                || trimmed.starts_with("import ")
        }
    }
}

pub(super) fn brace_delta(line: &str) -> i32 {
    let mut delta = 0i32;
    let mut in_str = false;
    let mut quote = '\0';
    let mut prev = '\0';
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if !in_str && c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            break;
        }
        if !in_str && (c == '"' || c == '\'') {
            // Evita que lifetimes de Rust como `'a` activen el modo literal char.
            if c == '\'' && i + 2 < chars.len() && chars[i + 2] != '\'' {
                i += 1;
                prev = c;
                continue;
            }
            in_str = true;
            quote = c;
        } else if in_str && c == quote && prev != '\\' {
            in_str = false;
        } else if !in_str {
            if c == '{' {
                delta += 1;
            } else if c == '}' {
                delta -= 1;
            }
        }
        prev = c;
        i += 1;
    }
    delta
}

/// Genera líneas de esqueleto compacto `[Lstart-Lend]` para un lenguaje de llaves.
pub(super) fn skeleton_brace_lang(
    lines: &[&str],
    lang: BraceLang,
    include_docstrings: bool,
) -> Vec<String> {
    let mut imports = Vec::new();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut depth = 0i32;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        let line_no = i + 1;

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if depth == 0 && is_import_line(trimmed, lang) {
            imports.push(trimmed.to_string());
            depth = (depth + brace_delta(trimmed)).max(0);
            i += 1;
            continue;
        }

        if include_docstrings
            && depth <= 1
            && (trimmed.starts_with("///") || trimmed.starts_with("/**"))
        {
            out.push(format!("L{line_no}: {trimmed}"));
            i += 1;
            continue;
        }

        if depth <= 1 && is_decl_start(trimmed, lang) {
            let start_line = line_no;
            let mut sig = trimmed.to_string();
            let mut d = brace_delta(trimmed);
            let mut j = i;

            // Recoge firmas multilínea hasta `{` o `;`.
            while d == 0 && !sig.ends_with(';') && !sig.ends_with('}') && j + 1 < lines.len() {
                j += 1;
                let next_t = lines[j].trim();
                if next_t.is_empty() {
                    continue;
                }
                sig.push(' ');
                sig.push_str(next_t);
                d += brace_delta(next_t);
                if sig.len() > 240 {
                    break;
                }
            }

            let is_container = sig.starts_with("impl")
                || sig.contains("trait ")
                || sig.starts_with("mod ")
                || sig.starts_with("pub mod ")
                || (sig.starts_with("pub(") && sig.contains(" mod "))
                || sig.starts_with("class ")
                || sig.starts_with("export class ")
                || sig.starts_with("object ");

            if d > 0 && !is_container {
                // Omite el cuerpo de función/struct/enum y emite el rango compacto.
                let mut local_depth = d;
                let mut end_idx = j;
                while local_depth > 0 && end_idx + 1 < lines.len() {
                    end_idx += 1;
                    local_depth += brace_delta(lines[end_idx]);
                }
                let end_line = end_idx + 1;
                let body_lines = end_line.saturating_sub(start_line);
                let clean_sig = sig.trim_end_matches('{').trim_end();
                let indent = if depth == 1 { "  " } else { "" };
                out.push(format!(
                    "{indent}[L{start_line}-L{end_line}] {clean_sig} {{ /* {body_lines}L */ }}"
                ));
                i = end_idx + 1;
                continue;
            } else {
                let indent = if depth == 1 { "  " } else { "" };
                out.push(format!("{indent}[L{start_line}] {sig}"));
                depth = (depth + d).max(0);
                i = j + 1;
                continue;
            }
        }

        depth = (depth + brace_delta(trimmed)).max(0);
        i += 1;
    }

    if !imports.is_empty() {
        let mut header = vec![format!("// imports ({})", imports.len())];
        for imp in imports.iter().take(8) {
            header.push(imp.clone());
        }
        if imports.len() > 8 {
            header.push(format!("// ... (+{} imports)", imports.len() - 8));
        }
        header.extend(out);
        header
    } else {
        out
    }
}
