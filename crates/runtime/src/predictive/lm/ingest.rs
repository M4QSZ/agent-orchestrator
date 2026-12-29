//! Ingesta segura (sin secretos ni prompts sintéticos) por idioma para `BilingualLm`.

use super::langid::{
    Lang, detect_sentence_lang, is_shared_code_token, strip_fenced_code_blocks, tokenize_sentence,
};
use super::store::NgramStore;
use crate::autocomplete_usage::{contains_secret_or_pii, is_synthetic_internal_prompt};

/// Ingiere texto de usuario en el store correspondiente al idioma de cada oración.
/// Respeta privacidad (`contains_secret_or_pii`), descarta prompts internos y bloques de código.
pub fn ingest_user_text(
    store_es: &mut NgramStore,
    store_en: &mut NgramStore,
    raw_text: &str,
    default_es: bool,
    weight: u32,
    now_secs: u64,
) -> usize {
    let body = raw_text.split("\n\n[Adjuntos:").next().unwrap_or(raw_text);
    let trimmed = body.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || is_synthetic_internal_prompt(trimmed)
        || contains_secret_or_pii(trimmed)
    {
        return 0;
    }
    let prose = strip_fenced_code_blocks(trimmed);
    let sample: String = prose.chars().take(2400).collect();
    let mut ingested_tokens = 0usize;

    for seg in crate::autocomplete_usage::split_sentences_preserving_dots(&sample) {
        let s = seg.trim();
        if s.len() < 3 || s.starts_with('/') || is_synthetic_internal_prompt(s) {
            continue;
        }
        let lang = detect_sentence_lang(s, default_es);
        let tokens = tokenize_sentence(s, lang);
        if tokens.len() < 2 {
            continue;
        }
        ingested_tokens += tokens.len();
        match lang {
            Lang::Es => store_es.observe_tokens(&tokens, weight, now_secs),
            Lang::En => store_en.observe_tokens(&tokens, weight, now_secs),
        }
        // Compartir vocabulario técnico (símbolos, archivos) entre ambos idiomas
        let shared: Vec<(String, String)> = tokens
            .into_iter()
            .filter(|(_, d)| is_shared_code_token(d))
            .collect();
        if !shared.is_empty() {
            let other: &mut NgramStore = match lang {
                Lang::Es => &mut *store_en,
                Lang::En => &mut *store_es,
            };
            for (k, d) in shared {
                let id = other.intern(&k, &d);
                other.unigrams[id as usize] = other.unigrams[id as usize].saturating_add(1);
                other.total_tokens = other.total_tokens.saturating_add(1);
            }
        }
    }
    ingested_tokens
}
