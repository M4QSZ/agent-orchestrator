//! Estructurador y limpiador determinista de prompts a costo cero (`$0`, `<1 ms`).
//!
//! - Preserva verbatim bloques de código, inline `` `...` ``, URLs y strings entrecomillados.
//! - Elimina relleno conversacional ES/EN sin perder requisitos.
//! - Separa cláusulas sin duplicación en `GOAL / TASKS / FILES / CONSTRAINTS / VERIFY`.
//! - Resuelve nombres de archivo simples (`composer.rs`) a rutas exactas del proyecto cuando
//!   existe una coincidencia única, evitando búsquedas extra del agente.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

/// Resultado detallado del estructurador local `$0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalStructureOutcome {
    pub structured: String,
    pub original_est_tokens: usize,
    pub structured_est_tokens: usize,
    pub task_count: usize,
    pub file_count: usize,
    pub resolved_file_count: usize,
    pub changed: bool,
}

const KNOWN_EXTS: &[&str] = &[
    ".rs", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py", ".toml", ".json", ".jsonc",
    ".md", ".css", ".scss", ".html", ".lua", ".luau", ".go", ".kt", ".java", ".swift", ".c",
    ".cpp", ".h", ".hpp", ".cs", ".sql", ".yaml", ".yml", ".sh", ".ps1",
];

const LEADING_FILLER: &[&str] = &[
    "hola", "buenas", "buenos dias", "buenos días", "hey", "hi", "hello", "oye", "mira",
    "a ver", "por favor", "porfa", "please", "puedes", "podrias", "podrías", "me puedes",
    "me podrias", "me podrías", "me ayudas a", "quiero que", "necesito que", "te pido que",
    "otra cosa", "un par de detalles", "ahora mismo", "o sea", "bueno", "pues",
    "could you", "can you", "would you", "i want you to", "i need you to", "help me",
];

const TRAILING_FILLER: &[&str] = &[
    "por favor", "porfa", "muchas gracias", "gracias", "sabes", "entiendes", "vale",
    "please", "thank you", "thanks", "you know",
];

const INLINE_CONSTRAINT_SEPS: &[&str] = &[
    " sin romper ", " sin tocar ", " sin cambiar ", " sin modificar ", " sin dependencias",
    " y no toques ", " y no tocar ", " pero no toques ", " pero sin ", " without breaking ",
    " without touching ", " do not touch ", " don't touch ",
];

const CONSTRAINT_SIGNALS: &[&str] = &[
    "no tocar", "no toques", "no modificar", "no modifiques", "no cambies", "no cambiar",
    "no rompas", "sin romper", "sin tocar", "sin dependencias", "sin cambiar", "evitar ",
    "evita ", "respetar ", "respeta ", "mantener ", "mantén ", "don't ", "do not ",
    "avoid ", "without breaking", "must not", "never ",
];

const VERIFY_SIGNALS: &[&str] = &[
    "cargo test", "cargo check", "cargo clippy", "npm test", "npm run", "pnpm test",
    "pytest", "verificar", "verifica ", "probar ", "prueba ", "compilar", "compila ",
    "correr tests", "corre los tests", "verify", "run tests", "typecheck",
];

const SKIP_DIRS: &[&str] = &[
    ".git", "target", "node_modules", "dist", "build", ".next", ".venv", "__pycache__",
    ".idea", ".vscode", "out",
];

/// Estructurador determinista `$0` sin contexto de carpeta (idempotente).
pub fn structure_prompt_zero_cost(raw: &str) -> String {
    structure_prompt_zero_cost_in_dir(raw, None).structured
}

