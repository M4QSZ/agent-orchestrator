//! Detección ligera de idioma por oración (ES/EN) y normalización de tokens para `predictive::lm`.

use crate::autocomplete_usage::{detect_draft_prefer_spanish, fold_spanish};
use crate::predictive::spanish_grammar::ngram_key_spanish;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
        }
    }
}

/// Detecta el idioma dominante de una oración o borrador usando las heurísticas existentes.
pub fn detect_sentence_lang(text: &str, default_es: bool) -> Lang {
    if detect_draft_prefer_spanish(text, "", default_es) {
        Lang::Es
    } else {
        Lang::En
    }
}

/// Identifica tokens de código/entidades (rutas, identificadores snake/camel, flags) que se
/// comparten entre español e inglés sin penalizar por idioma.
pub fn is_shared_code_token(word: &str) -> bool {
    if word.contains('_') || word.contains('/') || word.contains('.') || word.contains("::") {
        return true;
    }
    let has_upper_mid = word
        .chars()
        .skip(1)
        .any(|c| c.is_ascii_uppercase());
    let has_digit = word.chars().any(|c| c.is_ascii_digit());
    has_upper_mid || has_digit
}

/// Normaliza un token a su clave de n-grama según el idioma.
pub fn normalize_key(word: &str, lang: Lang) -> String {
    let trimmed = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '_' && c != '-' && c != '.');
    if trimmed.is_empty() {
        return String::new();
    }
    if is_shared_code_token(trimmed) {
        return trimmed.to_ascii_lowercase();
    }
    match lang {
        Lang::Es => ngram_key_spanish(trimmed),
        Lang::En => fold_spanish(trimmed),
    }
}

/// Elimina bloques de código cercados (```...```) para aprender solo prosa natural.
pub fn strip_fenced_code_blocks(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(4096));
    let mut in_fence = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Acrónimos técnicos válidos en MAYÚSCULAS que no deben bajarse a minúsculas (`API`, `GPU`, `PR`).
pub(crate) fn is_known_tech_acronym(lower: &str) -> bool {
    matches!(
        lower,
        "ai" | "ia" | "ui" | "ux" | "pr" | "ci" | "cd" | "qa" | "os" | "db" | "ip" | "id" | "ok"
            | "gpu" | "cpu" | "ram" | "api" | "sql" | "ssh" | "mcp" | "cli" | "ios" | "apk"
            | "ipa" | "ota" | "fps" | "lcp" | "tts" | "eof" | "wal" | "lru" | "dns" | "vpn"
            | "lan" | "url" | "uri" | "sdk" | "lsp" | "dom" | "css" | "svg" | "pdf" | "csv"
            | "tsv" | "png" | "jpg" | "mp4" | "wav" | "aaa" | "ipc" | "jwt" | "ssr" | "pwa"
            | "ast" | "tcp" | "udp" | "tls" | "ssl" | "llm" | "slm" | "rag" | "ocr" | "stt"
            | "nlp" | "pbr" | "lod" | "hdr" | "rgb" | "dpi" | "hud" | "ksr" | "es" | "en"
            | "http" | "https" | "html" | "json" | "toml" | "yaml" | "wasm" | "simd" | "llvm"
            | "wgpu" | "wgsl" | "dx12" | "cuda" | "uuid" | "crud" | "cors" | "grpc" | "rest"
            | "utf8"
    )
}

/// Extrae tokens de palabra válidos para el LM preservando el texto de display.
pub fn tokenize_sentence(sentence: &str, lang: Lang) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw in sentence.split_whitespace() {
        if raw.starts_with("http://") || raw.starts_with("https://") || raw.starts_with('/') {
            continue;
        }
        let clean = raw.trim_matches(|c: char| {
            matches!(
                c,
                ',' | ';' | ':' | '"' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '`' | '*'
                    | '¿' | '¡' | '?' | '!' | '.' | '´' | '¨' | '^' | '~'
            )
        });
        let char_len = clean.chars().count();
        if char_len == 0 || char_len > 42 {
            continue;
        }
        if !clean.chars().any(|c| c.is_alphabetic()) {
            continue;
        }
        let key = normalize_key(clean, lang);
        if key.is_empty() {
            continue;
        }
        let alpha_count = clean.chars().filter(|c| c.is_alphabetic()).count();
        let is_all_upper =
            alpha_count >= 2 && clean.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
        let display = if is_all_upper && !is_known_tech_acronym(&clean.to_ascii_lowercase()) {
            clean.to_lowercase()
        } else {
            clean.to_string()
        };
        out.push((key, display));
    }
    out
}
