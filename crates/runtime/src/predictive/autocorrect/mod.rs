//! Motor local de autocorrección y sugerencias estilo Gboard (`$0`, `<0.15 ms`).
//!
//! Combina:
//! - Tabla de transposiciones y typos frecuentes ES/EN (`qeu -> que`, `buts -> bugs`, `hazta -> hasta`).
//! - Búsqueda por distancia Damerau-Levenshtein <= 1 ponderada por proximidad QWERTY.
//! - Protección estricta contra código, rutas, menciones `@`, comandos `/`, URLs,
//!   identificadores `camelCase` / `ALLCAPS`, comillas invertidas y palabras rechazadas.

mod lexicon;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use crate::autocomplete_usage::fold_spanish;
use crate::predictive::spanish_grammar::is_likely_typo;

/// Resultado de una autocorrección lista para aplicarse al confirmar una palabra con espacio o puntuación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocorrectMatch {
    pub start_byte: usize,
    pub end_byte: usize,
    pub original: String,
    pub replacement: String,
    pub confidence: u8,
}

/// Chip de sugerencia estilo Gboard (corrección de palabra actual o continuación contextual).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionChip {
    pub label: String,
    pub replacement: String,
    pub replace_start: usize,
    pub replace_end: usize,
    pub is_correction: bool,
    pub append_space: bool,
}

/// Posición aproximada en teclado QWERTY (ES/US) para ponderar sustituciones adyacentes.
fn qwerty_pos(c: char) -> Option<(f32, f32)> {
    let row0 = "qwertyuiop";
    let row1 = "asdfghjklñ";
    let row2 = "zxcvbnm";
    let lc = c.to_ascii_lowercase();
    if let Some(col) = row0.chars().position(|x| x == lc) {
        return Some((0.0, col as f32));
    }
    if let Some(col) = row1.chars().position(|x| x == lc) {
        return Some((1.0, col as f32 + 0.3));
    }
    if let Some(col) = row2.chars().position(|x| x == lc) {
        return Some((2.0, col as f32 + 0.8));
    }
    None
}

fn qwerty_dist(a: char, b: char) -> f32 {
    if a == b {
        return 0.0;
    }
    match (qwerty_pos(a), qwerty_pos(b)) {
        (Some((r1, c1)), Some((r2, c2))) => ((r1 - r2).powi(2) + (c1 - c2).powi(2)).sqrt(),
        _ => 3.5,
    }
}