/// Estructurador determinista `$0` con resolución opcional de archivos reales en `working_dir`.
pub fn structure_prompt_zero_cost_in_dir(
    raw: &str,
    working_dir: Option<&Path>,
) -> LocalStructureOutcome {
    let trimmed = raw.trim();
    let orig_tok = trimmed.len().div_ceil(3);
    if trimmed.is_empty() || trimmed.starts_with("GOAL:") {
        return LocalStructureOutcome {
            structured: trimmed.to_string(),
            original_est_tokens: orig_tok,
            structured_est_tokens: orig_tok,
            task_count: 0,
            file_count: 0,
            resolved_file_count: 0,
            changed: false,
        };
    }

    let (masked, spans, standalone_fences) = mask_verbatim(trimmed);
    let raw_files = extract_file_candidates(trimmed);
    let (files, resolved_file_count) = resolve_workspace_files(&raw_files, working_dir);

    let mut goals: Vec<String> = Vec::new();
    let mut constraints: Vec<String> = Vec::new();
    let mut verifies: Vec<String> = Vec::new();

    for raw_clause in split_into_clauses(&masked) {
        let restored = restore_verbatim(&raw_clause, &spans);
        let cleaned = clean_clause(&restored);
        if cleaned.is_empty() {
            continue;
        }
        if let Some((head, tail)) = split_inline_constraint(&cleaned) {
            let h = clean_clause(&head);
            let t = clean_clause(&tail);
            if !h.is_empty() {
                push_unique(&mut goals, h);
            }
            if !t.is_empty() {
                push_unique(&mut constraints, t);
            }
            continue;
        }
        let low = cleaned.to_ascii_lowercase();
        if VERIFY_SIGNALS.iter().any(|sig| low.contains(sig)) {
            push_unique(&mut verifies, cleaned);
        } else if CONSTRAINT_SIGNALS.iter().any(|sig| low.contains(sig)) {
            push_unique(&mut constraints, cleaned);
        } else {
            push_unique(&mut goals, cleaned);
        }
    }

    if goals.is_empty() {
        if !verifies.is_empty() {
            goals.push(verifies.remove(0));
        } else if !constraints.is_empty() {
            goals.push(constraints.remove(0));
        } else {
            goals.push(clean_clause(trimmed));
        }
    }

    let task_count = goals.len();
    let mut out = format!("GOAL: {}", goals[0]);
    if goals.len() > 1 {
        out.push_str("\nTASKS:");
        for task in &goals[1..] {
            out.push_str(&format!("\n- {task}"));
        }
    }
    if !files.is_empty() {
        out.push_str(&format!("\nFILES: {}", files.join(", ")));
    }
    if constraints.len() == 1 {
        out.push_str(&format!("\nCONSTRAINTS: {}", constraints[0]));
    } else if constraints.len() > 1 {
        out.push_str("\nCONSTRAINTS:");
        for c in &constraints {
            out.push_str(&format!("\n- {c}"));
        }
    }
    if !verifies.is_empty() {
        out.push_str(&format!("\nVERIFY: {}", verifies.join("; ")));
    }
    for fence in standalone_fences {
        out.push_str("\n\n");
        out.push_str(&fence);
    }

    let structured_tok = out.len().div_ceil(3);
    let changed = out != trimmed;
    LocalStructureOutcome {
        structured: out,
        original_est_tokens: orig_tok,
        structured_est_tokens: structured_tok,
        task_count,
        file_count: files.len(),
        resolved_file_count,
        changed,
    }
}

fn push_unique(list: &mut Vec<String>, item: String) {
    let key = item.to_ascii_lowercase();
    if !list.iter().any(|existing| existing.to_ascii_lowercase() == key) {
        list.push(item);
    }
}

