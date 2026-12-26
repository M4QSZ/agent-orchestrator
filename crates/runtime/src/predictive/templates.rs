//! Minería e instanciación de plantillas parametrizadas con slots (`{FILE}`, `{CMD}`, `{SYM}`, `{ERR}`).
//! Permite generalizar hábitos repetidos como:
//!   `"arregla ota.rs y corre cargo test"` + `"arregla sidebar.rs y corre cargo test"`
//! -> `"arregla {FILE} y corre {CMD}"`

use std::collections::HashMap;

use crate::autocomplete_usage::{PhraseEntry, fold_spanish, frecency_score};
use crate::predictive::TurnPredictionIndex;

pub const MAX_TEMPLATE_ENTRIES: usize = 160;

const KNOWN_COMMANDS: &[&str] = &[
    "cargo test",
    "cargo check",
    "cargo build",
    "cargo clippy",
    "npm run build",
    "npm run test",
    "npm test",
    "pnpm test",
    "pytest",
    "git push",
    "git commit",
    "git diff",
];

const FILE_EXTS: &[&str] = &[
    ".rs", ".ts", ".tsx", ".js", ".jsx", ".py", ".go", ".lua", ".luau", ".toml", ".json",
    ".jsonc", ".yaml", ".yml", ".md", ".kt", ".swift", ".sql", ".css", ".html",
];

fn is_file_token(raw: &str) -> bool {
    let clean = raw
        .trim_start_matches('@')
        .trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '(' | ')' | '`' | '"' | '\''));
    if clean.len() < 4 || clean.contains("://") {
        return false;
    }
    let low = clean.to_ascii_lowercase();
    FILE_EXTS.iter().any(|ext| low.ends_with(ext))
}

fn is_error_code_token(raw: &str) -> bool {
    let clean = raw.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '(' | ')' | '[' | ']' | '`' | '"' | '\''));
    let b = clean.as_bytes();
    b.len() == 5 && b[0] == b'E' && b[1..].iter().all(u8::is_ascii_digit)
}

fn is_code_symbol_token(raw: &str) -> bool {
    let clean = raw.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '(' | ')' | '`' | '"' | '\''));
    if clean.len() < 6 || clean.len() > 48 {
        return false;
    }
    if clean.contains('/') || clean.contains('\\') || clean.contains('.') {
        return false;
    }
    let has_underscore = clean.contains('_');
    let has_internal_upper = clean.chars().skip(1).any(char::is_uppercase)
        && clean.chars().any(char::is_lowercase);
    (has_underscore || has_internal_upper)
        && clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Convierte un prompt limpio en una plantilla con slots si contiene >= 1 entidad reemplazable.
