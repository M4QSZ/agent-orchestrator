//! Reglas de proyecto filtradas por globs (`.cockpit/rules/*.md` y `.cursor/rules/*.mdc`),
//! compartidas de forma uniforme entre todos los motores de IA.

use std::path::{Path, PathBuf};

/// Regla contextual de proyecto cargada desde disco.
#[derive(Debug, Clone)]
pub struct ScopedRule {
    /// Nombre derivado del archivo fuente (sin extensión).
    pub name: String,
    /// Patrones glob que activan la regla (por ejemplo, `**/*.rs`).
    pub globs: Vec<String>,
    /// Si es `true`, la regla se inyecta siempre sin importar los archivos mencionados.
    pub always_apply: bool,
    /// Cuerpo de instrucciones truncado a un presupuesto compacto de caracteres.
    pub body: String,
}

/// Parsea el frontmatter (`alwaysApply`, `globs`) y el cuerpo de una regla de proyecto.
fn parse_scoped_rule(path: &Path, raw: &str) -> Option<ScopedRule> {
    let mut globs = Vec::new();
    let mut always_apply = false;
    let mut body = raw.trim();
    let mut lines = raw.lines();
    if lines.next().map(str::trim) == Some("---") {
        let mut end_offset = 0usize;
        let mut found_end = false;
        let mut cursor = raw.find('\n').map(|i| i + 1).unwrap_or(raw.len());
        for line in raw[cursor..].lines() {
            let trimmed = line.trim();
            cursor += line.len() + 1;
            if trimmed == "---" {
                end_offset = cursor.min(raw.len());
                found_end = true;
                break;
            }
            if let Some(rest) = trimmed.strip_prefix("alwaysApply:") {
                always_apply = rest.trim().eq_ignore_ascii_case("true");
            } else if let Some(rest) = trimmed.strip_prefix("globs:") {
                let inner = rest.trim().trim_start_matches('[').trim_end_matches(']');
                for item in inner.split(',') {
                    let g = item.trim().trim_matches(['"', '\'']);
                    if !g.is_empty() {
                        globs.push(g.to_string());
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("- ")
                && (rest.contains('*') || rest.contains('.'))
            {
                let g = rest.trim().trim_matches(['"', '\'']);
                if !g.is_empty() {
                    globs.push(g.to_string());
                }
            }
        }
        if found_end {
            body = raw[end_offset..].trim();
        }
    }
    if body.is_empty() {
        return None;
    }
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("rule")
        .to_string();
    Some(ScopedRule {
        name,
        globs,
        always_apply,
        body: body.chars().take(1_600).collect(),
    })
}

/// Descubre reglas en `.cockpit/rules/*.md` y `.cursor/rules/*.mdc` y devuelve formateadas
/// únicamente las que coinciden con `prompt` o `active_files`.
pub fn collect_scoped_rules(working_dir: &Path, prompt: &str, active_files: &[&str]) -> String {
    let dirs = [
        working_dir.join(".cockpit").join("rules"),
        working_dir.join(".cursor").join("rules"),
    ];
    let mut rules = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("md" | "mdc" | "txt")
                )
            })
            .collect();
        files.sort();
        for f in files {
            if let Ok(raw) = std::fs::read_to_string(&f)
                && let Some(rule) = parse_scoped_rule(&f, &raw)
            {
                rules.push(rule);
            }
        }
    }
    if rules.is_empty() {
        return String::new();
    }

    let mut candidates: Vec<String> = active_files.iter().map(|s| s.to_string()).collect();
    for tok in prompt.split_whitespace() {
        let clean = tok.trim_matches(|c: char| {
            matches!(
                c,
                '`' | '"' | '\'' | '(' | ')' | ',' | ';' | ':' | '[' | ']'
            )
        });
        if clean.contains('.') && clean.len() <= 120 && !clean.starts_with("http") {
            candidates.push(clean.replace('\\', "/"));
        }
    }

    let mut matched = Vec::new();
    let mut total_chars = 0usize;
    let learned_injected_at_tail = !crate::pinned_rules::load_project_learned_rules(working_dir).is_empty();
    for rule in rules {
        if learned_injected_at_tail && rule.name.eq_ignore_ascii_case("learned") {
            continue;
        }
        let applies = rule.always_apply
            || (!rule.globs.is_empty()
                && candidates
                    .iter()
                    .any(|c| rule.globs.iter().any(|g| crate::hooks::glob_matches(g, c))));
        if !applies {
            continue;
        }
        let block = format!("### Rule: {}\n{}", rule.name, rule.body);
        if total_chars + block.len() > 3_600 {
            break;
        }
        total_chars += block.len();
        matched.push(block);
    }
    if matched.is_empty() {
        return String::new();
    }
    format!("[Reglas activas del proyecto]\n{}", matched.join("\n\n"))
}
