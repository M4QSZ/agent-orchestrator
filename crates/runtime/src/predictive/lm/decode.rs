//! Decodificador beam (1..4 palabras) y completado de palabra parcial con score calibrado `f(log p)`.

use std::collections::HashSet;

use super::cache::SessionCache;
use super::langid::{Lang, detect_sentence_lang, normalize_key, tokenize_sentence};
use super::mixer::mixed_next_candidates;
use super::store::NgramStore;
use crate::autocomplete_usage::fold_spanish;
use crate::predictive::spanish_grammar::{
    bilingual_grammar_score, english_grammar_score, english_sentence_tense_coherence,
    is_dangling_ghost_word, sentence_tense_coherence,
};
use crate::predictive::{is_english_only_prose_word, is_spanish_only_prose_word};

const MIN_FIRST_STEP_PROB: f32 = 0.055;
const MIN_CHAIN_CUM_PROB: f32 = 0.025;
const CONFIDENT_STEP_PROB: f32 = 0.42;
const MAX_CHAIN_WORDS: usize = 4;
const MAX_CHAIN_WORDS_CONFIDENT: usize = 6;

#[derive(Debug, Clone, PartialEq)]
pub struct LmPrediction {
    pub suffix: String,
    pub prob: f32,
    pub score: i32,
    pub lang: Lang,
    pub word_count: usize,
}

/// Mapea probabilidad acumulada `[0.03, 1.0]` a score del pipeline `[245, 415]`.
pub fn prob_to_pipeline_score(prob: f32, from_personal_or_cache: bool, word_count: usize) -> i32 {
    let clamped = prob.clamp(1e-4, 1.0);
    // log2(0.05) ≈ -4.32, log2(0.5) = -1.0, log2(1.0) = 0.0
    let norm = ((clamped.log2() + 5.0) / 5.0).clamp(0.0, 1.0);
    let base = if from_personal_or_cache { 265.0 } else { 235.0 };
    let span = if from_personal_or_cache { 135.0 } else { 40.0 };
    let len_bonus = ((word_count.saturating_sub(1)) as i32 * 8).min(24);
    (base + norm * span).round() as i32 + len_bonus
}

/// Predice completado de palabra o continuación de 1..6 palabras desde `store` + `cache`.
pub fn decode_draft(
    store_es: &NgramStore,
    store_en: &NgramStore,
    cache: Option<&SessionCache>,
    current_line: &str,
    default_prefer_spanish: bool,
) -> Option<LmPrediction> {
    decode_draft_in_project(
        store_es,
        store_en,
        None,
        cache,
        current_line,
        default_prefer_spanish,
    )
}

/// Variante consciente del proyecto activo (`project_store` interpolado con `store` + `cache`).
pub fn decode_draft_in_project(
    store_es: &NgramStore,
    store_en: &NgramStore,
    project_store: Option<&NgramStore>,
    cache: Option<&SessionCache>,
    current_line: &str,
    default_prefer_spanish: bool,
) -> Option<LmPrediction> {
    let trimmed = current_line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return None;
    }
    let lang = detect_sentence_lang(trimmed, default_prefer_spanish);
    let store = match lang {
        Lang::Es => store_es,
        Lang::En => store_en,
    };
    let ends_with_space = current_line.ends_with(char::is_whitespace);
    let tokens = tokenize_sentence(trimmed, lang);
    if tokens.is_empty() {
        return None;
    }

    if ends_with_space {
        let ctx_keys: Vec<String> = tokens.iter().map(|(k, _)| k.clone()).collect();
        let ctx_displays: Vec<String> = tokens.iter().map(|(_, d)| d.clone()).collect();
        let (words, prob, personal_or_cache) = beam_continue(
            store,
            project_store,
            cache,
            &ctx_keys,
            &ctx_displays,
            Some(current_line),
            lang,
            MAX_CHAIN_WORDS_CONFIDENT,
        )?;
        let score = prob_to_pipeline_score(prob, personal_or_cache, words.len());
        return Some(LmPrediction {
            suffix: words.join(" "),
            prob,
            score,
            lang,
            word_count: words.len(),
        });
    }

    // Completado de palabra parcial (no después de puntuación final)
    let raw_last = current_line.rsplit(char::is_whitespace).next().unwrap_or("");
    if raw_last.is_empty()
        || raw_last.starts_with('@')
        || raw_last.ends_with(|c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')'))
    {
        return None;
    }
    let partial_chars = raw_last.chars().count();
    if partial_chars < 2 {
        return None;
    }
    let partial_folded = fold_spanish(raw_last);
    let ctx_keys: Vec<String> = tokens[..tokens.len().saturating_sub(1)]
        .iter()
        .map(|(k, _)| k.clone())
        .collect();
    let ctx_displays: Vec<String> = tokens[..tokens.len().saturating_sub(1)]
        .iter()
        .map(|(_, d)| d.clone())
        .collect();

    let cands = mixed_next_candidates(
        store,
        project_store,
        cache,
        &ctx_keys,
        Some(&partial_folded),
        Some(current_line),
        lang,
        6,
    );
    let prev1_disp = ctx_displays.last().map(String::as_str);
    let prev2_disp = ctx_displays.len().checked_sub(2).map(|i| ctx_displays[i].as_str());

    let ctx_refs: Vec<&str> = ctx_displays.iter().map(String::as_str).collect();
    let best = cands.into_iter().find(|c| {
        if c.prob < MIN_FIRST_STEP_PROB * 0.6 {
            return false;
        }
        if lang == Lang::Es && is_english_only_prose_word(&c.display) {
            return false;
        }
        if lang == Lang::En && is_spanish_only_prose_word(&c.display) {
            return false;
        }
        if let Some(p1) = prev1_disp {
            let g = if lang == Lang::En {
                english_grammar_score(prev2_disp, p1, &c.display)
            } else {
                bilingual_grammar_score(prev2_disp, p1, &c.display)
            };
            if g <= -80 {
                return false;
            }
        }
        if lang == Lang::Es && sentence_tense_coherence(&ctx_refs, &c.display) <= -80 {
            return false;
        }
        if lang == Lang::En && english_sentence_tense_coherence(&ctx_refs, &c.display) <= -80 {
            return false;
        }
        true
    })?;

    let word_suffix: String = best.display.chars().skip(partial_chars).collect();
    if word_suffix.is_empty() {
        return None;
    }

    let mut next_ctx = ctx_keys;
    next_ctx.push(best.key.clone());
    let mut next_disp = ctx_displays;
    next_disp.push(best.display.clone());

    let mut total_prob = best.prob;
    let mut full_suffix = word_suffix;
    let mut word_count = 1usize;
    if let Some((mut rest, rest_p, _)) = beam_continue(
        store,
        project_store,
        cache,
        &next_ctx,
        &next_disp,
        None,
        lang,
        4,
    )
        && (best.prob * rest_p >= MIN_CHAIN_CUM_PROB * 0.65
            || ((best.from_personal || best.from_cache) && rest_p >= CONFIDENT_STEP_PROB * 0.6))
    {
        while rest.last().is_some_and(|w| is_dangling_ghost_word(w)) {
            rest.pop();
        }
        if !rest.is_empty() {
            full_suffix.push(' ');
            full_suffix.push_str(&rest.join(" "));
            total_prob = best.prob * rest_p;
            word_count += rest.len();
        }
    }

    let score = prob_to_pipeline_score(total_prob, best.from_personal || best.from_cache, word_count);
    Some(LmPrediction {
        suffix: full_suffix,
        prob: total_prob,
        score,
        lang,
        word_count,
    })
}