/// Devuelve `None` si no hay ninguna entidad o si la frase resultante es demasiado corta.
pub fn extract_template_pattern(clean_phrase: &str) -> Option<String> {
    let trimmed = clean_phrase.trim();
    if trimmed.chars().count() < 10 || trimmed.starts_with('/') {
        return None;
    }

    // 1. Reemplazar comandos compuestos conocidos con límites de palabra (`cargo test` -> `{CMD}`).
    let mut working = trimmed.to_string();
    let mut replaced_any = false;
    for &cmd in KNOWN_COMMANDS {
        let low = working.to_ascii_lowercase();
        let bytes = low.as_bytes();
        let mut search_from = 0usize;
        while let Some(rel_pos) = low[search_from..].find(cmd) {
            let pos = search_from + rel_pos;
            let end = pos + cmd.len();
            let prev_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
            let next_ok = end == bytes.len()
                || !(bytes[end].is_ascii_alphanumeric()
                    || bytes[end] == b'-'
                    || bytes[end] == b'_');
            if prev_ok && next_ok && working.is_char_boundary(pos) && working.is_char_boundary(end)
            {
                working.replace_range(pos..end, "{CMD}");
                replaced_any = true;
                break;
            }
            search_from = end;
        }
    }

    // 2. Reemplazar tokens individuales `{FILE}`, `{ERR}`, `{SYM}` preservando puntuación inicial y final.
    let mut out_tokens: Vec<String> = Vec::new();
    for tok in working.split_whitespace() {
        if tok == "{CMD}" || tok.contains("{CMD}") {
            out_tokens.push(tok.to_string());
            continue;
        }
        let leading_len: usize = tok
            .chars()
            .take_while(|c| matches!(c, '`' | '(' | '[' | '"' | '\'' | '@'))
            .map(char::len_utf8)
            .sum();
        let leading = &tok[..leading_len];
        let after_lead = &tok[leading_len..];
        let trailing: String = after_lead
            .chars()
            .rev()
            .take_while(|c| matches!(c, ',' | '.' | ';' | ':' | '?' | '!' | ')' | ']' | '`' | '"' | '\''))
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let core = &after_lead[..after_lead.len() - trailing.len()];

        if is_file_token(core) {
            out_tokens.push(format!("{leading}{{FILE}}{trailing}"));
            replaced_any = true;
        } else if is_error_code_token(core) {
            out_tokens.push(format!("{leading}{{ERR}}{trailing}"));
            replaced_any = true;
        } else if is_code_symbol_token(core) {
            out_tokens.push(format!("{leading}{{SYM}}{trailing}"));
            replaced_any = true;
        } else {
            out_tokens.push(tok.to_string());
        }
    }

    if !replaced_any {
        return None;
    }
    let pattern = out_tokens.join(" ");
    let non_slot_chars = pattern
        .replace("{FILE}", "")
        .replace("{CMD}", "")
        .replace("{SYM}", "")
        .replace("{ERR}", "")
        .trim()
        .chars()
        .count();
    (non_slot_chars >= 6).then_some(pattern)
}

/// Instancia los slots `{FILE}`, `{CMD}`, `{SYM}`, `{ERR}` usando las entidades activas
/// del `TurnPredictionIndex`. Si falta alguna entidad requerida para un slot presente en
/// la plantilla, devuelve `None` (nunca filtra `{FILE}` literal al usuario).
pub fn instantiate_template(
    pattern: &str,
    index: &TurnPredictionIndex,
    draft: &str,
) -> Option<String> {
    let mut out = pattern.to_string();
    let draft_chars = draft.chars().count();
    let mut used_entities: Vec<String> = Vec::new();

    if out.contains("{FILE}") {
        let file = index.primary_file_label()?;
        out = out.replace("{FILE}", file);
        used_entities.push(file.to_ascii_lowercase());
    }
    if out.contains("{CMD}") {
        let cmd = match index.last_cmd.as_deref() {
            Some(c) => c,
            None => {
                let is_rust = index
                    .primary_file_label()
                    .is_some_and(|f| f.ends_with(".rs") || f.ends_with(".toml"));
                if is_rust {
                    "cargo test"
                } else {
                    return None;
                }
            }
        };
        out = out.replace("{CMD}", cmd);
        used_entities.push(cmd.to_ascii_lowercase());
    }
    if out.contains("{SYM}") {
        let sym = index.primary_symbol()?;
        out = out.replace("{SYM}", sym);
        used_entities.push(sym.to_ascii_lowercase());
    }
    if out.contains("{ERR}") {
        let err = index.last_error_code.as_deref()?;
        out = out.replace("{ERR}", err);
        used_entities.push(err.to_ascii_lowercase());
    }
    if out.contains('{') && out.contains('}') {
        return None;
    }
    // Solo rechazar si el *sufijo* restante repetiría una entidad que ya escribió el usuario en `draft`.
    if !draft.is_empty() && out.chars().count() > draft_chars {
        let draft_low = draft.to_ascii_lowercase();
        let suffix_low: String = out.chars().skip(draft_chars).collect::<String>().to_ascii_lowercase();
        if used_entities
            .iter()
            .any(|ent| draft_low.contains(ent.as_str()) && suffix_low.contains(ent.as_str()))
        {
            return None;
        }
    }
    Some(out)
}

