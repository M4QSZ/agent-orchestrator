use super::*;

/// Detecta automáticamente si el borrador actual está en español o inglés (priorizando siempre
/// las palabras que el usuario está escribiendo sobre el idioma de la interfaz).
/// Strips fenced code blocks (```` ```...``` ````) and inline backtick spans (`` `...` ``)
/// so English code, compiler errors, or identifiers inside an assistant reply never flip
/// a Spanish UI/draft into English mode.
fn strip_code_spans_for_lang_detect(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(1_200));
    let mut in_fence = false;
    for line in text.lines() {
        if out.len() >= 1_200 {
            break;
        }
        let t = line.trim_start();
        if t.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut in_inline = false;
        for ch in line.chars() {
            if ch == '`' {
                in_inline = !in_inline;
                out.push(' ');
            } else if !in_inline {
                out.push(ch);
            }
            if out.len() >= 1_200 {
                break;
            }
        }
        out.push(' ');
    }
    out
}

/// Returns `true` when a single word belongs to English-only vocabulary (full 39k/53k lexicons)
/// or carries clear English-only morphological suffixes, excluding shared tech loanwords/code.
pub fn is_likely_english_only_word(word: &str) -> bool {
    crate::predictive::is_english_only_prose_word(word)
}

/// Returns `true` when a single- or multi-word candidate suffix clearly reads as English prose
/// rather than Spanish (used to stop English Markov/history habits from hijacking Spanish drafts).
pub fn is_likely_english_prose(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.chars().any(|c| {
        matches!(
            c,
            '¿' | '¡' | 'ñ' | 'Ñ' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú'
        )
    }) {
        return false;
    }
    let mut en_prose = 0i32;
    let mut es_prose = 0i32;
    let mut prev_low = String::new();
    for raw in trimmed.split_whitespace().take(10) {
        let clean = clean_word_token(raw);
        let cur_low = clean.to_ascii_lowercase();
        if clean.len() < 2 {
            prev_low = cur_low;
            continue;
        }
        let cli_pair = matches!(
            (prev_low.as_str(), cur_low.as_str()),
            ("cargo", "test" | "check" | "build" | "run" | "clippy" | "fmt")
                | ("git", "status" | "diff" | "commit" | "push" | "pull" | "merge" | "branch")
                | ("npm" | "pnpm" | "yarn" | "bun" | "uv", "run" | "test" | "build" | "install")
                | ("pull", "request" | "requests")
        );
        if !cli_pair && crate::predictive::is_english_only_prose_word(clean) {
            en_prose += 1;
        } else if crate::predictive::is_spanish_only_prose_word(clean) {
            es_prose += 1;
        }
        prev_low = cur_low;
    }
    en_prose >= 1 && en_prose > es_prose
}

/// Returns `true` when a single word belongs to Spanish-only vocabulary (full 53k/39k lexicons)
/// or contains Spanish diacritics/ñ, used to keep English drafts free of Spanish prose.
pub fn is_likely_spanish_only_word(word: &str) -> bool {
    crate::predictive::is_spanish_only_prose_word(word)
}

/// Returns `true` when a single- or multi-word candidate suffix clearly reads as Spanish prose
/// rather than English (used to stop Spanish Markov/history habits from hijacking English drafts).
pub fn is_likely_spanish_prose(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.chars().any(|c| {
        matches!(
            c,
            '¿' | '¡' | 'ñ' | 'Ñ' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú'
        )
    }) {
        return true;
    }
    let mut es_prose = 0i32;
    let mut en_prose = 0i32;
    for raw in trimmed.split_whitespace().take(10) {
        let clean = clean_word_token(raw);
        if clean.len() < 2 {
            continue;
        }
        if crate::predictive::is_spanish_only_prose_word(clean) {
            es_prose += 1;
        } else if crate::predictive::is_english_only_prose_word(clean) {
            en_prose += 1;
        }
    }
    es_prose >= 1 && es_prose > en_prose
}