/// Sustituye bloques de código, inline code, URLs y literales cortos por marcadores `<<V{n}>>`.
fn mask_verbatim(input: &str) -> (String, Vec<String>, Vec<String>) {
    let mut spans = Vec::new();
    let mut standalone_fences = Vec::new();
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if input[i..].starts_with("```") {
            let start = i;
            i += 3;
            if let Some(rel_end) = input[i..].find("```") {
                i += rel_end + 3;
                let block = input[start..i].trim().to_string();
                standalone_fences.push(block);
                out.push('\n');
                continue;
            }
            standalone_fences.push(input[start..].trim().to_string());
            break;
        }
        if bytes[i] == b'`' {
            if let Some(rel_end) = input[i + 1..].find('`') {
                let end = i + 1 + rel_end + 1;
                let idx = spans.len();
                spans.push(input[i..end].to_string());
                out.push_str(&format!("<<V{idx}>>"));
                i = end;
                continue;
            }
        }
        if input[i..].starts_with("http://") || input[i..].starts_with("https://") {
            let end = input[i..]
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"'))
                .map(|off| i + off)
                .unwrap_or(input.len());
            let idx = spans.len();
            spans.push(input[i..end].to_string());
            out.push_str(&format!("<<V{idx}>>"));
            i = end;
            continue;
        }
        if bytes[i] == b'"' {
            if let Some(rel_end) = input[i + 1..].find('"')
                && (1..=120).contains(&rel_end)
            {
                let end = i + 1 + rel_end + 1;
                let idx = spans.len();
                spans.push(input[i..end].to_string());
                out.push_str(&format!("<<V{idx}>>"));
                i = end;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, spans, standalone_fences)
}

fn restore_verbatim(text: &str, spans: &[String]) -> String {
    let mut out = text.to_string();
    for (idx, span) in spans.iter().enumerate() {
        let token = format!("<<V{idx}>>");
        if out.contains(&token) {
            out = out.replace(&token, span);
        }
    }
    out
}

fn split_into_clauses(masked: &str) -> Vec<String> {
    let mut clauses = Vec::new();
    for raw_line in masked.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let line = strip_list_marker(line);
        // Divide en límites de oración (`.`/`!`/`?` seguidos de espacio, o `;`) sin romper `.rs` ni versiones.
        let mut cur = String::new();
        let chars: Vec<char> = line.chars().collect();
        let mut idx = 0usize;
        while idx < chars.len() {
            let ch = chars[idx];
            if ch == ';'
                || ((ch == '.' || ch == '!' || ch == '?')
                    && idx + 1 < chars.len()
                    && chars[idx + 1].is_whitespace())
            {
                if ch == '?' {
                    cur.push(ch);
                }
                split_connector_clauses(&cur, &mut clauses);
                cur.clear();
                idx += 1;
                continue;
            }
            cur.push(ch);
            idx += 1;
        }
        if !cur.trim().is_empty() {
            split_connector_clauses(&cur, &mut clauses);
        }
    }
    clauses
}

fn split_connector_clauses(segment: &str, out: &mut Vec<String>) {
    const CONNECTORS: &[&str] = &[
        ", y también ",
        ", y tambien ",
        ", también ",
        ", tambien ",
        ", además ",
        ", ademas ",
        " también ",
        " tambien ",
        " además ",
        " ademas ",
        ", also ",
        ", additionally ",
    ];
    let mut remaining = segment.trim().to_string();
    loop {
        let low = remaining.to_lowercase();
        let mut earliest: Option<(usize, usize)> = None;
        for &conn in CONNECTORS {
            if let Some(pos) = low.find(conn)
                && pos >= 12
                && remaining.is_char_boundary(pos)
                && remaining.is_char_boundary(pos + conn.len())
            {
                if earliest.is_none_or(|(best, _)| pos < best) {
                    earliest = Some((pos, conn.len()));
                }
            }
        }
        let Some((pos, len)) = earliest else {
            if !remaining.trim().is_empty() {
                out.push(remaining.trim().to_string());
            }
            break;
        };
        let left = remaining[..pos].trim().to_string();
        if !left.is_empty() {
            out.push(left);
        }
        remaining = remaining[pos + len..].trim().to_string();
    }
}

fn strip_list_marker(s: &str) -> &str {
    let t = s.trim_start();
    for p in ["- ", "* ", "• ", "+ "] {
        if let Some(rest) = t.strip_prefix(p) {
            return rest.trim_start();
        }
    }
    let digits = t.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 {
        let after = &t[digits..];
        if let Some(rest) = after.strip_prefix(". ").or_else(|| after.strip_prefix(") ")) {
            return rest.trim_start();
        }
    }
    t
}

fn clean_clause(raw: &str) -> String {
    let mut s = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" ,", ",")
        .replace(" .", ".");
    s = s.trim_matches(|c: char| matches!(c, ',' | ';' | '-' | ' ')).to_string();

    loop {
        let low = s.to_lowercase();
        let mut stripped = false;
        for &prefix in LEADING_FILLER {
            if let Some(rest_low) = low.strip_prefix(prefix) {
                let next_ok = rest_low.is_empty()
                    || rest_low.starts_with(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | '.' | '!'));
                if next_ok && s.is_char_boundary(prefix.len()) {
                    let tail = s[prefix.len()..]
                        .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | '.' | '!' | '-'));
                    if !tail.is_empty() {
                        s = tail.to_string();
                        stripped = true;
                        break;
                    }
                }
            }
        }
        if !stripped {
            break;
        }
    }

    loop {
        let trimmed_end = s.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?'));
        let low = trimmed_end.to_lowercase();
        let mut stripped = false;
        for &suffix in TRAILING_FILLER {
            if let Some(head_low) = low.strip_suffix(suffix) {
                let prev_ok = head_low.is_empty()
                    || head_low.ends_with(|c: char| c.is_whitespace() || matches!(c, ',' | ';'));
                let cut = trimmed_end.len().saturating_sub(suffix.len());
                if prev_ok && cut > 0 && trimmed_end.is_char_boundary(cut) {
                    let head = trimmed_end[..cut]
                        .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';'));
                    if !head.is_empty() {
                        s = head.to_string();
                        stripped = true;
                        break;
                    }
                }
            }
        }
        if !stripped {
            break;
        }
    }

    s.trim_end_matches(|c: char| matches!(c, '.' | ',' | ';')).trim().to_string()
}