#[allow(clippy::too_many_arguments)]
fn beam_continue(
    store: &NgramStore,
    project_store: Option<&NgramStore>,
    cache: Option<&SessionCache>,
    ctx_keys: &[String],
    ctx_displays: &[String],
    raw_first_draft: Option<&str>,
    lang: Lang,
    max_steps: usize,
) -> Option<(Vec<String>, f32, bool)> {
    let mut used: HashSet<String> = ctx_keys.iter().rev().take(3).cloned().collect();
    let mut cur_keys = ctx_keys.to_vec();
    let mut cur_disp = ctx_displays.to_vec();
    let mut out_words = Vec::with_capacity(max_steps);
    let mut cum_prob = 1.0f32;
    let mut any_personal_or_cache = false;

    for step in 0..max_steps {
        let raw_opt = if step == 0 { raw_first_draft } else { None };
        let cands = mixed_next_candidates(
            store,
            project_store,
            cache,
            &cur_keys,
            None,
            raw_opt,
            lang,
            5,
        );
        let prev1 = cur_disp.last().map(String::as_str);
        let prev2 = cur_disp.len().checked_sub(2).map(|i| cur_disp[i].as_str());
        let cur_refs: Vec<&str> = cur_disp.iter().map(String::as_str).collect();
        let picked = cands.into_iter().find(|c| {
            let min_p = if step == 0 {
                MIN_FIRST_STEP_PROB
            } else if step >= MAX_CHAIN_WORDS {
                // Beyond 4 words, only continue when the sequence is strongly repeated/obvious.
                if !(c.from_personal || c.from_cache) {
                    return false;
                }
                CONFIDENT_STEP_PROB
            } else {
                MIN_CHAIN_CUM_PROB / cum_prob.max(1e-4)
            };
            if c.prob < min_p || used.contains(&c.key) {
                return false;
            }
            if lang == Lang::Es && is_english_only_prose_word(&c.display) {
                return false;
            }
            if lang == Lang::En && is_spanish_only_prose_word(&c.display) {
                return false;
            }
            if let Some(p1) = prev1 {
                let g = if lang == Lang::En {
                    english_grammar_score(prev2, p1, &c.display)
                } else {
                    bilingual_grammar_score(prev2, p1, &c.display)
                };
                if g <= -80 {
                    return false;
                }
            }
            if lang == Lang::Es && sentence_tense_coherence(&cur_refs, &c.display) <= -80 {
                return false;
            }
            if lang == Lang::En && english_sentence_tense_coherence(&cur_refs, &c.display) <= -80 {
                return false;
            }
            true
        });
        let Some(c) = picked else {
            break;
        };
        cum_prob *= c.prob;
        if step > 0 && cum_prob < MIN_CHAIN_CUM_PROB {
            break;
        }
        any_personal_or_cache |= c.from_personal || c.from_cache;
        used.insert(c.key.clone());
        cur_keys.push(normalize_key(&c.display, lang));
        cur_disp.push(c.display.clone());
        out_words.push(c.display);
    }

    while out_words.len() >= 2 && out_words.last().is_some_and(|w| is_dangling_ghost_word(w)) {
        out_words.pop();
    }

    if out_words.is_empty() {
        None
    } else {
        Some((out_words, cum_prob, any_personal_or_cache))
    }
}
