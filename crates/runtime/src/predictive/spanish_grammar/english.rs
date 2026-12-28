use super::*;

/// Evalúa reglas gramaticales en inglés:
/// - `a` vs `an` por sonido inicial (incl. `a user`/`a URL`/`a unit` vs `an hour`/`an error`/`an API`/`an LLM`)
/// - Singular/plural tras `this`/`that`/`a`/`an`/`another`/`every` vs `these`/`those`/`many`/`several`/`both`/`few`
/// - Modales/auxiliares (`can`/`should`/`would`/`could`/`will`/`must`/`don't`/`doesn't`/`didn't`/`let's`) + verbo base
/// - Preposiciones/auxiliares de gerundio (`without`/`before`/`after`/`keep`/`avoid`/`is`/`are`) + `-ing`
/// - Concordancia sujeto-verbo (`it/this/that` vs `they/we/you/these/those`) y duplicados (`the a`, `a the`).
pub fn english_grammar_score(prev2: Option<&str>, prev1: &str, candidate: &str) -> i32 {
    let prev1 = strip_opening_punct(prev1.trim());
    let prev2 = prev2.map(|p| strip_opening_punct(p.trim()));
    let p1 = prev1.to_ascii_lowercase();
    let cand = candidate.to_ascii_lowercase();
    if p1.is_empty() || cand.is_empty() || !cand.is_ascii() {
        return 0;
    }

    // 1. Duplicados o determinantes incompatibles EN (`the a`, `a the`, `an the`, `the an`).
    if matches!(
        (p1.as_str(), cand.as_str()),
        ("the", "a" | "an") | ("a" | "an", "the") | ("to", "to") | ("of", "of")
    ) {
        return -200;
    }

    // 2. Artículo indefinido `a` vs `an` con heurística fonética real.
    let is_en_a_context = p1 == "a"
        && !prev2.is_some_and(|p2| {
            matches!(
                fold_spanish(&p2.to_lowercase()).as_str(),
                "voy" | "vas" | "va" | "vamos" | "ir" | "paso" | "frente" | "junto" | "gracias"
                    | "debido" | "sube" | "subelo" | "vuelve" | "empieza" | "ayuda" | "llega"
                    | "pasa" | "pon" | "envia" | "manda" | "agrega" | "anade" | "cambia"
            )
        })
        && !is_spanish_infinitive(&cand)
        && !matches!(
            cand.as_str(),
            "el" | "la" | "los" | "las" | "mi" | "tu" | "su" | "ver" | "git" | "main" | "partir"
                | "veces" | "traves" | "pesar" | "menos" | "nivel" | "fondo" | "mano" | "tiempo"
                | "mitad" | "todos" | "todas" | "esto" | "eso"
        );

    if p1 == "an" || is_en_a_context {
        if is_english_clear_plural(&cand) {
            return -130;
        }
        let vowel_sound = starts_with_english_vowel_sound(&cand);
        if p1 == "an" {
            return if vowel_sound { 45 } else { -140 };
        }
        if is_en_a_context && vowel_sound && is_known_english_noun_or_adj(&cand) {
            return -140;
        }
        if is_en_a_context && !vowel_sound && is_known_english_noun_or_adj(&cand) {
            return 35;
        }
    }

    // 3. Determinantes singulares vs plurales EN.
    if matches!(p1.as_str(), "this" | "that" | "another" | "every" | "each") {
        if is_english_clear_plural(&cand) {
            return -130;
        }
        if is_english_clear_singular(&cand) {
            return 35;
        }
    }
    if matches!(p1.as_str(), "these" | "those" | "many" | "several" | "both" | "few") {
        if is_english_clear_plural(&cand) {
            return 45;
        }
        if is_english_clear_singular(&cand) {
            return -130;
        }
    }

    // 4. Modales/auxiliares EN -> verbo base (rechaza `-ing` y 3ª persona `-s`).
    if matches!(
        p1.as_str(),
        "can"
            | "could"
            | "should"
            | "would"
            | "will"
            | "must"
            | "don't"
            | "dont"
            | "doesn't"
            | "doesnt"
            | "didn't"
            | "didnt"
            | "let's"
            | "lets"
    ) {
        if is_english_base_verb(&cand) {
            return 40;
        }
        if crate::predictive::morphology::is_en_gerund(&cand) {
            return -130;
        }
        if is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
        {
            return -130;
        }
    }

    // 4b. Infinitivo EN tras `to` (`have to compile`, rechaza `have to compiles` / `have to compiling`).
    if p1 == "to"
        && prev2.is_some_and(|p2| {
            matches!(
                p2.to_ascii_lowercase().as_str(),
                "have" | "has" | "had" | "want" | "wants" | "need" | "needs" | "try" | "trying"
                    | "able" | "going" | "used" | "how" | "ready" | "way"
            )
        })
    {
        if is_english_base_verb(&cand)
            || crate::predictive::morphology::is_en_unambiguous_base_verb(&cand)
        {
            return 35;
        }
        if is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
            || crate::predictive::morphology::is_en_gerund(&cand)
        {
            return -110;
        }
    }

    // 5. Preposiciones de gerundio (`without`, `before`, `after`, `keep`, `avoid`, `stop`, `finish`).
    if matches!(
        p1.as_str(),
        "without" | "before" | "after" | "keep" | "avoid" | "stop" | "finish"
    ) {
        if crate::predictive::morphology::is_en_gerund(&cand) {
            return 38;
        }
        if is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
        {
            return -110;
        }
    }

    // 5b. Adverbios aspectuales EN (`still`, `currently`) admiten `-ing`, base y 3ª sg (`it still fails`, `currently runs`).
    if matches!(p1.as_str(), "still" | "currently") {
        if crate::predictive::morphology::is_en_gerund(&cand) {
            return 50;
        }
        if is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
            || is_english_base_verb(&cand)
        {
            return 20;
        }
        return 0;
    }

    // 5b2. Auxiliares progresivos / pasivos EN (`is`, `are`, `am`, `was`, `were`, `been`).
    if matches!(
        p1.as_str(),
        "is" | "are" | "am" | "was" | "were" | "been"
    ) {
        if crate::predictive::morphology::is_en_gerund(&cand) {
            return 50;
        }
        // Verbos base cuya forma coincide con el participio (`run`, `read`, `put`, `set`, `cut`, `hit`, `become`)
        // se tratan como verbo base agramatical tras `is`/`are`/`was`/`were` (en `has`/`have` sí son participios válidos).
        if crate::predictive::morphology::is_en_participle(&cand)
            && !matches!(cand.as_str(), "run" | "read" | "put" | "set" | "cut" | "hit" | "become")
        {
            return 30;
        }
        if crate::predictive::morphology::is_en_valid_after_be(&cand) {
            return 0;
        }
        if is_english_base_verb(&cand)
            || crate::predictive::morphology::is_en_unambiguous_base_verb(&cand)
            || is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
            || crate::predictive::morphology::EN_VERBS
                .iter()
                .any(|v| v.base == cand && v.base != v.participle)
        {
            return -130;
        }
    }

    // 5c. Auxiliares perfectivos EN (`has`, `have`, `had`, `got`, `gets`), con excepción `have to` / `has to` / `had to`
    //     y sin bloquear sustantivos posesivos homógrafos (`has tests`, `have changes`, `has better`).
    if matches!(p1.as_str(), "has" | "have" | "had" | "got" | "gets") {
        if cand == "to" && matches!(p1.as_str(), "has" | "have" | "had") {
            return 20;
        }
        if crate::predictive::morphology::is_en_participle(&cand) {
            return 50;
        }
        if matches!(
            cand.as_str(),
            "break" | "write" | "go" | "begin" | "choose" | "drive" | "eat" | "fall"
                | "forget" | "grow" | "know" | "see" | "speak" | "take" | "throw" | "do"
                | "be" | "fail" | "build" | "compile" | "send" | "make" | "find" | "give"
                | "keep" | "leave"
        ) {
            return -120;
        }
    }

    // 6. Concordancia sujeto-verbo básica + 3ª persona singular `-s` EN.
    let p2_low = prev2.map(|s| s.to_ascii_lowercase()).unwrap_or_default();
    let prev2_is_modal_or_do = matches!(
        p2_low.as_str(),
        "can"
            | "could"
            | "should"
            | "would"
            | "will"
            | "must"
            | "does"
            | "did"
            | "doesn't"
            | "doesnt"
            | "didn't"
            | "didnt"
    );
    if matches!(p1.as_str(), "it" | "this" | "that" | "he" | "she") {
        if matches!(cand.as_str(), "are" | "were" | "have" | "do") {
            return -120;
        }
        if prev2_is_modal_or_do {
            // Inversión modal/auxiliar (`can it compile` ok; `can it compiles` / `does it failing` bloqueados).
            if is_english_third_person_verb(&cand)
                || crate::predictive::morphology::is_en_third_person_s(&cand)
                || crate::predictive::morphology::is_en_gerund(&cand)
            {
                return -120;
            }
            if is_english_base_verb(&cand)
                || crate::predictive::morphology::is_en_unambiguous_base_verb(&cand)
            {
                return 40;
            }
        } else {
            if is_english_third_person_verb(&cand)
                || crate::predictive::morphology::is_en_third_person_s(&cand)
            {
                return 40;
            }
            if matches!(p1.as_str(), "it" | "he" | "she")
                && crate::predictive::morphology::is_en_unambiguous_base_verb(&cand)
            {
                return -90;
            }
        }
    }
    if matches!(p1.as_str(), "they" | "we" | "you" | "these" | "those")
        && matches!(cand.as_str(), "is" | "was" | "has" | "does")
    {
        return -120;
    }

    // 7. Coherencia temporal local EN (`yesterday`/`tomorrow`, `have already <participle>`).
    super::english_tense::english_tense_local_score(prev2, &p1, &cand)
}
