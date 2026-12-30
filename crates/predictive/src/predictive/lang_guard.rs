//! Aislamiento estricto de idioma ES/EN para sugerencias *ghost-text*, caché de sesión y autocorrector (`$0`, `<5 µs`).
//!
//! Usa los léxicos comprimidos completos (~53k ES / ~39k EN) en `O(1)` junto con préstamos técnicos,
//! homógrafos bilingües y pares de comandos CLI (`cargo test`, `git push`, `npm run`, `pull request`)
//! para evitar que prosa en inglés se cuele en borradores en español (y viceversa) sin bloquear archivos ni símbolos.

use super::lang_guard_tables::{
    is_bilingual_homograph, is_shared_dev_loanword_set, is_strong_en_prose, is_strong_es_prose,
};
use crate::autocomplete_usage::{clean_word_token_pub, fold_spanish};
use crate::predictive::lm::langid::is_shared_code_token;
use crate::predictive::{custom_vocab, en_lexicon, es_lexicon};

#[inline]
pub fn is_shared_dev_loanword(low: &str) -> bool {
    is_shared_dev_loanword_set(low)
}

#[inline]
fn is_code_or_entity_token(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return true;
    }
    if t.starts_with(['@', '/', '#', '`', '$', '-'])
        || t.contains("://")
        || is_shared_code_token(t)
    {
        return true;
    }
    let alpha_count = t.chars().filter(|c| c.is_alphabetic()).count();
    let upper_count = t.chars().filter(|c| c.is_uppercase()).count();
    alpha_count >= 2 && upper_count == alpha_count
}

/// Pares de comandos CLI / términos compuestos válidos dentro de una oración en español.
fn is_known_cli_pair(prev_low: &str, cur_low: &str) -> bool {
    matches!(
        (prev_low, cur_low),
        ("cargo", "test" | "check" | "build" | "run" | "clippy" | "fmt" | "doc" | "clean")
            | ("git", "status" | "diff" | "commit" | "push" | "pull" | "merge" | "branch" | "log" | "add" | "checkout" | "switch" | "rebase" | "stash" | "fetch" | "clone" | "reset")
            | ("npm" | "pnpm" | "yarn" | "bun" | "uv", "run" | "test" | "build" | "install" | "dev" | "start" | "add" | "exec")
            | ("docker", "compose" | "build" | "run" | "up" | "down" | "ps" | "logs")
            | ("gh", "pr" | "issue" | "run" | "release" | "repo" | "auth")
            | ("pull", "request" | "requests")
    )
}

/// Devuelve `true` cuando una palabra simple pertenece a prosa inglesa (no español ni préstamo técnico).
pub fn is_english_only_prose_word(word: &str) -> bool {
    if is_code_or_entity_token(word) {
        return false;
    }
    let clean = clean_word_token_pub(word);
    if clean.len() < 2 || !clean.chars().all(|c| c.is_alphabetic() || c == '\'') {
        return false;
    }
    if clean.chars().any(|c| !c.is_ascii()) {
        return false;
    }
    let low = clean.to_ascii_lowercase();
    if is_bilingual_homograph(&low)
        || is_shared_dev_loanword(&low)
        || custom_vocab::is_known_custom_word(&low)
    {
        return false;
    }
    if is_strong_en_prose(&low) {
        return true;
    }
    match (en_lexicon::word_rank(&low), es_lexicon::word_rank(&low)) {
        (Some(_), None) => return true,
        (Some(r_en), Some(r_es)) => {
            if r_en < 5_000 && r_es > r_en.saturating_mul(4) {
                return true;
            }
            return false;
        }
        (None, Some(_)) => return false,
        (None, None) => {}
    }
    (low.len() >= 5 && low.ends_with("ing"))
        || (low.len() >= 6 && (low.ends_with("tion") || low.ends_with("ness") || low.ends_with("ment")))
        || (low.len() >= 5 && low.ends_with("ght"))
}

/// Devuelve `true` cuando una palabra simple pertenece a prosa española (no inglés ni préstamo técnico).
pub fn is_spanish_only_prose_word(word: &str) -> bool {
    if is_code_or_entity_token(word) {
        return false;
    }
    let clean = clean_word_token_pub(word);
    if clean.len() < 2 || !clean.chars().all(char::is_alphabetic) {
        return false;
    }
    if clean.chars().any(|c| {
        matches!(
            c,
            'ñ' | 'Ñ' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' | 'ü' | 'Ü'
        )
    }) {
        return true;
    }
    let low = fold_spanish(clean);
    if is_bilingual_homograph(&low)
        || is_shared_dev_loanword(&low)
        || custom_vocab::is_known_custom_word(&low)
    {
        return false;
    }
    if is_strong_es_prose(&low) {
        return true;
    }
    match (es_lexicon::word_rank(&low), en_lexicon::word_rank(&low)) {
        (Some(_), None) => return true,
        (Some(r_es), Some(r_en)) => {
            if r_es < 5_000 && r_en > r_es.saturating_mul(4) {
                return true;
            }
            return false;
        }
        (None, Some(_)) => return false,
        (None, None) => {}
    }
    (low.len() >= 6 && (low.ends_with("ando") || low.ends_with("iendo") || low.ends_with("cion")))
        || (low.len() >= 7 && low.ends_with("miento"))
}

