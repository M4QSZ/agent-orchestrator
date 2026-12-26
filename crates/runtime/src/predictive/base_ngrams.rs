//! N-gramas base embebidos ES/EN (`$0`, 0 disco, 0 red, `<0.05 ms`).
//!
//! Permiten predicciones naturales desde el día 1 (*cold start*) sin depender de que el
//! usuario haya repetido la frase `count >= 2` veces. Se rankean estrictamente por debajo
//! del Markov personal (`310`), inflexión verbal (`295`), `mid_clause` (`280`), dominio (`265`)
//! y vocabulario contextual (`255`), pero por encima del curado genérico (`150`).

use crate::autocomplete_usage::fold_spanish;
use crate::predictive::spanish_grammar::bilingual_grammar_score;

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
];

/// Trigramas base `(prev2, prev1, continuation)` en inglés (dev + conversación).
const BASE_TRIGRAMS_EN: &[(&str, &str, &str)] = &[
    ("add", "unit", "tests"),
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
    ("explain", "how it works"),
    ("fix", "the error"),
    ("has", "broken"),
    ("have", "changed"),
    ("is", "failing"),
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
        let is_es = looks_spanish_pair(prev2_orig, prev1_orig);
        let is_en = looks_english_pair(prev2_orig, prev1_orig);
        let is_homograph = matches!(p1.as_str(), "he" | "has");
        let (tri_banks, bi_banks): (&[&[(&str, &str, &str)]], &[&[(&str, &str)]]) =
            if is_en && !is_es {
                (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
            } else if is_es && !is_en {
                (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
            } else if is_homograph {
                if prefer_spanish {
                    (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
                } else {
                    (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
                }
            } else if prefer_spanish {
                (&[BASE_TRIGRAMS_ES, BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_ES, BASE_BIGRAMS_EN])
            } else {
                (&[BASE_TRIGRAMS_EN, BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_EN, BASE_BIGRAMS_ES])
            };

        if let Some(ref p2_k) = p2 {
            for bank in tri_banks {
                for &(t2, t1, cont) in *bank {
                    if eq_folded(t2, p2_k)
                        && eq_folded(t1, &p1)
                        && passes_grammar_guard(prev2_raw, prev1_raw, cont)
                    {
                        return Some(cont.to_string());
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
                } else {
                    eq_folded(t1, &p1)
                };
                if matches_key && passes_grammar_guard(prev2_raw, prev1_raw, cont) {
                    return Some(cont.to_string());
                }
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
    if partial_chars < 2 || !partial.chars().all(|c| c.is_alphabetic()) {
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
    let is_es = looks_spanish_pair(prev2_orig, prev1_orig);
    let is_en = looks_english_pair(prev2_orig, prev1_orig);
    let is_homograph = matches!(p1.as_str(), "he" | "has");
    let (tri_banks, bi_banks): (&[&[(&str, &str, &str)]], &[&[(&str, &str)]]) =
        if is_en && !is_es {
            (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
        } else if is_es && !is_en {
            (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
        } else if is_homograph {
            if prefer_spanish {
                (&[BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_ES])
            } else {
                (&[BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_EN])
            }
        } else if prefer_spanish {
            (&[BASE_TRIGRAMS_ES, BASE_TRIGRAMS_EN], &[BASE_BIGRAMS_ES, BASE_BIGRAMS_EN])
        } else {
            (&[BASE_TRIGRAMS_EN, BASE_TRIGRAMS_ES], &[BASE_BIGRAMS_EN, BASE_BIGRAMS_ES])
        };

    if let Some(ref p2_k) = p2 {
        for bank in tri_banks {
            for &(t2, t1, cont) in *bank {
                if eq_folded(t2, p2_k) && eq_folded(t1, &p1) {
                    let cont_fold = fold_spanish(&cont.to_lowercase());
                    if cont_fold.starts_with(&partial_fold)
                        && cont.chars().count() > partial_chars
                        && passes_grammar_guard(prev2_raw, prev1_raw, cont)
                    {
                        let sfx: String = cont.chars().skip(partial_chars).collect();
                        if !sfx.is_empty() {
                            return Some(sfx);
                        }
                    }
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
            } else {
                eq_folded(t1, &p1)
            };
            if matches_key {
                let cont_fold = fold_spanish(&cont.to_lowercase());
                if cont_fold.starts_with(&partial_fold)
                    && cont.chars().count() > partial_chars
                    && passes_grammar_guard(prev2_raw, prev1_raw, cont)
                {
                    let sfx: String = cont.chars().skip(partial_chars).collect();
                    if !sfx.is_empty() {
                        return Some(sfx);
                    }
                }
            }
        }
    }
    None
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
}
