//! N-gramas base embebidos ES/EN (`$0`, 0 disco, 0 red, `<0.05 ms`).
//!
//! cockpit-size: Embedded static ES/EN cold-start ngram tables and unit tests kept together for cohesive lookup maintenance.
//!
//! Permiten predicciones naturales desde el día 1 (*cold start*) sin depender de que el
//! usuario haya repetido la frase `count >= 2` veces. Se rankean estrictamente por debajo
//! del Markov personal (`310`), inflexión verbal (`295`), `mid_clause` (`280`), dominio (`265`)
//! y vocabulario contextual (`255`), pero por encima del curado genérico (`150`).

use crate::autocomplete_usage::fold_spanish;
use crate::predictive::en_lexicon::{
    lookup_extended_bigram_candidates as lookup_en_extended_bigram_candidates,
    lookup_extended_trigram_candidates as lookup_en_extended_trigram_candidates,
};
use crate::predictive::es_lexicon::{
    lookup_extended_bigram_candidates, lookup_extended_trigram_candidates,
};
use crate::predictive::spanish_grammar::{
    bilingual_grammar_score, english_sentence_tense_coherence, sentence_tense_coherence,
};

/// Trigramas base `(prev2, prev1, continuation)` en español (dev + conversación).
const BASE_TRIGRAMS_ES: &[(&str, &str, &str)] = &[
    ("antes", "de", "editar"),
    ("arregla", "el", "error"),
    ("busca", "donde", "se"),
    ("cambios", "y", "corre"),
    ("como", "puedo", "arreglar"),
    ("como", "puedo", "hacer"),
    ("compila", "y", "corre"),
    ("corre", "los", "tests"),
    ("corrige", "el", "error"),
    ("crea", "un", "plan"),
    ("de", "los", "cambios"),
    ("el", "error", "en"),
    ("en", "este", "archivo"),
    ("en", "el", "codigo"),
    ("es", "que", "no"),
    ("esta", "compilando", "en"),
    ("esta", "corriendo", "el"),
    ("esta", "fallando", "en"),
    ("hay", "que", "corregir"),
    ("hay", "que", "revisar"),
    ("lo", "que", "pasa"),
    ("los", "cambios", "y"),
    ("necesito", "que", "revises"),
    ("no", "esta", "funcionando"),
    ("no", "puedo", "compilar"),
    ("se", "esta", "corriendo"),
    ("servidor", "esta", "corriendo"),
    ("ya", "esta", "listo"),
    ("todavia", "esta", "fallando"),
    ("para", "que", "funcione"),
    ("para", "que", "pase"),
    ("paso", "a", "paso"),
    ("por", "que", "falla"),
    ("por", "que", "no"),
    ("puedes", "revisar", "el"),
    ("quiero", "que", "arregles"),
    ("revisa", "el", "diff"),
    ("revisa", "los", "cambios"),
    ("sigue", "fallando", "en"),
    ("sin", "romper", "nada"),
    ("si", "quieres", "que"),
    ("vamos", "a", "revisar"),
    ("verifica", "que", "pase"),
    ("verifica", "que", "compila"),
    ("voy", "a", "revisar"),
    ("y", "corre", "los"),
    ("y", "verifica", "que"),
    // Frases cotidianas y conversacionales en español (2–4 palabras por delante)
    ("a", "ver", "si funciona bien"),
    ("al", "menos", "una frase por delante"),
    ("ahora", "mismo", "está funcionando así"),
    ("como", "hago", "para mejorar esto"),
    ("creo", "que", "es mejor hacerlo así"),
    ("de", "esta", "forma queda más claro"),
    ("de", "hecho", "podemos mejorarlo"),
    ("en", "cuanto", "estará listo esto"),
    ("en", "este", "caso conviene"),
    ("en", "vez", "de hacerlo así"),
    ("hay", "alguna", "forma de mejorar"),
    ("lo", "que", "quiero es que"),
    ("mas", "o", "menos cuánto tarda"),
    ("me", "gustaria", "que sea más fluido"),
    ("no", "hay", "forma de mejorar"),
    ("no", "me", "deja hacer esto"),
    ("no", "se", "si conviene cambiar"),
    ("para", "ver", "si realmente sirve"),
    ("parece", "que", "falta ajustar esto"),
    ("por", "ejemplo", "si quiero hacer"),
    ("que", "pasa", "si cambiamos esto"),
    ("se", "puede", "mejorar todavía más"),
    ("si", "tengo", "el idioma en español"),
    ("sin", "tener", "que escribirlo todo"),
    ("tengo", "un", "problema con esto"),
    ("tengo", "una", "duda sobre esto"),
    ("tiene", "sentido", "hacerlo de esta forma"),
    ("todavia", "no", "está listo"),
    ("vale", "entonces", "aplica los cambios"),
];