fn is_known_context_token(tok: &str, known_symbols: &[String], known_files: &[String]) -> bool {
    let low = tok.to_ascii_lowercase();
    if known_symbols.iter().any(|s| s.eq_ignore_ascii_case(tok)) {
        return true;
    }
    known_files.iter().any(|f| {
        let base = f.rsplit('/').next().unwrap_or(f);
        base.eq_ignore_ascii_case(tok)
            || base
                .split('.')
                .next()
                .is_some_and(|stem| stem.len() >= 3 && stem.eq_ignore_ascii_case(&low))
    })
}

/// Firewall final de idioma ES/EN para cualquier candidato *ghost-text*.
/// Reconstruye la primera palabra si el sufijo completa a mitad de palabra (`config` + `uration`)
/// y bloquea prosa del idioma opuesto preservando rutas, archivos, símbolos y comandos CLI.
pub fn suggestion_violates_language(
    current_line: &str,
    suffix: &str,
    prefer_spanish: bool,
    known_symbols: &[String],
    known_files: &[String],
) -> bool {
    let sfx_trimmed = suffix.trim();
    if sfx_trimmed.is_empty() {
        return false;
    }
    let mut tokens: Vec<String> = Vec::with_capacity(8);
    let mut prev_word_low = current_line
        .split_whitespace()
        .last()
        .map(|w| clean_word_token_pub(w).to_ascii_lowercase())
        .unwrap_or_default();

    let joins_mid_word = !current_line.ends_with(char::is_whitespace)
        && !suffix.starts_with(char::is_whitespace);
    let mut raw_iter = suffix.split_whitespace();
    if joins_mid_word {
        if let Some(first_chunk) = raw_iter.next() {
            let last_typed = current_line.rsplit(char::is_whitespace).next().unwrap_or("");
            if !last_typed.is_empty() && !is_code_or_entity_token(last_typed) {
                tokens.push(format!("{last_typed}{first_chunk}"));
            } else {
                tokens.push(first_chunk.to_string());
            }
            let before_last = current_line
                .get(..current_line.len().saturating_sub(last_typed.len()))
                .unwrap_or("");
            prev_word_low = before_last
                .split_whitespace()
                .last()
                .map(|w| clean_word_token_pub(w).to_ascii_lowercase())
                .unwrap_or_default();
        }
    }
    for tok in raw_iter.take(12) {
        tokens.push(tok.to_string());
    }

    let mut soft_foreign = 0usize;
    let mut native_prose = 0usize;
    for tok in &tokens {
        if is_code_or_entity_token(tok) {
            prev_word_low = clean_word_token_pub(tok).to_ascii_lowercase();
            continue;
        }
        let clean = clean_word_token_pub(tok);
        let cur_low = clean.to_ascii_lowercase();
        if clean.len() < 2
            || is_known_cli_pair(&prev_word_low, &cur_low)
            || is_known_context_token(clean, known_symbols, known_files)
        {
            prev_word_low = cur_low;
            continue;
        }
        if prefer_spanish {
            if is_strong_en_prose(&cur_low) {
                return true;
            }
            if is_spanish_only_prose_word(clean) {
                native_prose += 1;
            } else if is_english_only_prose_word(clean) {
                soft_foreign += 1;
            }
        } else {
            let has_es_diacritic = clean.chars().any(|c| {
                matches!(
                    c,
                    'ñ' | 'Ñ' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' | 'ü' | 'Ü'
                )
            });
            if has_es_diacritic || is_strong_es_prose(&fold_spanish(clean)) {
                return true;
            }
            if is_english_only_prose_word(clean) {
                native_prose += 1;
            } else if is_spanish_only_prose_word(clean) {
                soft_foreign += 1;
            }
        }
        prev_word_low = cur_low;
    }
    soft_foreign > 0 && soft_foreign >= native_prose
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_english_prose_in_spanish_but_allows_files_symbols_and_cli() {
        let syms = vec!["render_composer_card".to_string()];
        let files = vec!["crates/ui/src/app/pipeline.rs".to_string()];
        assert!(suggestion_violates_language("revisa los ", "changes in this file", true, &syms, &files));
        assert!(suggestion_violates_language("config", "uration", true, &syms, &files));
        assert!(suggestion_violates_language("no, ", "instead ", true, &syms, &files));
        assert!(suggestion_violates_language("revisa ", "working", true, &syms, &files));
        assert!(suggestion_violates_language("ver ", "files", true, &syms, &files));
        assert!(!suggestion_violates_language("revisa los ", "cambios en pipeline.rs", true, &syms, &files));
        assert!(!suggestion_violates_language("corre ", "cargo test y verifica", true, &syms, &files));
        assert!(!suggestion_violates_language("haz ", "commit y push al PR", true, &syms, &files));
        assert!(!suggestion_violates_language("actualiza el ", "pull request con estos cambios", true, &syms, &files));
        assert!(!suggestion_violates_language("arregla el bug en ", "render_composer_card", true, &syms, &files));
        assert!(!suggestion_violates_language("config", "uración", true, &syms, &files));
    }

    #[test]
    fn blocks_spanish_prose_in_english_drafts() {
        assert!(suggestion_violates_language("fix the ", "archivo principal", false, &[], &[]));
        assert!(suggestion_violates_language("please ", "revisa los cambios", false, &[], &[]));
        assert!(!suggestion_violates_language("fix the ", "changes in pipeline.rs", false, &[], &[]));
    }
}
