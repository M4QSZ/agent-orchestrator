//! Tokenizador léxico multi-lenguaje en Rust puro ($0 deps C/C++) para syntax highlighting
//! determinista en diffs y vistas de código (Rust, TS/JS/TSX, Python, Lua/Luau, Go, C/C++,
//! C#, Java/Kotlin/Swift, JSON, TOML, YAML, SQL, CSS y Bash).

use std::path::Path;

/// Categoría semántica de un token para mapear a colores adaptativos al tema activo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    Type,
    Function,
    String,
    Number,
    Comment,
    Macro,
    Operator,
}

/// Fragmento continuo de una línea de código con su categoría de resaltado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub text: String,
    pub kind: TokenKind,
}

/// Estado multilínea persistido entre líneas consecutivas de un archivo o hunk de diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HighlightState {
    #[default]
    Normal,
    BlockComment,
    TripleDouble,
    TripleSingle,
    Backtick,
    RustRawString(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SyntaxLang {
    Rust,
    TsJs,
    Python,
    Luau,
    Go,
    CFamily,
    Config,
    Sql,
    Shell,
    Plain,
}

fn lang_from_path(path: &str) -> SyntaxLang {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "rs" => SyntaxLang::Rust,
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => SyntaxLang::TsJs,
        "py" | "pyi" => SyntaxLang::Python,
        "lua" | "luau" => SyntaxLang::Luau,
        "go" => SyntaxLang::Go,
        "c" | "h" | "cc" | "cpp" | "hpp" | "cs" | "java" | "kt" | "kts" | "swift" => {
            SyntaxLang::CFamily
        }
        "json" | "toml" | "yaml" | "yml" | "css" | "scss" => SyntaxLang::Config,
        "sql" => SyntaxLang::Sql,
        "sh" | "bash" | "zsh" | "ps1" => SyntaxLang::Shell,
        _ => SyntaxLang::Plain,
    }
}

/// Resalta una línea aislada de código fuente según la extensión de `file_path`.
pub fn highlight_code_line(file_path: &str, line: &str) -> Vec<HighlightSpan> {
    let mut state = HighlightState::Normal;
    highlight_code_line_stateful(file_path, line, &mut state)
}