/// Bigramas base `(prev1, continuation)` en español.
const BASE_BIGRAMS_ES: &[(&str, &str)] = &[
    ("actualiza", "la implementacion"),
    ("agrega", "pruebas unitarias"),
    ("analiza", "la causa"),
    ("arregla", "el error"),
    ("arreglando", "el fallo"),
    ("busca", "donde esta"),
    ("cambia", "el comportamiento"),
    ("compila", "y prueba"),
    ("compilando", "el proyecto"),
    ("corre", "los tests"),
    ("corriendo", "los tests"),
    ("corrige", "el error"),
    ("corrigiendo", "el bug"),
    ("crea", "un test"),
    ("elimina", "el codigo"),
    ("está", "fallando"),
    ("está", "corriendo"),
    ("estaba", "probando"),
    ("estoy", "revisando"),
    ("explica", "como funciona"),
    ("falla", "al compilar"),
    ("fallando", "al compilar"),
    ("ha", "roto"),
    ("has", "probado"),
    ("he", "probado"),
    ("hemos", "resuelto"),
    ("implementa", "la solucion"),
    ("mejora", "el rendimiento"),
    ("muestra", "el diff"),
    ("necesito", "arreglar esto"),
    ("optimiza", "el rendimiento"),
    ("para", "evitar errores"),
    ("por", "que falla"),
    ("puedes", "explicar esto"),
    ("quiero", "probar esto"),
    ("refactoriza", "este modulo"),
    ("resume", "los cambios"),
    ("revisa", "los cambios"),
    ("sigue", "fallando"),
    ("sin", "romper nada"),
    ("verifica", "los tests"),
    ("voy", "a probar"),
    // Bigramas conversacionales de frase corta por delante
    ("ahora", "mismo está funcionando"),
    ("aunque", "todavía falta probarlo"),
    ("bueno", "entonces vamos a probarlo"),
    ("creo", "que es mejor así"),
    ("cuanto", "tarda en terminar"),
    ("dame", "una versión más corta"),
    ("deberia", "funcionar sin errores"),
    ("dime", "si falta algo más"),
    ("entonces", "aplica los cambios"),
    ("falta", "agregar pruebas y verificar"),
    ("necesito", "que revises esto"),
    ("parece", "que falta ajustar esto"),
    ("pero", "todavía no funciona bien"),
    ("porque", "no respeta el contexto"),
    ("realmente", "funciona como esperamos"),
    ("sabes", "cómo mejorar esto"),
    ("siempre", "que sea posible"),
    ("solo", "falta verificar los tests"),
    ("tambien", "mejora esta parte"),
    ("tengo", "un problema con esto"),
    ("tipo", "que pueda predecir una frase"),
    ("todavia", "no está listo"),
    ("vale", "entonces hazlo así"),
];

/// Trigramas base `(prev2, prev1, continuation)` en inglés (dev + conversación).
const BASE_TRIGRAMS_EN: &[(&str, &str, &str)] = &[
    ("add", "unit", "tests"),
    ("add", "an", "error check"),
    ("and", "run", "the"),
    ("before", "making", "changes"),
    ("check", "if", "there"),
    ("explain", "how", "this"),
    ("find", "the", "root"),
    ("fix", "the", "error"),
    ("fix", "the", "failing"),
    ("how", "do", "i"),
    ("how", "do", "we"),
    ("if", "there", "are"),
    ("is", "still", "failing"),
    ("is", "this", "failing"),
    ("it", "is", "failing"),
    ("make", "sure", "all"),
    ("please", "fix", "the"),
    ("review", "the", "changes"),
    ("run", "the", "tests"),
    ("show", "the", "diff"),
    ("summarize", "the", "changes"),
    ("sure", "all", "tests"),
    ("there", "are", "any"),
    ("update", "the", "tests"),
    ("what", "is", "causing"),
    ("why", "is", "this"),
    ("without", "breaking", "anything"),
    ("without", "breaking", "existing"),
    // Everyday conversational & phrase-ahead English trigrams (2–4 words ahead)
    ("at", "least", "a full phrase ahead"),
    ("does", "it", "make sense to"),
    ("for", "example", "if we change this"),
    ("how", "can", "i improve this"),
    ("how", "long", "will it take"),
    ("i", "have", "a question about"),
    ("i", "think", "it is better to"),
    ("i", "would", "like it to work"),
    ("in", "this", "case it should"),
    ("instead", "of", "doing it manually"),
    ("is", "there", "any way to improve"),
    ("it", "seems", "like this still needs"),
    ("let", "me", "know when it's ready"),
    ("more", "or", "less how long"),
    ("right", "now", "it is working like"),
    ("the", "problem", "is that it ignores"),
    ("to", "see", "if it actually works"),
    ("what", "happens", "if we change this"),
    ("what", "i", "want is for it"),
    ("without", "having", "to type everything"),
];

