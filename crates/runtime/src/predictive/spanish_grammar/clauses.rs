use super::*;

const DANGLING_END_WORDS: &[&str] = &[
    // Español: preposiciones, artículos, conjunciones, negación y demostrativos colgando.
    "de", "del", "en", "el", "la", "los", "las", "un", "una", "unos", "unas", "a", "al", "con",
    "por", "para", "sin", "y", "o", "e", "u", "que", "pero", "si", "no", "ni", "su", "sus", "mi",
    "tu", "este", "esta", "estos", "estas", "ese", "esa", "esos", "esas", "como", "entre", "sobre",
    "desde", "hasta", "hacia", "cual", "quien", "donde", "cuando",
    // Inglés: articles, prepositions, conjunctions, dangling modals/auxiliaries & determiners.
    "the", "an", "of", "to", "in", "and", "for", "with", "on", "at", "from", "by", "or", "as",
    "if", "but", "not", "into", "about", "these", "those", "their", "our", "your", "its", "my",
    "could", "would", "should", "can", "will", "which", "who", "where", "when", "what", "is",
    "are", "was", "were",
];

#[inline]
pub fn is_dangling_ghost_word(raw: &str) -> bool {
    let cleaned = raw.trim_matches(|c: char| !c.is_alphanumeric());
    if cleaned.is_empty() {
        return false;
    }
    let folded = fold_spanish(cleaned);
    DANGLING_END_WORDS.contains(&folded.as_str())
}

/// Recorta preposiciones, artículos o conjunciones colgando al final de cualquier sufijo *ghost-text*
/// multi-palabra (sin importar su longitud), preservando siempre al menos 1 palabra útil.
pub fn trim_dangling_ghost_end(suffix: &str) -> String {
    let mut out = suffix.trim_end().to_string();
    for _ in 0..3 {
        let Some(last_sp) = out.rfind(char::is_whitespace) else {
            break;
        };
        if out[..last_sp].trim().is_empty() {
            break;
        }
        let sp_len = out[last_sp..]
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(1);
        let tail = &out[last_sp + sp_len..];
        if is_dangling_ghost_word(tail) {
            out.truncate(last_sp);
            out = out.trim_end().to_string();
        } else {
            break;
        }
    }
    out
}

/// Recorta un sufijo *ghost-text* excesivamente largo a un límite natural de cláusula (Smart Compose)
/// para evitar sugerencias de párrafo completo que distraen al usuario.
pub fn truncate_ghost_to_clause(suffix: &str, max_chars: usize) -> String {
    let total_chars = suffix.chars().count();
    if total_chars <= max_chars || max_chars < 16 {
        return suffix.to_string();
    }
    // 1. Buscar puntuación de cierre de cláusula dentro de [18..=max_chars].
    let mut best_punct_byte: Option<usize> = None;
    let mut last_space_byte: Option<usize> = None;
    for (ci, (bi, ch)) in suffix.char_indices().enumerate() {
        if ci > max_chars {
            break;
        }
        if ci >= 18 && matches!(ch, ',' | '.' | ';' | '?' | '!') {
            // No cortar dentro de un nombre de archivo (`foo.rs`)
            let next_is_ws = suffix[bi + ch.len_utf8()..]
                .chars()
                .next()
                .is_none_or(char::is_whitespace);
            if next_is_ws {
                best_punct_byte = Some(bi + ch.len_utf8());
            }
        }
        if ch.is_whitespace() && ci >= 14 {
            last_space_byte = Some(bi);
        }
    }
    let cut_byte = best_punct_byte.or(last_space_byte).unwrap_or(suffix.len());
    let out = suffix[..cut_byte].trim_end();
    trim_dangling_ghost_end(out)
}

/// Extrae sub-cláusulas cortas reutilizables (`12..=72 chars`, `2..=10 palabras`) de un prompt largo
/// para que las frases largas de un solo uso no desperdicien capacidad ni oculten hábitos cortos.
pub fn extract_reusable_clauses(clean_phrase: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in clean_phrase.split(|c: char| matches!(c, ',' | ';' | '?' | '!' | '\n')) {
        let trimmed = part.trim().trim_matches('.');
        let chars = trimmed.chars().count();
        let words = trimmed.split_whitespace().count();
        if (12..=72).contains(&chars) && (2..=10).contains(&words) {
            out.push(trimmed.to_string());
        }
    }
    out.truncate(3);
    out
}