/// Resalta una línea manteniendo estado multilínea (`/* ... */`, `r#"..."#`, `` `...` ``, `"""..."""`).
pub fn highlight_code_line_stateful(
    file_path: &str,
    line: &str,
    state: &mut HighlightState,
) -> Vec<HighlightSpan> {
    let lang = lang_from_path(file_path);
    if lang == SyntaxLang::Plain || line.is_empty() {
        return vec![HighlightSpan {
            text: line.to_string(),
            kind: TokenKind::Plain,
        }];
    }
    let mut spans: Vec<HighlightSpan> = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut i = 0usize;

    let push = |spans: &mut Vec<HighlightSpan>, text: String, kind: TokenKind| {
        if text.is_empty() {
            return;
        }
        if let Some(last) = spans.last_mut()
            && last.kind == kind
        {
            last.text.push_str(&text);
        } else {
            spans.push(HighlightSpan { text, kind });
        }
    };

    while i < len {
        // Continuación de tokens multilínea abiertos en líneas anteriores.
        match *state {
            HighlightState::BlockComment => {
                let start = i;
                while i < len {
                    if chars[i] == '*' && i + 1 < len && chars[i + 1] == '/' {
                        i += 2;
                        *state = HighlightState::Normal;
                        break;
                    }
                    i += 1;
                }
                push(&mut spans, chars[start..i].iter().collect(), TokenKind::Comment);
                continue;
            }
            HighlightState::TripleDouble => {
                let start = i;
                while i < len {
                    if chars[i] == '\\' && i + 1 < len {
                        i += 2;
                    } else if i + 2 < len && chars[i] == '"' && chars[i + 1] == '"' && chars[i + 2] == '"' {
                        i += 3;
                        *state = HighlightState::Normal;
                        break;
                    } else {
                        i += 1;
                    }
                }
                push(&mut spans, chars[start..i].iter().collect(), TokenKind::String);
                continue;
            }
            HighlightState::TripleSingle => {
                let start = i;
                while i < len {
                    if chars[i] == '\\' && i + 1 < len {
                        i += 2;
                    } else if i + 2 < len && chars[i] == '\'' && chars[i + 1] == '\'' && chars[i + 2] == '\'' {
                        i += 3;
                        *state = HighlightState::Normal;
                        break;
                    } else {
                        i += 1;
                    }
                }
                push(&mut spans, chars[start..i].iter().collect(), TokenKind::String);
                continue;
            }
            HighlightState::Backtick => {
                let start = i;
                while i < len {
                    if chars[i] == '\\' && i + 1 < len {
                        i += 2;
                    } else if chars[i] == '`' {
                        i += 1;
                        *state = HighlightState::Normal;
                        break;
                    } else {
                        i += 1;
                    }
                }
                push(&mut spans, chars[start..i].iter().collect(), TokenKind::String);
                continue;
            }
            HighlightState::RustRawString(hashes) => {
                let start = i;
                while i < len {
                    if chars[i] == '"' && i + hashes < len && (1..=hashes).all(|k| chars[i + k] == '#') {
                        i += 1 + hashes;
                        *state = HighlightState::Normal;
                        break;
                    }
                    i += 1;
                }
                push(&mut spans, chars[start..i].iter().collect(), TokenKind::String);
                continue;
            }
            HighlightState::Normal => {}
        }

        let c = chars[i];
        // Block comment (`/* ... */`) en lenguajes tipo C/Rust/JS/Go/CSS.
        if !matches!(lang, SyntaxLang::Python | SyntaxLang::Shell | SyntaxLang::Luau)
            && c == '/'
            && i + 1 < len
            && chars[i + 1] == '*'
        {
            let start = i;
            i += 2;
            *state = HighlightState::BlockComment;
            while i < len {
                if chars[i] == '*' && i + 1 < len && chars[i + 1] == '/' {
                    i += 2;
                    *state = HighlightState::Normal;
                    break;
                }
                i += 1;
            }
            push(&mut spans, chars[start..i].iter().collect(), TokenKind::Comment);
            continue;
        }
        // Line comments (`//`, `--`, `#`).
        let is_line_comment = match lang {
            SyntaxLang::Python | SyntaxLang::Shell | SyntaxLang::Config => c == '#',
            SyntaxLang::Luau | SyntaxLang::Sql => c == '-' && i + 1 < len && chars[i + 1] == '-',
            _ => c == '/' && i + 1 < len && chars[i + 1] == '/',
        };
        if is_line_comment {
            let rest: String = chars[i..].iter().collect();
            push(&mut spans, rest, TokenKind::Comment);
            break;
        }
        // Python triple-quoted docstrings (`"""..."""` / `'''...'''`).
        if lang == SyntaxLang::Python
            && i + 2 < len
            && ((c == '"' && chars[i + 1] == '"' && chars[i + 2] == '"')
                || (c == '\'' && chars[i + 1] == '\'' && chars[i + 2] == '\''))
        {
            let start = i;
            let q = c;
            i += 3;
            *state = if q == '"' { HighlightState::TripleDouble } else { HighlightState::TripleSingle };
            while i < len {
                if chars[i] == '\\' && i + 1 < len {
                    i += 2;
                } else if i + 2 < len && chars[i] == q && chars[i + 1] == q && chars[i + 2] == q {
                    i += 3;
                    *state = HighlightState::Normal;
                    break;
                } else {
                    i += 1;
                }
            }
            push(&mut spans, chars[start..i].iter().collect(), TokenKind::String);
            continue;
        }
        // Rust raw strings (`r"..."`, `r#"..."#`, `br#"..."#`).
        if lang == SyntaxLang::Rust && (c == 'r' || (c == 'b' && i + 1 < len && chars[i + 1] == 'r')) {
            let start = i;
            let mut j = if c == 'b' { i + 2 } else { i + 1 };
            let mut hashes = 0usize;
            while j < len && chars[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < len && chars[j] == '"' {
                i = j + 1;
                *state = HighlightState::RustRawString(hashes);
                while i < len {
                    if chars[i] == '"' && i + hashes < len && (1..=hashes).all(|k| chars[i + k] == '#') {
                        i += 1 + hashes;
                        *state = HighlightState::Normal;
                        break;
                    }
                    i += 1;
                }
                push(&mut spans, chars[start..i].iter().collect(), TokenKind::String);
                continue;
            }
        }
        // Attributes / decorators (`#[...]`, `@decorator`).
        if (lang == SyntaxLang::Rust && c == '#' && i + 1 < len && (chars[i + 1] == '[' || chars[i + 1] == '!'))
            || (matches!(lang, SyntaxLang::Python | SyntaxLang::TsJs | SyntaxLang::CFamily) && c == '@')
        {
            let start = i;
            i += 1;
            while i < len && (chars[i].is_alphanumeric() || matches!(chars[i], '_' | ':' | '.' | '!')) {
                i += 1;
            }
            push(&mut spans, chars[start..i].iter().collect(), TokenKind::Macro);
            continue;
        }
        // Template literals / backtick multiline strings (`` `...` ``).
        if c == '`' && matches!(lang, SyntaxLang::TsJs | SyntaxLang::Go | SyntaxLang::Luau) {
            let start = i;
            i += 1;
            *state = HighlightState::Backtick;
            while i < len {
                if chars[i] == '\\' && i + 1 < len {
                    i += 2;
                } else if chars[i] == '`' {
                    i += 1;
                    *state = HighlightState::Normal;
                    break;
                } else {
                    i += 1;
                }
            }
            push(&mut spans, chars[start..i].iter().collect(), TokenKind::String);
            continue;
        }
        // Strings (`"`, `'`). Skip Rust lifetimes like `'a`.
        let is_quote = c == '"' || c == '`' || (c == '\'' && !is_rust_lifetime(lang, &chars, i));
        if is_quote {
            let start = i;
            let q = c;
            i += 1;
            while i < len {
                let ch = chars[i];
                i += 1;
                if ch == '\\' && i < len {
                    i += 1;
                } else if ch == q {
                    break;
                }
            }
            push(&mut spans, chars[start..i].iter().collect(), TokenKind::String);
            continue;
        }
        // Numbers (`0x...`, `42`, `3.14`).
        if c.is_ascii_digit()
            && (i == 0 || !chars[i - 1].is_alphanumeric() && chars[i - 1] != '_')
        {
            let start = i;
            i += 1;
            while i < len && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '.' | '_')) {
                i += 1;
            }
            push(&mut spans, chars[start..i].iter().collect(), TokenKind::Number);
            continue;
        }
        // Identifiers, keywords, macros (`foo!`), types (`CamelCase`), calls (`foo(`).
        if c.is_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < len && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let kind = if lang == SyntaxLang::Rust && i < len && chars[i] == '!' {
                i += 1;
                push(&mut spans, format!("{word}!"), TokenKind::Macro);
                continue;
            } else if is_keyword(lang, &word) {
                TokenKind::Keyword
            } else if is_builtin_type(lang, &word)
                || (word.chars().next().is_some_and(|ch| ch.is_ascii_uppercase())
                    && word.chars().any(|ch| ch.is_ascii_lowercase()))
            {
                TokenKind::Type
            } else if i < len && chars[i] == '(' {
                TokenKind::Function
            } else {
                TokenKind::Plain
            };
            push(&mut spans, word, kind);
            continue;
        }
        // Operators & punctuation.
        if matches!(c, '=' | '+' | '-' | '*' | '/' | '%' | '!' | '<' | '>' | '&' | '|' | '^' | ':' | '?') {
            push(&mut spans, c.to_string(), TokenKind::Operator);
        } else {
            push(&mut spans, c.to_string(), TokenKind::Plain);
        }
        i += 1;
    }
    spans
}