fn split_inline_constraint(clause: &str) -> Option<(String, String)> {
    let low = clause.to_lowercase();
    for &sep in INLINE_CONSTRAINT_SEPS {
        if let Some(pos) = low.find(sep)
            && pos >= 10
            && clause.is_char_boundary(pos)
        {
            let head = clause[..pos].trim().to_string();
            let raw_tail = clause[pos..].trim();
            let tail = raw_tail
                .strip_prefix("y ")
                .or_else(|| raw_tail.strip_prefix("pero "))
                .unwrap_or(raw_tail)
                .trim()
                .to_string();
            if !head.is_empty() && !tail.is_empty() {
                return Some((head, tail));
            }
        }
    }
    None
}

fn extract_file_candidates(text: &str) -> Vec<String> {
    let mut files = Vec::new();
    for token in text.split_whitespace() {
        let clean = token.trim_matches(|c: char| {
            matches!(
                c,
                '`' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | ':' | '!' | '?'
            )
        });
        let clean = clean.trim_end_matches('.');
        if clean.len() < 4 || clean.starts_with("http://") || clean.starts_with("https://") {
            continue;
        }
        let low = clean.to_ascii_lowercase();
        let has_known_ext = KNOWN_EXTS
            .iter()
            .any(|ext| low.ends_with(ext) && clean.len() > ext.len() + 1);
        let looks_like_rel_path = (clean.contains('/') || clean.contains('\\'))
            && !clean.starts_with('/')
            && clean.chars().any(|c| c.is_ascii_alphabetic())
            && !clean.contains("://")
            && (has_known_ext || clean.split(['/', '\\']).count() >= 2);
        if (has_known_ext || looks_like_rel_path) && !files.iter().any(|f| f == clean) {
            files.push(clean.replace('\\', "/"));
        }
    }
    files
}

fn resolve_workspace_files(candidates: &[String], working_dir: Option<&Path>) -> (Vec<String>, usize) {
    let Some(root) = working_dir.filter(|p| p.is_dir()) else {
        return (candidates.to_vec(), 0);
    };
    let needs_lookup = candidates
        .iter()
        .any(|c| !c.contains('/') && !root.join(c).exists());
    if !needs_lookup {
        return (candidates.to_vec(), 0);
    }

    let index = build_bounded_filename_index(root, 2_500);
    let mut resolved = Vec::with_capacity(candidates.len());
    let mut resolved_count = 0usize;
    for cand in candidates {
        if !cand.contains('/')
            && !root.join(cand).exists()
            && let Some(matches) = index.get(&cand.to_ascii_lowercase())
            && matches.len() == 1
        {
            let full = matches[0].clone();
            if !resolved.iter().any(|f| f == &full) {
                resolved.push(full);
            }
            resolved_count += 1;
            continue;
        }
        if !resolved.iter().any(|f| f == cand) {
            resolved.push(cand.clone());
        }
    }
    (resolved, resolved_count)
}

fn build_bounded_filename_index(root: &Path, max_files: usize) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let mut queue = VecDeque::new();
    queue.push_back(root.to_path_buf());
    let mut seen = 0usize;

    while let Some(dir) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if seen >= max_files {
                return map;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str())
                    && !SKIP_DIRS.contains(&name)
                    && !name.starts_with('.')
                {
                    queue.push_back(path);
                }
            } else if ft.is_file() {
                seen += 1;
                if let Some(fname) = path.file_name().and_then(|n| n.to_str())
                    && let Ok(rel) = path.strip_prefix(root)
                {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    map.entry(fname.to_ascii_lowercase())
                        .or_default()
                        .push(rel_str);
                }
            }
        }
    }
    map
}
