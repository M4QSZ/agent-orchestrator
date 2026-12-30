//! Reglas morfosintácticas ligeras para español (y Spanglish técnico), normalización de claves
//! preservando diacríticos contrastivos, filtro anti-typo y recorte de *ghost-text* a límite de cláusula.
//!
//! Diseñado para ejecutarse en `<0.05 ms` por pulsación a `$0` y `0` GPU.

use crate::autocomplete_usage::fold_spanish;

mod clauses;
mod english;
mod english_lexicon;
mod english_tense;
mod morphology;
mod tense;
mod tense_verbs;
#[cfg(test)]
mod tests;
mod typos;

pub use clauses::{
    extract_reusable_clauses, is_dangling_ghost_word, trim_dangling_ghost_end,
    truncate_ghost_to_clause,
};
pub use english::english_grammar_score;
pub use english_tense::english_sentence_tense_coherence;
pub use tense::sentence_tense_coherence;
use english_lexicon::{
    is_english_base_verb,
    is_english_clear_plural,
    is_english_clear_singular,
    is_english_third_person_verb,
    is_known_english_noun_or_adj,
    starts_with_english_vowel_sound,
};
pub use morphology::{analyze_word_morph, ngram_key_spanish};
use morphology::{is_common_subjunctive, is_spanish_infinitive, lookup_lexicon_morph};
pub use typos::is_likely_typo;