/// Distancia Damerau-Levenshtein <= 1 con coste continuo ponderado por QWERTY (`None` si distancia > 1).
fn weighted_edit_cost(a: &str, b: &str) -> Option<f32> {
    if a == b {
        return Some(0.0);
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let (la, lb) = (ac.len(), bc.len());
    if la.abs_diff(lb) > 1 {
        return None;
    }
    if la == lb {
        let mut i = 0;
        let mut cost: Option<f32> = None;
        while i < la {
            if ac[i] != bc[i] {
                if cost.is_some() {
                    return None;
                }
                if i + 1 < la && ac[i] == bc[i + 1] && ac[i + 1] == bc[i] {
                    // Transposición adyacente (`qeu` -> `que`, `teh` -> `the`): typo muy claro.
                    cost = Some(0.55);
                    i += 2;
                    continue;
                }
                let kd = qwerty_dist(ac[i], bc[i]);
                // Sustitución en tecla adyacente (`buts` -> `bugs`, `sifue` -> `sigue`) cuesta mucho menos.
                cost = Some(if kd <= 1.45 { 0.72 } else if kd <= 2.2 { 1.15 } else { 1.55 });
            }
            i += 1;
        }
        cost
    } else {
        let (short, long) = if la < lb { (&ac, &bc) } else { (&bc, &ac) };
        let (mut si, mut li) = (0usize, 0usize);
        let mut skipped_idx: Option<usize> = None;
        while si < short.len() && li < long.len() {
            if short[si] == long[li] {
                si += 1;
                li += 1;
            } else if skipped_idx.is_none() {
                skipped_idx = Some(li);
                li += 1;
            } else {
                return None;
            }
        }
        let idx = skipped_idx.unwrap_or(long.len().saturating_sub(1));
        // Letra duplicada accidental (`errror` -> `error`) o letra faltante interior (`necesto` -> `necesito`).
        let is_double = (idx > 0 && long[idx] == long[idx - 1])
            || (idx + 1 < long.len() && long[idx] == long[idx + 1]);
        Some(if is_double { 0.60 } else { 0.95 })
    }
}

/// Evita tocar código, rutas, menciones, comandos, siglas, `camelCase` o texto dentro de backticks.
pub fn should_skip_token(token: &str, text_before_token: &str) -> bool {
    let char_len = token.chars().count();
    if char_len < 2 || char_len > 36 {
        return true;
    }
    if token.starts_with('@') || token.starts_with('/') || token.starts_with('#') {
        return true;
    }
    if !token.chars().all(char::is_alphabetic) {
        return true;
    }
    // Dentro de inline code (`...`) o bloque ```...```
    let backticks = text_before_token.bytes().filter(|&b| b == b'`').count();
    if backticks % 2 == 1 {
        return true;
    }
    // Evitar URLs o rutas pegadas (`foo/bar`, `a.b`, `a_b`, `a:b`)
    if let Some(prev) = text_before_token.chars().last()
        && matches!(prev, '/' | '\\' | '_' | '.' | ':' | '@' | '#' | '-' | '$')
    {
        return true;
    }
    // Evitar ALLCAPS (`API`, `GPU`, `UI`) y camelCase (`useState`, `myVar`)
    let upper_count = token.chars().filter(|c| c.is_uppercase()).count();
    if upper_count >= 2 {
        return true;
    }
    if upper_count == 1 && !token.chars().next().is_some_and(char::is_uppercase) {
        return true;
    }
    false
}

fn preserve_case(original: &str, replacement: &str) -> String {
    let mut orig_chars = original.chars();
    let first_upper = orig_chars.next().is_some_and(char::is_uppercase);
    let rest_lower = orig_chars.all(|c| !c.is_uppercase());
    if first_upper && rest_lower {
        let mut r = replacement.chars();
        if let Some(first) = r.next() {
            return format!("{}{}", first.to_uppercase(), r.as_str());
        }
    }
    replacement.to_string()
}

fn is_valid_known_word(folded: &str, extra_vocab: &[&str]) -> bool {
    if lexicon::folded_known_set().contains(folded)
        || crate::predictive::custom_vocab::is_known_custom_word(folded)
        || crate::predictive::es_lexicon::is_known_spanish_word(folded)
        || crate::predictive::en_lexicon::is_known_english_word(folded)
    {
        return true;
    }
    if extra_vocab.iter().any(|w| fold_spanish(w) == folded) {
        return true;
    }
    false
}

fn exact_typo_lookup(folded: &str, prefer_spanish: bool) -> Option<&'static str> {
    let (first, second) = if prefer_spanish {
        (lexicon::EXACT_TYPOS_ES, lexicon::EXACT_TYPOS_EN)
    } else {
        (lexicon::EXACT_TYPOS_EN, lexicon::EXACT_TYPOS_ES)
    };
    for table in [first, second] {
        if let Some(&(_, fix)) = table.iter().find(|&&(k, _)| k == folded)
            && fold_spanish(fix) != folded
        {
            return Some(fix);
        }
    }
    None
}

