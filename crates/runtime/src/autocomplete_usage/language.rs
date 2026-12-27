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

/// Returns `true` when a single word belongs to English-only curated vocabulary (not Spanish)
/// or carries clear English-only morphological suffixes, used to keep Spanish drafts from
/// being hijacked by English code/log tokens.
pub fn is_likely_english_only_word(word: &str) -> bool {
    let clean = clean_word_token(word);
    if clean.len() < 3 || !clean.chars().all(char::is_alphabetic) {
        return false;
    }
    if clean.chars().any(|c| !c.is_ascii()) {
        return false;
    }
    let low = clean.to_ascii_lowercase();
    if VOCAB_ES.iter().any(|&w| fold_spanish(w) == low) {
        return false;
    }
    if VOCAB_EN.iter().any(|&w| w == low) {
        return true;
    }
    (low.len() >= 5 && low.ends_with("ing"))
        || (low.len() >= 6 && (low.ends_with("tion") || low.ends_with("ness") || low.ends_with("ment")))
        || (low.len() >= 5 && low.ends_with("ght"))
        || matches!(
            low.as_str(),
            "the" | "this" | "that" | "these" | "those" | "with" | "without" | "from" | "into"
                | "about" | "please" | "would" | "could" | "should" | "which" | "where" | "when"
                | "what" | "why" | "how" | "have" | "been" | "were" | "will" | "does" | "their"
                | "there" | "here" | "your" | "only" | "just" | "also" | "still" | "already"
        )
}

/// Returns `true` when a multi-word candidate suffix clearly reads as English prose rather
/// than Spanish (used to stop English Markov/history habits from hijacking Spanish drafts).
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
    for raw in trimmed.split_whitespace().take(10) {
        let tok = fold_spanish(clean_word_token(raw));
        if tok.len() < 2 {
            continue;
        }
        if matches!(
            tok.as_str(),
            "the" | "this" | "that" | "these" | "those" | "with" | "without" | "from" | "into"
                | "about" | "please" | "would" | "could" | "should" | "which" | "where" | "when"
                | "what" | "why" | "how" | "have" | "been" | "were" | "will" | "does" | "did"
                | "their" | "there" | "your" | "our" | "they" | "doesn't" | "don't" | "can't"
                | "won't" | "it's" | "i'm" | "let's" | "we're" | "and" | "for" | "are" | "was"
                | "not" | "but" | "just" | "also" | "still" | "existing" | "changes" | "working"
                | "failing" | "running" | "passing" | "missing" | "broken"
        ) {
            en_prose += 1;
        }
        if matches!(
            tok.as_str(),
            "el" | "la" | "los" | "las" | "de" | "del" | "en" | "un" | "una" | "para" | "por"
                | "con" | "sin" | "que" | "como" | "donde" | "cuando" | "esto" | "esta" | "ese"
                | "esa" | "pero" | "mas" | "muy" | "todo" | "todos" | "cambios" | "pruebas"
                | "archivo" | "archivos" | "revisa" | "arregla" | "corrige" | "verifica"
                | "mejora" | "funcione" | "funciona" | "falla" | "paso" | "listo" | "ahora"
        ) {
            es_prose += 1;
        }
    }
    en_prose >= 2 && en_prose > es_prose
}

/// Returns `true` when a single word belongs to Spanish-only curated vocabulary (not English)
/// or contains Spanish diacritics/ñ, used to keep English drafts from being hijacked by
/// Spanish conversation tokens.
pub fn is_likely_spanish_only_word(word: &str) -> bool {
    let clean = clean_word_token(word);
    if clean.len() < 3 || !clean.chars().all(char::is_alphabetic) {
        return false;
    }
    if clean.chars().any(|c| {
        matches!(
            c,
            'ñ' | 'Ñ' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' | 'ü' | 'Ü'
        )
    }) {
        return true;
    }
    let low = clean.to_ascii_lowercase();
    if VOCAB_EN.iter().any(|&w| w == low) {
        return false;
    }
    if VOCAB_ES.iter().any(|&w| fold_spanish(w) == low) {
        return true;
    }
    (low.len() >= 6 && (low.ends_with("ando") || low.ends_with("iendo") || low.ends_with("cion")))
        || (low.len() >= 7 && low.ends_with("miento"))
}