/// Límite máximo recomendado de caracteres para una sugerencia *ghost-text* (Smart Compose).
pub const MAX_GHOST_CLAUSE_CHARS: usize = 76;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gender {
    Masc,
    Fem,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Number {
    Sg,
    Pl,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordPos {
    Noun,
    VerbInf,
    VerbSubj,
    VerbGerund,
    VerbParticiple,
    VerbIndicative,
    VerbImperative,
    VerbPast,
    Verb3Sg,
    VerbOther,
    Adj,
    CliticOrAdv,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordMorph {
    pub pos: WordPos,
    pub gender: Option<Gender>,
    pub number: Option<Number>,
    /// Sustantivo femenino singular con `a-`/`ha-` tónica que toma `el`/`un` en singular (`el área`, `el agua`)
    /// pero sigue siendo femenino en plural (`las áreas`).
    pub tonic_a_fem: bool,
}

/// Evalúa la compatibilidad gramatical española entre el contexto previo `(prev2, prev1)` y
/// la palabra candidata `candidate`.
///
/// Devuelve:
/// - `<= -100`: violación gramatical fuerte (debe descartarse).
/// - `> 0`: concordancia positiva (bonus de ranking).
/// - `0`: neutral.
/// Indica si un token comienza con puntuación de apertura exclusiva del español (`¿` o `¡`).
#[inline]
pub(crate) fn has_spanish_open_punct(tok: &str) -> bool {
    tok.trim_start().starts_with(['¿', '¡'])
}

/// Recorta únicamente signos de puntuación de apertura (`¿`, `¡`, `(`, `[`, `{`, `"`, `'`, `«`, `“`, `‘`)
/// preservando signos de cierre (`.`, `,`, `;`, `?`, `!`, `)`, `]`) para no cruzar límites de cláusula.
#[inline]
pub(crate) fn strip_opening_punct(tok: &str) -> &str {
    tok.trim_start_matches(|c: char| {
        matches!(
            c,
            '¿' | '¡' | '(' | '[' | '{' | '"' | '\'' | '«' | '“' | '‘'
        )
    })
}

/// Determina si `esta` (sin tilde) actúa como verbo `está` según la palabra previa `prev2`
/// (negación, adverbio, clítico o sujeto masculino singular; nunca preposición ni `None`).
pub(crate) fn is_esta_verb_context(prev2: Option<&str>) -> bool {
    let Some(p2_raw) = prev2 else {
        return false;
    };
    let p2_clean = strip_opening_punct(p2_raw.trim());
    let p2_low = p2_clean.to_lowercase();
    let p2_fold = fold_spanish(&p2_low);
    if matches!(
        p2_fold.as_str(),
        "no" | "ya" | "todavia" | "aun" | "se" | "que" | "porque" | "como" | "donde" | "cuando"
            | "ahora" | "siempre" | "nunca" | "tampoco" | "tambien" | "solo" | "aqui" | "ahi"
            | "alli" | "todo" | "esto" | "eso" | "algo" | "nada" | "pero" | "si" | "aunque"
            | "mientras" | "ademas"
    ) {
        return true;
    }
    lookup_lexicon_morph(&p2_fold, &p2_low)
        .is_some_and(|m| m.pos == WordPos::Noun && m.gender == Some(Gender::Masc) && m.number == Some(Number::Sg))
}

pub fn spanish_grammar_score(prev2: Option<&str>, prev1: &str, candidate: &str) -> i32 {
    let has_es_open_punct =
        has_spanish_open_punct(prev1) || prev2.is_some_and(has_spanish_open_punct);
    let prev1 = strip_opening_punct(prev1.trim());
    let prev2 = prev2.map(|p| strip_opening_punct(p.trim()));
    let p1_low = prev1.to_lowercase();
    let p1_fold = fold_spanish(&p1_low);
    let cand_low = candidate.to_lowercase();
    let cand_fold = fold_spanish(&cand_low);

    if p1_fold.is_empty() || cand_fold.is_empty() {
        return 0;
    }

    // 1. Palabra duplicada consecutiva (`que que`, `de de`, `el el`).
    if p1_fold == cand_fold {
        return -200;
    }

    // 2. Contracciones y eufonía obligatorias en español.
    if (p1_fold == "a" || p1_fold == "de") && cand_fold == "el" && cand_low != "él" {
        return -200;
    }
    if p1_fold == "y"
        && (cand_fold.starts_with('i') || cand_fold.starts_with("hi"))
        && !cand_fold.starts_with("hie")
        && !cand_fold.starts_with("hia")
    {
        return -160;
    }
    if p1_fold == "o" && (cand_fold.starts_with('o') || cand_fold.starts_with("ho")) {
        return -160;
    }

    let morph = analyze_word_morph(candidate);

    // 3. Triggers de subjuntivo (`para que`, `quiero que`, `necesito que`, `antes de que`, ...).
    if p1_fold == "que"
        && let Some(p2) = prev2
    {
        let p2_fold = fold_spanish(&p2.to_lowercase());
        let is_strict_subj = matches!(
            p2_fold.as_str(),
            "para" | "quiero" | "quieres" | "quiere" | "queremos" | "necesito" | "necesitas"
                | "necesita" | "espero" | "esperas" | "espera" | "sin" | "dudo" | "ojala"
                | "evitar" | "conviene" | "importa" | "basta" | "falta" | "pena" | "puede"
                | "mejor" | "posible" | "probable" | "necesario" | "importante" | "antes"
                | "despues" | "menos" | "hasta"
        );
        if is_strict_subj {
            if morph.pos == WordPos::VerbSubj {
                return 50;
            }
            if morph.pos == WordPos::CliticOrAdv {
                return 15;
            }
            if morph.pos == WordPos::VerbInf {
                return -110;
            }
            if matches!(morph.pos, WordPos::VerbIndicative | WordPos::VerbImperative)
                || crate::predictive::morphology::is_es_indicative_or_imperative(&cand_fold)
            {
                return -105;
            }
            return 0;
        }
        if p2_fold == "de" {
            return match morph.pos {
                WordPos::VerbSubj => 45,
                WordPos::CliticOrAdv => 15,
                WordPos::VerbInf => -110,
                _ => 0,
            };
        }
    }

    // 3b. Desambiguación de `esta` sin tilde cuando `prev2` indica verbo (`no esta func`, `se esta corr`, `servidor esta corr`).
    if p1_low == "esta" && is_esta_verb_context(prev2) {
        if cand_fold == "a" || morph.pos == WordPos::CliticOrAdv {
            return 0;
        }
        if morph.pos == WordPos::VerbGerund {
            return 55;
        }
        if morph.pos == WordPos::VerbParticiple
            || crate::predictive::morphology::is_es_participle(&cand_low)
        {
            return 30;
        }
        if matches!(
            morph.pos,
            WordPos::VerbInf | WordPos::VerbIndicative | WordPos::VerbImperative
        ) || crate::predictive::morphology::is_es_indicative_or_imperative(&cand_fold)
        {
            return -120;
        }
        // Permite `no esta pantalla` / `que esta funcion` sin penalizar ni aplastar gerundios (+55).
        return 0;
    }

    // 4. Concordancia de determinantes (artículos / demostrativos / cuantificadores).
    // Nota: `está` (con tilde) es verbo, NO demostrativo femenino `esta`.
    let det_expect: Option<(Gender, Number, bool)> = match p1_low.as_str() {
        "el" | "un" | "al" | "del" => Some((Gender::Masc, Number::Sg, true)),
        "este" | "ese" | "aquel" | "ningun" | "ningún" | "algun" | "algún" | "otro" | "mucho"
        | "poco" | "todo" => Some((Gender::Masc, Number::Sg, false)),
        "la" | "una" | "esta" | "esa" | "aquella" | "otra" | "mucha" | "poca" | "toda" => {
            Some((Gender::Fem, Number::Sg, false))
        }
        "los" | "unos" | "estos" | "esos" | "aquellos" | "otros" | "muchos" | "pocos"
        | "todos" | "ambos" => Some((Gender::Masc, Number::Pl, false)),
        "las" | "unas" | "estas" | "esas" | "aquellas" | "otras" | "muchas" | "pocas"
        | "todas" | "ambas" => Some((Gender::Fem, Number::Pl, false)),
        _ => None,
    };

    if let Some((exp_g, exp_n, allows_tonic_a_fem)) = det_expect {
        if morph.pos == WordPos::VerbInf && p1_low != "al" {
            // `la actualizar` / `los compilar` es agramatical (`el compilar` es raro; `al compilar` sí vale).
            if p1_low != "el" {
                return -130;
            }
        }
        if morph.pos == WordPos::VerbSubj || morph.pos == WordPos::VerbGerund {
            return -120;
        }
        let is_clitic_obj_ctx = matches!(p1_low.as_str(), "la" | "las" | "los")
            && prev2.is_some_and(|p2| {
                matches!(
                    fold_spanish(&p2.to_lowercase()).as_str(),
                    "no" | "se" | "me" | "te" | "nos" | "que" | "ya" | "nunca" | "siempre"
                        | "yo" | "tu" | "el" | "ella" | "ellos" | "nosotros" | "como" | "si"
                )
            });
        if !is_clitic_obj_ctx
            && matches!(
                morph.pos,
                WordPos::VerbOther | WordPos::VerbPast | WordPos::VerbIndicative
            )
        {
            return -120;
        }
        if let (Some(g), Some(n)) = (morph.gender, morph.number) {
            let num_ok = n == Number::Both || n == exp_n;
            let gen_ok = g == Gender::Both
                || g == exp_g
                || (allows_tonic_a_fem && morph.tonic_a_fem && exp_n == Number::Sg);
            if gen_ok && num_ok {
                return if morph.pos == WordPos::VerbParticiple {
                    20
                } else {
                    45
                };
            }
            if !gen_ok || !num_ok {
                return -140;
            }
        } else if let Some(n) = morph.number {
            if n != Number::Both && n != exp_n {
                return -120;
            }
        }
        return 0;
    }

    // 5. Triggers de infinitivo (`para`, `sin`, `al`, `puedes`, `podría`, `debería`, `hay que`, `voy a`, `acabo de`).
    let expects_infinitive = matches!(
        p1_fold.as_str(),
        "para" | "sin" | "al" | "puedes" | "puede" | "puedo" | "podemos" | "podria" | "podrias"
            | "podriamos" | "podrian" | "podre" | "podra" | "quiero" | "quieres" | "quiere"
            | "queremos" | "queria" | "quisiera" | "necesito" | "necesitas" | "necesita"
            | "necesitamos" | "necesitaba" | "debe" | "debes" | "debo" | "debemos" | "deberia"
            | "deberias" | "deberiamos" | "deberian" | "suele" | "suelo" | "suelen" | "solia"
            | "preferiria" | "intenta" | "intento" | "intentar" | "evitar" | "lograr" | "logra"
            | "permite" | "conviene"
    ) || (p1_fold == "a"
        && prev2.is_some_and(|p2| {
            matches!(
                fold_spanish(p2).as_str(),
                "voy" | "vas" | "va" | "vamos" | "van" | "iba" | "ibamos" | "iban" | "vuelve"
                    | "vuelvo" | "volvio" | "volver" | "empieza" | "empiezo" | "empezo" | "empezar"
                    | "comienza" | "comenzar" | "ayuda" | "ayudar" | "aprender" | "llegar" | "pasar"
            )
        }))
        || (p1_fold == "que"
            && prev2.is_some_and(|p2| {
                matches!(
                    fold_spanish(p2).as_str(),
                    "hay" | "habia" | "habra" | "habria" | "tengo" | "tienes" | "tiene"
                        | "tenemos" | "tienen" | "tenia" | "tendre" | "tendra" | "tendria"
                )
            }))
        || (p1_fold == "de"
            && prev2.is_some_and(|p2| {
                matches!(
                    fold_spanish(p2).as_str(),
                    "antes" | "despues" | "trata" | "trato" | "tratar" | "deja" | "dejo" | "dejar"
                        | "acaba" | "acabo" | "acabamos" | "acaban" | "termina" | "termino"
                        | "terminar" | "capaz" | "forma" | "manera" | "hora" | "ganas"
                )
            }));

    if expects_infinitive {
        return match morph.pos {
            WordPos::VerbInf => 40,
            WordPos::VerbSubj => -60,
            _ => 0,
        };
    }

    // 5b. Perífrasis progresivas ES (`está`, `están`, `estoy`, `estaba`, `estará`, `sigue`, `anda`, `lleva`, `viene`).
    // Nota: `esta` (sin tilde) es demostrativo femenino y se maneja arriba en determinantes.
    let is_es_estar_prog = matches!(
        p1_low.as_str(),
        "está" | "están" | "estás" | "esté" | "estén" | "estés" | "estoy" | "estamos"
            | "estaba" | "estaban" | "estabas" | "estábamos" | "estuve" | "estuvo"
            | "estuvimos" | "estuvieron" | "estaré" | "estará" | "estarán" | "estaría"
            | "estarían"
    );
    let is_es_other_prog = matches!(
        p1_low.as_str(),
        "sigo" | "sigue" | "siguen" | "sigues" | "seguimos" | "seguía" | "seguia"
            | "anda" | "andan" | "llevo" | "lleva" | "llevamos" | "llevan"
            | "viene" | "vienen" | "continúa" | "continúan"
    );
    if is_es_estar_prog || is_es_other_prog {
        if cand_fold == "a" || morph.pos == WordPos::CliticOrAdv {
            return 0;
        }
        if morph.pos == WordPos::VerbGerund {
            return 55;
        }
        let allows_adj_participle =
            matches!(p1_low.as_str(), "está" | "están" | "estaba" | "estaban" | "estoy" | "estamos");
        if allows_adj_participle
            && (morph.pos == WordPos::VerbParticiple
                || crate::predictive::morphology::is_es_participle(&cand_low))
        {
            return 30;
        }
        if matches!(
            morph.pos,
            WordPos::VerbInf | WordPos::VerbIndicative | WordPos::VerbImperative
        ) || crate::predictive::morphology::is_es_indicative_or_imperative(&cand_fold)
        {
            return -120;
        }
    }

    // 5c. Tiempos compuestos ES (`ha`, `han`, `hemos`, `había`, `habían`, `habrá`, `habrían`, `haya`, `hayan`),
    //     más desambiguación explícita de homógrafos `has` (`has roto` vs `has broken`) y `he` (`he hecho` vs `he compiles`/`can he appear`).
    let p2_fold = prev2.map(|p2| fold_spanish(&p2.to_lowercase()));
    let p2_low_ascii = prev2.map(|p2| p2.to_ascii_lowercase());
    let prev2_is_es_he_cue = p2_fold.as_deref().is_some_and(|p2| {
        matches!(
            p2,
            "ya" | "tu" | "yo" | "no" | "que" | "te" | "lo" | "la" | "le" | "nos" | "se"
                | "nunca" | "siempre"
        )
    });
    let prev2_is_es_has_cue = prev2_is_es_he_cue || p2_fold.as_deref() == Some("me");
    let prev2_is_en_modal_or_do = p2_low_ascii.as_deref().is_some_and(|p2| {
        matches!(
            p2,
            "can" | "could" | "should" | "would" | "will" | "must"
                | "does" | "did" | "doesn't" | "doesnt" | "didn't" | "didnt"
        )
    });
    let prev2_is_en_has_cue = p2_low_ascii.as_deref().is_some_and(|p2| {
        matches!(
            p2,
            "it" | "this" | "that" | "he" | "she" | "who" | "which" | "there"
                | "already" | "just" | "still" | "never"
        )
    });
    let cand_is_es_verb_form = crate::predictive::morphology::is_es_participle(&cand_low)
        || crate::predictive::morphology::is_es_gerund(&cand_low)
        || crate::predictive::morphology::is_es_indicative_or_imperative(&cand_fold)
        || crate::predictive::morphology::is_es_known_infinitive(&cand_fold)
        || !cand_low.is_ascii();
    if p1_low == "has" && prev2_is_en_has_cue && !has_es_open_punct {
        if cand_is_es_verb_form && !crate::predictive::morphology::is_en_participle(&cand_low) {
            return -120;
        }
    }
    let is_es_haber_strict = matches!(
        p1_low.as_str(),
        "ha" | "han" | "hemos" | "había" | "habia" | "habías" | "habíamos" | "habían" | "habian"
            | "habré" | "habrás" | "habrá" | "habra" | "habremos" | "habrán" | "habran"
            | "habría" | "habria" | "habrías" | "habríamos" | "habrían" | "habrian"
            | "haya" | "hayas" | "hayamos" | "hayan"
            | "hubiera" | "hubieras" | "hubiéramos" | "hubieran" | "hubiese" | "hubiesen"
    );
    let is_es_has_ctx = p1_low == "has"
        && !prev2_is_en_has_cue
        && (has_es_open_punct || prev2_is_es_has_cue || cand_is_es_verb_form);
    let is_es_he_ctx = p1_low == "he"
        && !prev2_is_en_modal_or_do
        && (has_es_open_punct || prev2_is_es_he_cue || cand_is_es_verb_form);
    if is_es_haber_strict || is_es_has_ctx || is_es_he_ctx {
        if matches!(cand_fold.as_str(), "de" | "que" | "no" | "ya" | "sido" | "estado" | "podido")
            || morph.pos == WordPos::CliticOrAdv
        {
            return 0;
        }
        if morph.pos == WordPos::VerbParticiple
            || crate::predictive::morphology::is_es_participle(&cand_low)
        {
            return 55;
        }
        if matches!(
            morph.pos,
            WordPos::VerbInf | WordPos::VerbGerund | WordPos::VerbIndicative | WordPos::VerbImperative
        ) || crate::predictive::morphology::is_es_indicative_or_imperative(&cand_fold)
            || crate::predictive::morphology::is_es_known_infinitive(&cand_fold)
        {
            return -120;
        }
        // En contexto explícito ES (`ya has `, `lo has `, `me has `, `¿has `, `ya he `, `ha `), jamás caer a `english_grammar_score`
        // (evita que `ya has broken` o `¿has broken` obtengan +50 por regla EN).
        let explicit_es_cue = is_es_haber_strict
            || has_es_open_punct
            || (p1_low == "has" && prev2_is_es_has_cue)
            || (p1_low == "he" && prev2_is_es_he_cue);
        if explicit_es_cue {
            if crate::predictive::morphology::is_en_participle(&cand_low) {
                return -120;
            }
            return 0;
        }
    }

    // 5d. Coherencia de tiempo verbal, modo (condicional/subjuntivo imperfecto), persona sujeto-verbo y voz pasiva ES.
    let tense_sc = tense::spanish_tense_score(
        prev2,
        &p1_low,
        &p1_fold,
        candidate,
        &cand_low,
        &cand_fold,
    );
    if tense_sc != 0 {
        return tense_sc;
    }

    // 6. Reglas gramaticales en inglés (no colisionan con español; manejan `a`/`an` fonético,
    //    singular/plural, modales+infinitivo, gerundios/participios y concordancia sujeto-verbo).
    english_grammar_score(prev2, prev1, candidate)
}

/// Alias explícito bilingüe (ES + EN) para puntuar concordancia gramatical.
pub fn bilingual_grammar_score(prev2: Option<&str>, prev1: &str, candidate: &str) -> i32 {
    spanish_grammar_score(prev2, prev1, candidate)
}