fn is_inflection_pair(a: &str, b: &str) -> bool {
    let same_stem_plural = (a.len() == b.len() + 1
        && a.starts_with(b)
        && matches!(a.as_bytes().last(), Some(b's' | b'd')))
        || (b.len() == a.len() + 1
            && b.starts_with(a)
            && matches!(b.as_bytes().last(), Some(b's' | b'd')));
    let same_stem_gender = a.len() == b.len()
        && a.len() >= 3
        && a[..a.len() - 1] == b[..b.len() - 1]
        && matches!(
            (a.as_bytes().last(), b.as_bytes().last()),
            (Some(b'a'), Some(b'o'))
                | (Some(b'o'), Some(b'a'))
                | (Some(b'a'), Some(b'e'))
                | (Some(b'e'), Some(b'a'))
                | (Some(b's'), Some(b'd'))
                | (Some(b'd'), Some(b's'))
        );
    same_stem_plural || same_stem_gender
}

/// Rankea correcciones candidatas `(palabra, coste)` para una palabra potencialmente mal escrita.
fn rank_corrections(
    token: &str,
    prefer_spanish: bool,
    extra_vocab: &[&str],
    ignored: &HashSet<String>,
) -> Vec<(String, f32)> {
    let folded = fold_spanish(token);
    if ignored.contains(&folded) {
        return Vec::new();
    }
    let exact_override = exact_typo_lookup(&folded, prefer_spanish);
    if exact_override.is_none() && is_valid_known_word(&folded, extra_vocab) {
        return Vec::new();
    }
    let mut ranked: Vec<(String, f32)> = Vec::new();
    if let Some(exact) = exact_override {
        ranked.push((exact.to_string(), 0.25));
    }
    let char_len = folded.chars().count();
    // Para palabras de 3 letras solo aceptamos tabla exacta o transposición adyacente en diccionario.
    let (primary, secondary) = if prefer_spanish {
        (lexicon::COMMON_ES, lexicon::COMMON_EN)
    } else {
        (lexicon::COMMON_EN, lexicon::COMMON_ES)
    };
    let consider = |ranked: &mut Vec<(String, f32)>, cand: &str, lang_bias: f32| {
        let cf = fold_spanish(cand);
        if cf == folded || is_inflection_pair(&folded, &cf) {
            return;
        }
        if char_len <= 3 && (cf.chars().count() != char_len) {
            return;
        }
        if let Some(mut cost) = weighted_edit_cost(&folded, &cf) {
            if char_len <= 3 && cost > 0.60 {
                return;
            }
            cost += lang_bias;
            if let Some(existing) = ranked.iter_mut().find(|(w, _)| fold_spanish(w) == cf) {
                if cost < existing.1 {
                    *existing = (cand.to_string(), cost);
                }
            } else {
                ranked.push((cand.to_string(), cost));
            }
        }
    };
    for &w in primary {
        consider(&mut ranked, w, 0.0);
    }
    // Si el diccionario compacto no produjo un acierto claro, consultar el top-12k comprimido (ES o EN).
    let best_so_far = ranked
        .iter()
        .map(|(_, c)| *c)
        .fold(f32::INFINITY, f32::min);
    if char_len >= 4 && best_so_far > 0.70 {
        let top_words = if prefer_spanish {
            crate::predictive::es_lexicon::top_words_for_autocorrect()
        } else {
            crate::predictive::en_lexicon::top_words_for_autocorrect()
        };
        for (idx, w) in top_words.iter().enumerate() {
            if w.len().abs_diff(folded.len()) > 3 {
                continue;
            }
            // Ligero sesgo por frecuencia para preferir palabras cotidianas frente a términos raros.
            let freq_bias = 0.03 + (idx as f32 / 120_000.0);
            consider(&mut ranked, w.as_str(), freq_bias);
        }
    }
    for &w in secondary {
        consider(&mut ranked, w, 0.12);
    }
    for &w in extra_vocab {
        if w.chars().count() >= 4 && w.chars().all(char::is_alphabetic) && !is_likely_typo(w, 1) {
            consider(&mut ranked, w, 0.05);
        }
    }
    for w in crate::predictive::custom_vocab::all_words_for_autocorrect() {
        if w.chars().count() >= 3 && w.chars().all(char::is_alphabetic) {
            consider(&mut ranked, &w, 0.02);
        }
    }
    ranked.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.len().cmp(&b.0.len())));
    ranked
}

