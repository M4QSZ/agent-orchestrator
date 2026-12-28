//! Coherencia de tiempo verbal y cláusula condicional en inglés (`$0`, `<0.02 ms`).
//!
//! Paridad con `tense.rs` (español):
//! - Detecta tiempo/modo en formas verbales inglesas claras (pasado irregular/regular,
//!   modales futuros `will`/`shall`, condicionales `would`/`could`/`might`/`should`, 3ª sg).
//! - Evalúa coherencia temporal de cláusula completa (`english_sentence_tense_coherence`):
//!   anclas de pasado (`yesterday`, `last week`, `ago`), futuro (`tomorrow`, `next week`),
//!   y prótasis condicional irreal (`if we had ... would`, `if it were ... could`).

use crate::predictive::morphology::{EN_VERBS, is_en_third_person_s, is_en_unambiguous_base_verb};

use super::english_lexicon::is_english_third_person_verb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EnTense {
    Past,
    FutureModal,
    ConditionalModal,
    Present3Sg,
    BaseOrPresent,
}

/// Palabras terminadas en `-ed` que NO son verbos en pasado (sustantivos/adjetivos comunes).
fn is_non_past_ed_word(w: &str) -> bool {
    matches!(
        w,
        "red"
            | "bed"
            | "fed"
            | "led"
            | "wed"
            | "shed"
            | "sled"
            | "fled"
            | "bled"
            | "bred"
            | "need"
            | "feed"
            | "seed"
            | "weed"
            | "speed"
            | "bleed"
            | "breed"
            | "greed"
            | "creed"
            | "freed"
            | "indeed"
            | "exceed"
            | "proceed"
            | "succeed"
            | "hundred"
            | "sacred"
            | "wicked"
            | "naked"
            | "tired"
            | "bored"
            | "scared"
            | "excited"
            | "interested"
            | "worried"
            | "related"
            | "detailed"
            | "advanced"
            | "embedded"
            | "united"
            | "limited"
            | "nested"
            | "sorted"
            | "cached"
    )
}

/// Detecta el tiempo/modo verbal de una palabra inglesa clara.
pub(crate) fn analyze_english_verb_tense(raw: &str) -> Option<EnTense> {
    let low = raw.trim().to_ascii_lowercase();
    if low.len() < 2 || !low.is_ascii() {
        return None;
    }
    match low.as_str() {
        "will" | "shall" | "won't" | "wont" => return Some(EnTense::FutureModal),
        "would" | "could" | "should" | "might" | "wouldn't" | "couldn't" | "shouldn't" => {
            return Some(EnTense::ConditionalModal);
        }
        "was" | "were" | "had" | "did" | "went" | "came" | "saw" | "made" | "took" | "gave"
        | "found" | "got" | "said" | "told" | "sent" | "kept" | "left" | "knew" | "felt"
        | "thought" | "brought" | "bought" | "caught" | "taught" | "meant" | "spent" | "heard"
        | "held" | "stood" | "understood" | "began" | "chose" | "drove" | "ate" | "fell"
        | "forgot" | "grew" | "spoke" | "threw" | "won" | "lost" | "met" | "paid" | "sat"
        | "slept" | "built" | "wrote" | "broke" | "ran" | "didn't" | "didnt" | "wasn't"
        | "weren't" | "hadn't" => return Some(EnTense::Past),
        "is" | "has" | "does" | "isn't" | "hasn't" | "doesn't" => return Some(EnTense::Present3Sg),
        "am" | "are" | "do" | "have" | "don't" | "aren't" => return Some(EnTense::BaseOrPresent),
        _ => {}
    }

    if EN_VERBS
        .iter()
        .any(|v| v.past_only == Some(low.as_str()) || (v.participle == low && v.participle != v.base))
    {
        return Some(EnTense::Past);
    }

    if low.len() >= 5 && low.ends_with("ed") && !is_non_past_ed_word(&low) {
        return Some(EnTense::Past);
    }

    if is_english_third_person_verb(&low) || is_en_third_person_s(&low) {
        return Some(EnTense::Present3Sg);
    }

    if is_en_unambiguous_base_verb(&low) {
        return Some(EnTense::BaseOrPresent);
    }

    None
}

/// Comprueba si `prev1` es un auxiliar pasivo/perfectivo tras el cual un `-ed` es participio
/// (no pasado simple), ej. `"tomorrow it will be fixed"`, `"will have finished"`.
#[inline]
fn is_passive_or_perfect_aux(w: &str) -> bool {
    matches!(
        w,
        "be" | "been"
            | "being"
            | "is"
            | "are"
            | "am"
            | "was"
            | "were"
            | "have"
            | "has"
            | "had"
            | "get"
            | "gets"
            | "got"
            | "already"
            | "just"
            | "never"
            | "still"
            | "not"
            | "properly"
            | "fully"
    )
}