/// Bigramas base `(prev1, continuation)` en inglés.
const BASE_BIGRAMS_EN: &[(&str, &str)] = &[
    ("add", "unit tests"),
    ("are", "failing"),
    ("avoid", "breaking anything"),
    ("before", "editing"),
    ("build", "and test"),
    ("building", "the project"),
    ("can", "you check"),
    ("check", "the logs"),
    ("compile", "without warnings"),
    ("compiling", "with errors"),
    ("debug", "this issue"),
    ("didn't", "work as expected"),
    ("doesn't", "work as expected"),
    ("don't", "know if this works"),
    ("explain", "how it works"),
    ("fix", "the error"),
    ("has", "broken"),
    ("have", "changed"),
    ("i'm", "trying to fix this"),
    ("is", "failing"),
    ("isn't", "working right now"),
    ("it's", "still failing"),
    ("let's", "check the diff"),
    ("that's", "why it fails"),
    ("we're", "still seeing this"),
    ("you're", "right let's fix it"),
    ("it", "compiles"),
    ("it", "fails"),
    ("keep", "it minimal"),
    ("make", "sure"),
    ("optimize", "performance"),
    ("refactor", "this code"),
    ("review", "the diff"),
    ("run", "the tests"),
    ("running", "the tests"),
    ("should", "pass"),
    ("still", "failing"),
    ("summarize", "the changes"),
    ("verify", "all tests"),
    ("was", "fixed"),
    ("why", "is this failing"),
    ("without", "breaking anything"),
    // Everyday conversational phrase-ahead English bigrams
    ("actually", "works as expected"),
    ("although", "it still needs testing"),
    ("because", "it ignores the context"),
    ("maybe", "we can make it faster"),
    ("really", "works in both languages"),
    ("probably", "needs a quick fix"),
    ("however", "it still needs tests"),
    ("please", "check and verify this"),
    ("trying", "to make this work cleanly"),
];

fn looks_english_pair(prev2: Option<&str>, prev1: &str) -> bool {
    const EN_TOKENS: &[&str] = &[
        "the", "is", "are", "was", "were", "have", "had", "can", "could", "should",
        "would", "will", "must", "does", "did", "doesn't", "didn't", "if", "and", "but",
        "so", "because", "she", "not", "tell", "why", "how", "what", "when", "where",
        "who", "which", "already", "just", "never",
        "fix", "run", "review", "check", "add", "make", "sure", "without", "before",
        "after", "with", "this", "that", "these", "those", "it", "they", "we", "you",
        "there", "please", "still", "failing", "running", "building", "compiling", "debug",
        "refactor", "optimize", "verify", "update", "summarize", "explain", "show", "build",
        "compile", "avoid", "keep",
    ];
    const ES_TOKENS: &[&str] = &[
        "ya", "tu", "tú", "yo", "lo", "te", "le", "nos", "se", "nunca", "siempre", "el", "la",
        "los", "las", "un", "una", "esta", "está", "están", "estoy", "estaba", "esté", "sigue",
        "por", "que", "qué", "como", "cómo", "para", "sin", "con", "hay", "voy", "vamos",
        "revisa", "arregla", "corrige", "corre", "compila", "verifica", "explica", "resume",
        "agrega", "añade", "busca", "muestra", "crea", "elimina", "cambia", "falla", "fallando",
        "corriendo", "compilando", "no", "si", "sí", "quiero", "necesito", "puedes", "antes",
        "después", "despues", "ha", "han", "hemos",
    ];
    let p1 = crate::predictive::spanish_grammar::strip_opening_punct(prev1).to_lowercase();
    let p1_f = fold_spanish(&p1);
    let p2_f = prev2.map(|s| {
        fold_spanish(&crate::predictive::spanish_grammar::strip_opening_punct(s).to_lowercase())
    });
    if p1_f == "has" && p2_f.as_deref() == Some("he") {
        return true;
    }
    let mut en_hits = 0i32;
    let mut es_hits = 0i32;
    if EN_TOKENS.contains(&p1_f.as_str()) {
        en_hits += 2;
    }
    if ES_TOKENS.contains(&p1.as_str()) || ES_TOKENS.contains(&p1_f.as_str()) {
        es_hits += 2;
    }
    if let Some(ref p2) = p2_f {
        if EN_TOKENS.contains(&p2.as_str()) {
            en_hits += 1;
        }
        if ES_TOKENS.contains(&p2.as_str()) {
            es_hits += 1;
        }
    }
    en_hits > es_hits
}

