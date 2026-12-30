use super::*;

pub(super) fn suffix_has_noise_or_typo(suffix: &str, phrase_count: u32) -> bool {
    for raw in suffix.split_whitespace() {
        if raw.starts_with('/')
            && raw.len() >= 2
            && !raw.contains('.')
            && raw[1..]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return true;
        }
        if phrase_count >= 3 {
            continue;
        }
        let clean = clean_word_token(raw);
        if clean.chars().count() >= 5
            && clean.chars().all(char::is_alphabetic)
            && crate::predictive::is_likely_typo(clean, phrase_count)
        {
            return true;
        }
    }
    false
}

fn extract_continuation_suffix(
    text: &str,
    span: &WordSpan<'_>,
    last_q_folded: &str,
    last_match: WordMatch,
    ends_with_space: bool,
) -> Option<String> {
    let candidate = if !ends_with_space && matches!(last_match, WordMatch::Prefix) {
        let q_chars = last_q_folded.chars().count();
        let word_rest: String = span.raw.chars().skip(q_chars).collect();
        let tail = text.get(span.end_byte..).unwrap_or("");
        let combined = format!("{word_rest}{tail}");
        if combined.trim().chars().count() < 2 {
            return None;
        }
        combined
    } else {
        let tail = text.get(span.end_byte..).unwrap_or("");
        if tail.trim().chars().count() < 3 {
            return None;
        }
        if ends_with_space {
            tail.trim_start().to_string()
        } else if tail.starts_with(char::is_whitespace)
            || tail.starts_with([',', '.', ';', ':', '?', '!'])
        {
            tail.to_string()
        } else {
            format!(" {tail}")
        }
    };
    let tail_check = text.get(span.end_byte..).unwrap_or("");
    if suffix_has_noise_or_typo(tail_check, 1) {
        return None;
    }
    Some(candidate)
}

/// Busca una continuación natural en una lista de frases `(texto, puntaje_base)` tolerando:
/// - palabras omitidas entre medias (ej. `"revisa errores"` -> `" y corre los tests"`),
/// - typos menores (distancia de edición 1 en palabras >= 4 caracteres) o prefijo por palabra,
/// - ancla en mitad de una frase (últimas 2–3 palabras del borrador coinciden en medio de una frase recordada).
pub fn suggest_similar_in_phrases(
    draft: &str,
    phrases: &[(String, i32)],
) -> Option<(i32, String)> {
    let refs: Vec<(&str, i32)> = phrases.iter().map(|(s, sc)| (s.as_str(), *sc)).collect();
    suggest_similar_in_phrase_refs(draft, &refs)
}

/// Variante zero-clone de [`suggest_similar_in_phrases`] que opera sobre `&[(&str, i32)]`.
pub fn suggest_similar_in_phrase_refs(
    draft: &str,
    phrases: &[(&str, i32)],
) -> Option<(i32, String)> {
    suggest_similar_in_candidates(
        draft,
        phrases.iter().map(|&(text, score)| (text, score, None)),
    )
}