/// Busca la mejor plantilla repetida (`count >= 2` o del mismo proyecto reciente) cuyo texto
/// instanciado extienda `draft` (insensible a tildes/mayúsculas).
pub fn match_template_for_draft(
    templates: &HashMap<String, PhraseEntry>,
    draft: &str,
    index: &TurnPredictionIndex,
    active_project_dir: &str,
    now_secs: u64,
) -> Option<(i32, String)> {
    let trimmed = draft.trim_start();
    let query_chars = trimmed.chars().count();
    if query_chars < 3 || templates.is_empty() {
        return None;
    }
    let folded_query = fold_spanish(trimmed);
    let mut best: Option<(i32, String)> = None;

    for entry in templates.values() {
        if entry.count < 2 && now_secs.saturating_sub(entry.last_used_secs) > 86_400 {
            continue;
        }
        if !active_project_dir.is_empty()
            && !entry.project_dir.is_empty()
            && entry.project_dir != active_project_dir
            && entry.count < 2
        {
            continue;
        }
        let Some(instantiated) = instantiate_template(&entry.text, index, trimmed) else {
            continue;
        };
        if instantiated.chars().count() <= query_chars + 2 {
            continue;
        }
        let folded_inst = fold_spanish(&instantiated);
        if !folded_inst.starts_with(&folded_query) {
            continue;
        }
        let suffix: String = instantiated.chars().skip(query_chars).collect();
        if suffix.is_empty() {
            continue;
        }
        let same_proj = if !active_project_dir.is_empty() && entry.project_dir == active_project_dir
        {
            24
        } else {
            0
        };
        let dismiss_penalty = (entry.dismiss_count as i32).saturating_mul(55);
        let score = frecency_score(entry.count, entry.last_used_secs, now_secs)
            + same_proj
            + (if entry.count >= 2 { 35 } else { 0 })
            - dismiss_penalty;
        if score > 0 && best.as_ref().is_none_or(|(b, _)| score > *b) {
            best = Some((score, suffix));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::predictive::TurnPredictionInput;

    #[test]
    fn mines_and_instantiates_slot_templates_without_leaking_placeholders() {
        assert_eq!(
            extract_template_pattern("arregla ota.rs y corre cargo test").as_deref(),
            Some("arregla {FILE} y corre {CMD}")
        );
        assert_eq!(
            extract_template_pattern("arregla `ota.rs` y corre cargo tests").as_deref(),
            Some("arregla `{FILE}` y corre cargo tests")
        );
        assert_eq!(
            extract_template_pattern("corrige E0425 en render_composer_card").as_deref(),
            Some("corrige {ERR} en {SYM}")
        );
        assert!(extract_template_pattern("hola mundo").is_none());

        let idx = TurnPredictionIndex::build(&TurnPredictionInput {
            last_ai_markdown: "Revisé `render_composer_card`.".into(),
            modified_files: vec!["crates/ui/src/app/sidebar.rs".into()],
            terminal_tail: "cargo check failed\nerror[E0425]".into(),
            ..Default::default()
        });
        assert_eq!(
            instantiate_template("arregla {FILE} y corre {CMD}", &idx, "arregla ").as_deref(),
            Some("arregla sidebar.rs y corre cargo check")
        );
        // Mid-template continuation after `{FILE}` is already typed should still succeed!
        assert_eq!(
            instantiate_template("arregla {FILE} y corre {CMD}", &idx, "arregla sidebar.rs y ")
                .as_deref(),
            Some("arregla sidebar.rs y corre cargo check")
        );
        // Never suggest repeating `{FILE}` inside the suffix when already present in draft.
        assert!(instantiate_template("revisa {FILE} y edita {FILE}", &idx, "revisa sidebar.rs ").is_none());
    }
}