pub fn detect_draft_prefer_spanish(
    draft: &str,
    last_ai_text: &str,
    ui_prefer_spanish: bool,
) -> bool {
    let trimmed = draft.trim();
    if !trimmed.is_empty() {
        if trimmed.chars().any(|c| {
            matches!(
                c,
                '¿' | '¡' | 'ñ' | 'Ñ' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú'
            )
        }) {
            return true;
        }
        let mut es_hits = 0i32;
        let mut en_hits = 0i32;
        const ES_CUES: &[&str] = &[
            "el", "la", "de", "en", "un", "es", "se", "lo", "te", "nos", "mi", "tu", "ya", "mas",
            "pero", "eso", "asi", "hay", "todo", "todos", "toda", "todas", "bien", "mal",
            "algo", "nada", "poco", "mucho", "mejor", "peor", "entonces", "vale",
            "bueno", "ejemplo", "forma", "tipo", "realmente", "pueda", "ver", "creo", "sabes",
            "idioma", "palabras", "palabra", "frase", "frases", "cuanto", "estara", "vez",
            "menos", "al", "estoy", "tiene", "tienen", "puede", "pueden", "hace",
            "hacen", "va", "van", "vamos", "voy", "fue", "ser", "estar", "saber", "decir",
            "usar", "usa", "pon", "poner", "mete", "meter", "dale", "mira", "deja", "sigue",
            "aqui", "ahi", "alli", "muy", "tampoco", "nunca", "siempre", "todavia", "aun",
            "aunque", "mientras", "sobre", "entre", "hasta", "desde", "cada", "otro", "otra",
            "otros", "otras", "mismo", "misma", "nuevo", "nueva", "nuevas", "nuevos",
            "pequenas", "pequeno", "pequena", "grande", "largo", "corto", "sirve", "verdad",
            "delante", "revisa", "explica", "corrige", "arregla", "agrega", "anade",
            "actualiza", "elimina", "quita", "busca", "muestra", "crea", "haz", "corre",
            "ejecuta", "compila", "verifica", "comprueba", "optimiza", "refactoriza",
            "resume", "continua", "aplica", "revierte", "analiza", "mejora", "cambia",
            "ayudame", "puedes", "quiero", "dame", "dime", "por", "para", "con", "sin",
            "como", "donde", "cuando", "cual", "esto", "esta", "estos", "los", "las", "del",
            "una", "uno", "que", "archivo", "archivos", "cambios", "pruebas", "fallo",
            "problema", "codigo", "paso", "si", "necesito", "mejores", "sistema",
            "prediccion", "texto", "tambien", "sube", "subelo", "arreglalo", "avisas",
            "listo", "ahora", "antes", "despues", "porque", "hacer", "tengo", "tienes",
            "falta", "mejorar", "funciona", "rendimiento", "memoria", "pantalla", "hola",
            "gracias", "perfecto", "claro", "genial", "oye", "lee", "baja", "pasa", "soy",
            "era", "eran", "eres", "somos", "son", "porfa", "buenos", "buenas", "noche",
            "casa", "mundo", "quien", "nadie", "alguien", "casi", "luego", "ademas",
        ];
        // Unambiguous English prose cues (intentionally excludes dev loanwords commonly
        // mixed into Spanish like `build`, `commit`, `push`, `branch`, `test`, `debug`, `code`).
        const EN_CUES: &[&str] = &[
            "fix", "review", "explain", "add", "remove", "delete", "please", "can", "could",
            "would", "should", "what", "why", "how", "where", "when", "which", "who", "if",
            "the", "this", "that", "these", "those", "with", "without", "for", "from", "into",
            "about", "help", "write", "summarize", "continue", "changes", "yes", "don't",
            "doesn't", "didn't", "isn't", "aren't", "wasn't", "weren't", "haven't", "hasn't",
            "hadn't", "wouldn't", "couldn't", "shouldn't", "can't", "won't", "it's", "i'm",
            "let's", "we're", "you're", "they're", "that's", "there's", "here's", "what's",
            "who's", "i've", "i'll", "i'd", "you've", "you'll", "we've", "we'll", "they've",
            "they'll", "it", "is", "am", "hi", "hello", "thanks", "sorry", "my", "she", "her",
            "him", "them", "compile", "optimize", "refactor", "running", "you", "your", "our",
            "they", "their", "there", "here", "have", "been", "are", "was", "were", "will",
            "does", "did", "not", "but", "and", "just", "also", "only", "still", "need", "want",
            "make", "sure", "actually", "really", "maybe", "example", "phrase", "words",
            "language", "better", "faster", "cleaner", "trying", "working", "getting", "looking",
            "using", "going", "think", "know", "see", "give", "take", "put", "let", "try",
            "tell", "show", "check", "instead", "problem", "problems", "project", "file",
            "files", "failing", "broken", "verify", "update", "create", "looks", "seems",
            "because", "although", "while", "always", "never", "already", "before", "after",
            "between", "under", "over", "every", "other", "another", "same", "new", "small",
            "short", "long", "least", "ahead",
        ];
        let ends_with_space = draft.ends_with(char::is_whitespace);
        let words: Vec<&str> = trimmed.split_whitespace().take(12).collect();
        let last_idx = words.len().saturating_sub(1);
        for (idx, raw_tok) in words.iter().enumerate() {
            let clean = clean_word_token(raw_tok);
            let tok = fold_spanish(clean);
            let tok_chars = tok.chars().count();
            if tok_chars < 2 {
                continue;
            }
            let is_incomplete_tail = !ends_with_space && idx == last_idx;
            let in_es_cue = ES_CUES.contains(&tok.as_str());
            let in_en_cue = EN_CUES.contains(&tok.as_str());
            // Never let a short incomplete prefix (e.g. `arr`, `car`, `pan`, `for`, `men`, `has`)
            // hijack the user's UI language before they finish typing the word, but DO count
            // unmistakable >=4-char cues (`hola`, `oye`, `vale`, `hello`) with zero opposite-lang prefix.
            let allow_tail_cue = !is_incomplete_tail
                || tok_chars >= 5
                || (tok_chars == 4
                    && ((in_es_cue
                        && !in_en_cue
                        && !crate::predictive::en_lexicon::has_prefix(&tok))
                        || (in_en_cue
                            && !in_es_cue
                            && !crate::predictive::es_lexicon::has_prefix(&tok))));
            if allow_tail_cue {
                if in_es_cue {
                    es_hits += 2;
                }
                if in_en_cue {
                    en_hits += 2;
                }
            }
            if !in_es_cue && !in_en_cue && (!is_incomplete_tail && tok_chars >= 3 || tok_chars >= 6) {
                if crate::predictive::is_spanish_only_prose_word(clean) {
                    es_hits += 1;
                } else if crate::predictive::is_english_only_prose_word(clean) {
                    en_hits += 1;
                }
            }
        }
        if es_hits == en_hits
            && words.len() == 1
            && let Some(last) = words.last()
        {
            let folded_last = fold_spanish(clean_word_token(last));
            if folded_last.chars().count() >= 5 {
                let both_lexicons = crate::predictive::es_lexicon::has_prefix(&folded_last)
                    && crate::predictive::en_lexicon::has_prefix(&folded_last);
                if !both_lexicons {
                    let es_p = ES_CUES.iter().any(|w| w.starts_with(&folded_last));
                    let en_p = EN_CUES.iter().any(|w| w.starts_with(&folded_last));
                    if es_p && !en_p {
                        es_hits += 1;
                    } else if en_p && !es_p {
                        en_hits += 1;
                    }
                }
            }
        }
        if es_hits != en_hits {
            return es_hits > en_hits;
        }
        // When a non-empty draft already has tied native signals, keep the configured UI language.
        if es_hits > 0 {
            return ui_prefer_spanish;
        }
    }
    if !last_ai_text.is_empty() {
        let prose_only = strip_code_spans_for_lang_detect(last_ai_text);
        let ai_low = prose_only.to_lowercase();
        let ai_es_score = [
            "¿",
            " los ",
            " para ",
            " cambios",
            " puedes ",
            " quieres ",
            " esto ",
        ]
        .iter()
        .filter(|&&pat| ai_low.contains(pat))
        .count();
        let ai_en_score = [
            " the ",
            " changes ",
            " would you ",
            " please ",
            " should ",
            " with the ",
        ]
        .iter()
        .filter(|&&pat| ai_low.contains(pat))
        .count();
        // Symmetric UI anchoring: require strong opposite-language prose (and zero native prose)
        // before flipping away from the user's configured UI language.
        let ai_es = if ui_prefer_spanish {
            ai_es_score >= 1
        } else {
            ai_es_score >= 2 && ai_en_score == 0
        };
        let ai_en = if ui_prefer_spanish {
            ai_en_score >= 2 && ai_es_score == 0
        } else {
            ai_en_score >= 1
        };
        if ai_es != ai_en {
            return ai_es;
        }
    }
    ui_prefer_spanish
}
