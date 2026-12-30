//! Coherencia de tiempo verbal, modo y persona en español (`$0`, `<0.02 ms`).
//!
//! Complementa `spanish_grammar.rs` sin interferir con la concordancia de determinantes:
//! - Concordancia sujeto-verbo (`yo`, `tú`, `él`/`ella`/`esto`, `nosotros`, `ellos`/`ustedes`).
//! - Coherencia temporal local (`ayer`/`anoche` vs `mañana`/`próximamente`) y de cláusula completa
//!   (`sentence_tense_coherence`: pasado narrativo, futuro, o prótasis condicional `si tuviera ... sería`).
//! - Modo condicional y subjuntivo imperfecto (`si` condicional ≠ condicional/futuro).

use crate::autocomplete_usage::fold_spanish;

use super::tense_verbs::{is_non_verb_suffix_trap, lookup_irregular_verb};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EsTense {
    Present,
    Preterite,
    Imperfect,
    Future,
    Conditional,
    SubjPresent,
    SubjImperfect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EsPerson {
    Sg1,
    Sg2,
    Sg3,
    Pl1,
    Pl3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EsVerbSignature {
    pub tense: EsTense,
    pub person: Option<EsPerson>,
}

#[inline]
const fn sig(tense: EsTense, person: Option<EsPerson>) -> EsVerbSignature {
    EsVerbSignature { tense, person }
}

/// Detecta rasgos de tiempo, modo y persona de una forma verbal española clara.
pub(crate) fn analyze_spanish_verb_tense(raw: &str) -> Option<EsVerbSignature> {
    let low = raw.to_lowercase();
    let fold = fold_spanish(&low);
    analyze_spanish_verb_tense_precomputed(&low, &fold)
}

/// Variante sin allocs cuando el llamador ya dispone de `low` y `fold`.
pub(crate) fn analyze_spanish_verb_tense_precomputed(
    low: &str,
    fold: &str,
) -> Option<EsVerbSignature> {
    if fold.len() < 2 {
        return None;
    }
    if let Some(s) = lookup_irregular_verb(low) {
        return Some(s);
    }
    if is_non_verb_suffix_trap(fold) {
        return None;
    }

    // Condicional simple
    if low.ends_with("aríamos") || low.ends_with("eríamos") || low.ends_with("iríamos") {
        return Some(sig(EsTense::Conditional, Some(EsPerson::Pl1)));
    }
    if low.ends_with("arían") || low.ends_with("erían") || low.ends_with("irían") {
        return Some(sig(EsTense::Conditional, Some(EsPerson::Pl3)));
    }
    if low.ends_with("arías") || low.ends_with("erías") || low.ends_with("irías") {
        return Some(sig(EsTense::Conditional, Some(EsPerson::Sg2)));
    }
    if low.len() >= 6 && (low.ends_with("aría") || low.ends_with("ería") || low.ends_with("iría")) {
        return Some(sig(EsTense::Conditional, None));
    }

    // Futuro simple
    if low.ends_with("aremos") || low.ends_with("eremos") || low.ends_with("iremos") {
        return Some(sig(EsTense::Future, Some(EsPerson::Pl1)));
    }
    if low.ends_with("arán") || low.ends_with("erán") || low.ends_with("irán") {
        return Some(sig(EsTense::Future, Some(EsPerson::Pl3)));
    }
    if low.ends_with("arás") || low.ends_with("erás") || low.ends_with("irás") {
        return Some(sig(EsTense::Future, Some(EsPerson::Sg2)));
    }
    if low.ends_with("ará") || low.ends_with("erá") || low.ends_with("irá") {
        return Some(sig(EsTense::Future, Some(EsPerson::Sg3)));
    }
    if low.len() >= 5 && (low.ends_with("aré") || low.ends_with("eré") || low.ends_with("iré")) {
        return Some(sig(EsTense::Future, Some(EsPerson::Sg1)));
    }

    // Imperfecto de subjuntivo
    if low.ends_with("áramos") || low.ends_with("iéramos") || low.ends_with("ásemos") || low.ends_with("iésemos") {
        return Some(sig(EsTense::SubjImperfect, Some(EsPerson::Pl1)));
    }
    if fold.len() >= 6
        && (fold.ends_with("aran") || fold.ends_with("ieran") || fold.ends_with("asen") || fold.ends_with("iesen"))
        && !low.ends_with("arán") && !low.ends_with("erán") && !low.ends_with("irán")
    {
        return Some(sig(EsTense::SubjImperfect, Some(EsPerson::Pl3)));
    }
    if fold.len() >= 6
        && (fold.ends_with("aras") || fold.ends_with("ieras") || fold.ends_with("ases") || fold.ends_with("ieses"))
        && !low.ends_with("arás")
    {
        return Some(sig(EsTense::SubjImperfect, Some(EsPerson::Sg2)));
    }
    if fold.len() >= 6
        && (fold.ends_with("ara") || fold.ends_with("iera") || fold.ends_with("ase") || fold.ends_with("iese"))
        && !low.ends_with("ará")
        && !matches!(
            fold,
            "camara" | "cuchara" | "mascara" | "lampara" | "barbara" | "clara" | "rara" | "cara"
                | "para" | "cualquiera" | "manera" | "primera" | "tercera" | "carrera" | "barrera"
                | "bandera" | "escalera" | "frontera" | "carpeta" | "frase" | "clase" | "base" | "fase"
        )
    {
        return Some(sig(EsTense::SubjImperfect, None));
    }

    // Pretérito indefinido regular
    if fold.len() >= 6 && (fold.ends_with("aron") || fold.ends_with("ieron")) {
        return Some(sig(EsTense::Preterite, Some(EsPerson::Pl3)));
    }
    if fold.len() >= 6 && (fold.ends_with("aste") || fold.ends_with("iste")) {
        return Some(sig(EsTense::Preterite, Some(EsPerson::Sg2)));
    }
    if low.ends_with("ó") && fold.len() >= 4 && !fold.ends_with("cion") && !fold.ends_with("sion") {
        return Some(sig(EsTense::Preterite, Some(EsPerson::Sg3)));
    }

    // Pretérito imperfecto
    if low.ends_with("ábamos") {
        return Some(sig(EsTense::Imperfect, Some(EsPerson::Pl1)));
    }
    if fold.len() >= 6 && fold.ends_with("aban") {
        return Some(sig(EsTense::Imperfect, Some(EsPerson::Pl3)));
    }
    if fold.len() >= 6 && fold.ends_with("abas") {
        return Some(sig(EsTense::Imperfect, Some(EsPerson::Sg2)));
    }
    if fold.len() >= 5 && fold.ends_with("aba") && !matches!(fold, "acaba" | "graba") {
        return Some(sig(EsTense::Imperfect, None));
    }

    // 1ª persona plural clara
    if fold.len() >= 5 && (fold.ends_with("amos") || fold.ends_with("emos") || fold.ends_with("imos")) {
        return Some(sig(EsTense::Present, Some(EsPerson::Pl1)));
    }
    None
}

/// Puntúa la coherencia de tiempo verbal, modo y persona en el par `(prev2, prev1) -> candidate`.
pub(crate) fn spanish_tense_score(
    prev2: Option<&str>,
    prev1_low: &str,
    prev1_fold: &str,
    candidate: &str,
    cand_low: &str,
    cand_fold: &str,
) -> i32 {
    let p2_fold = prev2.map(|p| fold_spanish(&p.to_lowercase()));
    let v_sig = analyze_spanish_verb_tense(candidate);

    // A. `si` condicional rechaza condicional y futuro (`si funcionaría` ❌), salvo interrogativa indirecta (`no sé si funcionará` ✅).
    if prev1_low == "si" {
        let is_indirect_q = p2_fold.as_deref().is_some_and(|p2| {
            matches!(
                p2,
                "se" | "ver" | "saber" | "dime" | "pregunto" | "pregunta" | "dudo" | "comprueba"
                    | "verifica" | "revisa" | "mira" | "confirmar" | "depende"
            )
        });
        if !is_indirect_q && let Some(vs) = v_sig {
            return match vs.tense {
                EsTense::Conditional => -140,
                EsTense::Future => -120,
                EsTense::SubjImperfect => 40,
                EsTense::Present => 20,
                _ => 0,
            };
        }
    }

    // B. Subjuntivo imperfecto obligado (`como si`, `me gustaría que`, `quería que`, `pedí que`).
    let expects_subj_imperfect = (prev1_low == "si" && p2_fold.as_deref() == Some("como"))
        || (prev1_fold == "que"
            && p2_fold.as_deref().is_some_and(|p2| {
                matches!(
                    p2,
                    "gustaria" | "preferiria" | "queria" | "necesitaba" | "esperaba" | "pedi"
                        | "pidio" | "dije" | "dijo" | "seria" | "convendria"
                )
            }));
    if expects_subj_imperfect {
        if let Some(vs) = v_sig {
            return match vs.tense {
                EsTense::SubjImperfect => 55,
                EsTense::SubjPresent => 20,
                EsTense::Future | EsTense::Conditional => -110,
                _ => -40,
            };
        }
        if crate::predictive::morphology::is_es_known_infinitive(cand_fold) {
            return -120;
        }
    }

    // C. Marcadores temporales inmediatos (`ayer`/`anoche` vs `mañana`/`próximamente`).
    if matches!(prev1_fold, "ayer" | "anoche") && let Some(vs) = v_sig {
        return match vs.tense {
            EsTense::Preterite | EsTense::Imperfect => 40,
            EsTense::Future | EsTense::Conditional => -115,
            _ => 0,
        };
    }
    if matches!(prev1_fold, "manana" | "proximamente") && let Some(vs) = v_sig {
        return match vs.tense {
            EsTense::Future => 40,
            EsTense::Preterite => -115,
            _ => 0,
        };
    }

    // D. Concordancia estricta de persona sujeto-verbo.
    let expected_person: Option<EsPerson> = match prev1_low {
        "yo" => Some(EsPerson::Sg1),
        "tú" => Some(EsPerson::Sg2),
        "él" | "ella" | "usted" | "esto" | "eso" => Some(EsPerson::Sg3),
        "nosotros" | "nosotras" => Some(EsPerson::Pl1),
        "ellos" | "ellas" | "ustedes" => Some(EsPerson::Pl3),
        _ => None,
    };
    if let Some(exp_p) = expected_person {
        if crate::predictive::morphology::is_es_known_infinitive(cand_fold)
            && !matches!(cand_fold, "poder" | "deber" | "haber")
        {
            return -120;
        }
        if let Some(vs) = v_sig && let Some(got_p) = vs.person {
            return if got_p == exp_p { 45 } else { -135 };
        }
    }

    // E. Voz pasiva `ser` + participio (`fue corregido`, `será actualizado`, `sido resuelto`).
    if matches!(prev1_low, "fue" | "fueron" | "será" | "serán" | "sería" | "serían" | "sido") {
        if crate::predictive::morphology::is_es_participle(cand_low) {
            return 45;
        }
        if crate::predictive::morphology::is_es_gerund(cand_low)
            || crate::predictive::morphology::is_es_known_infinitive(cand_fold)
        {
            return -110;
        }
    }
    0
}

/// Coherencia temporal a nivel de frase/cláusula completa (cuando el marcador temporal o prótasis
/// condicional está varias palabras atrás, ej. `"ayer probé el cambio y ..."` o `"si tuviera tiempo ..."`).
pub fn sentence_tense_coherence(prior_words: &[&str], candidate: &str) -> i32 {
    if prior_words.len() < 2 {
        return 0;
    }
    let Some(vs) = analyze_spanish_verb_tense(candidate) else {
        return 0;
    };
    let tail_start = prior_words.len().saturating_sub(8);
    let window = &prior_words[tail_start..];
    let mut past_anchor = false;
    let mut future_anchor = false;
    let mut irrealis_if = false;

    for (idx, raw) in window.iter().enumerate() {
        let low = raw.to_lowercase();
        let fold = fold_spanish(&low);
        if matches!(fold.as_str(), "pero" | "ahora" | "hoy") {
            past_anchor = false;
            future_anchor = false;
        }
        if matches!(fold.as_str(), "ayer" | "anoche" | "anteayer" | "antier") {
            past_anchor = true;
            future_anchor = false;
        } else if matches!(fold.as_str(), "manana" | "proximamente") {
            future_anchor = true;
            past_anchor = false;
        } else if low == "si" {
            let next_subj = window
                .get(idx + 1)
                .or_else(|| window.get(idx + 2))
                .and_then(|w| analyze_spanish_verb_tense(w))
                .is_some_and(|s| s.tense == EsTense::SubjImperfect);
            if next_subj {
                irrealis_if = true;
            }
        }
    }

    if irrealis_if {
        return match vs.tense {
            EsTense::Conditional => 35,
            EsTense::Future => -75,
            _ => 0,
        };
    }
    if past_anchor {
        return match vs.tense {
            EsTense::Preterite | EsTense::Imperfect => 25,
            EsTense::Future => -90,
            _ => 0,
        };
    }
    if future_anchor {
        return match vs.tense {
            EsTense::Future => 25,
            EsTense::Preterite => -90,
            _ => 0,
        };
    }
    0
}