fn looks_spanish_pair(prev2: Option<&str>, prev1: &str) -> bool {
    if crate::predictive::spanish_grammar::has_spanish_open_punct(prev1)
        || prev2.is_some_and(crate::predictive::spanish_grammar::has_spanish_open_punct)
    {
        return true;
    }
    const ES_CUES: &[&str] = &[
        "ya", "tu", "tú", "yo", "lo", "te", "le", "nos", "se", "nunca", "siempre", "el", "la",
        "los", "las", "un", "una", "esta", "está", "están", "estoy", "estaba", "esté", "sigue",
        "por", "que", "qué", "como", "cómo", "para", "sin", "con", "hay", "voy", "vamos",
        "revisa", "arregla", "corrige", "corre", "compila", "verifica", "explica", "resume",
        "agrega", "añade", "busca", "muestra", "crea", "elimina", "cambia", "falla", "fallando",
        "corriendo", "compilando", "no", "si", "sí", "quiero", "necesito", "puedes", "antes",
        "después", "despues", "ha", "han", "hemos",
    ];
    let p1 = crate::predictive::spanish_grammar::strip_opening_punct(prev1).to_lowercase();
    let p1_f = fold_spanish(&p1);
    if ES_CUES.contains(&p1.as_str()) || ES_CUES.contains(&p1_f.as_str()) {
        return true;
    }
    prev2.is_some_and(|p2| {
        let p2l = crate::predictive::spanish_grammar::strip_opening_punct(p2).to_lowercase();
        let p2f = fold_spanish(&p2l);
        if p1_f == "has" && p2f == "me" {
            return true;
        }
        ES_CUES.contains(&p2l.as_str()) || ES_CUES.contains(&p2f.as_str())
    })
}

fn passes_grammar_guard(prev2: Option<&str>, prev1: &str, continuation: &str) -> bool {
    let mut p2 = prev2.map(str::to_string);
    let mut p1 = prev1.to_string();
    for tok in continuation.split_whitespace() {
        let g = bilingual_grammar_score(p2.as_deref(), &p1, tok);
        if g <= -80 {
            return false;
        }
        p2 = Some(p1);
        p1 = tok.to_string();
    }
    true
}

#[inline]
fn fold_es_char_ascii(c: char) -> char {
    match c {
        'Á' | 'À' | 'Ä' | 'á' | 'à' | 'ä' => 'a',
        'É' | 'È' | 'Ë' | 'é' | 'è' | 'ë' => 'e',
        'Í' | 'Ì' | 'Ï' | 'í' | 'ì' | 'ï' => 'i',
        'Ó' | 'Ò' | 'Ö' | 'ó' | 'ò' | 'ö' => 'o',
        'Ú' | 'Ù' | 'Ü' | 'ú' | 'ù' | 'ü' => 'u',
        'Ñ' | 'ñ' => 'n',
        other => other.to_ascii_lowercase(),
    }
}

#[inline]
fn eq_folded(a: &str, folded_b: &str) -> bool {
    a.chars().map(fold_es_char_ascii).eq(folded_b.chars().map(fold_es_char_ascii))
}