/// Sugerencias de corrección para la palabra en curso (mientras el usuario escribe, antes del espacio).
pub fn suggest_word_corrections(
    text: &str,
    cursor: usize,
    prefer_spanish: bool,
    extra_vocab: &[&str],
    ignored: &HashSet<String>,
    limit: usize,
) -> Vec<SuggestionChip> {
    if limit == 0 || cursor == 0 || cursor > text.len() || !text.is_char_boundary(cursor) {
        return Vec::new();
    }
    let before = &text[..cursor];
    if before.chars().last().is_none_or(|c| !c.is_alphabetic()) {
        return Vec::new();
    }
    let word_start = before
        .char_indices()
        .rev()
        .take_while(|&(_, c)| c.is_alphabetic())
        .last()
        .map_or(cursor, |(idx, _)| idx);
    let token = &before[word_start..cursor];
    if should_skip_token(token, &before[..word_start]) {
        return Vec::new();
    }
    let ranked = rank_corrections(token, prefer_spanish, extra_vocab, ignored);
    ranked
        .into_iter()
        .filter(|(_, cost)| *cost <= 1.25)
        .take(limit)
        .map(|(cand, _)| {
            let fixed = preserve_case(token, &cand);
            SuggestionChip {
                label: fixed.clone(),
                replacement: fixed,
                replace_start: word_start,
                replace_end: cursor,
                is_correction: true,
                append_space: true,
            }
        })
        .collect()
}

/// Evalúa si la palabra recién cerrada por un delimitador (`' '`, `,`, `.`, `?`, `!`, `;`, `:`)
/// debe autocorregirse automáticamente estilo Gboard.
pub fn autocorrect_committed_word(
    text: &str,
    cursor: usize,
    prefer_spanish: bool,
    extra_vocab: &[&str],
    ignored: &HashSet<String>,
) -> Option<AutocorrectMatch> {
    if cursor == 0 || cursor > text.len() || !text.is_char_boundary(cursor) {
        return None;
    }
    let before_cursor = &text[..cursor];
    let trigger = before_cursor.chars().last()?;
    if !matches!(trigger, ' ' | ',' | '.' | '?' | '!' | ';' | ':') {
        return None;
    }
    let word_end = cursor - trigger.len_utf8();
    let before_trigger = &text[..word_end];
    let word_start = before_trigger
        .char_indices()
        .rev()
        .take_while(|&(_, c)| c.is_alphabetic())
        .last()
        .map_or(word_end, |(idx, _)| idx);
    let token = &before_trigger[word_start..word_end];
    if should_skip_token(token, &before_trigger[..word_start]) {
        return None;
    }
    let ranked = rank_corrections(token, prefer_spanish, extra_vocab, ignored);
    let (best, best_cost) = ranked.first()?;
    // Solo autocorregir en automático si la confianza es alta (tabla exacta, transposición o tecla adyacente).
    let max_auto_cost = if token.chars().count() <= 3 { 0.60 } else { 1.00 };
    if *best_cost > max_auto_cost {
        return None;
    }
    // Si hay un segundo candidato casi empatado en palabras cortas (<5), no adivinar automáticamente.
    if let Some((_, second_cost)) = ranked.get(1)
        && token.chars().count() < 5
        && *best_cost > 0.35
        && (*second_cost - *best_cost) < 0.15
    {
        return None;
    }
    let replacement = preserve_case(token, best);
    if replacement == token {
        return None;
    }
    let confidence = ((1.0 - (*best_cost / 1.5).clamp(0.0, 0.9)) * 100.0).round() as u8;
    Some(AutocorrectMatch {
        start_byte: word_start,
        end_byte: word_end,
        original: token.to_string(),
        replacement,
        confidence,
    })
}
