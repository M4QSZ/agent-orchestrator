//! Diccionario inglés comprimido embebido (`flate2` gzip, 0 dependencias extra, `$0`).
//!
//! Paridad directa con `es_lexicon.rs`:
//! - `data/en_vocab.txt.gz`: ~38,000 palabras inglesas ordenadas por frecuencia decreciente (~146 KB).
//! - `data/en_ngrams.txt.gz`: ~1,300 trigramas y bigramas ingleses naturales (~12 KB).
//! - Descompresión perezosa única (`OnceLock`), búsqueda por prefijo `O(log N)` (`<0.02 ms`).

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

use flate2::read::GzDecoder;

const EN_VOCAB_GZ: &[u8] = include_bytes!("data/en_vocab.txt.gz");
const EN_NGRAMS_GZ: &[u8] = include_bytes!("data/en_ngrams.txt.gz");

/// Máximo de palabras frecuentes consideradas como candidatas de autocorrección por distancia 1.
const AUTOCORRECT_TOP_LIMIT: usize = 25_000;
const MAX_EXTENDED_NGRAM_CANDS: usize = 8;

pub struct EnVocabIndex {
    /// Palabras en orden de frecuencia decreciente (`rank = índice`).
    words: Vec<String>,
    /// `(lower_word, rank, char_len)` ordenado lexicográficamente por `(lower_word, rank)`.
    by_lower: Vec<(String, u32, u8)>,
    /// Mapa `O(1)` `lower_word -> rank` para pertenencia y comparación de rango bilingüe.
    rank_by_lower: HashMap<String, u32>,
}

pub struct EnNgramBank {
    trigrams: HashMap<String, HashMap<String, Vec<String>>>,
    bigrams: HashMap<String, Vec<String>>,
}

fn gunzip_to_string(bytes: &[u8]) -> String {
    let mut decoder = GzDecoder::new(bytes);
    let mut out = String::new();
    let _ = decoder.read_to_string(&mut out);
    out
}

pub fn en_vocab() -> &'static EnVocabIndex {
    static VOCAB: OnceLock<EnVocabIndex> = OnceLock::new();
    VOCAB.get_or_init(|| {
        let text = gunzip_to_string(EN_VOCAB_GZ);
        let mut words = Vec::with_capacity(40_000);
        let mut by_lower = Vec::with_capacity(40_000);
        let mut rank_by_lower = HashMap::with_capacity(40_000);
        for line in text.lines() {
            let w = line.trim();
            if w.is_empty() {
                continue;
            }
            let rank = words.len() as u32;
            let low = w.to_ascii_lowercase();
            let chars = w.chars().count().min(u8::MAX as usize) as u8;
            rank_by_lower.entry(low.clone()).or_insert(rank);
            by_lower.push((low, rank, chars));
            words.push(w.to_string());
        }
        by_lower.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        EnVocabIndex {
            words,
            by_lower,
            rank_by_lower,
        }
    })
}