fn is_rust_lifetime(lang: SyntaxLang, chars: &[char], i: usize) -> bool {
    if lang != SyntaxLang::Rust {
        return false;
    }
    let is_char_lit = (i + 2 < chars.len() && chars[i + 2] == '\'')
        || (i + 3 < chars.len() && chars[i + 1] == '\\' && chars[i + 3] == '\'');
    !is_char_lit
}

fn is_keyword(lang: SyntaxLang, w: &str) -> bool {
    match lang {
        SyntaxLang::Rust => matches!(
            w,
            "fn" | "pub" | "let" | "mut" | "const" | "static" | "struct" | "enum" | "trait"
                | "impl" | "mod" | "use" | "crate" | "super" | "self" | "Self" | "if" | "else"
                | "match" | "for" | "while" | "loop" | "in" | "return" | "break" | "continue"
                | "async" | "await" | "move" | "ref" | "type" | "where" | "unsafe" | "extern"
                | "as" | "dyn" | "true" | "false"
        ),
        SyntaxLang::TsJs => matches!(
            w,
            "function" | "const" | "let" | "var" | "return" | "if" | "else" | "for" | "while"
                | "switch" | "case" | "break" | "continue" | "class" | "interface" | "type"
                | "enum" | "export" | "import" | "from" | "default" | "async" | "await" | "new"
                | "try" | "catch" | "finally" | "throw" | "extends" | "implements" | "public"
                | "private" | "protected" | "readonly" | "true" | "false" | "null" | "undefined"
        ),
        SyntaxLang::Python => matches!(
            w,
            "def" | "class" | "return" | "if" | "elif" | "else" | "for" | "while" | "in" | "is"
                | "not" | "and" | "or" | "import" | "from" | "as" | "with" | "try" | "except"
                | "finally" | "raise" | "pass" | "break" | "continue" | "async" | "await"
                | "lambda" | "yield" | "True" | "False" | "None" | "self"
        ),
        SyntaxLang::Luau => matches!(
            w,
            "local" | "function" | "end" | "if" | "then" | "elseif" | "else" | "for" | "in"
                | "do" | "while" | "repeat" | "until" | "return" | "break" | "continue" | "and"
                | "or" | "not" | "export" | "type" | "true" | "false" | "nil" | "self"
        ),
        SyntaxLang::Go => matches!(
            w,
            "package" | "import" | "func" | "type" | "struct" | "interface" | "var" | "const"
                | "if" | "else" | "for" | "range" | "switch" | "case" | "default" | "return"
                | "go" | "defer" | "chan" | "select" | "map" | "true" | "false" | "nil"
        ),
        SyntaxLang::CFamily => matches!(
            w,
            "class" | "struct" | "enum" | "interface" | "protocol" | "namespace" | "public"
                | "private" | "protected" | "internal" | "static" | "const" | "final" | "override"
                | "virtual" | "async" | "await" | "fun" | "func" | "val" | "var" | "let" | "if"
                | "else" | "for" | "while" | "switch" | "case" | "return" | "new" | "try"
                | "catch" | "throw" | "import" | "package" | "using" | "template" | "typename"
                | "true" | "false" | "null" | "nullptr" | "nil" | "void" | "auto"
        ),
        SyntaxLang::Sql => matches!(
            w.to_ascii_uppercase().as_str(),
            "SELECT" | "FROM" | "WHERE" | "INSERT" | "INTO" | "VALUES" | "UPDATE" | "SET"
                | "DELETE" | "CREATE" | "TABLE" | "INDEX" | "VIEW" | "VIRTUAL" | "JOIN" | "ON"
                | "ORDER" | "BY" | "GROUP" | "LIMIT" | "AND" | "OR" | "NOT" | "NULL" | "PRIMARY"
                | "KEY" | "IF" | "EXISTS" | "BEGIN" | "END" | "TRIGGER" | "AFTER" | "AS"
        ),
        SyntaxLang::Shell => matches!(
            w,
            "if" | "then" | "else" | "elif" | "fi" | "for" | "in" | "do" | "done" | "while"
                | "case" | "esac" | "function" | "local" | "export" | "return" | "exit" | "param"
        ),
        SyntaxLang::Config => matches!(w, "true" | "false" | "null"),
        SyntaxLang::Plain => false,
    }
}

fn is_builtin_type(lang: SyntaxLang, w: &str) -> bool {
    match lang {
        SyntaxLang::Rust => matches!(
            w,
            "bool" | "char" | "str" | "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8"
                | "i16" | "i32" | "i64" | "i128" | "isize" | "f32" | "f64" | "String" | "Vec"
                | "Option" | "Result" | "Box" | "Arc" | "Path" | "PathBuf" | "HashMap" | "HashSet"
        ),
        SyntaxLang::TsJs | SyntaxLang::Luau => matches!(
            w,
            "string" | "number" | "boolean" | "any" | "void" | "unknown" | "never" | "Promise"
                | "Record" | "Array" | "Instance" | "Vector3" | "CFrame" | "Color3" | "UDim2"
        ),
        SyntaxLang::Go | SyntaxLang::CFamily => matches!(
            w,
            "int" | "int32" | "int64" | "uint" | "float32" | "float64" | "double" | "float"
                | "bool" | "byte" | "rune" | "string" | "error" | "size_t"
        ),
        SyntaxLang::Python => matches!(w, "int" | "str" | "float" | "bool" | "list" | "dict" | "set" | "tuple"),
        _ => false,
    }
}
