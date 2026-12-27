//! Persistencia y ranking por frecuencia + recencia (*frecency*) para autocompletado
//! de `/comandos`, `@archivos` y sugerencias *ghost-text* en el composer de Cockpit.
//!
//! Se guarda de forma atómica en `<app_data_dir>/autocomplete_usage.json` para que tus
//! comandos, archivos y frases más usadas suban siempre al #1 y nunca desaparezcan
//! aunque un chat crezca más allá de los últimos turnos.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const MAX_SLASH_ENTRIES: usize = 160;
const MAX_FILE_ENTRIES: usize = 300;
const MAX_PHRASE_ENTRIES: usize = 240;
const MAX_PHRASE_STAGING_ENTRIES: usize = 64;
const MAX_SHORT_ONE_OFF_PHRASE_CHARS: usize = 88;
const MAX_BIGRAM_KEYS: usize = 768;
const MAX_TRIGRAM_KEYS: usize = 768;
const MAX_NEXT_WORDS_PER_KEY: usize = 6;
const MAX_ENTROPY_CHAIN_BITS: f32 = 1.85;
const MIN_TOP1_PROB_CHAIN: f32 = 0.45;
const MIN_PHRASE_CHARS: usize = 8;
const MAX_PHRASE_CHARS: usize = 160;
const MAX_PERSISTED_REJECTED_ENTRIES: usize = 64;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PredictiveTelemetry {
    #[serde(default)]
    pub accept_full: u64,
    #[serde(default)]
    pub accept_word: u64,
    #[serde(default)]
    pub dismiss_esc: u64,
    #[serde(default)]
    pub chars_saved: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsageEntry {
    pub count: u32,
    pub last_used_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhraseEntry {
    pub text: String,
    pub count: u32,
    pub last_used_secs: u64,
    #[serde(default)]
    pub project_dir: String,
    #[serde(default)]
    pub dismiss_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NextWordEntry {
    pub word: String,
    pub count: u32,
    pub last_used_secs: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutocompleteUsage {
    #[serde(default)]
    pub slash: HashMap<String, UsageEntry>,
    #[serde(default)]
    pub files: HashMap<String, UsageEntry>,
    #[serde(default)]
    pub phrases: HashMap<String, PhraseEntry>,
    /// Buffer efímero de admisión (W-TinyLFU, TTL 48h) para frases largas `count == 1` (>88 chars)
    /// y sub-cláusulas: solo se promueven a `phrases` si se repiten (`count >= 2`).
    #[serde(default)]
    pub phrase_staging: HashMap<String, PhraseEntry>,
    #[serde(default)]
    pub next_word_bigrams: HashMap<String, Vec<NextWordEntry>>,
    #[serde(default)]
    pub next_word_trigrams: HashMap<String, Vec<NextWordEntry>>,
    /// Plantillas parametrizadas con slots (`{FILE}`, `{CMD}`, `{SYM}`, `{ERR}`) minadas de prompts repetidos.
    #[serde(default)]
    pub templates: HashMap<String, PhraseEntry>,
    /// Display spelling (preserving Spanish accents / capitalization) for folded bigram keys.
    #[serde(default)]
    pub bigram_display: HashMap<String, String>,
    /// Persisted explicit `Esc` rejections (TTL 14d, capped at 64) so dismissed Markov/entity/curated
    /// suggestions stay quiet across restarts.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub persisted_rejected: HashMap<String, UsageEntry>,
    /// Local acceptance / dismissal counters for offline KSR & Precision@Show diagnostics.
    #[serde(default)]
    pub telemetry: PredictiveTelemetry,
    /// In-memory session suppression counts (explicit `Esc` = 3, typed-past ignore = +1)
    /// keyed by `(folded_tail, folded_suffix)` so unwanted suggestions across ALL tiers stay silent.
    #[serde(skip)]
    pub session_rejected: HashMap<String, u8>,
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Normaliza a minúsculas sin tildes españolas (incluyendo `ñ -> n`) para coincidencia tolerante
/// de prefijos y detección robusta de secretos/PII (`contraseña` -> `contrasena`).
pub fn fold_spanish(s: &str) -> String {
    s.chars()
        .map(|c| match c.to_lowercase().next().unwrap_or(c) {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// Detecta prompts sintéticos/automáticos de Cockpit que nunca deben contaminar la memoria predictiva.
pub fn is_synthetic_internal_prompt(raw: &str) -> bool {
    let trimmed = raw.trim_start();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.contains("Cockpit · Bugs") || trimmed.contains("Cockpit · Statistics") {
        return true;
    }
    let prefixes = [
        "[Stop-Gate",
        "[Cockpit",
        "[Auto-Failover",
        "[Playtest-Driven",
        "[Make-Tool",
        "[Canva Template",
        "[WhatsApp Studio",
        "[Corrección en vivo",
        "[Correccion en vivo",
        "[Maratón",
        "[Maraton",
        "[Android",
        "[iOS",
        "[Remote",
        "[Timer",
        "[Auto-resume",
        "### Cockpit · Bugs",
        "Reintento automático",
        "Reintento automatico",
        "Revisa las citas de código adjuntas",
        "Revisa las citas de codigo adjuntas",
        "Continúa exactamente la tarea pendiente",
        "Continua exactamente la tarea pendiente",
        "Recuperación automática tras hang silencioso",
        "Recuperacion automatica tras hang silencioso",
        "Continúa el turno interrumpido",
        "Continua el turno interrumpido",
        "Continue silently from the last verified step",
        "Continue from the last verified step",
        "Analiza las imágenes o archivos adjuntos.",
        "Analiza las imagenes o archivos adjuntos.",
        "Analyze the attached images",
        "Corte/interrupción previa",
        "Corte/interrupcion previa",
        "Actúa como un **",
        "Actua como un **",
    ];
    prefixes.iter().any(|p| {
        trimmed.len() >= p.len()
            && trimmed.is_char_boundary(p.len())
            && trimmed[..p.len()].eq_ignore_ascii_case(p)
    })
}

/// Evita persistir secretos, claves API, datos de pago o hashes largos en `autocomplete_usage.json`.
pub fn contains_secret_or_pii(text: &str) -> bool {
    let low = fold_spanish(text);
    // Split detector token prefixes into `(head, tail)` pairs so LLVM `.rodata` pooling
    // never places a contiguous credential prefix adjacent to unrelated ASCII literals.
    const SPLIT_PREFIXES: &[(&str, &str)] = &[
        ("gh", "p_"),
        ("gh", "o_"),
        ("gh", "u_"),
        ("gh", "s_"),
        ("gh", "r_"),
        ("sk", "-ant-"),
        ("sk", "-proj-"),
        ("sb_", "secret_"),
        ("ai", "za"),
        ("ak", "ia"),
    ];
    if SPLIT_PREFIXES.iter().any(|&(a, b)| {
        let mut cursor = low.as_str();
        while let Some(pos) = cursor.find(a) {
            let after = &cursor[pos + a.len()..];
            if after.starts_with(b) {
                return true;
            }
            cursor = after;
        }
        false
    }) {
        return true;
    }
    if [
        "-----begin ",
        "bearer ",
        "xoxb-",
        "xoxp-",
        "visa pre pagada",
        "visa prepagada",
        "tarjeta de credito",
        "tarjeta de debito",
        "mastercard",
        "cvv",
        "contrasena",
        "password",
    ]
    .iter()
    .any(|needle| low.contains(needle))
    {
        return true;
    }
    for tok in text.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.');
        if clean.starts_with("sk") && clean.as_bytes().get(2) == Some(&b'-') && clean.len() >= 20 {
            return true;
        }
        if clean.starts_with("eyJ") && clean.matches('.').count() >= 2 && clean.len() >= 30 {
            return true;
        }
        if clean.len() >= 32 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
            return true;
        }
    }
    false
}

fn is_synthetic_ngram_fragment(text: &str) -> bool {
    let f = fold_spanish(text);
    f.contains("interrumpido")
        || f.contains("silencioso")
        || f.contains("adjuntos")
        || f.contains("stop-gate")
        || f.contains("[correccion")
        || f.contains("[cockpit")
        || f.contains("[maraton")
}

fn is_known_short_acronym(folded: &str) -> bool {
    matches!(
        folded,
        "ui" | "ux" | "pr" | "ci" | "cd" | "qa" | "os" | "ai" | "ia" | "db" | "ip" | "id" | "ok"
            | "gpu" | "cpu" | "ram" | "api" | "sql" | "ssh" | "mcp" | "cli" | "ios" | "apk"
            | "ipa" | "ota" | "fps" | "lcp" | "tts" | "eof" | "wal" | "lru" | "dns" | "vpn"
            | "lan" | "url" | "uri" | "sdk" | "lsp" | "dom" | "css" | "svg" | "pdf" | "csv"
            | "tsv" | "png" | "jpg" | "mp4" | "wav" | "aaa"
    )
}

fn project_folder_name(project_dir: &str) -> Option<String> {
    let trimmed = project_dir.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    let last = trimmed.rsplit(['/', '\\']).next()?;
    let folded = fold_spanish(last);
    (folded.chars().count() >= 3).then_some(folded)
}

fn phrase_allowed_for_project(
    folded_phrase: &str,
    entry_project: &str,
    entry_count: u32,
    active_project_dir: &str,
) -> bool {
    if active_project_dir.is_empty() || entry_project.is_empty() || entry_project == active_project_dir
    {
        return true;
    }
    // Never leak one-off prompts (`count < 2`) from another project into the active workspace.
    if entry_count < 2 {
        return false;
    }
    // Even repeated prompts that explicitly mention another project's folder name or a project-specific
    // file path/extension stay scoped to their origin project so unrelated repos never bleed.
    if let Some(other_name) = project_folder_name(entry_project)
        && project_folder_name(active_project_dir).as_deref() != Some(other_name.as_str())
        && folded_phrase.contains(&other_name)
    {
        return false;
    }
    if [".rs", ".kt", ".swift", ".md", ".blend", ".lua", ".luau", ".tsx", ".py", "docs/", "crates/"]
        .iter()
        .any(|ext| folded_phrase.contains(ext))
    {
        return false;
    }
    true
}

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

/// Extrae la primera línea limpia de un prompt de usuario apta para sugerencia ghost-text.
pub fn extract_clean_phrase(raw: &str) -> Option<String> {
    if is_synthetic_internal_prompt(raw) {
        return None;
    }
    let first_line = raw
        .split("\n\n[Adjuntos:")
        .next()
        .unwrap_or(raw)
        .lines()
        .next()
        .unwrap_or("")
        .trim();
    if first_line.is_empty()
        || first_line.starts_with('/')
        || is_synthetic_internal_prompt(first_line)
        || contains_secret_or_pii(first_line)
    {
        return None;
    }
    let len = first_line.chars().count();
    if !(MIN_PHRASE_CHARS..=MAX_PHRASE_CHARS).contains(&len) {
        return None;
    }
    Some(first_line.to_string())
}

/// Calcula puntuación *frecency* (frecuencia × decaimiento por recencia).
pub fn frecency_score(count: u32, last_used_secs: u64, now_secs: u64) -> i32 {
    if count == 0 {
        return 0;
    }
    let age_secs = now_secs.saturating_sub(last_used_secs);
    let decay_mult = if age_secs < 86_400 {
        4 // < 24h
    } else if age_secs < 86_400 * 7 {
        3 // < 7d
    } else if age_secs < 86_400 * 30 {
        2 // < 30d
    } else {
        1 // histórico: nunca desaparece
    };
    let capped = count.min(60) as i32;
    // Garantiza que incluso 1 uso reciente (+16) supere el orden alfabético plano,
    // mientras 10+ usos frecuentes escalan hasta ~+360 sin romper coincidencias exactas.
    capped * 3 * decay_mult + decay_mult * 2
}

pub fn usage_path_in(base_dir: &Path) -> PathBuf {
    base_dir.join("autocomplete_usage.json")
}

impl AutocompleteUsage {
    pub fn load() -> Self {
        Self::load_in(&app_data_dir())
    }

    pub fn load_in(base_dir: &Path) -> Self {
        let path = usage_path_in(base_dir);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut usage: Self = serde_json::from_str(&raw).unwrap_or_default();
        usage.sanitize_loaded();
        usage
    }

    /// Limpia contaminación heredada (prompts sintéticos, secretos/PII, residuos en n-gramas,
    /// entradas `count == 1` caducadas >7d, redundantes `k == v` en `bigram_display` y mayúsculas erróneas).
    pub fn sanitize_loaded(&mut self) {
        let now = now_unix_secs();
        let stale_one_off_cutoff = now.saturating_sub(86_400 * 7);
        let stale_long_one_off_cutoff = now.saturating_sub(86_400 * 2);
        self.phrases.retain(|_, entry| {
            let too_long_stale = entry.count == 1
                && entry.text.chars().count() > MAX_SHORT_ONE_OFF_PHRASE_CHARS
                && entry.last_used_secs < stale_long_one_off_cutoff;
            !is_synthetic_internal_prompt(&entry.text)
                && !contains_secret_or_pii(&entry.text)
                && !too_long_stale
                && (entry.count >= 2 || entry.last_used_secs >= stale_one_off_cutoff)
        });
        self.phrase_staging.retain(|_, entry| {
            !is_synthetic_internal_prompt(&entry.text)
                && !contains_secret_or_pii(&entry.text)
                && entry.last_used_secs >= stale_long_one_off_cutoff
        });
        self.templates.retain(|_, entry| {
            !is_synthetic_internal_prompt(&entry.text)
                && !contains_secret_or_pii(&entry.text)
                && (entry.count >= 2 || entry.last_used_secs >= stale_one_off_cutoff)
        });
        // Backfill de plantillas desde `phrases` ya existentes si `templates` está vacío.
        if self.templates.is_empty() && !self.phrases.is_empty() {
            for entry in self.phrases.values() {
                if let Some(pattern) = crate::predictive::extract_template_pattern(&entry.text) {
                    let tkey = fold_spanish(&pattern);
                    let tent = self.templates.entry(tkey).or_insert(PhraseEntry {
                        text: pattern.clone(),
                        count: 0,
                        last_used_secs: entry.last_used_secs,
                        project_dir: entry.project_dir.clone(),
                        dismiss_count: 0,
                    });
                    tent.count = tent.count.saturating_add(entry.count);
                    tent.last_used_secs = tent.last_used_secs.max(entry.last_used_secs);
                }
            }
            prune_phrase_map(
                &mut self.templates,
                crate::predictive::MAX_TEMPLATE_ENTRIES,
                now,
            );
        }
        for list in self.next_word_bigrams.values_mut() {
            list.retain(|e| {
                !is_synthetic_ngram_fragment(&e.word)
                    && !contains_secret_or_pii(&e.word)
                    && !crate::predictive::is_likely_typo(&e.word, e.count)
                    && (e.count >= 2 || e.last_used_secs >= stale_one_off_cutoff)
            });
        }
        self.next_word_bigrams
            .retain(|k, list| !list.is_empty() && !is_synthetic_ngram_fragment(k));
        for list in self.next_word_trigrams.values_mut() {
            list.retain(|e| {
                !is_synthetic_ngram_fragment(&e.word)
                    && !contains_secret_or_pii(&e.word)
                    && !crate::predictive::is_likely_typo(&e.word, e.count)
                    && (e.count >= 2 || e.last_used_secs >= stale_one_off_cutoff)
            });
        }
        self.next_word_trigrams
            .retain(|k, list| !list.is_empty() && !is_synthetic_ngram_fragment(k));
        self.bigram_display.retain(|k, v| {
            if is_synthetic_ngram_fragment(k) || crate::predictive::is_likely_typo(v, 1) {
                return false;
            }
            let is_all_upper = v.chars().any(char::is_alphabetic)
                && v.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
            if is_all_upper && !is_known_short_acronym(k) {
                return false;
            }
            // Drop redundant identity mappings (`"que" => "que"`) to shrink JSON on disk.
            v != k
        });
        let rejected_cutoff = now.saturating_sub(86_400 * 14);
        self.persisted_rejected
            .retain(|_, e| e.count >= 1 && e.last_used_secs >= rejected_cutoff);
        prune_usage_map(&mut self.persisted_rejected, MAX_PERSISTED_REJECTED_ENTRIES, now);
    }

    pub fn save(&self) {
        self.save_in(&app_data_dir());
    }

    /// Persiste de forma asíncrona y coalescida en segundo plano sin bloquear el hilo de UI.
    pub fn save_async(&self) {
        static TX: std::sync::OnceLock<std::sync::mpsc::Sender<AutocompleteUsage>> =
            std::sync::OnceLock::new();
        let tx = TX.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<AutocompleteUsage>();
            let _ = std::thread::Builder::new()
                .name("cockpit-ac-usage".into())
                .spawn(move || {
                    while let Ok(mut latest) = rx.recv() {
                        while let Ok(newer) = rx.try_recv() {
                            latest = newer;
                        }
                        latest.save();
                    }
                });
            tx
        });
        let _ = tx.send(self.clone());
    }

    pub fn save_in(&self, base_dir: &Path) {
        let path = usage_path_in(base_dir);
        if let Ok(bytes) = serde_json::to_vec(self) {
            let _ = atomic_write_bytes(&path, &bytes);
        }
    }

    pub fn record_slash(&mut self, name: &str) {
        self.record_slash_at(name, now_unix_secs());
    }

    pub fn record_slash_at(&mut self, name: &str, now_secs: u64) {
        let key = name.trim().trim_start_matches('/').to_ascii_lowercase();
        if key.is_empty() || key.len() > 80 {
            return;
        }
        let entry = self.slash.entry(key).or_insert(UsageEntry {
            count: 0,
            last_used_secs: now_secs,
        });
        entry.count = entry.count.saturating_add(1);
        entry.last_used_secs = now_secs;
        prune_usage_map(&mut self.slash, MAX_SLASH_ENTRIES, now_secs);
    }

    pub fn record_file(&mut self, rel_path: &str) {
        self.record_file_at(rel_path, now_unix_secs());
    }

    pub fn record_file_at(&mut self, rel_path: &str, now_secs: u64) {
        let key = rel_path
            .trim()
            .trim_start_matches('@')
            .replace('\\', "/")
            .to_ascii_lowercase();
        if key.is_empty() || key.len() > 260 {
            return;
        }
        let entry = self.files.entry(key).or_insert(UsageEntry {
            count: 0,
            last_used_secs: now_secs,
        });
        entry.count = entry.count.saturating_add(1);
        entry.last_used_secs = now_secs;
        prune_usage_map(&mut self.files, MAX_FILE_ENTRIES, now_secs);
    }

    pub fn record_phrase(&mut self, raw_prompt: &str, project_dir: &str) {
        self.record_phrase_at_with_known(raw_prompt, project_dir, now_unix_secs(), &[], &[], &[], &[]);
    }

    pub fn record_phrase_with_known(
        &mut self,
        raw_prompt: &str,
        project_dir: &str,
        known_repos: &[String],
        known_skills: &[String],
        known_bridges: &[String],
        known_branches: &[String],
    ) {
        self.record_phrase_at_with_known(
            raw_prompt,
            project_dir,
            now_unix_secs(),
            known_repos,
            known_skills,
            known_bridges,
            known_branches,
        );
    }

    pub fn record_phrase_at(&mut self, raw_prompt: &str, project_dir: &str, now_secs: u64) {
        self.record_phrase_at_with_known(raw_prompt, project_dir, now_secs, &[], &[], &[], &[]);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_phrase_at_with_known(
        &mut self,
        raw_prompt: &str,
        project_dir: &str,
        now_secs: u64,
        known_repos: &[String],
        known_skills: &[String],
        known_bridges: &[String],
        known_branches: &[String],
    ) {
        if is_synthetic_internal_prompt(raw_prompt) || contains_secret_or_pii(raw_prompt) {
            return;
        }
        if let Some(clean) = extract_clean_phrase(raw_prompt) {
            let key = fold_spanish(&clean);
            let is_long_prompt = clean.chars().count() > MAX_SHORT_ONE_OFF_PHRASE_CHARS;
            if is_long_prompt && !self.phrases.contains_key(&key) {
                // Admisión 2-etapas (W-TinyLFU): frases largas (>88 chars) esperan en `phrase_staging`
                // hasta repetirse (`count >= 2`) antes de ocupar un slot en `phrases`.
                let promoted = if let Some(mut staged) = self.phrase_staging.remove(&key) {
                    staged.text = clean.clone();
                    staged.count = staged.count.saturating_add(1);
                    staged.last_used_secs = now_secs;
                    if !project_dir.is_empty() {
                        staged.project_dir = project_dir.to_string();
                    }
                    Some(staged)
                } else {
                    self.phrase_staging.insert(
                        key.clone(),
                        PhraseEntry {
                            text: clean.clone(),
                            count: 1,
                            last_used_secs: now_secs,
                            project_dir: project_dir.to_string(),
                            dismiss_count: 0,
                        },
                    );
                    prune_phrase_map(&mut self.phrase_staging, MAX_PHRASE_STAGING_ENTRIES, now_secs);
                    None
                };
                if let Some(promoted_entry) = promoted {
                    self.phrases.insert(key, promoted_entry);
                    prune_phrase_map(&mut self.phrases, MAX_PHRASE_ENTRIES, now_secs);
                }
                // Extraer sub-cláusulas cortas reutilizables del prompt largo hacia `phrase_staging`
                // (o promoverlas a `phrases` si ya aparecieron antes).
                for clause in crate::predictive::extract_reusable_clauses(&clean) {
                    let ckey = fold_spanish(&clause);
                    if let Some(existing) = self.phrases.get_mut(&ckey) {
                        existing.count = existing.count.saturating_add(1);
                        existing.last_used_secs = now_secs;
                    } else if let Some(mut staged) = self.phrase_staging.remove(&ckey) {
                        staged.count = staged.count.saturating_add(1);
                        staged.last_used_secs = now_secs;
                        self.phrases.insert(ckey, staged);
                        prune_phrase_map(&mut self.phrases, MAX_PHRASE_ENTRIES, now_secs);
                    } else {
                        self.phrase_staging.insert(
                            ckey,
                            PhraseEntry {
                                text: clause,
                                count: 1,
                                last_used_secs: now_secs,
                                project_dir: project_dir.to_string(),
                                dismiss_count: 0,
                            },
                        );
                        prune_phrase_map(
                            &mut self.phrase_staging,
                            MAX_PHRASE_STAGING_ENTRIES,
                            now_secs,
                        );
                    }
                }
            } else {
                let entry = self.phrases.entry(key).or_insert(PhraseEntry {
                    text: clean.clone(),
                    count: 0,
                    last_used_secs: now_secs,
                    project_dir: project_dir.to_string(),
                    dismiss_count: 0,
                });
                entry.text = clean.clone();
                entry.count = entry.count.saturating_add(1);
                entry.last_used_secs = now_secs;
                entry.dismiss_count = entry.dismiss_count.saturating_sub(1);
                if !project_dir.is_empty() {
                    entry.project_dir = project_dir.to_string();
                }
                prune_phrase_map(&mut self.phrases, MAX_PHRASE_ENTRIES, now_secs);
            }
            if let Some(pattern) = crate::predictive::extract_template_pattern_with_known(
                &clean,
                known_repos,
                known_skills,
                known_bridges,
                known_branches,
            ) {
                let tkey = fold_spanish(&pattern);
                let tent = self.templates.entry(tkey).or_insert(PhraseEntry {
                    text: pattern.clone(),
                    count: 0,
                    last_used_secs: now_secs,
                    project_dir: project_dir.to_string(),
                    dismiss_count: 0,
                });
                tent.text = pattern;
                tent.count = tent.count.saturating_add(1);
                tent.last_used_secs = now_secs;
                tent.dismiss_count = tent.dismiss_count.saturating_sub(1);
                if !project_dir.is_empty() {
                    tent.project_dir = project_dir.to_string();
                }
                prune_phrase_map(
                    &mut self.templates,
                    crate::predictive::MAX_TEMPLATE_ENTRIES,
                    now_secs,
                );
            }
        }
        // Learn n-grams even from multi-line or >160-char prompts (capped at 600 chars, split on sentences).
        let body = raw_prompt.split("\n\n[Adjuntos:").next().unwrap_or(raw_prompt);
        let sample: String = body.chars().take(600).collect();
        if !sample.trim_start().starts_with('/') {
            self.learn_ngrams(&sample, project_dir, now_secs);
        }
    }

    fn rejection_key(draft: &str, suffix: &str) -> String {
        let d_fold = fold_spanish(draft.trim_start());
        let tail: String = d_fold
            .chars()
            .rev()
            .take(28)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let s_fold = fold_spanish(suffix.trim());
        format!("{tail}\x1f{s_fold}")
    }

    /// Penaliza una sugerencia rechazada explícitamente con `Esc` en TODOS los tiers (frases,
    /// Markov, mid-clause, contextual y curadas) y persiste la supresión entre reinicios.
    pub fn record_dismiss(&mut self, draft: &str, dismissed_suffix: &str) {
        self.record_dismiss_at(draft, dismissed_suffix, now_unix_secs());
    }

    pub fn record_dismiss_at(&mut self, draft: &str, dismissed_suffix: &str, now_secs: u64) {
        let full = format!("{}{}", draft.trim_start(), dismissed_suffix);
        let key = fold_spanish(full.trim());
        if let Some(entry) = self.phrases.get_mut(&key) {
            entry.dismiss_count = entry.dismiss_count.saturating_add(1).min(12);
        }
        if let Some(pattern) = crate::predictive::extract_template_pattern(full.trim()) {
            let tkey = fold_spanish(&pattern);
            if let Some(entry) = self.templates.get_mut(&tkey) {
                entry.dismiss_count = entry.dismiss_count.saturating_add(1).min(12);
            }
        }
        if self.session_rejected.len() >= 128 {
            self.session_rejected.clear();
        }
        let rkey = Self::rejection_key(draft, dismissed_suffix);
        self.session_rejected.insert(rkey.clone(), 3);
        let entry = self
            .persisted_rejected
            .entry(rkey)
            .or_insert(UsageEntry { count: 0, last_used_secs: now_secs });
        entry.count = entry.count.saturating_add(1).min(12);
        entry.last_used_secs = now_secs;
        prune_usage_map(
            &mut self.persisted_rejected,
            MAX_PERSISTED_REJECTED_ENTRIES,
            now_secs,
        );
        self.telemetry.dismiss_esc = self.telemetry.dismiss_esc.saturating_add(1);
    }

    /// Registra aceptación explícita (`Tab` o `Ctrl+→`) para cerrar el ciclo de retroalimentación:
    /// acumula telemetría local (KSR) y limpia cualquier supresión previa de esa sugerencia.
    pub fn record_accept(&mut self, draft: &str, accepted_suffix: &str, is_word_accept: bool) {
        let trimmed_sfx = accepted_suffix.trim();
        if trimmed_sfx.is_empty() {
            return;
        }
        if is_word_accept {
            self.telemetry.accept_word = self.telemetry.accept_word.saturating_add(1);
        } else {
            self.telemetry.accept_full = self.telemetry.accept_full.saturating_add(1);
        }
        self.telemetry.chars_saved = self
            .telemetry
            .chars_saved
            .saturating_add(accepted_suffix.chars().count() as u64);

        let rkey = Self::rejection_key(draft, accepted_suffix);
        self.session_rejected.remove(&rkey);
        self.persisted_rejected.remove(&rkey);

        let full = format!("{}{}", draft.trim_start(), accepted_suffix);
        let key = fold_spanish(full.trim());
        if let Some(entry) = self.phrases.get_mut(&key) {
            entry.dismiss_count = entry.dismiss_count.saturating_sub(1);
        }
        if let Some(pattern) = crate::predictive::extract_template_pattern(full.trim()) {
            let tkey = fold_spanish(&pattern);
            if let Some(entry) = self.templates.get_mut(&tkey) {
                entry.dismiss_count = entry.dismiss_count.saturating_sub(1);
            }
        }
    }

    /// Registra un rechazo implícito cuando el usuario escribe divergiendo de la sugerencia mostrada.
    pub fn record_implicit_reject(&mut self, draft: &str, shown_suffix: &str) {
        if shown_suffix.trim().is_empty() {
            return;
        }
        if self.session_rejected.len() >= 128 {
            self.session_rejected.retain(|_, v| *v >= 2);
            if self.session_rejected.len() >= 128 {
                self.session_rejected.clear();
            }
        }
        let rkey = Self::rejection_key(draft, shown_suffix);
        let count = self.session_rejected.entry(rkey).or_insert(0);
        *count = count.saturating_add(1).min(6);
    }

    /// Devuelve `true` si la sugerencia `(draft, suffix)` fue descartada con `Esc` o ignorada
    /// repetidamente en esta sesión, persiste rechazada en disco, o acumula rechazos en `phrases`.
    pub fn is_suggestion_suppressed(&self, draft: &str, suffix: &str) -> bool {
        let rkey = Self::rejection_key(draft, suffix);
        if self.session_rejected.get(&rkey).copied().unwrap_or(0) >= 2 {
            return true;
        }
        if self
            .persisted_rejected
            .get(&rkey)
            .is_some_and(|e| e.count >= 1)
        {
            return true;
        }
        let full = format!("{}{}", draft.trim_start(), suffix);
        let pkey = fold_spanish(full.trim());
        self.phrases
            .get(&pkey)
            .is_some_and(|e| e.dismiss_count >= 2 && e.dismiss_count >= e.count)
    }

    /// Aprende transiciones de palabras (bigramas y trigramas) respetando límites de oración
    /// y manteniendo límites estrictos de memoria (`MAX_BIGRAM_KEYS` / `MAX_TRIGRAM_KEYS` × `MAX_NEXT_WORDS_PER_KEY`).
    fn learn_ngrams(&mut self, clean_text: &str, project_dir: &str, now_secs: u64) {
        for segment in split_sentences_preserving_dots(clean_text) {
            let seg = segment.trim();
            if seg.is_empty() || seg.starts_with('/') || is_synthetic_internal_prompt(seg) {
                continue;
            }
            let words: Vec<WordSpan<'_>> = extract_word_spans(seg)
                .into_iter()
                .filter(|w| is_valid_ngram_word(w.raw) && !crate::predictive::is_likely_typo(w.raw, 1))
                .collect();
            if words.len() < 2 {
                continue;
            }
            let keys: Vec<String> = words
                .iter()
                .map(|w| crate::predictive::ngram_key_spanish(w.raw))
                .collect();
            for (w, key) in words.iter().zip(keys.iter()) {
                let is_all_upper = w.raw.chars().any(char::is_alphabetic)
                    && w.raw.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
                let safe_display = if is_all_upper && !is_known_short_acronym(&w.folded) {
                    key.clone()
                } else {
                    w.raw.to_string()
                };
                if safe_display != *key {
                    let entry = self
                        .bigram_display
                        .entry(key.clone())
                        .or_insert_with(|| safe_display.clone());
                    if !is_all_upper {
                        *entry = w.raw.to_string();
                    }
                }
            }
            for i in 0..words.len().saturating_sub(1) {
                if crate::predictive::spanish_grammar_score(None, words[i].raw, words[i + 1].raw)
                    <= -90
                {
                    continue;
                }
                upsert_next_word(
                    &mut self.next_word_bigrams,
                    keys[i].clone(),
                    words[i + 1].raw,
                    project_dir,
                    now_secs,
                );
            }
            for i in 0..words.len().saturating_sub(2) {
                if crate::predictive::spanish_grammar_score(
                    Some(words[i].raw),
                    words[i + 1].raw,
                    words[i + 2].raw,
                ) <= -90
                {
                    continue;
                }
                let key = format!("{} {}", keys[i], keys[i + 1]);
                upsert_next_word(
                    &mut self.next_word_trigrams,
                    key,
                    words[i + 2].raw,
                    project_dir,
                    now_secs,
                );
            }
        }
        prune_ngram_map(&mut self.next_word_bigrams, MAX_BIGRAM_KEYS, now_secs);
        prune_ngram_map(&mut self.next_word_trigrams, MAX_TRIGRAM_KEYS, now_secs);
        if self.bigram_display.len() > MAX_BIGRAM_KEYS * 2 {
            self.bigram_display
                .retain(|k, _| self.next_word_bigrams.contains_key(k));
        }
    }

    pub fn slash_bonus(&self, name: &str, now_secs: u64) -> i32 {
        let key = name.trim().trim_start_matches('/').to_ascii_lowercase();
        self.slash
            .get(&key)
            .map_or(0, |e| frecency_score(e.count, e.last_used_secs, now_secs))
    }

    pub fn file_bonus(&self, rel_path: &str, now_secs: u64) -> i32 {
        let key = rel_path.replace('\\', "/").to_ascii_lowercase();
        self.files
            .get(&key)
            .map_or(0, |e| frecency_score(e.count, e.last_used_secs, now_secs))
    }

    /// Tier 1: Devuelve el mejor sufijo ghost-text por prefijo exacto/sin tildes desde frases
    /// persistidas ordenadas por *frecency*, aislando proyectos y filtrando frases rechazadas.
    pub fn best_phrase_match(
        &self,
        folded_query: &str,
        query_chars: usize,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        self.best_phrase_match_min_count(folded_query, query_chars, active_project_dir, now_secs, 1)
    }

    /// Variante con umbral mínimo de repeticiones (`min_count = 2` para priorizar hábitos reales
    /// sobre respuestas contextuales, o `min_count = 1` solo para frases recientes del mismo proyecto).
    pub fn best_phrase_match_min_count(
        &self,
        folded_query: &str,
        query_chars: usize,
        active_project_dir: &str,
        now_secs: u64,
        min_count: u32,
    ) -> Option<(i32, String)> {
        let mut best: Option<(i32, String)> = None;
        for (folded_key, entry) in &self.phrases {
            if entry.count < min_count {
                continue;
            }
            if !phrase_allowed_for_project(
                folded_key,
                &entry.project_dir,
                entry.count,
                active_project_dir,
            ) {
                continue;
            }
            if entry.count == 1 && now_secs.saturating_sub(entry.last_used_secs) > 7 * 86_400 {
                continue;
            }
            let line_chars = entry.text.chars().count();
            if line_chars <= query_chars + 2 {
                continue;
            }
            if !folded_key.starts_with(folded_query) {
                continue;
            }
            let suffix: String = entry.text.chars().skip(query_chars).collect();
            if suffix.is_empty() {
                continue;
            }
            let same_proj_bonus = if !active_project_dir.is_empty()
                && entry.project_dir == active_project_dir
            {
                28
            } else {
                0
            };
            let repeat_bonus = if entry.count >= 2 { 40 } else { 0 };
            let dismiss_penalty = (entry.dismiss_count as i32).saturating_mul(55);
            let score = frecency_score(entry.count, entry.last_used_secs, now_secs)
                + same_proj_bonus
                + repeat_bonus
                - dismiss_penalty;
            if score <= 0 {
                continue;
            }
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, suffix));
            }
        }
        best
    }

    /// Tier 2: Coincidencia por similitud (palabras omitidas, typos de distancia 1 en palabras >=4,
    /// prefijos por palabra y continuación por ancla de últimas 2–3 palabras en mitad de una frase).
    /// Solo usa frases repetidas (`count >= 2`) o del mismo proyecto recientes (< 24h) no descartadas.
    pub fn suggest_similar_phrase(
        &self,
        draft: &str,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        if self.phrases.is_empty() {
            return None;
        }
        let phrases: Vec<(String, i32)> = self
            .phrases
            .iter()
            .filter_map(|(folded_key, entry)| {
                if !phrase_allowed_for_project(
                    folded_key,
                    &entry.project_dir,
                    entry.count,
                    active_project_dir,
                ) {
                    return None;
                }
                let is_recent_same_proj = entry.count == 1
                    && entry.dismiss_count == 0
                    && now_secs.saturating_sub(entry.last_used_secs) <= 86_400;
                if entry.count < 2 && !is_recent_same_proj {
                    return None;
                }
                let same_proj_bonus = if !active_project_dir.is_empty()
                    && entry.project_dir == active_project_dir
                {
                    28
                } else {
                    0
                };
                let dismiss_penalty = (entry.dismiss_count as i32).saturating_mul(55);
                let base = frecency_score(entry.count, entry.last_used_secs, now_secs)
                    + same_proj_bonus
                    - dismiss_penalty;
                (base > 0).then(|| (entry.text.clone(), base))
            })
            .collect();
        if phrases.is_empty() {
            return None;
        }
        suggest_similar_in_phrases(draft, &phrases)
    }

    /// Combina Tier 1 (prefijo exacto/sin tildes) y Tier 2 (similitud / ancla en mitad de frase).
    pub fn suggest_phrase(
        &self,
        draft: &str,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        let trimmed = draft.trim_start();
        let query_chars = trimmed.chars().count();
        if query_chars >= 3 {
            let folded = fold_spanish(trimmed);
            if let Some(hit) =
                self.best_phrase_match(&folded, query_chars, active_project_dir, now_secs)
            {
                return Some(hit);
            }
        }
        self.suggest_similar_phrase(trimmed, active_project_dir, now_secs)
    }

    /// Predictor Markov personal (trigramas -> bigramas + *frecency*):
    /// a partir de las últimas 1–2 palabras del borrador (o una palabra parcial tras otra conocida),
    /// encadena de forma voraz 1–4 palabras probables devolviendo el sufijo ghost-text exacto.
    pub fn predict_next_phrase(&self, draft: &str, now_secs: u64) -> Option<String> {
        self.predict_next_phrase_in_project(draft, "", now_secs)
    }

    /// Variante consciente del proyecto activo: prioriza transiciones Markov aprendidas en el
    /// mismo proyecto (`+24`) y atenúa las exclusivas de otros proyectos (`-14`).
    pub fn predict_next_phrase_in_project(
        &self,
        draft: &str,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<String> {
        if self.next_word_bigrams.is_empty() && self.next_word_trigrams.is_empty() {
            return None;
        }
        let trimmed = draft.trim_start();
        if trimmed.is_empty() {
            return None;
        }
        let ends_with_space = trimmed.ends_with(char::is_whitespace);
        let spans = extract_word_spans(trimmed);
        if spans.is_empty() {
            return None;
        }

        let mut used_folded = std::collections::HashSet::<String>::new();
        for s in spans.iter().rev().take(3) {
            used_folded.insert(s.folded.clone());
        }

        if ends_with_space {
            let mut prev1 = crate::predictive::ngram_key_spanish(spans.last()?.raw);
            let mut prev2 = if spans.len() >= 2 {
                Some(crate::predictive::ngram_key_spanish(
                    spans[spans.len() - 2].raw,
                ))
            } else {
                None
            };
            let mut chain: Vec<String> = Vec::with_capacity(4);
            for step in 0..4 {
                let Some((word, _from_trigram, strong)) = self.pick_best_next_word(
                    prev2.as_deref(),
                    &prev1,
                    None,
                    active_project_dir,
                    now_secs,
                ) else {
                    break;
                };
                if step > 0 && !strong {
                    break;
                }
                let folded_w = fold_spanish(&word);
                if !used_folded.insert(folded_w) {
                    break;
                }
                let next_key = crate::predictive::ngram_key_spanish(&word);
                chain.push(word);
                prev2 = Some(prev1);
                prev1 = next_key;
            }
            (!chain.is_empty()).then(|| chain.join(" "))
        } else {
            let partial = spans.last()?;
            // Never append a word completion after trailing punctuation (e.g. `"revisa esto."` -> `"s"`).
            if partial.end_byte != trimmed.len() {
                return None;
            }
            let partial_chars = partial.raw.chars().count();
            if partial_chars == 0 {
                return None;
            }
            if spans.len() < 2 {
                // Single partial word >= 2 chars: require repeated habit (`total_uses >= 2`) so
                // one-off typos (`teroria`, `otpmizado`) never pollute single-word completions.
                if partial_chars < 2 {
                    return None;
                }
                let mut best_key: Option<(i32, &str)> = None;
                for (key, entries) in &self.next_word_bigrams {
                    if key.chars().count() <= partial_chars || !key.starts_with(&partial.folded) {
                        continue;
                    }
                    let total_uses: u32 = entries.iter().map(|e| e.count).sum();
                    if total_uses < 2 {
                        continue;
                    }
                    let top_sc = entries
                        .iter()
                        .map(|e| {
                            frecency_score(e.count, e.last_used_secs, now_secs)
                                + ngram_project_bonus(&e.project_dir, active_project_dir)
                        })
                        .max()
                        .unwrap_or(0);
                    if best_key.as_ref().is_none_or(|(b, _)| top_sc > *b) {
                        best_key = Some((top_sc, key.as_str()));
                    }
                }
                let (_, matched_key) = best_key?;
                let display_word = self
                    .bigram_display
                    .get(matched_key)
                    .map(String::as_str)
                    .unwrap_or(matched_key);
                let word_suffix: String = display_word.chars().skip(partial_chars).collect();
                if word_suffix.is_empty() {
                    return None;
                }
                used_folded.insert(matched_key.to_string());
                let mut cur_prev2: Option<String> = None;
                let mut cur_prev1 = matched_key.to_string();
                let mut rest: Vec<String> = Vec::with_capacity(3);
                for step in 0..3 {
                    let Some((word, _from_trigram, strong)) = self.pick_best_next_word(
                        cur_prev2.as_deref(),
                        &cur_prev1,
                        None,
                        active_project_dir,
                        now_secs,
                    ) else {
                        break;
                    };
                    if step > 0 && !strong {
                        break;
                    }
                    let folded_w = fold_spanish(&word);
                    if !used_folded.insert(folded_w) {
                        break;
                    }
                    let next_key = crate::predictive::ngram_key_spanish(&word);
                    rest.push(word);
                    cur_prev2 = Some(cur_prev1);
                    cur_prev1 = next_key;
                }
                return if rest.is_empty() {
                    Some(word_suffix)
                } else {
                    Some(format!("{word_suffix} {}", rest.join(" ")))
                };
            }
            let prev1 = crate::predictive::ngram_key_spanish(spans[spans.len() - 2].raw);
            let prev2 = if spans.len() >= 3 {
                Some(crate::predictive::ngram_key_spanish(
                    spans[spans.len() - 3].raw,
                ))
            } else {
                None
            };
            let (first_word, _, _) = self.pick_best_next_word(
                prev2.as_deref(),
                &prev1,
                Some((&partial.folded, partial_chars)),
                active_project_dir,
                now_secs,
            )?;
            let word_suffix: String = first_word.chars().skip(partial_chars).collect();
            if word_suffix.is_empty() {
                return None;
            }
            let first_folded = fold_spanish(&first_word);
            used_folded.insert(first_folded);

            let mut cur_prev2 = Some(prev1);
            let mut cur_prev1 = crate::predictive::ngram_key_spanish(&first_word);
            let mut rest: Vec<String> = Vec::with_capacity(3);
            for _ in 0..3 {
                let Some((word, _from_trigram, strong)) = self.pick_best_next_word(
                    cur_prev2.as_deref(),
                    &cur_prev1,
                    None,
                    active_project_dir,
                    now_secs,
                ) else {
                    break;
                };
                if !strong {
                    break;
                }
                let folded_w = fold_spanish(&word);
                if !used_folded.insert(folded_w) {
                    break;
                }
                let next_key = crate::predictive::ngram_key_spanish(&word);
                rest.push(word);
                cur_prev2 = Some(cur_prev1);
                cur_prev1 = next_key;
            }
            if rest.is_empty() {
                Some(word_suffix)
            } else {
                Some(format!("{word_suffix} {}", rest.join(" ")))
            }
        }
    }

    fn pick_best_next_word(
        &self,
        prev2: Option<&str>,
        prev1: &str,
        partial_prefix: Option<(&str, usize)>,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(String, bool, bool)> {
        // 1. Trigram lookup first (preserve Spanish diacritics; fallback to folded key for legacy data).
        if let Some(p2) = prev2 {
            let tri_key = format!("{p2} {prev1}");
            let entries_opt = self.next_word_trigrams.get(&tri_key).or_else(|| {
                let folded = format!("{} {}", fold_spanish(p2), fold_spanish(prev1));
                (folded != tri_key)
                    .then(|| self.next_word_trigrams.get(&folded))
                    .flatten()
            });
            if let Some(entries) = entries_opt
                && let Some(best) = best_entry_matching(
                    entries,
                    Some(p2),
                    prev1,
                    partial_prefix,
                    active_project_dir,
                    now_secs,
                )
                && (best.count >= 2 || partial_prefix.is_some())
            {
                let (entropy, top1_p) = distribution_entropy_and_top1_prob(entries, best.count);
                let strong = best.count >= 2
                    && entropy <= MAX_ENTROPY_CHAIN_BITS
                    && top1_p >= MIN_TOP1_PROB_CHAIN;
                return Some((best.word.clone(), true, strong));
            }
        }
        // 2. Backoff to bigram lookup (require >= 2 occurrences so one-off typos/rants never chain).
        let bi_entries_opt = self.next_word_bigrams.get(prev1).or_else(|| {
            let folded = fold_spanish(prev1);
            (folded != prev1)
                .then(|| self.next_word_bigrams.get(&folded))
                .flatten()
        });
        if let Some(entries) = bi_entries_opt
            && let Some(best) = best_entry_matching(
                entries,
                prev2,
                prev1,
                partial_prefix,
                active_project_dir,
                now_secs,
            )
            && best.count >= 2
        {
            let (entropy, top1_p) = distribution_entropy_and_top1_prob(entries, best.count);
            let strong = best.count >= 2
                && entropy <= MAX_ENTROPY_CHAIN_BITS
                && top1_p >= MIN_TOP1_PROB_CHAIN;
            return Some((best.word.clone(), false, strong));
        }
        // 3. Backoff O(k) por lema verbal (`corre los tests` -> `está corriendo ` sugiere `los tests`).
        if let Some(lemma) = crate::predictive::morphology::lemmatize_verb(prev1) {
            let p1_folded = fold_spanish(prev1);
            let mut best_lemma: Option<(i32, String, bool)> = None;
            for form in crate::predictive::morphology::verb_forms_for_lemma(lemma) {
                let form_key = crate::predictive::ngram_key_spanish(form);
                if form_key == prev1 || fold_spanish(&form_key) == p1_folded {
                    continue;
                }
                // No degradar `dé` (dar subj) a `de` (preposición).
                let entries_opt = if form_key == "dé" {
                    self.next_word_bigrams.get(&form_key)
                } else {
                    self.next_word_bigrams.get(&form_key).or_else(|| {
                        let fk = fold_spanish(&form_key);
                        (fk != form_key)
                            .then(|| self.next_word_bigrams.get(&fk))
                            .flatten()
                    })
                };
                let Some(entries) = entries_opt else {
                    continue;
                };
                for e in entries {
                    if e.count < 2 {
                        continue;
                    }
                    if let Some((prefix, prefix_chars)) = partial_prefix {
                        let w_fold = fold_spanish(&e.word);
                        if !w_fold.starts_with(prefix) || e.word.chars().count() <= prefix_chars {
                            continue;
                        }
                    }
                    let gram = crate::predictive::spanish_grammar::bilingual_grammar_score(
                        prev2,
                        prev1,
                        &e.word,
                    );
                    if gram <= -80 {
                        continue;
                    }
                    // Penalización suave (-15) respecto a coincidencia literal.
                    let sc = frecency_score(e.count, e.last_used_secs, now_secs)
                        + ngram_project_bonus(&e.project_dir, active_project_dir)
                        + gram
                        - 15;
                    let (entropy, top1_p) = distribution_entropy_and_top1_prob(entries, e.count);
                    let strong = e.count >= 2
                        && entropy <= MAX_ENTROPY_CHAIN_BITS
                        && top1_p >= MIN_TOP1_PROB_CHAIN;
                    if best_lemma.as_ref().is_none_or(|(b, _, _)| sc > *b) {
                        best_lemma = Some((sc, e.word.clone(), strong));
                    }
                }
            }
            if let Some((_, word, strong)) = best_lemma {
                return Some((word, false, strong));
            }
        }
        None
    }
}

/// Diccionario compacto curado de continuaciones naturales para desarrollo/Cockpit en español e inglés.
/// Prioridad más baja: solo se usa cuando `AutocompleteUsage` y el contexto del hilo no producen coincidencia.
const CURATED_DEV_PHRASES_ES: &[&str] = &[
    "revisa los cambios y corre los tests",
    "corrige el error y verifica con los tests",
    "arregla el fallo y vuelve a compilar",
    "explica cómo funciona este módulo paso a paso",
    "implementa esta funcionalidad con pruebas unitarias",
    "agrega pruebas unitarias para este cambio",
    "añade tests unitarios y verifica que pasen",
    "optimiza el rendimiento sin romper compatibilidad",
    "refactoriza este código para hacerlo más limpio",
    "resume los cambios realizados y el resultado de las pruebas",
    "busca dónde se define y usa este símbolo",
    "compila y ejecuta los tests del proyecto",
    "crea un plan paso a paso antes de editar",
    "actualiza la implementación y verifica con cargo test",
    "verifica que compila sin warnings y pasan los tests",
    "haz commit y push de los cambios",
    "muestra el diff de los cambios realizados",
    "analiza la causa raíz del problema",
    "debuggea este error y propón una solución",
    "mejora la legibilidad y cobertura de tests",
    "corre los tests y reporta el resultado",
    "comprueba que no haya regresiones",
    "necesito que mejores el rendimiento y la precisión",
    "quiero que arregles esto y subas la actualización",
    "arréglalo y súbelo a git para probar la actualización",
    "me avisas cuando esté listo",
    "sube los cambios a main y verifica el CI",
    "asegúrate de que funcione en Windows, macOS y Linux",
    "puedes revisar por qué está fallando esto",
    "haz una auditoría completa de rendimiento y bugs",
    "continúa con el siguiente paso pendiente",
    "revierte el último cambio y prueba un enfoque más simple",
];

const CURATED_DEV_PHRASES_EN: &[&str] = &[
    "fix the error and run the tests",
    "review the changes and run the tests",
    "explain how this module works step by step",
    "implement this feature with unit tests",
    "add unit tests for this change",
    "refactor this code to make it cleaner",
    "optimize performance without breaking compatibility",
    "summarize the changes made and test results",
    "search where this symbol is defined and used",
    "check that everything builds and tests pass",
    "verify with cargo test and report the output",
    "update the implementation and add unit tests",
    "create a step-by-step plan before editing",
    "run the unit tests and fix any failures",
    "build and verify there are no warnings",
    "debug this issue and identify the root cause",
    "improve readability and edge-case handling",
    "write unit tests covering the main edge cases",
    "commit and push these changes",
    "show the diff of the modified files",
    "analyze the root cause of this issue",
    "check for regressions across the workspace",
    "can you review this and suggest improvements",
    "please fix the failing tests and verify",
    "help me debug why this is failing",
    "how does this function handle edge cases",
    "what is causing this error and how do we fix it",
    "where is this symbol defined and called",
    "why does this fail under concurrent load",
    "let's make this faster and reduce memory usage",
    "clean up dead code and unused imports",
    "make sure it works on Windows, macOS, and Linux",
    "compare the performance before and after this change",
    "audit this module for bugs and security issues",
    "continue with the next pending step and verify",
    "revert the last change and try a simpler approach",
];

const CURATED_GENERAL_PHRASES_ES: &[&str] = &[
    "ayúdame a redactar un mensaje claro y breve",
    "resume este texto en 3 puntos clave",
    "explícame esto de forma sencilla paso a paso",
    "haz un plan paso a paso para organizar esto",
    "traduce esto al inglés de forma natural",
    "corrige la redacción y ortografía de este texto",
    "dame 3 opciones breves para responder",
    "compara los pros y contras de estas opciones",
];

const CURATED_GENERAL_PHRASES_EN: &[&str] = &[
    "help me write a clear and concise message",
    "summarize this text in 3 key bullet points",
    "explain this simply step by step",
    "create a step-by-step plan to organize this",
    "translate this into natural Spanish",
    "proofread and polish this text for clarity",
    "give me 3 short options to reply",
    "compare the pros and cons of these options",
    "can you make this shorter and more direct",
    "please draft a polite follow-up email",
];

fn match_curated_in_lists(trimmed: &str, trimmed_chars: usize, lists: &[&[&str]]) -> Option<String> {
    let folded_query = fold_spanish(trimmed);
    for &list in lists {
        for &phrase in list {
            let phrase_chars = phrase.chars().count();
            if phrase_chars <= trimmed_chars + 1 {
                continue;
            }
            let folded_phrase = fold_spanish(phrase);
            if folded_phrase.starts_with(&folded_query) {
                let suffix: String = phrase.chars().skip(trimmed_chars).collect();
                if !suffix.is_empty() {
                    return Some(suffix);
                }
            }
        }
    }
    const POLITE_PREFIXES: &[&str] = &[
        "please ",
        "can you ",
        "could you ",
        "por favor ",
        "puedes ",
    ];
    for &pol in POLITE_PREFIXES {
        if let Some(rest_folded) = folded_query.strip_prefix(pol) {
            let rest_chars = rest_folded.chars().count();
            if rest_chars >= 2 {
                for &list in lists {
                    for &phrase in list {
                        let phrase_chars = phrase.chars().count();
                        if phrase_chars <= rest_chars + 1 {
                            continue;
                        }
                        if fold_spanish(phrase).starts_with(rest_folded) {
                            let suffix: String = phrase.chars().skip(rest_chars).collect();
                            if !suffix.is_empty() {
                                return Some(suffix);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// Devuelve una continuación curada (español o inglés) para arranque en frío (*cold start*)
/// tras 1 palabra + espacio o una palabra parcial de >= 2 caracteres, auto-detectando el idioma del borrador.
pub fn curated_fallback_suggestion(draft: &str, prefer_spanish: bool) -> Option<String> {
    let trimmed = draft.trim_start();
    let trimmed_chars = trimmed.chars().count();
    if trimmed_chars < 2 || trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let effective_es = detect_draft_prefer_spanish(trimmed, "", prefer_spanish);
    let lists: [&[&str]; 2] = if effective_es {
        [CURATED_DEV_PHRASES_ES, CURATED_DEV_PHRASES_EN]
    } else {
        [CURATED_DEV_PHRASES_EN, CURATED_DEV_PHRASES_ES]
    };
    match_curated_in_lists(trimmed, trimmed_chars, &lists)
}

/// Variante general (sin jerga técnica/dev) para Modo Simple y chats de asistente personal (ES + EN).
pub fn curated_general_fallback_suggestion(draft: &str, prefer_spanish: bool) -> Option<String> {
    let trimmed = draft.trim_start();
    let trimmed_chars = trimmed.chars().count();
    if trimmed_chars < 2 || trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let effective_es = detect_draft_prefer_spanish(trimmed, "", prefer_spanish);
    let lists: [&[&str]; 2] = if effective_es {
        [CURATED_GENERAL_PHRASES_ES, CURATED_GENERAL_PHRASES_EN]
    } else {
        [CURATED_GENERAL_PHRASES_EN, CURATED_GENERAL_PHRASES_ES]
    };
    match_curated_in_lists(trimmed, trimmed_chars, &lists)
}

/// Continuaciones naturales de mitad de oración y colocaciones frecuentes (ES + EN).
/// Se evalúa sobre la cláusula final del borrador (tras `.`, `,`, `;`, `?`, `!`, `\n`), tanto
/// tras espacio final (`"necesito que "`) como a mitad de una palabra (`"sin rom"`).
const MID_CLAUSE_DEV_ES: &[(&str, &str)] = &[
    ("me avisas cuando", "esté listo"),
    ("avisame cuando", "termine de compilar"),
    ("lo antes", "posible"),
    ("paso a", "paso"),
    ("sin romper", "compatibilidad ni tests existentes"),
    ("sin tener que", "escribirlo todo manualmente"),
    ("necesito que mejores", "el rendimiento y la precisión"),
    ("necesito que arregles", "este error y verifiques"),
    ("necesito que revises", "los cambios y corras los tests"),
    ("necesito que", "revises y arregles esto"),
    ("quiero que lo", "arregles y lo subas"),
    ("quiero que", "arregles esto y lo verifiques"),
    ("quiero ver", "si realmente funciona bien"),
    ("arreglalo y", "súbelo a git"),
    ("arregla esto y", "corre los tests"),
    ("asegurate de que", "pasen todos los tests"),
    ("asegurate de", "que funcione en Windows, macOS y Linux"),
    ("que se puede", "mejorar en rendimiento y consumo"),
    ("que pasa si", "cambiamos este comportamiento"),
    ("para que sea", "más rápido y consuma menos"),
    ("para que funcione", "en Windows, macOS y Linux"),
    ("para ver si", "funciona correctamente"),
    ("para que", "funcione mejor y más rápido"),
    ("antes de", "hacer commit y push"),
    ("despues de", "verificar que pasen los tests"),
    ("como funciona", "este módulo paso a paso"),
    ("como puedo", "hacer para que funcione mejor"),
    ("como hago", "para mejorar esta parte"),
    ("por ejemplo", "si quiero hacer esto"),
    ("por que esta", "fallando esto"),
    ("por que no", "funciona como debería"),
    ("por que", "ocurre este error"),
    ("donde esta", "definido y dónde se usa"),
    ("no hay forma", "de mejorar esta parte"),
    ("no hay manera", "de que funcione así"),
    ("hay alguna forma", "de hacerlo más rápido y limpio"),
    ("en cuanto", "estará listo esto"),
    ("cuanto tarda", "en compilar y terminar"),
    ("cuanto peso", "le suma a la app"),
    ("tiene sentido", "hacerlo de esta forma"),
    ("se puede", "mejorar todavía más"),
    ("no se si", "conviene cambiar esta parte"),
    ("no me deja", "hacer esto correctamente"),
    ("creo que", "es mejor hacerlo así"),
    ("parece que", "todavía falta ajustar esto"),
    ("me gustaria", "que funcione más fluido y preciso"),
    ("al menos", "una frase completa por delante"),
    ("lo que quiero", "es que sea más preciso"),
    ("lo que pasa", "es que no coincide con el contexto"),
    ("el problema es", "que no respeta el idioma"),
    ("ahora mismo", "está funcionando así"),
    ("todavia no", "se ha probado esa parte"),
    ("ya esta", "listo para probar"),
    ("vale entonces", "aplica los cambios y verifica"),
    ("bueno entonces", "vamos a probarlo así"),
    ("si quieres", "puedes hacerlo ahora"),
    ("si puedes", "mejora también esta parte"),
    ("tengo un problema", "con esta parte del código"),
    ("tengo una duda", "sobre cómo funciona esto"),
    ("hay un error", "al ejecutar esta parte"),
    ("dime si", "falta algo más por revisar"),
    ("puedes hacer", "que sea más natural y preciso"),
    ("ademas de", "esto también revisa los tests"),
    ("mas o menos", "cuánto tiempo tarda esto"),
    ("en español", "y sin mezclar palabras en inglés"),
    ("haz un plan", "paso a paso antes de editar"),
    ("haz una auditoria", "de rendimiento, memoria y bugs"),
    ("sube la", "actualización a git"),
    ("sube los", "cambios a main"),
    ("corre los", "tests y verifica que pasen"),
    ("ejecuta los", "tests y reporta el resultado"),
    ("y verifica que", "no haya regresiones"),
    ("y verifica", "con cargo test"),
    ("y sube", "los cambios a main"),
    ("y corre", "los tests"),
    ("y agrega", "pruebas unitarias"),
    ("sistema de prediccion", "en el texto"),
    ("sistema de", "predicción de texto"),
    ("consumo de", "RAM, CPU y batería"),
    ("manejo de", "errores y casos borde"),
    ("pruebas unitarias", "para cubrir este cambio"),
    ("interfaz de", "usuario más limpia y rápida"),
    ("en tiempo", "real sin bloquear la UI"),
    ("no pares hasta", "completar y verificar todo"),
    ("en vez de", "duplicar lógica"),
    ("en lugar de", "reemplazarlo por completo"),
    ("puedes revisar", "los cambios y correr los tests"),
    ("puedes mejorar", "el rendimiento y la calidad"),
    ("mejora el", "rendimiento y la precisión"),
    ("mejora la", "velocidad y experiencia de uso"),
    ("mejorar el", "rendimiento y la precisión"),
    ("mejorar la", "velocidad y experiencia de uso"),
    ("tambien debe", "funcionar en inglés y español"),
    ("tambien agrega", "tests unitarios"),
    ("a ver si", "pasan todos los tests"),
    ("me sale", "este error al ejecutar"),
    ("no funciona", "correctamente en Windows"),
];

const MID_CLAUSE_DEV_EN: &[(&str, &str)] = &[
    ("let me know when", "it's ready"),
    ("as soon as", "possible"),
    ("step by", "step"),
    ("without breaking", "existing behavior or tests"),
    ("i need you to", "fix this and run the tests"),
    ("i want you to", "review this and apply the fix"),
    ("make sure all", "tests pass without warnings"),
    ("make sure it", "works on Windows, macOS, and Linux"),
    ("make sure", "all tests pass and nothing regresses"),
    ("so that it", "runs faster and uses less memory"),
    ("so that", "it works cleanly across all platforms"),
    ("before", "committing and pushing"),
    ("after", "verifying all tests pass"),
    ("and push", "the changes to main"),
    ("and run", "the unit tests"),
    ("and verify", "that everything passes"),
    ("and add", "unit tests covering edge cases"),
    ("why is this", "failing"),
    ("how does this", "work step by step"),
    ("where is this", "defined and called"),
    ("add unit", "tests for this change"),
    ("fix the", "error and run the tests"),
    ("review the", "changes and flag any issues"),
    ("optimize the", "performance and memory usage"),
    ("improve the", "predictive text quality and speed"),
    ("instead of", "duplicating the logic"),
    ("don't stop until", "everything is fixed and verified"),
    ("across", "Windows, macOS, and Linux"),
    ("in real", "time without blocking the UI"),
    ("can you also", "add unit tests for this"),
    ("can you", "review the changes and verify"),
    ("could you", "check why this is failing"),
    ("please fix", "the issue and run the tests"),
    ("check if", "there are any regressions"),
    ("for example", "if I want to do this"),
    ("is there any way", "to make this faster and cleaner"),
    ("no way to", "make this work properly"),
    ("how long will", "it take to finish"),
    ("what happens if", "we change this behavior"),
    ("how can i", "improve this part"),
    ("how do i", "make this work cleanly"),
    ("i think", "it is better to do it this way"),
    ("it seems like", "this still needs a small fix"),
    ("i would like", "it to feel smoother and more accurate"),
    ("at least", "a full phrase ahead"),
    ("to see if", "it works as expected"),
    ("what i want", "is for it to be more accurate"),
    ("the problem is", "that it ignores the context"),
    ("without having to", "type everything manually"),
    ("more or less", "how long does this take"),
    ("right now", "it is behaving like this"),
    ("not yet", "tested on this branch"),
    ("if you want", "we can apply it right now"),
    ("if you can", "also improve this part"),
    ("does it make sense", "to do it this way"),
    ("i have a problem", "with this part of the code"),
    ("i have a question", "about how this works"),
    ("there is an error", "when I try to run this"),
    ("let me know if", "anything else is missing"),
    ("can you make it", "work in both English and Spanish"),
    ("it should", "work cleanly without errors"),
    ("we still need to", "add tests and verify"),
    ("in english", "without mixing Spanish words"),
];

const MID_CLAUSE_GENERAL_ES: &[(&str, &str)] = &[
    ("me avisas cuando", "esté listo"),
    ("avisame cuando", "esté listo"),
    ("lo antes", "posible"),
    ("paso a", "paso"),
    ("en 3 puntos", "clave"),
    ("de forma", "clara y concisa"),
    ("por ejemplo", "en este caso"),
    ("no hay forma", "de mejorar esto"),
    ("como puedo", "hacer esto más fácil"),
    ("que pasa si", "probamos otra opción"),
    ("creo que", "es mejor hacerlo así"),
    ("me gustaria", "que fuera más claro y natural"),
    ("para ver si", "queda mejor así"),
    ("sin tener que", "repetirlo todo"),
    ("al menos", "un par de opciones claras"),
    ("tiene sentido", "hacerlo de esta manera"),
    ("necesito que", "me ayudes a redactar esto"),
    ("quiero que", "sea más corto y directo"),
    ("para que", "quede más claro y natural"),
    ("en vez de", "sonar tan formal"),
    ("dame 3", "opciones breves"),
];

const MID_CLAUSE_GENERAL_EN: &[(&str, &str)] = &[
    ("let me know when", "it's ready"),
    ("as soon as", "possible"),
    ("step by", "step"),
    ("in 3 key", "bullet points"),
    ("more clearly", "and concisely"),
    ("i need you to", "help me draft a clear reply"),
    ("make sure", "it sounds natural and concise"),
    ("so that", "it is easier to read"),
    ("instead of", "sounding too formal"),
    ("give me 3", "short options"),
    ("for example", "in this case"),
    ("is there any way", "to make this simpler"),
    ("what happens if", "we try another approach"),
    ("i think", "it is clearer this way"),
    ("i would like", "it to sound more natural"),
    ("to see if", "it reads better"),
    ("without having to", "rewrite everything"),
    ("at least", "a couple of clear options"),
    ("does it make sense", "to structure it this way"),
];

fn match_mid_clause_table(
    clause: &str,
    ends_with_space: bool,
    table: &[(&str, &str)],
) -> Option<(usize, String)> {
    let spans = extract_word_spans(clause);
    if spans.is_empty() {
        return None;
    }
    let mut best: Option<(usize, String)> = None;
    if ends_with_space {
        // Try longest matching trigger suffix (up to 4 trailing words).
        let max_k = spans.len().min(4);
        for k in (1..=max_k).rev() {
            let tail_key = spans[spans.len() - k..]
                .iter()
                .map(|w| w.folded.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            for &(trigger, cont) in table {
                if trigger == tail_key {
                    let priority = k * 100 + trigger.len();
                    if best.as_ref().is_none_or(|(p, _)| priority > *p) {
                        best = Some((priority, cont.to_string()));
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
    } else {
        // User is halfway through typing either the last word of a trigger OR the first word of a continuation.
        let last = spans.last()?;
        if last.end_byte != clause.len() {
            return None;
        }
        let last_chars = last.raw.chars().count();
        if last_chars < 2 {
            return None;
        }
        // Case 1: Previous 1..=3 words match `trigger` and `last` prefixes the continuation's first word.
        if spans.len() >= 2 {
            let prev_spans = &spans[..spans.len() - 1];
            let max_k = prev_spans.len().min(3);
            for k in (1..=max_k).rev() {
                let prev_key = prev_spans[prev_spans.len() - k..]
                    .iter()
                    .map(|w| w.folded.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                for &(trigger, cont) in table {
                    if trigger != prev_key {
                        continue;
                    }
                    let cont_folded = fold_spanish(cont);
                    if cont_folded.starts_with(&last.folded)
                        && cont.chars().count() > last_chars + 1
                    {
                        let suffix: String = cont.chars().skip(last_chars).collect();
                        if !suffix.is_empty() {
                            let priority = k * 120 + last_chars * 10;
                            if best.as_ref().is_none_or(|(p, _)| priority > *p) {
                                best = Some((priority, suffix));
                            }
                        }
                    }
                }
                if best.is_some() {
                    break;
                }
            }
        }
        // Case 2: Trailing 1..=3 words prefix the full `"<trigger> <cont>"` phrase (e.g. `"sin rom"` -> `"per compatibilidad..."`).
        if best.is_none() {
            let max_k = spans.len().min(3);
            for k in (1..=max_k).rev() {
                let tail_key = spans[spans.len() - k..]
                    .iter()
                    .map(|w| w.folded.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let tail_chars = tail_key.chars().count();
                if tail_chars < 4 {
                    continue;
                }
                for &(trigger, cont) in table {
                    let full = format!("{trigger} {cont}");
                    let full_folded = fold_spanish(&full);
                    if full_folded.starts_with(&tail_key) && full.chars().count() > tail_chars + 2 {
                        // Compute exact suffix after the user's partial last word.
                        if let Some(trig_rest) = trigger.strip_prefix(&tail_key) {
                            let suffix = if trig_rest.is_empty() {
                                format!(" {cont}")
                            } else {
                                format!("{trig_rest} {cont}")
                            };
                            let priority = k * 80 + tail_chars;
                            if best.as_ref().is_none_or(|(p, _)| priority > *p) {
                                best = Some((priority, suffix));
                            }
                        }
                    }
                }
                if best.is_some() {
                    break;
                }
            }
        }
    }
    best
}

/// Returns `true` if a `.` at byte offset `dot_idx` is a real sentence/clause boundary
/// (at end-of-string or followed by whitespace), preserving internal dots in filenames
/// and versions like `composer.rs`, `Cargo.toml`, or `v0.2.199`.
fn is_sentence_dot_boundary(text: &str, dot_idx: usize) -> bool {
    text[dot_idx + 1..]
        .chars()
        .next()
        .is_none_or(char::is_whitespace)
}

/// Splits text into sentences on `\n`, `!`, `?`, `;`, and `.` only when `.` is a real sentence boundary.
fn split_sentences_preserving_dots(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        let is_boundary = match ch {
            '\n' | '!' | '?' | ';' => true,
            '.' => is_sentence_dot_boundary(text, idx),
            _ => false,
        };
        if is_boundary {
            out.push(&text[start..idx]);
            start = idx + ch.len_utf8();
        }
    }
    if start <= text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Returns the active trailing clause after `\n`, `!`, `?`, `;`, `,`, or a sentence-boundary `.`.
fn trailing_clause_preserving_dots(draft: &str) -> &str {
    for (idx, ch) in draft.char_indices().rev() {
        let is_boundary = match ch {
            '\n' | '!' | '?' | ';' | ',' => true,
            '.' => is_sentence_dot_boundary(draft, idx),
            _ => false,
        };
        if is_boundary {
            return &draft[idx + ch.len_utf8()..];
        }
    }
    draft
}

/// Predictor bilingüe (ES + EN) de cláusulas y colocaciones tanto al inicio como a mitad de oración.
pub fn suggest_bilingual_continuation(
    draft: &str,
    last_ai_text: &str,
    ui_prefer_spanish: bool,
    is_non_dev_chat: bool,
) -> Option<String> {
    let trimmed = draft.trim_start();
    if trimmed.chars().count() < 2 || trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let ends_with_space = draft.ends_with(char::is_whitespace);
    // Focus on the active trailing clause after sentence/clause punctuation without splitting filenames.
    let clause = trailing_clause_preserving_dots(draft).trim_start();
    if clause.is_empty() {
        return None;
    }
    let effective_es = detect_draft_prefer_spanish(clause, last_ai_text, ui_prefer_spanish);
    // Strict language isolation: never fall back to the opposite language table.
    let tables: [&[(&str, &str)]; 2] = if is_non_dev_chat {
        if effective_es {
            [MID_CLAUSE_GENERAL_ES, MID_CLAUSE_DEV_ES]
        } else {
            [MID_CLAUSE_GENERAL_EN, MID_CLAUSE_DEV_EN]
        }
    } else if effective_es {
        [MID_CLAUSE_DEV_ES, MID_CLAUSE_GENERAL_ES]
    } else {
        [MID_CLAUSE_DEV_EN, MID_CLAUSE_GENERAL_EN]
    };
    for table in tables {
        if let Some((_, suffix)) = match_mid_clause_table(clause, ends_with_space, table)
            && !suffix.is_empty()
        {
            return Some(suffix);
        }
    }
    None
}

const VOCAB_ES: &[&str] = &[
    "abajo", "abrir", "abriendo", "acabar", "acelerar", "acerca", "activar", "actual",
    "actualización", "actualizaciones", "actualizador", "actualizar", "actualizando", "actualizado",
    "adelante", "además", "agente", "agentes", "agregar", "agregando", "agrupar", "ahora",
    "ajustar", "ajustando", "ajuste", "ajustes", "alguien", "alrededor", "analizar", "analizando",
    "animación", "anterior", "antes", "añadir", "aplicación", "aplicaciones", "aprovechar",
    "archivo", "archivos", "arquitectura", "arreglar", "arreglando", "arreglado", "arregles",
    "arriba", "asegurar", "auditoría", "audio", "aumentar", "aunque", "autenticación",
    "autocompletado", "automáticamente", "automático", "automática", "aviso", "avisos", "ayudar",
    "bajar", "bastante", "batería", "bloque", "bloquear", "bloques", "borrar", "botón", "botones",
    "breve", "bueno", "buscar", "buscando", "búsqueda", "caché", "calcular", "calidad", "cambiar",
    "cambiando", "cambio", "cambios", "campo", "campos", "cantidad", "cargar", "cargando",
    "carpeta", "carpetas", "caso", "causa", "centro", "cerca", "cerrar", "cerrando", "cierre",
    "clara", "claro", "clave", "claves", "cliente", "código", "color", "colores", "combinar",
    "comenzar", "comparar", "compatibilidad", "compilación", "compilar", "compilando", "compilado",
    "compile", "complejo", "completar", "completando", "completa", "completo", "componente",
    "componentes", "comportamiento", "comprender", "comprobar", "comprobando", "común", "conectar",
    "conectando", "conexión", "conexiones", "configuración", "configurar", "confirmar",
    "conseguir", "conservar", "consola", "construir", "consumo", "contexto", "continuar", "contra",
    "convertir", "copiar", "correcta", "correctamente", "correcto", "corregir", "corrigiendo",
    "corregido", "corrijas", "correr", "corriendo", "corrido", "corra", "cortar", "corto", "costo",
    "creación", "crear", "creando", "creer", "cualquier", "cuándo", "cuanto", "cuenta", "cuentas",
    "dato", "datos", "debajo", "deber", "decidir", "decir", "diciendo", "dejar", "delante",
    "demasiado", "dentro", "depuración", "depurar", "dependencia", "dependencias", "derecha",
    "desactivar", "desarrollo", "descarga", "descargar", "desconectar", "desde", "deshabilitar",
    "desinstalar", "después", "detalle", "detalles", "detener", "diagnosticar", "diferente",
    "diferentes", "directamente", "diseñar", "diseño", "dispositivo", "dispositivos", "dividir",
    "documentación", "dónde", "durante", "editar", "editando", "efecto", "ejecución", "ejecutar",
    "ejecutando", "ejecutes", "ejemplo", "ejemplos", "elegir", "elemento", "elementos", "eliminar",
    "empezar", "encima", "encontrar", "encontrando", "enlace", "enlaces", "entender", "entonces",
    "entorno", "entrada", "entrar", "entre", "enviar", "enviando", "equipo", "equipos", "error",
    "errores", "escribir", "escribiendo", "escritorio", "espaciado", "espacio", "específico",
    "esperar", "estado", "estar", "estilo", "estructura", "evaluación", "evaluar", "evitar",
    "exacta", "exacto", "experiencia", "explicación", "explicar", "explicando", "extensión",
    "extensiones", "fácilmente", "fallar", "fallando", "fallado", "fallo", "fallos", "faltar",
    "filtrar", "final", "forma", "formato", "frase", "frases", "fuente", "fuera", "funcionalidad",
    "funcionamiento", "funcionar", "funcione", "funcionando", "garantizar", "generación",
    "general", "generar", "generando", "grande", "grupo", "grupos", "guardar", "guardando",
    "gustar", "habilitar", "hacer", "haciendo", "hacia", "hasta", "herramienta", "herramientas",
    "hilo", "hilos", "historial", "icono", "iconos", "idioma", "imagen", "imágenes",
    "implementación", "implementar", "implementando", "importante", "imposible", "incluir",
    "información", "inicialización", "inicio", "instalación", "instalador", "instalar",
    "instalando", "integración", "intentar", "intentando", "interfaz", "interfaces", "investigar",
    "izquierda", "largo", "latencia", "leer", "leyendo", "lejos", "lenta", "lento", "límite",
    "límites", "limpiar", "limpiando", "limpieza", "línea", "líneas", "lista", "llegar", "llevar",
    "lograr", "lugar", "manera", "mantener", "margen", "mediante", "medir", "mejora", "mejor",
    "mejorar", "mejorando", "memoria", "mensaje", "mensajes", "menú", "meter", "mientras",
    "migración", "misma", "mismo", "modelo", "modelos", "modificar", "modificando", "modo",
    "módulo", "módulos", "momento", "mostrar", "mostrando", "motivo", "motor", "mover", "moviendo",
    "mucho", "natural", "navegación", "necesario", "necesitar", "ninguna", "ninguno", "nivel",
    "normal", "notificación", "nueva", "nuevas", "nuevo", "nuevos", "número", "nunca", "objetivo",
    "obtener", "ocultar", "opción", "opciones", "optimización", "optimizar", "optimizando",
    "orden", "ordenar", "organizar", "palabra", "palabras", "panel", "paneles", "pantalla",
    "pantallas", "parámetro", "parámetros", "parar", "parecer", "parte", "particular", "pasar",
    "pasando", "paso", "pasos", "pegar", "pendiente", "pendientes", "pensar", "pequeña",
    "pequeñas", "pequeño", "pequeños", "perfil", "perfiles", "permisos", "permitir",
    "persistencia", "peso", "pestaña", "pestañas", "planificar", "plantilla", "plantillas",
    "poder", "poner", "porque", "posible", "precio", "precisión", "predecir", "prediciendo",
    "predicción", "predictivo", "preferencias", "preferir", "pregunta", "preguntas", "preservar",
    "prevenir", "principal", "principio", "probar", "probando", "problema", "problemas", "proceso",
    "procesos", "protocolo", "proyecto", "proyectos", "prueba", "pruebas", "publicar", "puerto",
    "punto", "quedar", "querer", "quién", "quitar", "rápida", "rápido", "razón", "realmente",
    "recibir", "recibiendo", "reciente", "redacción", "reducir", "refactorización", "refactorizar",
    "registro", "registros", "regla", "reglas", "regresión", "regresiones", "reiniciar",
    "reiniciando", "rendimiento", "repositorio", "repositorios", "reproducir", "resolver",
    "resolviendo", "respuesta", "respuestas", "resultado", "resultados", "resumen", "resumir",
    "revisión", "revisar", "revisando", "revises", "ruta", "rutas", "saber", "sacar", "salir",
    "saliendo", "sección", "secciones", "según", "seguir", "siguiendo", "seguridad", "selección",
    "sencillo", "separar", "servidor", "servidores", "servir", "sesión", "sesiones", "siempre",
    "siguiente", "simple", "simplificar", "sincronización", "sistema", "sistemas", "sobre",
    "solución", "soluciones", "solucionar", "sonido", "soportar", "subir", "subiendo",
    "suficiente", "sugerencia", "sugerencias", "sugerir", "sugiriendo", "tabla", "tamaño",
    "también", "tampoco", "tardar", "tarea", "tareas", "teclado", "telemetría", "tema", "tener",
    "terminal", "terminar", "texto", "tiempo", "todavía", "tomar", "traducir", "traer",
    "transformar", "transición", "turno", "turnos", "unir", "usar", "usando", "usuario",
    "usuarios", "utilizar", "validación", "validar", "validando", "valor", "velocidad", "ventana",
    "ventanas", "verdad", "verificación", "verificar", "verificando", "verifiques", "versión",
    "versiones", "video", "visualización", "volver",
];

const VOCAB_EN: &[&str] = &[
    "accessibility", "actually", "ahead", "algorithm", "alignment", "already", "although", "always",
    "animation", "another", "anything", "application", "architecture", "around",
    "argument", "assistant", "asynchronous", "authentication", "autocomplete", "automatic",
    "background", "battery", "because", "before", "behind", "benchmark", "better", "between",
    "branch", "branches", "breaking", "breakpoint",
    "browser", "build", "building", "caching", "callback", "cancellation", "carefully", "change",
    "changes", "check", "checking", "cleanup", "clearly", "clipboard", "command", "commit",
    "commits", "compatibility", "compilation", "compile", "compiling", "completely", "component",
    "components", "compression", "concurrency", "configuration", "connection", "console",
    "container", "context", "continue", "controller", "coverage", "currently", "database",
    "debugging", "default", "dependency", "dependencies", "deployment", "description", "desktop",
    "detection", "development", "diagnostics", "dictionary", "different", "directly", "directory",
    "disabled", "dispatch", "display", "documentation", "download", "dropdown", "duplicate",
    "easily", "editing", "efficiency", "element", "enabled", "encoding", "endpoint", "endpoints",
    "enough", "environment", "error", "errors", "especially", "evaluation", "everything",
    "exactly", "example", "exception", "execution", "experience", "explanation", "extension",
    "failing", "fallback", "faster", "feature", "features", "feedback", "file", "files",
    "filtering", "finally", "fixing", "formatting", "forward", "framework", "function",
    "functions", "functionality", "general", "generation", "getting", "handling", "hardware",
    "highlight", "history", "however", "identifier", "implementation", "implement", "implementing",
    "important", "impossible", "improvement", "improvements", "indexing", "indicator", "inference",
    "initialization", "installation", "installer", "instead", "integration", "interface",
    "interval", "investigation", "issue", "issues", "keyboard", "knowing", "language", "latency",
    "layout", "library", "lifecycle", "loading", "logging", "looking", "making", "markdown",
    "matching", "maybe", "meaning", "memory", "message", "messages", "metadata", "migration",
    "minimal", "missing", "mobile", "module", "modules", "monitor", "natural", "navigation",
    "necessary", "network", "nothing", "notification", "obviously", "optimization", "optimize",
    "optimizing", "orchestrator", "otherwise", "output", "overlay", "package", "packages",
    "packaging", "padding", "parallel", "parameter", "parsing", "particular", "password",
    "pattern", "pending", "performance", "perhaps", "permission", "permissions", "persistence",
    "phrase", "phrases", "pipeline", "platform", "platforms", "polling", "possible", "prediction",
    "predictive", "preference", "preferences", "preview", "priority", "probably", "problem",
    "process", "processes", "profile", "progress", "project", "projects", "properly", "protocol",
    "provider", "publish", "pushing", "quality", "queue", "quickly", "readability", "really",
    "recently", "recovery", "refactor", "refactoring", "reference", "regression", "regressions",
    "release", "reliability", "remember", "rendering", "repository", "request", "resolution",
    "resource", "resources", "response", "responsiveness", "restart", "result", "results",
    "review", "reviewing", "routing", "running", "runtime", "sandbox", "saving", "schedule",
    "schema", "screenshot", "script", "scripts", "scrolling", "search", "searching", "security",
    "selection", "semantic", "sentence", "sentences", "sequence", "server", "servers", "session",
    "sessions", "settings", "several", "shortcut", "shortly", "should", "sidebar", "signature",
    "similar", "simple", "simply", "skeleton", "smaller", "snapshot", "solution", "something",
    "sometimes", "somewhere", "sorting", "spacing", "specific", "stability", "staging", "startup",
    "statement", "still", "storage", "streaming", "structure", "suddenly", "suggestion",
    "suggestions", "summary", "summarize", "support", "synchronization", "synchronous",
    "telemetry", "template", "templates", "terminal", "test", "testing", "tests", "thread",
    "threading", "threads", "throttle", "through", "timeout", "timestamp", "together", "token",
    "tokens", "toolbar", "tooltip", "towards", "tracking", "transaction", "transition",
    "translation", "transport", "trigger", "trying", "typing", "understand", "understanding",
    "update", "updater", "updates", "updating", "upgrade", "upload", "usage", "user", "users",
    "usually", "validation", "variable", "variables", "verification", "verify", "verifying",
    "version", "viewport", "visibility", "warning", "warnings", "whether", "window", "windows",
    "without", "words", "workflow", "working", "workspace",
];

/// Completa la palabra parcial final (>= 3 caracteres alfabéticos) a mitad de frase usando:
/// 1) Vocabulario vivo de la última respuesta del asistente (términos del tema actual),
/// 2) Diccionario bilingüe curado (ES/EN según idioma detectado), preservando tildes.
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
    // Do not suggest mid-word if the user already typed trailing punctuation.
    if clean_last.is_empty() || !last_raw.ends_with(clean_last) {
        return None;
    }
    let last_chars = clean_last.chars().count();
    if last_chars < 3 || !clean_last.chars().all(char::is_alphabetic) {
        return None;
    }
    let folded_last = fold_spanish(clean_last);
    // Extraer palabras previas (`prev2`, `prev1`) preservando `¿`/`¡` iniciales para señal ES.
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
            if w_chars <= last_chars + 1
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
            // Prefer accented spelling if encountered.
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
            if suffix.chars().count() >= 2 {
                return Some(suffix);
            }
        }
    }

    // 2. Curated bilingual vocabulary (pre-folded once in OnceLock — zero per-keystroke String allocs).
    static VOCAB_ES_FOLDED: std::sync::OnceLock<Vec<(String, &'static str, usize)>> =
        std::sync::OnceLock::new();
    static VOCAB_EN_FOLDED: std::sync::OnceLock<Vec<(String, &'static str, usize)>> =
        std::sync::OnceLock::new();
    let es_bank = VOCAB_ES_FOLDED.get_or_init(|| {
        VOCAB_ES
            .iter()
            .map(|&w| (fold_spanish(w), w, w.chars().count()))
            .collect()
    });
    let en_bank = VOCAB_EN_FOLDED.get_or_init(|| {
        VOCAB_EN
            .iter()
            .map(|&w| (fold_spanish(w), w, w.chars().count()))
            .collect()
    });
    // Strict language isolation: never complete a Spanish word using the English dictionary.
    let bank = if effective_es {
        es_bank.as_slice()
    } else {
        en_bank.as_slice()
    };
    let mut best: Option<(i32, &str)> = None;
    for (folded, word, w_chars) in bank {
        if *w_chars <= last_chars + 1 || !folded.starts_with(&folded_last) {
            continue;
        }
        let g = if prev1.is_empty() {
            0
        } else {
            crate::predictive::spanish_grammar_score(prev2, prev1, word)
        };
        if g <= -90 {
            continue;
        }
        // Priorizar concordancia gramatical española y, a igualdad, palabra más concisa.
        let score = g * 4 - (*w_chars as i32);
        if best.is_none_or(|(b_sc, _)| score > b_sc) {
            best = Some((score, *word));
        }
    }
    if let Some((_, word)) = best {
        let suffix: String = word.chars().skip(last_chars).collect();
        if suffix.chars().count() >= 2 {
            return Some(suffix);
        }
    }
    None
}

#[derive(Debug, Clone)]
struct WordSpan<'a> {
    raw: &'a str,
    folded: String,
    end_byte: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordMatch {
    Exact,
    Prefix,
    Typo,
}

fn distribution_entropy_and_top1_prob(entries: &[NextWordEntry], best_count: u32) -> (f32, f32) {
    let total: u32 = entries.iter().map(|e| e.count).sum();
    if total == 0 {
        return (f32::MAX, 0.0);
    }
    let total_f = total as f32;
    let mut entropy = 0.0f32;
    for e in entries {
        if e.count > 0 {
            let p = (e.count as f32) / total_f;
            entropy -= p * p.log2();
        }
    }
    let top1_p = (best_count as f32) / total_f;
    (entropy, top1_p)
}

pub(crate) fn clean_word_token_pub(raw: &str) -> &str {
    clean_word_token(raw)
}

pub(crate) fn is_stopword_pub(w: &str) -> bool {
    is_stopword(w)
}

fn clean_word_token(raw: &str) -> &str {
    raw.trim_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | '¿' | '¡'
                | '(' | ')' | '[' | ']' | '{' | '}'
                | '"' | '\'' | '“' | '”' | '`' | '*'
        )
    })
}

fn is_valid_ngram_word(w: &str) -> bool {
    let char_len = w.chars().count();
    if w.is_empty()
        || char_len > 40
        || w.starts_with("http://")
        || w.starts_with("https://")
        || !w.chars().any(char::is_alphabetic)
    {
        return false;
    }
    if char_len >= 8 && w.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    true
}

fn extract_word_spans(text: &str) -> Vec<WordSpan<'_>> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ws_len: usize = text[i..]
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum();
        i += ws_len;
        if i >= bytes.len() {
            break;
        }
        let tok_len: usize = text[i..]
            .chars()
            .take_while(|c| !c.is_whitespace())
            .map(char::len_utf8)
            .sum();
        let tok_start = i;
        let tok_end = i + tok_len;
        i = tok_end;

        let raw_tok = &text[tok_start..tok_end];
        let cleaned = clean_word_token(raw_tok);
        if cleaned.is_empty() {
            continue;
        }
        let offset_in_tok = cleaned.as_ptr() as usize - raw_tok.as_ptr() as usize;
        let end_byte = tok_start + offset_in_tok + cleaned.len();
        out.push(WordSpan {
            raw: cleaned,
            folded: fold_spanish(cleaned),
            end_byte,
        });
    }
    out
}

/// Damerau-Levenshtein <= 1 sin asignaciones en heap para palabras <= 48 caracteres.
fn edit_distance_le_1(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let mut abuf = ['\0'; 48];
    let mut bbuf = ['\0'; 48];
    let mut la = 0usize;
    for c in a.chars() {
        if la == abuf.len() {
            return false;
        }
        abuf[la] = c;
        la += 1;
    }
    let mut lb = 0usize;
    for c in b.chars() {
        if lb == bbuf.len() {
            return false;
        }
        bbuf[lb] = c;
        lb += 1;
    }
    if la.abs_diff(lb) > 1 {
        return false;
    }
    let ac = &abuf[..la];
    let bc = &bbuf[..lb];
    if la == lb {
        let mut i = 0;
        let mut diffs = 0;
        while i < la {
            if ac[i] != bc[i] {
                diffs += 1;
                if diffs > 1 {
                    return false;
                }
                if i + 1 < la && ac[i] == bc[i + 1] && ac[i + 1] == bc[i] {
                    i += 2;
                    continue;
                }
            }
            i += 1;
        }
        diffs <= 1
    } else {
        let (short, long) = if la < lb { (ac, bc) } else { (bc, ac) };
        let mut si = 0;
        let mut li = 0;
        let mut skipped = false;
        while si < short.len() && li < long.len() {
            if short[si] == long[li] {
                si += 1;
                li += 1;
            } else if !skipped {
                skipped = true;
                li += 1;
            } else {
                return false;
            }
        }
        true
    }
}

fn match_word(q: &str, cand: &str, allow_prefix: bool) -> Option<WordMatch> {
    if q == cand {
        return Some(WordMatch::Exact);
    }
    if allow_prefix && cand.starts_with(q) && cand.len() > q.len() {
        return Some(WordMatch::Prefix);
    }
    if q.chars().count() >= 4 && cand.chars().count() >= 4 && edit_distance_le_1(q, cand) {
        return Some(WordMatch::Typo);
    }
    None
}

fn is_stopword(w: &str) -> bool {
    matches!(
        w,
        "el" | "la"
            | "los"
            | "las"
            | "un"
            | "una"
            | "unos"
            | "unas"
            | "de"
            | "del"
            | "al"
            | "a"
            | "en"
            | "y"
            | "o"
            | "que"
            | "con"
            | "por"
            | "para"
            | "es"
            | "se"
            | "lo"
            | "le"
            | "su"
            | "mi"
            | "no"
            | "si"
            | "the"
            | "an"
            | "of"
            | "to"
            | "in"
            | "on"
            | "at"
            | "for"
            | "with"
            | "and"
            | "or"
            | "is"
            | "it"
            | "this"
            | "that"
    )
}

fn extract_continuation_suffix(
    text: &str,
    span: &WordSpan<'_>,
    last_q_folded: &str,
    last_match: WordMatch,
    ends_with_space: bool,
) -> Option<String> {
    if !ends_with_space && matches!(last_match, WordMatch::Prefix) {
        let q_chars = last_q_folded.chars().count();
        let word_rest: String = span.raw.chars().skip(q_chars).collect();
        let tail = text.get(span.end_byte..).unwrap_or("");
        let combined = format!("{word_rest}{tail}");
        return (combined.trim().chars().count() >= 2).then_some(combined);
    }
    let tail = text.get(span.end_byte..).unwrap_or("");
    if tail.trim().chars().count() < 3 {
        return None;
    }
    if ends_with_space {
        Some(tail.trim_start().to_string())
    } else if tail.starts_with(char::is_whitespace)
        || tail.starts_with([',', '.', ';', ':', '?', '!'])
    {
        Some(tail.to_string())
    } else {
        Some(format!(" {tail}"))
    }
}

/// Busca una continuación natural en una lista de frases `(texto, puntaje_base)` tolerando:
/// - palabras omitidas entre medias (ej. `"revisa errores"` -> `" y corre los tests"`),
/// - typos menores (distancia de edición 1 en palabras >= 4 caracteres) o prefijo por palabra,
/// - ancla en mitad de una frase (últimas 2–3 palabras del borrador coinciden en medio de una frase recordada).
pub fn suggest_similar_in_phrases(
    draft: &str,
    phrases: &[(String, i32)],
) -> Option<(i32, String)> {
    let trimmed_start = draft.trim_start();
    let ends_with_space = trimmed_start.ends_with(char::is_whitespace);
    let q_spans = extract_word_spans(trimmed_start);
    if q_spans.is_empty() {
        return None;
    }
    if !ends_with_space && q_spans.last().is_some_and(|s| s.end_byte != trimmed_start.len()) {
        return None;
    }
    if q_spans.len() == 1 {
        let min_len = if ends_with_space { 3 } else { 4 };
        if q_spans[0].folded.chars().count() < min_len {
            return None;
        }
    }

    let mut best: Option<(i32, String)> = None;

    for (phrase_text, base_score) in phrases {
        let c_spans = extract_word_spans(phrase_text);
        if c_spans.len() < 2 {
            continue;
        }

        // Estrategia A: subsecuencia ordenada de tokens con saltos (<=2 palabras) y tolerancia a typos.
        let max_start = 3usize.min(c_spans.len().saturating_sub(1));
        for start_ix in 0..=max_start {
            let first_allow_prefix =
                (q_spans.len() == 1 && !ends_with_space) || q_spans[0].folded.chars().count() >= 3;
            let Some(first_m) = match_word(
                &q_spans[0].folded,
                &c_spans[start_ix].folded,
                first_allow_prefix,
            ) else {
                continue;
            };
            // Para 1 palabra exacta sin espacio, Tier 1 ya lo cubre mejor.
            if q_spans.len() == 1 && !ends_with_space && first_m == WordMatch::Exact {
                continue;
            }
            let mut exact_cnt = usize::from(first_m == WordMatch::Exact);
            let mut prefix_cnt = usize::from(first_m == WordMatch::Prefix);
            let mut typo_cnt = usize::from(first_m == WordMatch::Typo);
            let mut skipped = 0usize;
            let mut cur_ci = start_ix;
            let mut last_match = first_m;
            let mut all_ok = true;

            for (qi, q_tok) in q_spans.iter().enumerate().skip(1) {
                let is_last = qi + 1 == q_spans.len();
                let allow_prefix =
                    (is_last && !ends_with_space) || q_tok.folded.chars().count() >= 3;
                let search_end = (cur_ci + 3).min(c_spans.len().saturating_sub(1));
                let mut found: Option<(usize, WordMatch)> = None;
                for ci in (cur_ci + 1)..=search_end {
                    if let Some(m) = match_word(&q_tok.folded, &c_spans[ci].folded, allow_prefix) {
                        found = Some((ci, m));
                        break;
                    }
                }
                if let Some((next_ci, m)) = found {
                    skipped += next_ci - cur_ci - 1;
                    cur_ci = next_ci;
                    last_match = m;
                    match m {
                        WordMatch::Exact => exact_cnt += 1,
                        WordMatch::Prefix => prefix_cnt += 1,
                        WordMatch::Typo => typo_cnt += 1,
                    }
                } else {
                    all_ok = false;
                    break;
                }
            }

            let max_typos = (q_spans.len() / 2).max(1);
            if all_ok
                && typo_cnt <= max_typos
                && let Some(suffix) = extract_continuation_suffix(
                    phrase_text,
                    &c_spans[cur_ci],
                    &q_spans[q_spans.len() - 1].folded,
                    last_match,
                    ends_with_space,
                )
            {
                let score = base_score
                    + 120
                    + (exact_cnt as i32 * 22)
                    + (prefix_cnt as i32 * 12)
                    - (typo_cnt as i32 * 18)
                    - (skipped as i32 * 10)
                    - (start_ix as i32 * 8);
                if best.as_ref().is_none_or(|(b, _)| score > *b) {
                    best = Some((score, suffix));
                }
                break;
            }
        }

        // Estrategia B: continuación por ancla de las últimas 2–3 palabras en mitad de la frase.
        if q_spans.len() >= 2 {
            for anchor_len in [3usize, 2usize] {
                if q_spans.len() < anchor_len || c_spans.len() <= anchor_len {
                    continue;
                }
                let anchor = &q_spans[q_spans.len() - anchor_len..];
                if anchor_len == 2 && anchor.iter().all(|w| is_stopword(&w.folded)) {
                    continue;
                }
                let max_window_start = c_spans.len() - anchor_len;
                for start in 0..max_window_start {
                    let mut typos = 0usize;
                    let mut last_m = WordMatch::Exact;
                    let mut matched = true;
                    for k in 0..anchor_len {
                        let is_last = k + 1 == anchor_len;
                        let allow_prefix = is_last && !ends_with_space;
                        if let Some(m) = match_word(
                            &anchor[k].folded,
                            &c_spans[start + k].folded,
                            allow_prefix,
                        ) {
                            if m == WordMatch::Typo {
                                typos += 1;
                                if typos > 1 {
                                    matched = false;
                                    break;
                                }
                            }
                            last_m = m;
                        } else {
                            matched = false;
                            break;
                        }
                    }
                    if matched {
                        let end_ci = start + anchor_len - 1;
                        if let Some(suffix) = extract_continuation_suffix(
                            phrase_text,
                            &c_spans[end_ci],
                            &anchor[anchor_len - 1].folded,
                            last_m,
                            ends_with_space,
                        ) {
                            let score = base_score + 90 + (anchor_len as i32 * 30)
                                - (typos as i32 * 18);
                            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                                best = Some((score, suffix));
                            }
                        }
                    }
                }
            }
        }
    }

    best
}

fn ngram_project_bonus(entry_project: &str, active_project_dir: &str) -> i32 {
    if active_project_dir.is_empty() || entry_project.is_empty() {
        return 0;
    }
    if entry_project == active_project_dir {
        24
    } else {
        -14
    }
}

fn best_entry_matching<'a>(
    entries: &'a [NextWordEntry],
    prev2: Option<&str>,
    prev1: &str,
    partial_prefix: Option<(&str, usize)>,
    active_project_dir: &str,
    now_secs: u64,
) -> Option<&'a NextWordEntry> {
    let mut best: Option<(i32, &NextWordEntry)> = None;
    for e in entries {
        if crate::predictive::is_likely_typo(&e.word, e.count) {
            continue;
        }
        if let Some((folded_pref, pref_chars)) = partial_prefix {
            if e.word.chars().count() <= pref_chars {
                continue;
            }
            if !fold_spanish(&e.word).starts_with(folded_pref) {
                continue;
            }
        }
        let gram = crate::predictive::spanish_grammar_score(prev2, prev1, &e.word);
        if gram <= -90 {
            continue;
        }
        let sc = frecency_score(e.count, e.last_used_secs, now_secs)
            + gram
            + ngram_project_bonus(&e.project_dir, active_project_dir);
        if best.as_ref().is_none_or(|(b, _)| sc > *b) {
            best = Some((sc, e));
        }
    }
    best.map(|(_, e)| e)
}

fn upsert_next_word(
    map: &mut HashMap<String, Vec<NextWordEntry>>,
    key: String,
    next_word: &str,
    project_dir: &str,
    now_secs: u64,
) {
    let next_folded = fold_spanish(next_word);
    let list = map.entry(key).or_default();
    if let Some(existing) = list.iter_mut().find(|e| fold_spanish(&e.word) == next_folded) {
        existing.count = existing.count.saturating_add(1);
        existing.last_used_secs = now_secs;
        if !next_word.chars().all(|c| !c.is_lowercase() && c.is_alphabetic()) {
            existing.word = next_word.to_string();
        }
        if existing.project_dir.is_empty() {
            existing.project_dir = project_dir.to_string();
        } else if !project_dir.is_empty() && existing.project_dir != project_dir {
            // Seen across multiple projects -> treat as cross-project neutral.
            existing.project_dir.clear();
        }
    } else {
        list.push(NextWordEntry {
            word: next_word.to_string(),
            count: 1,
            last_used_secs: now_secs,
            project_dir: project_dir.to_string(),
        });
    }
    if list.len() > MAX_NEXT_WORDS_PER_KEY {
        list.sort_by(|a, b| {
            frecency_score(b.count, b.last_used_secs, now_secs)
                .cmp(&frecency_score(a.count, a.last_used_secs, now_secs))
        });
        list.truncate(MAX_NEXT_WORDS_PER_KEY);
    }
}

fn prune_ngram_map(
    map: &mut HashMap<String, Vec<NextWordEntry>>,
    max_keys: usize,
    now_secs: u64,
) {
    if map.len() <= max_keys {
        return;
    }
    // Separar claves confirmadas (`max_count >= 2`) de claves en probación (`count == 1`):
    // las confirmadas tienen prioridad absoluta (+500) y las `count == 1` no pueden ocupar >30%
    // cuando el mapa alcanza el límite, evitando el ~70% de dead keys.
    let mut confirmed: Vec<(String, i32)> = Vec::new();
    let mut probation: Vec<(String, i32)> = Vec::new();
    for (k, list) in map.iter() {
        let max_count = list.iter().map(|e| e.count).max().unwrap_or(0);
        let best_sc = list
            .iter()
            .map(|e| frecency_score(e.count, e.last_used_secs, now_secs))
            .max()
            .unwrap_or(0);
        if max_count >= 2 {
            confirmed.push((k.clone(), best_sc + 500));
        } else {
            probation.push((k.clone(), best_sc));
        }
    }
    confirmed.sort_by(|a, b| b.1.cmp(&a.1));
    probation.sort_by(|a, b| b.1.cmp(&a.1));

    let max_probation = (max_keys * 3) / 10;
    let mut keep: std::collections::HashSet<String> = confirmed
        .into_iter()
        .take(max_keys)
        .map(|(k, _)| k)
        .collect();
    let remaining = max_keys.saturating_sub(keep.len()).min(max_probation.max(max_keys.saturating_sub(keep.len()) / 2));
    for (k, _) in probation.into_iter().take(remaining) {
        keep.insert(k);
    }
    map.retain(|k, _| keep.contains(k));
}

fn prune_usage_map(map: &mut HashMap<String, UsageEntry>, max_entries: usize, now_secs: u64) {
    if map.len() <= max_entries {
        return;
    }
    let mut ranked: Vec<(String, i32)> = map
        .iter()
        .map(|(k, v)| (k.clone(), frecency_score(v.count, v.last_used_secs, now_secs)))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let keep: std::collections::HashSet<String> = ranked
        .into_iter()
        .take(max_entries)
        .map(|(k, _)| k)
        .collect();
    map.retain(|k, _| keep.contains(k));
}

fn prune_phrase_map(map: &mut HashMap<String, PhraseEntry>, max_entries: usize, now_secs: u64) {
    if map.len() <= max_entries {
        return;
    }
    let mut ranked: Vec<(String, i32)> = map
        .iter()
        .map(|(k, v)| {
            let dismiss_penalty = (v.dismiss_count.min(12) as i32) * 140;
            // Proteger hábitos repetidos (`count >= 2`) frente a frases de un solo uso (`count == 1`).
            let repeat_shield = if v.count >= 2 { 220 } else { 0 };
            // Penalizar frases largas `count == 1` (>55 chars) para que nunca expulsen frases cortas útiles.
            let len_chars = v.text.chars().count();
            let long_one_off_penalty = if v.count == 1 && len_chars > 55 {
                ((len_chars - 55) as i32).saturating_mul(2)
            } else {
                0
            };
            let score = frecency_score(v.count, v.last_used_secs, now_secs)
                + repeat_shield
                - dismiss_penalty
                - long_one_off_penalty;
            (k.clone(), score)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let keep: std::collections::HashSet<String> = ranked
        .into_iter()
        .take(max_entries)
        .map(|(k, _)| k)
        .collect();
    map.retain(|k, _| keep.contains(k));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frecency_ranks_frequent_and_recent_above_stale() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        usage.record_slash_at("agenda", now - 86_400 * 40);
        for _ in 0..5 {
            usage.record_slash_at("pin", now - 60);
        }
        usage.record_slash_at("undo", now - 3600);
        assert!(usage.slash_bonus("pin", now) > usage.slash_bonus("undo", now));
        assert!(usage.slash_bonus("undo", now) > usage.slash_bonus("agenda", now));
        assert_eq!(usage.slash_bonus("never-used", now), 0);
    }

    #[test]
    fn phrase_matching_folds_accents_and_persists_roundtrip() {
        let root = std::env::temp_dir().join(format!("ac-usage-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let now = 1_800_000_000u64;

        let mut usage = AutocompleteUsage::default();
        usage.record_phrase_at("Revisión rápida de Blender", "/proj/a", now - 7200);
        for _ in 0..4 {
            usage.record_phrase_at("Revisa el edificio en Blender y Roblox", "/proj/a", now - 30);
        }
        usage.record_file_at("crates\\ui\\src\\app\\sidebar.rs", now - 10);
        usage.save_in(&root);

        let loaded = AutocompleteUsage::load_in(&root);
        assert!(loaded.file_bonus("crates/ui/src/app/sidebar.rs", now) > 0);
        let q = fold_spanish("revisa");
        let (_, suffix) = loaded
            .best_phrase_match(&q, "revisa".chars().count(), "/proj/a", now)
            .expect("should match frequent phrase");
        assert_eq!(suffix, " el edificio en Blender y Roblox");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn similar_phrase_matches_skipped_words_typos_and_partial_last_word() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        usage.record_phrase_at("revisa los errores y corre los tests", "/proj/a", now - 20);
        usage.record_phrase_at("revisa los errores y corre los tests", "/proj/a", now - 10);

        // Skipped word ("los")
        let (_, sfx) = usage
            .suggest_similar_phrase("revisa errores", "/proj/a", now)
            .expect("should match with skipped word");
        assert_eq!(sfx, " y corre los tests");

        // With trailing space -> no double leading space
        let (_, sfx_sp) = usage
            .suggest_similar_phrase("revisa errores ", "/proj/a", now)
            .expect("should match with trailing space");
        assert_eq!(sfx_sp, "y corre los tests");

        // Partial last word after skipped word
        let (_, sfx_part) = usage
            .suggest_similar_phrase("revisa err", "/proj/a", now)
            .expect("should complete partial word + tail");
        assert_eq!(sfx_part, "ores y corre los tests");

        // Typo (transposition / edit distance 1 on >=4 char word)
        let (_, sfx_typo) = usage
            .suggest_similar_phrase("revsia los errores", "/proj/a", now)
            .expect("should tolerate edit distance 1 typo");
        assert_eq!(sfx_typo, " y corre los tests");
    }

    #[test]
    fn similar_phrase_continues_from_mid_phrase_anchor_and_ignores_stopword_anchors() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        usage.record_phrase_at(
            "siempre corre los tests antes de subir al PR",
            "/proj/a",
            now - 10,
        );
        usage.record_phrase_at("el estado de la ventana principal", "/proj/a", now - 5);

        let (_, sfx) = usage
            .suggest_similar_phrase("por favor corre los tests", "/proj/a", now)
            .expect("should anchor on last 3 words mid-phrase");
        assert_eq!(sfx, " antes de subir al PR");

        // Pure stopword 2-word anchor ("de la") should not fire noisy mid-phrase matches
        assert!(
            usage
                .suggest_similar_phrase("cambia algo de la", "/proj/a", now)
                .is_none()
        );
    }

    #[test]
    fn markov_ngram_predicts_next_phrase_and_partial_word_with_trigram_priority() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        for _ in 0..3 {
            usage.record_phrase_at("corre los tests de integracion ahora", "/proj/a", now - 10);
        }
        usage.record_phrase_at("abre los archivos del proyecto", "/proj/a", now - 5);

        // Trigram ("corre los" -> "tests ...") beats bigram ("los" -> "archivos")
        let pred = usage
            .predict_next_phrase("corre los ", now)
            .expect("should predict next phrase after trailing space");
        assert!(
            pred.starts_with("tests de integracion"),
            "expected trigram chain, got: {pred}"
        );

        // Partial word completion after known previous words
        let part = usage
            .predict_next_phrase("corre los te", now)
            .expect("should complete partial word + chain");
        assert!(
            part.starts_with("sts de"),
            "expected partial word completion + chain, got: {part}"
        );

        // Cycle prevention: repeating words should never loop infinitely
        usage.record_phrase_at("alpha beta alpha beta alpha", "/proj/a", now);
        let cyc = usage.predict_next_phrase("alpha ", now).unwrap_or_default();
        assert!(cyc.split_whitespace().count() <= 4);
    }

    #[test]
    fn serde_backwards_compat_and_ngram_memory_caps() {
        let legacy_json = r#"{
            "slash": {"undo": {"count": 2, "last_used_secs": 100}},
            "files": {"src/main.rs": {"count": 1, "last_used_secs": 100}},
            "phrases": {}
        }"#;
        let loaded: AutocompleteUsage =
            serde_json::from_str(legacy_json).expect("legacy JSON must deserialize cleanly");
        assert!(loaded.next_word_bigrams.is_empty());
        assert!(loaded.next_word_trigrams.is_empty());
        assert_eq!(loaded.slash.get("undo").map(|e| e.count), Some(2));

        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        // Feed > MAX_BIGRAM_KEYS distinct words and > MAX_NEXT_WORDS_PER_KEY continuations
        for i in 0..600 {
            let prompt = format!("seedword next{i} tail{i} extra{i}");
            usage.record_phrase_at(&prompt, "/proj", now + i as u64);
        }
        assert!(usage.next_word_bigrams.len() <= MAX_BIGRAM_KEYS);
        assert!(usage.next_word_trigrams.len() <= MAX_TRIGRAM_KEYS);
        if let Some(entries) = usage.next_word_bigrams.get("seedword") {
            assert!(entries.len() <= MAX_NEXT_WORDS_PER_KEY);
        }
    }

    #[test]
    fn markov_predicts_after_single_word_space_and_single_partial_word() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        for _ in 0..3 {
            usage.record_phrase_at("compila el proyecto en release", "/proj/a", now - 10);
        }

        // 1 word + trailing space
        let after_space = usage
            .predict_next_phrase("compila ", now)
            .expect("should predict after 1 word + trailing space");
        assert!(
            after_space.starts_with("el proyecto"),
            "unexpected prediction after 1 word + space: {after_space}"
        );

        // Single partial word >= 2 chars (no space yet)
        let partial = usage
            .predict_next_phrase("comp", now)
            .expect("should predict from single partial word >= 2 chars");
        assert!(
            partial.starts_with("ila el proyecto"),
            "unexpected partial word prediction: {partial}"
        );
    }

    #[test]
    fn curated_fallback_covers_spanish_and_english_without_double_spaces() {
        // Spanish: 1 word + trailing space
        let es_space = curated_fallback_suggestion("revisa ", true)
            .expect("should suggest Spanish continuation after 1 word + space");
        assert!(!es_space.starts_with(' '), "must not start with space: {es_space:?}");
        assert!(es_space.contains("tests"), "got: {es_space}");

        // Spanish: partial word >= 2 chars with/without accent
        let es_part = curated_fallback_suggestion("ex", true)
            .expect("should suggest Spanish continuation for 2-char partial word");
        assert!(es_part.starts_with("plica "), "got: {es_part}");
        let es_accent = curated_fallback_suggestion("añ", true)
            .expect("should match accented Spanish starter");
        assert!(es_accent.starts_with("ade "), "got: {es_accent}");

        // English: 1 word + trailing space and 2-char partial word
        let en_space = curated_fallback_suggestion("fix ", false)
            .expect("should suggest English continuation after 1 word + space");
        assert!(!en_space.starts_with(' '), "must not start with space: {en_space:?}");
        assert!(en_space.contains("tests"), "got: {en_space}");

        let en_part = curated_fallback_suggestion("im", false)
            .expect("should suggest English continuation for 2-char partial word");
        assert!(en_part.starts_with("plement "), "got: {en_part}");

        // Bilingual fallback works even when UI prefers Spanish
        let en_in_es_ui = curated_fallback_suggestion("debug ", true)
            .expect("should fall back to English curated phrase when Spanish has no match");
        assert!(en_in_es_ui.contains("root cause"), "got: {en_in_es_ui}");

        // Slash commands never trigger curated fallback
        assert!(curated_fallback_suggestion("/ex", true).is_none());
    }

    #[test]
    fn synthetic_prompts_and_secrets_never_poison_predictive_memory_and_en_autodetects() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        for bad in [
            "[Corrección en vivo del usuario]\ncambia esto",
            "Continúa exactamente la tarea pendiente desde donde se detuvo al alcanzar el límite.",
            "Recuperación automática tras hang silencioso (1/2). Verifica lo ya escrito.",
            "Analiza las imágenes o archivos adjuntos.",
            "### Cockpit · Bugs (1)",
            "use token ghp_1234567890abcdef1234567890abcdef",
        ] {
            usage.record_phrase_at(bad, "/proj/a", now);
        }
        assert!(usage.phrases.is_empty());
        assert!(usage.next_word_bigrams.is_empty());

        // English auto-detection works even when UI prefers Spanish
        assert!(!detect_draft_prefer_spanish("please fix the ", "", true));
        assert!(!detect_draft_prefer_spanish("can you explain ", "", true));
        assert!(detect_draft_prefer_spanish("revisa los cambios", "", false));
        assert!(detect_draft_prefer_spanish("qué pasó con ", "", false));

        // Polite English prefix triggers English curated completion even in Spanish UI
        let en_polite = curated_fallback_suggestion("please fix ", true)
            .expect("should suggest English completion after polite prefix");
        assert!(en_polite.contains("tests"), "got: {en_polite}");

        // General non-dev curated fallback works in both English & Spanish
        let gen_en = curated_general_fallback_suggestion("help me ", true).expect("general EN");
        assert!(gen_en.contains("message"), "got: {gen_en}");
        let gen_es = curated_general_fallback_suggestion("resume ", false).expect("general ES");
        assert!(gen_es.contains("puntos"), "got: {gen_es}");

        // Single-word Markov preserves Spanish accents
        for _ in 0..2 {
            usage.record_phrase_at("revisión completa del módulo", "/proj/a", now);
        }
        let acc = usage.predict_next_phrase("revi", now).expect("accented single word");
        assert!(acc.starts_with("sión"), "expected accented suffix, got: {acc}");
    }

    #[test]
    fn fold_spanish_handles_ene_pii_filter_synthetic_and_punctuation_guards() {
        let now = 1_800_000_000u64;
        assert_eq!(fold_spanish("Añade contraseña"), "anade contrasena");
        assert!(contains_secret_or_pii("mi contraseña nueva es 1234"));
        assert!(is_synthetic_internal_prompt("[Auto-Failover desde AGY] reanuda"));
        assert!(is_synthetic_internal_prompt("(### Cockpit · Bugs (1))"));

        let mut usage = AutocompleteUsage::default();
        for _ in 0..3 {
            usage.record_phrase_at("revisa los errores de compilación", "/proj/a", now);
        }
        // Trailing punctuation must NOT trigger mid-word suffix completion.
        assert!(usage.predict_next_phrase("revisa los err)", now).is_none());
        assert!(suggest_bilingual_continuation("sin (rom)", "", true, false).is_none());

        // Universal session rejection suppresses explicit Esc and repeated typed-past ignores.
        usage.record_dismiss("revisa los ", "errores de compilación");
        assert!(usage.is_suggestion_suppressed("revisa los ", "errores de compilación"));
        assert!(!usage.is_suggestion_suppressed("corre ", "los tests"));
        usage.record_implicit_reject("corre ", "los tests");
        assert!(!usage.is_suggestion_suppressed("corre ", "los tests"));
        usage.record_implicit_reject("corre ", "los tests");
        assert!(usage.is_suggestion_suppressed("corre ", "los tests"));
    }

    #[test]
    fn project_isolation_and_one_off_typo_guard_block_cross_project_and_rant_leaks() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        // One-off rant/typo from another project (`inertia`) must never leak into `agent-orchestrator`.
        usage.record_phrase_at("puedes hacer un inertia vs sculta?", "/work/inertia", now - 60);
        usage.record_phrase_at("no me respondiste maldito", "/work/inertia", now - 60);
        usage.record_phrase_at("fue visa pre pagada agrega lo que falta", "/work/inertia", now - 60);
        usage.record_phrase_at("cockpit ahora estar super otpmizado?", "/work/cockpit", now - 86_400 * 10);

        assert!(usage.phrases.values().all(|e| !e.text.contains("visa")));
        assert!(
            usage
                .best_phrase_match("puedes", 6, "/work/cockpit", now)
                .is_none(),
            "one-off other-project phrase must not leak"
        );
        assert!(
            usage
                .suggest_similar_phrase("no me respondiste", "/work/cockpit", now)
                .is_none(),
            "other-project one-off must not match in similar phrases"
        );
        assert!(
            usage
                .best_phrase_match("cockpit", 7, "/work/cockpit", now)
                .is_none(),
            "stale >7d one-off typo must expire"
        );
        // One-off Markov typo must NOT complete single partial word
        usage.record_phrase_at("teroria extraña aqui", "/work/cockpit", now);
        assert!(
            usage.predict_next_phrase("tero", now).is_none(),
            "single-occurrence typo must not fire single-word Markov"
        );

        // sanitize_loaded cleans synthetic ngram residue and wrong uppercase `"a": "A"`.
        usage.next_word_trigrams.insert(
            "el turno".into(),
            vec![NextWordEntry {
                word: "interrumpido".into(),
                count: 2,
                last_used_secs: now,
                project_dir: String::new(),
            }],
        );
        usage.bigram_display.insert("a".into(), "A".into());
        usage.bigram_display.insert("gpu".into(), "GPU".into());
        usage.sanitize_loaded();
        assert!(!usage.next_word_trigrams.contains_key("el turno"));
        // Redundant `"a" => "a"` (after sanitizing wrong `"a" => "A"`) is pruned to save JSON bytes.
        assert_eq!(usage.bigram_display.get("a"), None);
        assert_eq!(usage.bigram_display.get("gpu").map(String::as_str), Some("GPU"));
    }

    #[test]
    fn bilingual_mid_sentence_continuation_and_word_completion_work_in_es_and_en() {
        // Spanish mid-sentence after trailing space
        let es1 = suggest_bilingual_continuation("necesito que ", "", true, false)
            .expect("ES mid-clause after space");
        assert!(es1.contains("revises"), "got: {es1}");
        let es2 = suggest_bilingual_continuation("hola, arreglalo y ", "", false, false)
            .expect("ES mid-clause auto-detected even in EN UI");
        assert!(es2.contains("súbelo"), "got: {es2}");
        let es3 = suggest_bilingual_continuation("mejora el sistema de pred", "", true, false)
            .expect("ES partial word after trigger");
        assert!(es3.starts_with("icción"), "got: {es3}");

        // English mid-sentence after trailing space and partial word
        let en1 = suggest_bilingual_continuation("ok, make sure ", "", true, false)
            .expect("EN mid-clause auto-detected even in ES UI");
        assert!(en1.contains("tests pass"), "got: {en1}");
        let en2 = suggest_bilingual_continuation("update it without bro", "", true, false);
        assert!(en2.is_none());
        let en3 = suggest_bilingual_continuation("update it without bre", "", true, false)
            .expect("EN partial trigger completion");
        assert!(en3.starts_with("aking "), "got: {en3}");

        // Context-aware word completion harvests live conversation terms & accented vocab
        let ai_reply = "Podemos optimizar la telemetría y la predicción de texto en tiempo real.";
        let w_conv = complete_word_in_context("revisa la tele", ai_reply, true, false)
            .expect("harvests telemetría from conversation");
        assert_eq!(w_conv, "metría");
        let w_es = complete_word_in_context("mejora el rend", "", true, false)
            .expect("curated ES vocabulary");
        assert_eq!(w_es, "imiento");
        let w_en = complete_word_in_context("check the perf", "", true, false)
            .expect("curated EN vocabulary auto-detected");
        assert_eq!(w_en, "ormance");
    }

    #[test]
    fn sentence_splitting_preserves_dotted_filenames_and_versions() {
        let mut usage = AutocompleteUsage::default();
        let now = 1_700_000_000u64;
        usage.record_phrase_at("revisa composer.rs y corre cargo test", "/work/cockpit", now);

        let revisa_next = usage
            .next_word_bigrams
            .get("revisa")
            .expect("bigram entry for 'revisa'");
        assert!(
            revisa_next.iter().any(|e| e.word == "composer.rs"),
            "expected 'composer.rs' after 'revisa', got: {:?}",
            revisa_next
        );
        assert!(
            usage
                .next_word_trigrams
                .get("revisa composer.rs")
                .is_some_and(|list| list.iter().any(|e| e.word == "y")),
            "expected trigram 'revisa composer.rs' -> 'y'"
        );
        assert!(
            !usage.next_word_bigrams.contains_key("rs"),
            "'rs' must not be learned as a standalone sentence-start key"
        );

        let cont = suggest_bilingual_continuation("arregla ota.rs lo antes ", "", true, false);
        assert_eq!(cont.as_deref(), Some("posible"));
    }

    #[test]
    fn long_one_off_phrases_stage_until_repeated_and_never_evict_short_habits() {
        let mut usage = AutocompleteUsage::default();
        let now = 1_800_000_000u64;
        let long_prompt = "necesito que revises todo el historial completo del proyecto y me digas por qué esta parte específica tarda tanto en cargar hoy";
        assert!(long_prompt.chars().count() > MAX_SHORT_ONE_OFF_PHRASE_CHARS);

        // Primer uso: entra en `phrase_staging`, NO ocupa slot en `phrases`.
        usage.record_phrase_at(long_prompt, "/work/cockpit", now);
        assert!(!usage.phrases.contains_key(&fold_spanish(long_prompt)));
        assert!(usage.phrase_staging.contains_key(&fold_spanish(long_prompt)));

        // Segundo uso: se promueve a `phrases` con `count == 2`.
        usage.record_phrase_at(long_prompt, "/work/cockpit", now + 60);
        let promoted = usage
            .phrases
            .get(&fold_spanish(long_prompt))
            .expect("long phrase should promote on 2nd use");
        assert_eq!(promoted.count, 2);

        // Pruning protege frases repetidas y cortas frente a largas `count == 1`.
        let mut map = HashMap::new();
        map.insert(
            "sube los cambios".to_string(),
            PhraseEntry {
                text: "sube los cambios".to_string(),
                count: 2,
                last_used_secs: now - 86_400 * 10,
                project_dir: String::new(),
                dismiss_count: 0,
            },
        );
        map.insert(
            "corre los tests".to_string(),
            PhraseEntry {
                text: "corre los tests".to_string(),
                count: 1,
                last_used_secs: now - 3600,
                project_dir: String::new(),
                dismiss_count: 0,
            },
        );
        let long_text = "x".repeat(145);
        map.insert(
            long_text.clone(),
            PhraseEntry {
                text: long_text.clone(),
                count: 1,
                last_used_secs: now,
                project_dir: String::new(),
                dismiss_count: 0,
            },
        );
        prune_phrase_map(&mut map, 2, now);
        assert!(map.contains_key("sube los cambios"));
        assert!(map.contains_key("corre los tests"));
        assert!(!map.contains_key(&long_text));
    }

    #[test]
    fn spanish_grammar_guides_word_completion_and_diacritic_ngrams() {
        // Concordancia género/número/infinitivo en `complete_word_in_context`
        assert_eq!(
            complete_word_in_context("el actuali", "", true, false).as_deref(),
            Some("zador")
        );
        assert_eq!(
            complete_word_in_context("la actuali", "", true, false).as_deref(),
            Some("zación")
        );
        assert_eq!(
            complete_word_in_context("las actuali", "", true, false).as_deref(),
            Some("zaciones")
        );
        assert_eq!(
            complete_word_in_context("los archiv", "", true, false).as_deref(),
            Some("os")
        );
        assert_eq!(
            complete_word_in_context("para actuali", "", true, false).as_deref(),
            Some("zar")
        );

        // Separación de diacríticos contrastivos (`está` verbo vs `esta` demostrativo)
        let mut usage = AutocompleteUsage::default();
        let now = 1_800_000_000u64;
        for i in 0..3 {
            usage.record_phrase_at("ahora está mejor el panel", "/work/cockpit", now + i);
            usage.record_phrase_at("revisa esta pantalla principal", "/work/cockpit", now + i);
        }
        let after_verb = usage.predict_next_phrase("ahora está ", now + 10);
        let after_det = usage.predict_next_phrase("revisa esta ", now + 10);
        assert!(
            after_verb.as_deref().is_some_and(|s| s.starts_with("mejor")),
            "expected 'mejor' after 'está ', got: {after_verb:?}"
        );
        assert!(
            after_det.as_deref().is_some_and(|s| s.starts_with("pantalla")),
            "expected 'pantalla' after 'esta ', got: {after_det:?}"
        );
    }

    #[test]
    fn sanitize_filters_typos_synthetic_interrupts_and_backfills_templates() {
        let mut usage = AutocompleteUsage::default();
        let now = now_unix_secs();
        // Prompt sintético de corte no debe guardarse
        usage.record_phrase_at(
            "Corte/interrupción previa. Retoma exacto desde donde quedó",
            "/work/cockpit",
            now,
        );
        assert!(usage.phrases.is_empty());

        // Typos no deben entrar a bigramas
        usage.record_phrase_at("como mejorarrlo y sifue hazta terminar", "/work/cockpit", now);
        assert!(
            usage
                .next_word_bigrams
                .get("como")
                .is_none_or(|v| !v.iter().any(|e| e.word == "mejorarrlo"))
        );

        // Backfill de templates al sanitizar datos heredados
        usage.phrases.insert(
            "arregla ota.rs y corre cargo test".to_string(),
            PhraseEntry {
                text: "arregla ota.rs y corre cargo test".to_string(),
                count: 3,
                last_used_secs: now,
                project_dir: "/work/cockpit".to_string(),
                dismiss_count: 0,
            },
        );
        usage.templates.clear();
        usage.sanitize_loaded();
        assert!(
            !usage.templates.is_empty(),
            "expected sanitize_loaded to backfill templates from existing phrases"
        );
    }

    #[test]
    fn english_grammar_guides_word_completion_and_blocks_bad_ngrams() {
        assert_eq!(
            complete_word_in_context("an err", "", false, false).as_deref(),
            Some("or")
        );
        assert_eq!(
            complete_word_in_context("these err", "", false, false).as_deref(),
            Some("ors")
        );
        assert_eq!(
            complete_word_in_context("without bre", "", false, false).as_deref(),
            Some("aking")
        );
        assert_eq!(
            complete_word_in_context("can opti", "", false, false).as_deref(),
            Some("mize")
        );
        assert_eq!(
            complete_word_in_context("before pus", "", false, false).as_deref(),
            Some("hing")
        );

        let mut usage = AutocompleteUsage::default();
        let now = 1_800_000_000u64;
        for i in 0..3 {
            usage.record_phrase_at("fix this file and check performace", "/work/cockpit", now + i);
            usage.record_phrase_at("review these files before pushing", "/work/cockpit", now + i);
        }
        assert!(
            usage
                .next_word_bigrams
                .get("check")
                .is_none_or(|v| !v.iter().any(|e| e.word == "performace"))
        );
        assert_eq!(
            usage.predict_next_phrase("review these ", now + 10).as_deref(),
            Some("files before pushing")
        );
    }

    #[test]
    fn known_entity_mining_persisted_rejects_telemetry_and_project_markov() {
        let mut usage = AutocompleteUsage::default();
        let now = 1_800_000_000u64;

        // 1. Known-entity slot mining without explicit `@repo:` prefix
        let repos = vec!["orchestrator-runtime".to_string()];
        let skills = vec!["caveman".to_string()];
        let bridges = vec!["roblox-studio".to_string()];
        let branches = vec!["feat/predictive".to_string()];
        for i in 0..2 {
            usage.record_phrase_at_with_known(
                "revisa orchestrator-runtime usando caveman",
                "/proj/cockpit",
                now + i,
                &repos,
                &skills,
                &bridges,
                &branches,
            );
        }
        assert!(
            usage
                .templates
                .values()
                .any(|t| t.text.contains("{REPO}") && t.text.contains("{SKILL}")),
            "expected template with {{REPO}} and {{SKILL}}, got {:?}",
            usage.templates.values().map(|t| &t.text).collect::<Vec<_>>()
        );

        // 2. Persisted Esc rejection survives JSON roundtrip; record_accept clears it & logs KSR
        usage.record_dismiss_at("revisa ", "los cambios", now);
        assert!(usage.is_suggestion_suppressed("revisa ", "los cambios"));
        assert_eq!(usage.telemetry.dismiss_esc, 1);

        let json = serde_json::to_string(&usage).unwrap();
        let mut reloaded: AutocompleteUsage = serde_json::from_str(&json).unwrap();
        assert!(
            reloaded.is_suggestion_suppressed("revisa ", "los cambios"),
            "persisted rejection must survive restart"
        );
        reloaded.record_accept("revisa ", "los cambios", false);
        assert!(!reloaded.is_suggestion_suppressed("revisa ", "los cambios"));
        assert_eq!(reloaded.telemetry.accept_full, 1);
        assert_eq!(reloaded.telemetry.chars_saved, "los cambios".chars().count() as u64);

        // 3. Project-aware Markov prefers same-project continuation over another project
        for i in 0..3 {
            reloaded.record_phrase_at("compila el binario principal ahora", "/proj/rust", now + i);
            reloaded.record_phrase_at("compila el mapa roblox ahora", "/proj/roblox", now + i);
        }
        assert_eq!(
            reloaded
                .predict_next_phrase_in_project("compila el ", "/proj/rust", now + 20)
                .as_deref(),
            Some("binario principal ahora")
        );
        assert_eq!(
            reloaded
                .predict_next_phrase_in_project("compila el ", "/proj/roblox", now + 20)
                .as_deref(),
            Some("mapa roblox ahora")
        );

        // 4. Single-word Markov chain preserves contrastive Spanish diacritics (`está` vs `esta`)
        let mut es_usage = AutocompleteUsage::default();
        for i in 0..3 {
            es_usage.record_phrase_at("todavía está listo ahora", "/proj/es", now + i);
            es_usage.record_phrase_at("revisa esta pantalla principal", "/proj/es", now + i);
        }
        assert_eq!(
            es_usage
                .predict_next_phrase_in_project("todav", "/proj/es", now + 10)
                .as_deref(),
            Some("ía está listo ahora")
        );

        // 5. Markov lemma backoff (`corre los tests` x3 -> `está corriendo ` inherits `los tests`)
        let mut lemma_usage = AutocompleteUsage::default();
        for i in 0..3 {
            lemma_usage.record_phrase_at("corre los tests ahora", "/proj/es", now + i);
        }
        assert_eq!(
            lemma_usage
                .predict_next_phrase_in_project("está corriendo ", "/proj/es", now + 10)
                .as_deref(),
            Some("los tests ahora")
        );
    }
}