pub(super) fn suggest_similar_in_candidates<'a>(
    draft: &str,
    phrases: impl IntoIterator<Item = (&'a str, i32, Option<u32>)>,
) -> Option<(i32, String)> {
    let trimmed_start = draft.trim_start();
    let ends_with_space = trimmed_start.ends_with(char::is_whitespace);
    let q_spans = extract_word_spans(trimmed_start);
    if q_spans.is_empty() {
        return None;
    }
    if !ends_with_space && q_spans.last().is_some_and(|s| s.end_byte != trimmed_start.len()) {
        return None;
    }
    if q_spans.len() == 1 {
        let min_len = if ends_with_space { 3 } else { 4 };
        if q_spans[0].folded.chars().count() < min_len {
            return None;
        }
    }

    let mut best: Option<(i32, String)> = None;

    'phrases: for (phrase_text, base_score, phrase_count) in phrases {
        let phrase_is_clean = std::cell::OnceCell::new();
        // Learned phrases also filter noise in the matched words. Check once after a viable match.
        let is_clean = || {
            *phrase_is_clean.get_or_init(|| {
                phrase_count.is_none_or(|count| !suffix_has_noise_or_typo(phrase_text, count))
            })
        };
        let c_spans = extract_word_spans(phrase_text);
        if c_spans.len() < 2 {
            continue;
        }

        // Estrategia A: subsecuencia ordenada de tokens con saltos (<=2 palabras) y tolerancia a typos.
        let max_start = 3usize.min(c_spans.len().saturating_sub(1));
        for start_ix in 0..=max_start {
            let first_allow_prefix =
                (q_spans.len() == 1 && !ends_with_space) || q_spans[0].folded.chars().count() >= 3;
            let Some(first_m) = match_word(
                &q_spans[0].folded,
                &c_spans[start_ix].folded,
                first_allow_prefix,
            ) else {
                continue;
            };
            // Para 1 palabra exacta sin espacio, Tier 1 ya lo cubre mejor.
            if q_spans.len() == 1 && !ends_with_space && first_m == WordMatch::Exact {
                continue;
            }
            let mut exact_cnt = usize::from(first_m == WordMatch::Exact);
            let mut prefix_cnt = usize::from(first_m == WordMatch::Prefix);
            let mut typo_cnt = usize::from(first_m == WordMatch::Typo);
            let mut skipped = 0usize;
            let mut cur_ci = start_ix;
            let mut last_match = first_m;
            let mut all_ok = true;

            for (qi, q_tok) in q_spans.iter().enumerate().skip(1) {
                let is_last = qi + 1 == q_spans.len();
                let allow_prefix =
                    (is_last && !ends_with_space) || q_tok.folded.chars().count() >= 3;
                let search_end = (cur_ci + 3).min(c_spans.len().saturating_sub(1));
                let mut found: Option<(usize, WordMatch)> = None;
                for ci in (cur_ci + 1)..=search_end {
                    if let Some(m) = match_word(&q_tok.folded, &c_spans[ci].folded, allow_prefix) {
                        found = Some((ci, m));
                        break;
                    }
                }
                if let Some((next_ci, m)) = found {
                    skipped += next_ci - cur_ci - 1;
                    cur_ci = next_ci;
                    last_match = m;
                    match m {
                        WordMatch::Exact => exact_cnt += 1,
                        WordMatch::Prefix => prefix_cnt += 1,
                        WordMatch::Typo => typo_cnt += 1,
                    }
                } else {
                    all_ok = false;
                    break;
                }
            }

            let max_typos = (q_spans.len() / 2).max(1);
            if all_ok
                && typo_cnt <= max_typos
                && let Some(suffix) = extract_continuation_suffix(
                    phrase_text,
                    &c_spans[cur_ci],
                    &q_spans[q_spans.len() - 1].folded,
                    last_match,
                    ends_with_space,
                )
            {
                if !is_clean() {
                    continue 'phrases;
                }
                let score = base_score
                    + 120
                    + (exact_cnt as i32 * 22)
                    + (prefix_cnt as i32 * 12)
                    - (typo_cnt as i32 * 18)
                    - (skipped as i32 * 10)
                    - (start_ix as i32 * 8);
                if best.as_ref().is_none_or(|(b, _)| score > *b) {
                    best = Some((score, suffix));
                }
                break;
            }
        }

        // Estrategia B: continuación por ancla de las últimas 2–3 palabras en mitad de la frase.
        if q_spans.len() >= 2 {
            for anchor_len in [3usize, 2usize] {
                if q_spans.len() < anchor_len || c_spans.len() <= anchor_len {
                    continue;
                }
                let anchor = &q_spans[q_spans.len() - anchor_len..];
                if anchor_len == 2 && anchor.iter().all(|w| is_stopword(&w.folded)) {
                    continue;
                }
                let max_window_start = c_spans.len() - anchor_len;
                for start in 0..max_window_start {
                    let mut typos = 0usize;
                    let mut last_m = WordMatch::Exact;
                    let mut matched = true;
                    for k in 0..anchor_len {
                        let is_last = k + 1 == anchor_len;
                        let allow_prefix = is_last && !ends_with_space;
                        if let Some(m) = match_word(
                            &anchor[k].folded,
                            &c_spans[start + k].folded,
                            allow_prefix,
                        ) {
                            if m == WordMatch::Typo {
                                typos += 1;
                                if typos > 1 {
                                    matched = false;
                                    break;
                                }
                            }
                            last_m = m;
                        } else {
                            matched = false;
                            break;
                        }
                    }
                    if matched {
                        let end_ci = start + anchor_len - 1;
                        if let Some(suffix) = extract_continuation_suffix(
                            phrase_text,
                            &c_spans[end_ci],
                            &anchor[anchor_len - 1].folded,
                            last_m,
                            ends_with_space,
                        ) {
                            if !is_clean() {
                                continue 'phrases;
                            }
                            let score = base_score + 90 + (anchor_len as i32 * 30)
                                - (typos as i32 * 18);
                            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                                best = Some((score, suffix));
                            }
                        }
                    }
                }
            }
        }
    }

    best
}
