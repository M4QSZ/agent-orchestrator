use super::vocab_data::{VOCAB_EN, vocab_en_set, vocab_es_index};
use super::*;

#[inline]
fn vocab_freq_bonus(rank: u32) -> i32 {
    if rank < 500 {
        60
    } else if rank < 3_000 {
        45
    } else if rank < 10_000 {
        25
    } else if rank < 20_000 {
        12
    } else {
        0
    }
}

/// Completa la palabra parcial final (>= 3 chars al inicio, o >= 2 chars a mitad de frase) usando:
/// 1) Vocabulario vivo de la última respuesta del asistente (términos del tema actual),
/// 2) Diccionario bilingüe comprimido (~38.5k ES / ~38.6k EN) + vocabulario dev/chat `O(1)`,
///    preservando tildes, concordancia gramatical y coherencia temporal.
pub fn complete_word_in_context(
    draft: &str,
    last_ai_text: &str,
    ui_prefer_spanish: bool,
    _is_non_dev_chat: bool,
) -> Option<String> {
    if draft.is_empty() || draft.ends_with(char::is_whitespace) {
        return None;
    }
    let trimmed = draft.trim_start();
    if trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let last_raw = draft.rsplit(char::is_whitespace).next().unwrap_or("");
    if last_raw.starts_with('/')
        || last_raw.starts_with('@')
        || last_raw.contains('/')
        || last_raw.contains('\\')
        || last_raw.contains('.')
        || last_raw.contains('_')
    {
        return None;
    }
    let clean_last = clean_word_token(last_raw);
    if clean_last.is_empty() || !last_raw.ends_with(clean_last) {
        return None;
    }
    let last_chars = clean_last.chars().count();
    if last_chars < 2
        || !clean_last.chars().any(char::is_alphabetic)
        || !clean_last.chars().all(|c| c.is_alphabetic() || c == '\'')
    {
        return None;
    }
    let folded_last = fold_spanish(clean_last);
    let prior_words: Vec<&str> = draft[..draft.len().saturating_sub(last_raw.len())]
        .split_whitespace()
        .map(|tok| {
            let trimmed_end = tok.trim_end_matches(|c: char| !c.is_alphanumeric());
            if trimmed_end.starts_with(['¿', '¡']) {
                trimmed_end
            } else {
                clean_word_token(tok)
            }
        })
        .filter(|w| !clean_word_token(w).is_empty())
        .collect();
    // 2-char word completion activates mid-sentence (with context) for instant responsiveness.
    if last_chars < 3 && prior_words.is_empty() {
        return None;
    }
    let min_suffix_chars = if last_chars == 2 { 3 } else { 2 };
    let prev1 = prior_words.last().copied().unwrap_or("");
    let prev2 = if prior_words.len() >= 2 {
        Some(prior_words[prior_words.len() - 2])
    } else {
        None
    };

    let effective_es = detect_draft_prefer_spanish(trimmed, last_ai_text, ui_prefer_spanish);

    // 1. Domain words from the active conversation (bounded 6 KB sample for <0.1ms speed).
    if !last_ai_text.is_empty() {
        let sample: &str = if last_ai_text.len() <= 6_144 {
            last_ai_text
        } else {
            let mut start = last_ai_text.len() - 6_144;
            while start < last_ai_text.len() && !last_ai_text.is_char_boundary(start) {
                start += 1;
            }
            &last_ai_text[start..]
        };
        let mut counts: HashMap<String, (u32, String)> = HashMap::new();
        for tok in sample.split_whitespace() {
            let w = clean_word_token(tok);
            let w_chars = w.chars().count();
            if w_chars < last_chars + min_suffix_chars
                || w_chars > 28
                || !w.chars().all(char::is_alphabetic)
            {
                continue;
            }
            if effective_es && is_likely_english_only_word(w) {
                continue;
            }
            if !effective_es && is_likely_spanish_only_word(w) {
                continue;
            }
            let fw = fold_spanish(w);
            if !fw.starts_with(&folded_last) || fw == folded_last || is_stopword(&fw) {
                continue;
            }
            let lower_display = w.to_lowercase();
            let entry = counts
                .entry(fw)
                .or_insert_with(|| (0, lower_display.clone()));
            entry.0 += 1;
            if lower_display.chars().any(|c| !c.is_ascii()) {
                entry.1 = lower_display;
            }
        }
        if let Some((_, word)) = counts
            .into_values()
            .filter_map(|(cnt, w)| {
                let g = if prev1.is_empty() {
                    0
                } else {
                    crate::predictive::spanish_grammar_score(prev2, prev1, &w)
                };
                if g <= -90 {
                    None
                } else {
                    let score = (cnt.min(20) as i32) * 10 + g - (w.len().min(30) as i32);
                    Some((score, w))
                }
            })
            .max_by(|a, b| a.0.cmp(&b.0))
        {
            let suffix: String = word.chars().skip(last_chars).collect();
            if suffix.chars().count() >= min_suffix_chars {
                return Some(suffix);
            }
        }
    }

    // 1b. Vocabulario personal editable del usuario (`/vocab add` / `custom_vocab.txt`).
    let custom_hits = crate::predictive::custom_vocab::prefix_matches(&folded_last, 32);
    if !custom_hits.is_empty() {
        let mut best_custom: Option<(i32, String)> = None;
        for word in custom_hits {
            let w_chars = word.chars().count();
            if w_chars < last_chars + min_suffix_chars {
                continue;
            }
            let g = if prev1.is_empty() {
                0
            } else {
                crate::predictive::spanish_grammar_score(prev2, prev1, &word)
            };
            if g <= -90 {
                continue;
            }
            let score = 200 + g * 4 - (w_chars as i32);
            if best_custom.as_ref().is_none_or(|(b_sc, _)| score > *b_sc) {
                best_custom = Some((score, word));
            }
        }
        if let Some((_, word)) = best_custom {
            let suffix: String = word.chars().skip(last_chars).collect();
            if suffix.chars().count() >= min_suffix_chars {
                return Some(suffix);
            }
        }
    }

    // 2. Compressed bilingual dictionary (~45k+ ES / ~45k+ EN) + O(1) dev/chat boost.
    if effective_es {
        let mut best: Option<(i32, &str)> = None;
        let es_idx = vocab_es_index();
        let mut eval_es = |word: &'static str, rank: u32, w_chars: usize, is_dev: bool| {
            if w_chars < last_chars + min_suffix_chars {
                return;
            }
            let g = if prev1.is_empty() {
                0
            } else {
                crate::predictive::spanish_grammar_score(prev2, prev1, word)
            };
            if g <= -90 {
                return;
            }
            if last_chars == 2 && !is_dev && ((g <= 0 && rank >= 4_000) || rank >= 10_000) {
                return;
            }
            let t = crate::predictive::sentence_tense_coherence(&prior_words, word);
            if t <= -80 {
                return;
            }
            let dev_bonus: i32 = if is_dev { 24 } else { 0 };
            let score = g * 5 + t * 3 + vocab_freq_bonus(rank) + dev_bonus - (w_chars as i32);
            if best.is_none_or(|(b_sc, _)| score > b_sc) {
                best = Some((score, word));
            }
        };
        for (word, rank, w_chars) in
            crate::predictive::es_lexicon::prefix_matches(&folded_last, 48)
        {
            let is_dev = if word.is_ascii() {
                es_idx.set.contains(word)
            } else {
                es_idx.set.contains(&fold_spanish(word))
            };
            eval_es(word, rank, w_chars, is_dev);
        }
        for (folded, word, w_chars) in &es_idx.entries {
            if folded.starts_with(&folded_last) {
                eval_es(word, 2_500, *w_chars, true);
            }
        }
        if let Some((_, word)) = best {
            let suffix: String = word.chars().skip(last_chars).collect();
            if suffix.chars().count() >= min_suffix_chars {
                return Some(suffix);
            }
        }
        return None;
    }

    let mut best: Option<(i32, &str)> = None;
    let en_dev = vocab_en_set();
    let mut eval_en = |word: &'static str, rank: u32, w_chars: usize, is_dev: bool| {
        if w_chars < last_chars + min_suffix_chars {
            return;
        }
        let g = if prev1.is_empty() {
            0
        } else {
            crate::predictive::english_grammar_score(prev2, prev1, word)
        };
        if g <= -90 {
            return;
        }
        if last_chars == 2 && !is_dev && ((g <= 0 && rank >= 4_000) || rank >= 10_000) {
            return;
        }
        let t = crate::predictive::english_sentence_tense_coherence(&prior_words, word);
        if t <= -80 {
            return;
        }
        let dev_bonus: i32 = if is_dev { 25 } else { 0 };
        let score = g * 5 + t * 3 + vocab_freq_bonus(rank) + dev_bonus - (w_chars as i32);
        if best.is_none_or(|(b_sc, _)| score > b_sc) {
            best = Some((score, word));
        }
    };
    for (word, rank, w_chars) in
        crate::predictive::en_lexicon::prefix_matches(&folded_last, 48)
    {
        eval_en(word, rank, w_chars, en_dev.contains(word));
    }
    for &word in VOCAB_EN {
        if word.starts_with(&folded_last) {
            eval_en(word, 2_500, word.chars().count(), true);
        }
    }
    if let Some((_, word)) = best {
        let suffix: String = word.chars().skip(last_chars).collect();
        if suffix.chars().count() >= min_suffix_chars {
            return Some(suffix);
        }
    }
    None
}