/// Coherencia temporal local `(prev2, prev1) -> candidate` para inglés.
pub(crate) fn english_tense_local_score(
    prev2: Option<&str>,
    prev1_low: &str,
    cand_low: &str,
) -> i32 {
    let p2_low = prev2.map(|s| s.to_ascii_lowercase()).unwrap_or_default();

    // `have/has/had` + adverbio (`already`/`never`/`just`/`not`/`still`) -> participio.
    if matches!(p2_low.as_str(), "have" | "has" | "had")
        && matches!(
            prev1_low,
            "already" | "never" | "ever" | "just" | "not" | "still" | "also" | "always"
        )
    {
        if crate::predictive::morphology::is_en_participle(cand_low) {
            return 45;
        }
        if is_en_unambiguous_base_verb(cand_low) {
            return -110;
        }
    }

    let Some(tense) = analyze_english_verb_tense(cand_low) else {
        return 0;
    };

    // Marcadores temporales inmediatos.
    if matches!(prev1_low, "yesterday" | "previously" | "formerly") {
        return match tense {
            EnTense::Past => 30,
            EnTense::FutureModal => -100,
            EnTense::Present3Sg => -80,
            _ => 0,
        };
    }
    if matches!(prev1_low, "tomorrow" | "soon" | "eventually") {
        return match tense {
            EnTense::FutureModal => 35,
            EnTense::Past => -100,
            _ => 0,
        };
    }

    0
}

/// Coherencia temporal a nivel de frase/cláusula completa en inglés
/// (ej. `"yesterday we tested the change and it ..."` -> `worked`/`failed`, rechaza `will`/`fails`;
/// `"if we had more time we ..."` -> `would`/`could`, rechaza `will`;
/// `"tomorrow we will check if ..."`).
pub fn english_sentence_tense_coherence(prior_words: &[&str], candidate: &str) -> i32 {
    if prior_words.len() < 2 {
        return 0;
    }
    let Some(tense) = analyze_english_verb_tense(candidate) else {
        return 0;
    };
    let tail_start = prior_words.len().saturating_sub(8);
    let window = &prior_words[tail_start..];
    let prev1_low = window
        .last()
        .map(|w| w.trim().to_ascii_lowercase())
        .unwrap_or_default();

    let mut past_anchor = false;
    let mut future_anchor = false;
    let mut irrealis_if = false;

    for (idx, raw) in window.iter().enumerate() {
        let low = raw.trim().to_ascii_lowercase();
        if matches!(low.as_str(), "but" | "however" | "now" | "today" | "currently") {
            past_anchor = false;
            future_anchor = false;
        }
        if matches!(low.as_str(), "yesterday" | "ago" | "previously" | "formerly" | "earlier") {
            past_anchor = true;
            future_anchor = false;
        } else if low == "last" {
            let next_unit = window
                .get(idx + 1)
                .map(|w| w.trim().to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(
                next_unit.as_str(),
                "week"
                    | "month"
                    | "year"
                    | "night"
                    | "time"
                    | "sprint"
                    | "release"
                    | "commit"
                    | "monday"
                    | "tuesday"
                    | "wednesday"
                    | "thursday"
                    | "friday"
                    | "saturday"
                    | "sunday"
            ) {
                past_anchor = true;
                future_anchor = false;
            }
        } else if matches!(low.as_str(), "tomorrow" | "soon" | "eventually" | "shortly") {
            future_anchor = true;
            past_anchor = false;
        } else if low == "next" {
            let next_unit = window
                .get(idx + 1)
                .map(|w| w.trim().to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(
                next_unit.as_str(),
                "week"
                    | "month"
                    | "year"
                    | "time"
                    | "sprint"
                    | "release"
                    | "version"
                    | "monday"
                    | "tuesday"
                    | "wednesday"
                    | "thursday"
                    | "friday"
                    | "saturday"
                    | "sunday"
            ) {
                future_anchor = true;
                past_anchor = false;
            }
        } else if low == "if" {
            let has_past_protasis = (1..=3).any(|offset| {
                window
                    .get(idx + offset)
                    .and_then(|w| analyze_english_verb_tense(w))
                    .is_some_and(|t| t == EnTense::Past)
            });
            if has_past_protasis {
                irrealis_if = true;
            }
        }
    }

    if irrealis_if {
        return match tense {
            EnTense::ConditionalModal => 35,
            EnTense::FutureModal => -85,
            _ => 0,
        };
    }
    if past_anchor {
        return match tense {
            EnTense::Past => 25,
            EnTense::FutureModal => -90,
            EnTense::Present3Sg => -85,
            _ => 0,
        };
    }
    if future_anchor {
        return match tense {
            EnTense::FutureModal => 25,
            EnTense::Past if !is_passive_or_perfect_aux(&prev1_low) => -90,
            _ => 0,
        };
    }
    0
}