pub fn en_ngrams() -> &'static EnNgramBank {
    static NGRAMS: OnceLock<EnNgramBank> = OnceLock::new();
    NGRAMS.get_or_init(|| {
        let text = gunzip_to_string(EN_NGRAMS_GZ);
        let mut trigrams: HashMap<String, HashMap<String, Vec<String>>> =
            HashMap::with_capacity(1024);
        let mut bigrams: HashMap<String, Vec<String>> = HashMap::with_capacity(1024);
        for line in text.lines() {
            let mut parts = line.split('\t');
            match parts.next() {
                Some("3") => {
                    if let (Some(p2), Some(p1), Some(cont)) =
                        (parts.next(), parts.next(), parts.next())
                    {
                        let list = trigrams
                            .entry(p2.to_string())
                            .or_default()
                            .entry(p1.to_string())
                            .or_default();
                        if list.len() < MAX_EXTENDED_NGRAM_CANDS
                            && !list.iter().any(|c| c == cont)
                        {
                            list.push(cont.to_string());
                        }
                    }
                }
                Some("2") => {
                    if let (Some(p1), Some(cont)) = (parts.next(), parts.next()) {
                        let list = bigrams.entry(p1.to_string()).or_default();
                        if list.len() < MAX_EXTENDED_NGRAM_CANDS
                            && !list.iter().any(|c| c == cont)
                        {
                            list.push(cont.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        EnNgramBank { trigrams, bigrams }
    })
}

pub fn vocab_count() -> usize {
    en_vocab().words.len()
}

pub fn ngram_count() -> (usize, usize) {
    let bank = en_ngrams();
    let bi: usize = bank.bigrams.values().map(Vec::len).sum();
    let tri: usize = bank
        .trigrams
        .values()
        .flat_map(HashMap::values)
        .map(Vec::len)
        .sum();
    (bi, tri)
}

/// Comprueba en `O(1)` si `lower` pertenece al diccionario inglés ampliado (~39k palabras).
#[inline]
pub fn is_known_english_word(lower: &str) -> bool {
    en_vocab().rank_by_lower.contains_key(lower)
}

/// Devuelve el rango de frecuencia `0..N` (`0` = más frecuente) en inglés, o `None`.
#[inline]
pub fn word_rank(lower: &str) -> Option<u32> {
    en_vocab().rank_by_lower.get(lower).copied()
}

/// Comprueba en `O(log N)` sin asignaciones si existe al menos una palabra inglesa con `lower_prefix`.
#[inline]
pub fn has_prefix(lower_prefix: &str) -> bool {
    if lower_prefix.is_empty() {
        return false;
    }
    let idx = en_vocab();
    let start = idx
        .by_lower
        .partition_point(|(f, _, _)| f.as_str() < lower_prefix);
    idx.by_lower
        .get(start)
        .is_some_and(|(f, _, _)| f.starts_with(lower_prefix))
}

/// Devuelve las palabras más frecuentes del diccionario inglés para autocorrección por distancia 1.
#[inline]
pub fn top_words_for_autocorrect() -> &'static [String] {
    let words = &en_vocab().words;
    &words[..words.len().min(AUTOCORRECT_TOP_LIMIT)]
}

/// Devuelve `(palabra, rank_frecuencia, char_len)` para las hasta `max_scan` palabras
/// más frecuentes cuyo prefijo coincide con `lower_prefix` (sin truncamiento alfabético).
pub fn prefix_matches(lower_prefix: &str, max_scan: usize) -> Vec<(&'static str, u32, usize)> {
    if max_scan == 0 || lower_prefix.is_empty() {
        return Vec::new();
    }
    let idx = en_vocab();
    let start = idx
        .by_lower
        .partition_point(|(f, _, _)| f.as_str() < lower_prefix);
    let mut end = start;
    while end < idx.by_lower.len() && idx.by_lower[end].0.starts_with(lower_prefix) {
        end += 1;
    }
    let slice = &idx.by_lower[start..end];
    if slice.len() <= max_scan {
        return slice
            .iter()
            .map(|(_, rank, chars)| (idx.words[*rank as usize].as_str(), *rank, *chars as usize))
            .collect();
    }
    let mut ranked: Vec<(u32, u8)> = slice.iter().map(|(_, rank, chars)| (*rank, *chars)).collect();
    ranked.select_nth_unstable_by_key(max_scan - 1, |&(rank, _)| rank);
    ranked.truncate(max_scan);
    ranked
        .into_iter()
        .map(|(rank, chars)| (idx.words[rank as usize].as_str(), rank, chars as usize))
        .collect()
}

/// Busca continuación inglesa extendida por trigrama `(p2_low, p1_low)` en `O(1)` sin allocs.
#[inline]
pub fn lookup_extended_trigram(p2_low: &str, p1_low: &str) -> Option<&'static str> {
    lookup_extended_trigram_candidates(p2_low, p1_low)
        .first()
        .map(String::as_str)
}

/// Devuelve hasta `MAX_EXTENDED_NGRAM_CANDS` continuaciones ordenadas para `(p2_low, p1_low)`.
#[inline]
pub fn lookup_extended_trigram_candidates(p2_low: &str, p1_low: &str) -> &'static [String] {
    en_ngrams()
        .trigrams
        .get(p2_low)
        .and_then(|m| m.get(p1_low))
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// Busca continuación inglesa extendida por bigrama `p1_low` en `O(1)`.
#[inline]
pub fn lookup_extended_bigram(p1_low: &str) -> Option<&'static str> {
    lookup_extended_bigram_candidates(p1_low)
        .first()
        .map(String::as_str)
}

/// Devuelve hasta `MAX_EXTENDED_NGRAM_CANDS` continuaciones ordenadas para `p1_low`.
#[inline]
pub fn lookup_extended_bigram_candidates(p1_low: &str) -> &'static [String] {
    en_ngrams()
        .bigrams
        .get(p1_low)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autocomplete_usage::complete_word_in_context;
    use crate::predictive::english_sentence_tense_coherence;

    #[test]
    fn loads_large_compressed_english_lexicon_and_ngrams() {
        assert!(en_vocab().words.len() >= 35_000);
        assert!(is_known_english_word("dictionary"));
        assert!(is_known_english_word("library"));
        assert!(is_known_english_word("wonderful"));
        assert!(is_known_english_word("architecture"));
        let tri_count: usize = en_ngrams().trigrams.values().map(HashMap::len).sum();
        assert!(tri_count >= 500);
        assert!(en_ngrams().bigrams.len() >= 400);
    }

    #[test]
    fn completes_everyday_english_words_with_tense_coherence() {
        // Everyday words absent from the old ~500-word curated list
        assert_eq!(
            complete_word_in_context("I went to the libr", "", false, false).as_deref(),
            Some("ary")
        );
        // Full-clause English tense coherence
        assert!(
            english_sentence_tense_coherence(&["yesterday", "we", "tested", "the", "fix", "and", "it"], "worked")
                > 0
        );
        assert!(
            english_sentence_tense_coherence(&["yesterday", "we", "tested", "the", "fix", "and", "it"], "will")
                <= -80
        );
        assert!(
            english_sentence_tense_coherence(&["yesterday", "we", "tested", "the", "fix", "and", "it"], "fails")
                <= -80
        );
        assert!(
            english_sentence_tense_coherence(&["if", "we", "had", "more", "time", "we"], "would")
                > 0
        );
        assert!(
            english_sentence_tense_coherence(&["if", "we", "had", "more", "time", "we"], "will")
                <= -80
        );
        assert!(
            english_sentence_tense_coherence(&["tomorrow", "we", "will", "see", "what"], "happened")
                <= -80
        );
        // Passive future ("tomorrow it will be fixed") must NOT be rejected
        assert!(
            english_sentence_tense_coherence(&["tomorrow", "it", "will", "be"], "fixed") >= 0
        );
    }

    #[test]
    fn prefix_matches_never_truncates_frequent_words_and_includes_expanded_vocab() {
        let con = prefix_matches("con", 64);
        assert!(con.iter().any(|(w, _, _)| *w == "continue"), "missing continue in con hits");
        assert!(con.iter().any(|(w, _, _)| *w == "control"), "missing control in con hits");
        let st = prefix_matches("st", 64);
        assert!(st.iter().any(|(w, _, _)| *w == "still"), "missing still in st hits");
        assert!(is_known_english_word("debug"));
        assert!(is_known_english_word("filename"));
        assert!(is_known_english_word("rollback"));
        assert!(is_known_english_word("bottleneck"));
        assert_eq!(
            complete_word_in_context("please deb", "", false, false).as_deref(),
            Some("ug")
        );
        assert!(is_known_english_word("worktree"));
        assert!(is_known_english_word("autosave"));
        assert_eq!(
            crate::predictive::predict_base_ngram("i want to im", false).as_deref(),
            Some("prove this")
        );
        assert_eq!(
            crate::predictive::predict_base_ngram("i want to ad", false).as_deref(),
            Some("d more words")
        );
    }
}