/// Predicción estadística base en *cold start* para español o inglés.
///
/// - Si `draft` termina en espacio: devuelve la continuación más probable (1–3 palabras).
/// - Si `draft` termina en palabra parcial tras `prev1`: completa esa palabra + 0–2 palabras.
/// - Filtra cada paso con [`bilingual_grammar_score`] (descarta `<= -80`).
pub fn predict_base_ngram(draft: &str, prefer_spanish: bool) -> Option<String> {
    let trimmed_start = draft.trim_start();
    if trimmed_start.is_empty() {
        return None;
    }
    let ends_with_space = draft.ends_with(char::is_whitespace);
    let tokens: Vec<&str> = trimmed_start.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    if ends_with_space {
        let prev1_orig = *tokens.last()?;
        let prev2_orig = (tokens.len() >= 2).then(|| tokens[tokens.len() - 2]);
        let prev1_raw = crate::predictive::spanish_grammar::strip_opening_punct(prev1_orig);
        let prev1_low = prev1_raw.to_lowercase();
        let prev2_raw = prev2_orig.map(crate::predictive::spanish_grammar::strip_opening_punct);
        let p1 = fold_spanish(&prev1_low);
        let p2 = prev2_raw.map(|s| fold_spanish(&s.to_lowercase()));
        let draft_is_es = crate::autocomplete_usage::detect_draft_prefer_spanish(
            trimmed_start,
            "",
            prefer_spanish,
        );
        let is_es = draft_is_es || looks_spanish_pair(prev2_orig, prev1_orig);
        let is_en = !draft_is_es && looks_english_pair(prev2_orig, prev1_orig);
        let is_homograph = matches!(p1.as_str(), "he" | "has");
        let (tri_banks, bi_banks): (&[&[(&str, &str, &str)]], &[&[(&str, &str)]]) =
            if is_en && !draft_is_es {
                (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
            } else if is_es && draft_is_es {
                (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
            } else if is_homograph {
                if draft_is_es {
                    (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
                } else {
                    (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
                }
            } else if draft_is_es {
                (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
            } else {
                (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
            };

        let use_es = std::ptr::eq(tri_banks[0], BASE_TRIGRAMS_ES);
        let passes_tense = |cont: &str| -> bool {
            let first = cont.split_whitespace().next().unwrap_or("");
            if use_es {
                sentence_tense_coherence(&tokens, first) > -80
            } else {
                english_sentence_tense_coherence(&tokens, first) > -80
            }
        };
        if let Some(ref p2_k) = p2 {
            for bank in tri_banks {
                for &(t2, t1, cont) in *bank {
                    if eq_folded(t2, p2_k)
                        && eq_folded(t1, &p1)
                        && passes_grammar_guard(prev2_raw, prev1_raw, cont)
                        && passes_tense(cont)
                    {
                        return Some(cont.to_string());
                    }
                }
            }
            let ext_tris = if use_es {
                lookup_extended_trigram_candidates(p2_k, &p1)
            } else {
                lookup_en_extended_trigram_candidates(p2_k, &p1)
            };
            for cont in ext_tris {
                if passes_grammar_guard(prev2_raw, prev1_raw, cont) && passes_tense(cont) {
                    return Some(cont.clone());
                }
            }
        }
        for bank in bi_banks {
            for &(t1, cont) in *bank {
                let matches_key = if p1.starts_with("est")
                    && (prev1_low.contains('á') || t1.contains('á'))
                {
                    t1 == prev1_low
                        || (prev1_low == "esta"
                            && t1 == "está"
                            && crate::predictive::spanish_grammar::is_esta_verb_context(prev2_raw))
                } else {
                    eq_folded(t1, &p1)
                };
                if matches_key
                    && passes_grammar_guard(prev2_raw, prev1_raw, cont)
                    && passes_tense(cont)
                {
                    return Some(cont.to_string());
                }
            }
        }
        let ext_bis = if use_es {
            lookup_extended_bigram_candidates(&p1)
        } else {
            lookup_en_extended_bigram_candidates(&p1)
        };
        for cont in ext_bis {
            if passes_grammar_guard(prev2_raw, prev1_raw, cont) && passes_tense(cont) {
                return Some(cont.clone());
            }
        }
        return None;
    }

    // Palabra parcial tras al menos 1 palabra previa (`prev1 partial`).
    if tokens.len() < 2 {
        return None;
    }
    let partial = *tokens.last()?;
    let partial_chars = partial.chars().count();
    if partial_chars < 2
        || !partial.chars().any(char::is_alphabetic)
        || !partial.chars().all(|c| c.is_alphabetic() || c == '\'')
    {
        return None;
    }
    let prev1_orig = tokens[tokens.len() - 2];
    let prev2_orig = (tokens.len() >= 3).then(|| tokens[tokens.len() - 3]);
    let prev1_raw = crate::predictive::spanish_grammar::strip_opening_punct(prev1_orig);
    let prev1_low = prev1_raw.to_lowercase();
    let prev2_raw = prev2_orig.map(crate::predictive::spanish_grammar::strip_opening_punct);
    let p1 = fold_spanish(&prev1_low);
    let p2 = prev2_raw.map(|s| fold_spanish(&s.to_lowercase()));
    let partial_fold = fold_spanish(&partial.to_lowercase());
    let draft_is_es = crate::autocomplete_usage::detect_draft_prefer_spanish(
        trimmed_start,
        "",
        prefer_spanish,
    );
    let is_es = draft_is_es || looks_spanish_pair(prev2_orig, prev1_orig);
    let is_en = !draft_is_es && looks_english_pair(prev2_orig, prev1_orig);
    let is_homograph = matches!(p1.as_str(), "he" | "has");
    let (tri_banks, bi_banks): (&[&[(&str, &str, &str)]], &[&[(&str, &str)]]) =
        if is_en && !draft_is_es {
            (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
        } else if is_es && draft_is_es {
            (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
        } else if is_homograph {
            if draft_is_es {
                (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
            } else {
                (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
            }
        } else if draft_is_es {
            (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
        } else {
            (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
        };

    let use_es = std::ptr::eq(tri_banks[0], BASE_TRIGRAMS_ES);
    let prior_tokens = &tokens[..tokens.len().saturating_sub(1)];
    let passes_tense = |cont: &str| -> bool {
        let first = cont.split_whitespace().next().unwrap_or("");
        if use_es {
            sentence_tense_coherence(prior_tokens, first) > -80
        } else {
            english_sentence_tense_coherence(prior_tokens, first) > -80
        }
    };
    if let Some(ref p2_k) = p2 {
        for bank in tri_banks {
            for &(t2, t1, cont) in *bank {
                if eq_folded(t2, p2_k) && eq_folded(t1, &p1) {
                    let cont_fold = fold_spanish(&cont.to_lowercase());
                    if cont_fold.starts_with(&partial_fold)
                        && cont.chars().count() > partial_chars
                        && passes_grammar_guard(prev2_raw, prev1_raw, cont)
                        && passes_tense(cont)
                    {
                        let sfx: String = cont.chars().skip(partial_chars).collect();
                        if !sfx.is_empty() {
                            return Some(sfx);
                        }
                    }
                }
            }
        }
        let ext_tris = if use_es {
            lookup_extended_trigram_candidates(p2_k, &p1)
        } else {
            lookup_en_extended_trigram_candidates(p2_k, &p1)
        };
        for cont in ext_tris {
            let cont_fold = fold_spanish(&cont.to_lowercase());
            if cont_fold.starts_with(&partial_fold)
                && cont.chars().count() > partial_chars
                && passes_grammar_guard(prev2_raw, prev1_raw, cont)
                && passes_tense(cont)
            {
                let sfx: String = cont.chars().skip(partial_chars).collect();
                if !sfx.is_empty() {
                    return Some(sfx);
                }
            }
        }
    }
    for bank in bi_banks {
        for &(t1, cont) in *bank {
            let matches_key = if p1.starts_with("est")
                && (prev1_low.contains('á') || t1.contains('á'))
            {
                t1 == prev1_low
                    || (prev1_low == "esta"
                        && t1 == "está"
                        && crate::predictive::spanish_grammar::is_esta_verb_context(prev2_raw))
            } else {
                eq_folded(t1, &p1)
            };
            if matches_key {
                let cont_fold = fold_spanish(&cont.to_lowercase());
                if cont_fold.starts_with(&partial_fold)
                    && cont.chars().count() > partial_chars
                    && passes_grammar_guard(prev2_raw, prev1_raw, cont)
                    && passes_tense(cont)
                {
                    let sfx: String = cont.chars().skip(partial_chars).collect();
                    if !sfx.is_empty() {
                        return Some(sfx);
                    }
                }
            }
        }
    }
    let ext_bis = if use_es {
        lookup_extended_bigram_candidates(&p1)
    } else {
        lookup_en_extended_bigram_candidates(&p1)
    };
    for cont in ext_bis {
        let cont_fold = fold_spanish(&cont.to_lowercase());
        if cont_fold.starts_with(&partial_fold)
            && cont.chars().count() > partial_chars
            && passes_grammar_guard(prev2_raw, prev1_raw, cont)
            && passes_tense(cont)
        {
            let sfx: String = cont.chars().skip(partial_chars).collect();
            if !sfx.is_empty() {
                return Some(sfx);
            }
        }
    }
    None
}

/// Variante rápida para `lm/mixer.rs` cuando el idioma ya fue detectado (evita re-ejecutar `detect_draft_prefer_spanish`).
pub(crate) fn predict_base_ngram_candidates_for_lang(
    draft: &str,
    draft_is_es: bool,
    limit: usize,
) -> Vec<String> {
    if limit == 0 {
        return Vec::new();
    }
    let trimmed_start = draft.trim_start();
    if trimmed_start.is_empty() {
        return Vec::new();
    }
    let ends_with_space = draft.ends_with(char::is_whitespace);
    let tokens: Vec<&str> = trimmed_start.split_whitespace().collect();
    if tokens.is_empty() || (!ends_with_space && tokens.len() < 2) {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::with_capacity(limit);
    let (prev2_orig, prev1_orig, partial_opt) = if ends_with_space {
        (
            (tokens.len() >= 2).then(|| tokens[tokens.len() - 2]),
            *tokens.last().unwrap_or(&""),
            None,
        )
    } else {
        let partial = *tokens.last().unwrap_or(&"");
        if partial.chars().count() < 2
            || !partial.chars().any(char::is_alphabetic)
            || !partial.chars().all(|c| c.is_alphabetic() || c == '\'')
        {
            return out;
        }
        (
            (tokens.len() >= 3).then(|| tokens[tokens.len() - 3]),
            tokens[tokens.len() - 2],
            Some((partial, fold_spanish(&partial.to_lowercase()))),
        )
    };
    let prev1_raw = crate::predictive::spanish_grammar::strip_opening_punct(prev1_orig);
    let prev2_raw = prev2_orig.map(crate::predictive::spanish_grammar::strip_opening_punct);
    let p1 = fold_spanish(&prev1_raw.to_lowercase());
    let p2 = prev2_raw.map(|s| fold_spanish(&s.to_lowercase()));
    let prior_tokens = if ends_with_space {
        &tokens[..]
    } else {
        &tokens[..tokens.len().saturating_sub(1)]
    };

    let mut push_if_valid = |cont: &str| {
        if out.len() >= limit {
            return;
        }
        if !passes_grammar_guard(prev2_raw, prev1_raw, cont) {
            return;
        }
        let first_w = cont.split_whitespace().next().unwrap_or("");
        let tense_ok = if draft_is_es {
            sentence_tense_coherence(prior_tokens, first_w) > -80
        } else {
            english_sentence_tense_coherence(prior_tokens, first_w) > -80
        };
        if !tense_ok {
            return;
        }
        let cand = if let Some((partial, ref pfold)) = partial_opt {
            let cf = fold_spanish(&cont.to_lowercase());
            let pc = partial.chars().count();
            if !cf.starts_with(pfold) || cont.chars().count() <= pc {
                return;
            }
            cont.chars().skip(pc).collect::<String>()
        } else {
            cont.to_string()
        };
        if !cand.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(&cand)) {
            out.push(cand);
        }
    };

    if let Some(ref p2_k) = p2 {
        let tris = if draft_is_es {
            lookup_extended_trigram_candidates(p2_k, &p1)
        } else {
            lookup_en_extended_trigram_candidates(p2_k, &p1)
        };
        for c in tris {
            push_if_valid(c);
        }
    }
    let bis = if draft_is_es {
        lookup_extended_bigram_candidates(&p1)
    } else {
        lookup_en_extended_bigram_candidates(&p1)
    };
    for c in bis {
        push_if_valid(c);
    }
    out
}

/// Devuelve hasta `limit` continuaciones base (cold-start) ordenadas para ES o EN.
/// Permite a `lm/mixer.rs` inyectar múltiples candidatos con probabilidad decreciente en vez de 1 solo.
pub fn predict_base_ngram_candidates(draft: &str, prefer_spanish: bool, limit: usize) -> Vec<String> {
    if limit == 0 {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::with_capacity(limit);
    if let Some(first) = predict_base_ngram(draft, prefer_spanish) {
        out.push(first);
    }
    if out.len() >= limit {
        return out;
    }
    let trimmed_start = draft.trim_start();
    if trimmed_start.is_empty() {
        return out;
    }
    let draft_is_es = crate::autocomplete_usage::detect_draft_prefer_spanish(
        trimmed_start,
        "",
        prefer_spanish,
    );
    for cand in predict_base_ngram_candidates_for_lang(draft, draft_is_es, limit) {
        if out.len() >= limit {
            break;
        }
        if !out.iter().any(|x| x.eq_ignore_ascii_case(&cand)) {
            out.push(cand);
        }
    }
    out
}

/// Si `draft_before_word` + `completed_word` forma una frase obvia con continuación multi-palabra
/// en los bancos base ES/EN, devuelve `" <continuación>"` (solo si aporta >= 2 palabras o >= 8 chars).
pub fn predict_obvious_phrase_after_word(
    draft_before_word: &str,
    completed_word: &str,
    prefer_spanish: bool,
) -> Option<String> {
    if completed_word.chars().count() < 3 {
        return None;
    }
    let probe = if draft_before_word.trim().is_empty() {
        format!("{completed_word} ")
    } else {
        format!("{} {completed_word} ", draft_before_word.trim_end())
    };
    let cont = predict_base_ngram(&probe, prefer_spanish)?;
    let trimmed = cont.trim();
    if trimmed.contains(' ') && trimmed.chars().count() >= 8 {
        Some(format!(" {trimmed}"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predicts_cold_start_spanish_and_english_ngrams() {
        assert_eq!(predict_base_ngram("por que ", true).as_deref(), Some("falla"));
        assert_eq!(predict_base_ngram("revisa los ", true).as_deref(), Some("cambios"));
        assert_eq!(predict_base_ngram("why is ", false).as_deref(), Some("this"));
        assert_eq!(predict_base_ngram("run the ", false).as_deref(), Some("tests"));
        assert_eq!(
            predict_base_ngram("without breaking ", false).as_deref(),
            Some("anything")
        );
        // Parcial UTF-8 safe
        assert_eq!(predict_base_ngram("revisa los cam", true).as_deref(), Some("bios"));
        assert_eq!(predict_base_ngram("run the te", false).as_deref(), Some("sts"));
    }

    #[test]
    fn respects_draft_language_even_when_prefer_spanish_differs() {
        assert_eq!(predict_base_ngram("why is ", true).as_deref(), Some("this"));
        assert_eq!(predict_base_ngram("revisa los ", false).as_deref(), Some("cambios"));
        // `esta` (sin tilde) nunca debe sugerir gerundios (`fallando`/`corriendo`).
        assert_ne!(predict_base_ngram("esta ", true).as_deref(), Some("fallando"));
        assert_eq!(predict_base_ngram("esta corr", true), None);
        assert_eq!(predict_base_ngram("en esta fa", true), None);
        assert_eq!(predict_base_ngram("Está ", true).as_deref(), Some("fallando"));
        assert_ne!(predict_base_ngram("ya has ", false).as_deref(), Some("broken"));
    }

    #[test]
    fn spanish_ui_anchoring_and_phrase_ahead_predictions() {
        use crate::autocomplete_usage::{
            complete_word_in_context, detect_draft_prefer_spanish, is_likely_english_only_word,
            is_likely_english_prose, suggest_bilingual_continuation,
        };

        // Dev anglicisms inside Spanish prompts stay Spanish.
        assert!(detect_draft_prefer_spanish("haz un commit y push", "", true));
        assert!(detect_draft_prefer_spanish("corre el build y el test", "", true));
        // English code blocks in last_ai_text never override Spanish UI.
        let ai_with_en_code = "Listo.\n```rust\n// fix the changes and check the build\nfn main() {}\n```";
        assert!(detect_draft_prefer_spanish("en cuanto ", ai_with_en_code, true));

        // Strict ES vocabulary isolation: never complete Spanish words into English.
        assert_eq!(
            complete_word_in_context("una pal", "parallel processing", true, false).as_deref(),
            Some("abra")
        );
        assert_eq!(
            complete_word_in_context("una fra", "framework architecture", true, false).as_deref(),
            Some("se")
        );
        assert!(is_likely_english_only_word("framework"));
        assert!(!is_likely_english_only_word("sistema"));
        assert!(is_likely_english_prose("the changes should work without breaking"));
        assert!(!is_likely_english_prose("los cambios y corre los tests"));

        // Multi-word phrase-ahead predictions in everyday Spanish.
        let p1 = predict_base_ngram("por ejemplo ", true).unwrap_or_default();
        assert!(p1.contains(' '), "expected phrase-ahead for 'por ejemplo ', got {p1:?}");
        let p2 = predict_base_ngram("no hay ", true).unwrap_or_default();
        assert!(p2.contains(' '), "expected phrase-ahead for 'no hay ', got {p2:?}");
        let p3 = suggest_bilingual_continuation("para ver si ", "", true, false).unwrap_or_default();
        assert!(p3.contains(' '), "expected phrase-ahead for 'para ver si ', got {p3:?}");
        let p4 = suggest_bilingual_continuation("no hay forma ", "", true, false).unwrap_or_default();
        assert!(p4.contains(' '), "expected phrase-ahead for 'no hay forma ', got {p4:?}");
    }

    #[test]
    fn english_ui_anchoring_isolation_and_phrase_ahead_predictions() {
        use crate::autocomplete_usage::{
            complete_word_in_context, detect_draft_prefer_spanish, is_likely_spanish_only_word,
            is_likely_spanish_prose, suggest_bilingual_continuation,
        };

        // English UI stays English even when last_ai_text has a small Spanish snippet.
        let ai_with_es_code = "Done.\n```\n// revisa los cambios para ver si pasa\n```";
        assert!(!detect_draft_prefer_spanish("for example ", ai_with_es_code, false));
        assert!(!detect_draft_prefer_spanish("what happens if ", "", false));

        // Strict EN vocabulary isolation: never complete an English word into Spanish.
        assert_eq!(
            complete_word_in_context("a short phr", "palabra frase", false, false).as_deref(),
            Some("ase")
        );
        assert!(is_likely_spanish_only_word("predicción"));
        assert!(is_likely_spanish_only_word("rendimiento"));
        assert!(!is_likely_spanish_only_word("performance"));
        assert!(is_likely_spanish_prose("los cambios para verificar que pase"));
        assert!(!is_likely_spanish_prose("the changes and run the tests"));

        // Multi-word phrase-ahead predictions in everyday English.
        let e1 = predict_base_ngram("for example ", false).unwrap_or_default();
        assert!(e1.contains(' '), "expected phrase-ahead for 'for example ', got {e1:?}");
        let e2 = predict_base_ngram("what happens ", false).unwrap_or_default();
        assert!(e2.contains(' '), "expected phrase-ahead for 'what happens ', got {e2:?}");
        let e3 = suggest_bilingual_continuation("to see if ", "", false, false).unwrap_or_default();
        assert!(e3.contains(' '), "expected phrase-ahead for 'to see if ', got {e3:?}");
        let e4 = suggest_bilingual_continuation("without having to ", "", false, false).unwrap_or_default();
        assert!(e4.contains(' '), "expected phrase-ahead for 'without having to ', got {e4:?}");
    }
}