/// Returns `true` when a multi-word candidate suffix clearly reads as Spanish prose rather
/// than English (used to stop Spanish Markov/history habits from hijacking English drafts).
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
        let tok = fold_spanish(clean_word_token(raw));
        if tok.len() < 2 {
            continue;
        }
        if matches!(
            tok.as_str(),
            "el" | "la" | "los" | "las" | "de" | "del" | "en" | "un" | "una" | "para" | "por"
                | "con" | "sin" | "que" | "como" | "donde" | "cuando" | "esto" | "esta" | "ese"
                | "esa" | "pero" | "mas" | "muy" | "todo" | "todos" | "cambios" | "pruebas"
                | "archivo" | "archivos" | "revisa" | "arregla" | "corrige" | "verifica"
                | "mejora" | "funcione" | "funciona" | "falla" | "paso" | "listo" | "ahora"
                | "tambien" | "porque" | "entonces" | "todavia" | "quiero" | "necesito"
        ) {
            es_prose += 1;
        }
        if matches!(
            tok.as_str(),
            "the" | "this" | "that" | "these" | "those" | "with" | "without" | "from" | "into"
                | "about" | "please" | "would" | "could" | "should" | "which" | "where" | "when"
                | "what" | "why" | "how" | "have" | "been" | "were" | "will" | "does" | "did"
                | "their" | "there" | "your" | "our" | "they" | "and" | "for" | "are" | "was"
        ) {
            en_prose += 1;
        }
    }
    es_prose >= 2 && es_prose > en_prose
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
            "el", "la", "de", "en", "un", "es", "no", "me", "se", "mi", "tu", "ya", "mas",
            "pero", "eso", "asi", "hay", "todo", "todos", "toda", "todas", "bien", "mal",
            "algo", "nada", "solo", "poco", "mucho", "mejor", "peor", "entonces", "vale",
            "bueno", "ejemplo", "forma", "tipo", "realmente", "pueda", "ver", "creo", "sabes",
            "idioma", "palabras", "palabra", "frase", "frases", "cuanto", "estara", "vez",
            "menos", "al", "son", "estoy", "tiene", "tienen", "puede", "pueden", "hace",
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
            "falta", "mejorar", "funciona", "rendimiento", "memoria", "pantalla",
        ];
        // Unambiguous English prose cues (intentionally excludes dev loanwords commonly
        // mixed into Spanish like `build`, `commit`, `push`, `branch`, `test`, `debug`, `code`).
        const EN_CUES: &[&str] = &[
            "fix", "review", "explain", "add", "remove", "delete", "please", "can", "could",
            "would", "should", "what", "why", "how", "where", "when", "which", "the", "this",
            "that", "these", "those", "with", "without", "for", "from", "into", "about",
            "help", "write", "summarize", "continue", "changes", "yes", "don't", "doesn't",
            "can't", "won't", "it's", "i'm", "let's", "we're", "you", "your", "our", "they",
            "their", "there", "here", "have", "been", "are", "was", "were", "will", "does",
            "did", "not", "but", "and", "just", "also", "only", "still", "need", "want", "make",
            "sure", "actually", "really", "maybe", "example", "phrase", "words", "language",
            "better", "faster", "cleaner", "trying", "working", "getting", "looking", "using",
            "going", "think", "know", "see", "give", "take", "put", "let", "try", "looks",
            "seems", "because", "although", "while", "always", "never", "already", "before",
            "after", "between", "under", "over", "every", "other", "another", "same", "new",
            "small", "short", "long", "least", "ahead",
        ];
        for raw_tok in trimmed.split_whitespace().take(12) {
            let tok = fold_spanish(clean_word_token(raw_tok));
            if tok.len() < 2 {
                continue;
            }
            if ES_CUES.contains(&tok.as_str()) {
                es_hits += 2;
            }
            if EN_CUES.contains(&tok.as_str()) {
                en_hits += 2;
            }
        }
        if es_hits == en_hits
            && let Some(last) = trimmed.split_whitespace().last()
        {
            let folded_last = fold_spanish(clean_word_token(last));
            if folded_last.chars().count() >= 3 {
                let es_p = ES_CUES.iter().any(|w| w.starts_with(&folded_last));
                let en_p = EN_CUES.iter().any(|w| w.starts_with(&folded_last));
                if es_p && !en_p {
                    es_hits += 1;
                } else if en_p && !es_p {
                    en_hits += 1;
                }
            }
        }
        if es_hits != en_hits {
            return es_hits > en_hits;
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
