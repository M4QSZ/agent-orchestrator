//! Diccionario español comprimido embebido (`flate2` gzip, 0 dependencias extra, `$0`).
//!
//! - `data/es_vocab.txt.gz`: ~38,000 palabras españolas ordenadas por frecuencia decreciente (~146 KB).
//! - `data/es_ngrams.txt.gz`: ~1,300 trigramas y bigramas españoles naturales (~12 KB).
//! - Descompresión perezosa única (`OnceLock`), búsqueda por prefijo `O(log N)` (`<0.02 ms`).

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::OnceLock;

use flate2::read::GzDecoder;

use crate::autocomplete_usage::fold_spanish;

const ES_VOCAB_GZ: &[u8] = include_bytes!("data/es_vocab.txt.gz");
const ES_NGRAMS_GZ: &[u8] = include_bytes!("data/es_ngrams.txt.gz");

/// Máximo de palabras frecuentes consideradas como candidatas de autocorrección por distancia 1.
const AUTOCORRECT_TOP_LIMIT: usize = 25_000;
const MAX_EXTENDED_NGRAM_CANDS: usize = 8;

pub struct EsVocabIndex {
    /// Palabras en orden de frecuencia decreciente (`rank = índice`).
    words: Vec<String>,
    /// `(folded_word, rank, char_len)` ordenado lexicográficamente por `(folded_word, rank)`.
    by_folded: Vec<(String, u32, u8)>,
    /// Mapa `O(1)` `folded_word -> mejor rank` para pertenencia y comparación de rango bilingüe.
    rank_by_folded: HashMap<String, u32>,
    /// Conjunto `O(1)` de formas exactas en minúscula (con tildes tal como figuran en el léxico).
    known_exact: HashSet<String>,
}

pub struct EsNgramBank {
    trigrams: HashMap<String, HashMap<String, Vec<String>>>,
    bigrams: HashMap<String, Vec<String>>,
}

fn gunzip_to_string(bytes: &[u8]) -> String {
    let mut decoder = GzDecoder::new(bytes);
    let mut out = String::new();
    let _ = decoder.read_to_string(&mut out);
    out
}

pub fn es_vocab() -> &'static EsVocabIndex {
    static VOCAB: OnceLock<EsVocabIndex> = OnceLock::new();
    VOCAB.get_or_init(|| {
        let text = gunzip_to_string(ES_VOCAB_GZ);
        let mut words = Vec::with_capacity(54_000);
        let mut by_folded = Vec::with_capacity(54_000);
        let mut rank_by_folded = HashMap::with_capacity(54_000);
        let mut known_exact = HashSet::with_capacity(54_000);
        for line in text.lines() {
            let w = line.trim();
            if w.is_empty() {
                continue;
            }
            let rank = words.len() as u32;
            let folded = fold_spanish(w);
            let chars = w.chars().count().min(u8::MAX as usize) as u8;
            rank_by_folded.entry(folded.clone()).or_insert(rank);
            known_exact.insert(w.to_lowercase());
            by_folded.push((folded, rank, chars));
            words.push(w.to_string());
        }
        by_folded.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        EsVocabIndex {
            words,
            by_folded,
            rank_by_folded,
            known_exact,
        }
    })
}

pub fn es_ngrams() -> &'static EsNgramBank {
    static NGRAMS: OnceLock<EsNgramBank> = OnceLock::new();
    NGRAMS.get_or_init(|| {
        let text = gunzip_to_string(ES_NGRAMS_GZ);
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
        EsNgramBank { trigrams, bigrams }
    })
}

pub fn vocab_count() -> usize {
    es_vocab().words.len()
}

pub fn ngram_count() -> (usize, usize) {
    let bank = es_ngrams();
    let bi: usize = bank.bigrams.values().map(Vec::len).sum();
    let tri: usize = bank
        .trigrams
        .values()
        .flat_map(HashMap::values)
        .map(Vec::len)
        .sum();
    (bi, tri)
}

/// Comprueba en `O(1)` si `folded` pertenece al diccionario español ampliado (~52k palabras).
#[inline]
pub fn is_known_spanish_word(folded: &str) -> bool {
    es_vocab().rank_by_folded.contains_key(folded)
}

/// Comprueba en `O(1)` si la forma exacta `lower` (respetando tildes) existe en `es_vocab`.
#[inline]
pub fn has_exact_spanish_word(lower: &str) -> bool {
    es_vocab().known_exact.contains(lower)
}

/// Devuelve el rango de frecuencia `0..N` (`0` = más frecuente) en español, o `None`.
#[inline]
pub fn word_rank(folded: &str) -> Option<u32> {
    es_vocab().rank_by_folded.get(folded).copied()
}

/// Devuelve la forma canónica más frecuente (con tildes) para una clave plegada.
#[inline]
pub fn canonical_word(folded: &str) -> Option<&'static str> {
    let idx = es_vocab();
    let &rank = idx.rank_by_folded.get(folded)?;
    idx.words.get(rank as usize).map(String::as_str)
}

/// Comprueba en `O(log N)` sin asignaciones si existe al menos una palabra española con `folded_prefix`.
#[inline]
pub fn has_prefix(folded_prefix: &str) -> bool {
    if folded_prefix.is_empty() {
        return false;
    }
    let idx = es_vocab();
    let start = idx
        .by_folded
        .partition_point(|(f, _, _)| f.as_str() < folded_prefix);
    idx.by_folded
        .get(start)
        .is_some_and(|(f, _, _)| f.starts_with(folded_prefix))
}

/// Devuelve las palabras más frecuentes del diccionario español para autocorrección por distancia 1.
#[inline]
pub fn top_words_for_autocorrect() -> &'static [String] {
    let words = &es_vocab().words;
    &words[..words.len().min(AUTOCORRECT_TOP_LIMIT)]
}

/// Devuelve `(palabra_con_tildes, rank_frecuencia, char_len)` para las hasta `max_scan` palabras
/// más frecuentes cuyo prefijo plegado coincide con `folded_prefix` (escanea todo el rango de
/// prefijo en `O(log N + M)` sin truncar alfabéticamente palabras frecuentes como `después` o `proyecto`).
pub fn prefix_matches(folded_prefix: &str, max_scan: usize) -> Vec<(&'static str, u32, usize)> {
    if max_scan == 0 || folded_prefix.is_empty() {
        return Vec::new();
    }
    let idx = es_vocab();
    let start = idx
        .by_folded
        .partition_point(|(f, _, _)| f.as_str() < folded_prefix);
    let mut end = start;
    while end < idx.by_folded.len() && idx.by_folded[end].0.starts_with(folded_prefix) {
        end += 1;
    }
    let slice = &idx.by_folded[start..end];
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

/// Busca continuación española extendida por trigrama `(p2_fold, p1_fold)` en `O(1)` sin allocs.
#[inline]
pub fn lookup_extended_trigram(p2_fold: &str, p1_fold: &str) -> Option<&'static str> {
    lookup_extended_trigram_candidates(p2_fold, p1_fold)
        .first()
        .map(String::as_str)
}

/// Devuelve hasta `MAX_EXTENDED_NGRAM_CANDS` continuaciones ordenadas para `(p2_fold, p1_fold)`.
#[inline]
pub fn lookup_extended_trigram_candidates(p2_fold: &str, p1_fold: &str) -> &'static [String] {
    es_ngrams()
        .trigrams
        .get(p2_fold)
        .and_then(|m| m.get(p1_fold))
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// Busca continuación española extendida por bigrama `p1_fold` en `O(1)`.
#[inline]
pub fn lookup_extended_bigram(p1_fold: &str) -> Option<&'static str> {
    lookup_extended_bigram_candidates(p1_fold)
        .first()
        .map(String::as_str)
}

/// Devuelve hasta `MAX_EXTENDED_NGRAM_CANDS` continuaciones ordenadas para `p1_fold`.
#[inline]
pub fn lookup_extended_bigram_candidates(p1_fold: &str) -> &'static [String] {
    es_ngrams()
        .bigrams
        .get(p1_fold)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autocomplete_usage::complete_word_in_context;
    use crate::predictive::sentence_tense_coherence;

    #[test]
    fn loads_large_compressed_spanish_lexicon_and_ngrams() {
        assert!(es_vocab().words.len() >= 30_000);
        assert!(is_known_spanish_word("diccionario"));
        assert!(is_known_spanish_word("biblioteca"));
        assert!(is_known_spanish_word("computadora"));
        assert!(is_known_spanish_word("maravilloso"));
        let tri_count: usize = es_ngrams().trigrams.values().map(HashMap::len).sum();
        assert!(tri_count >= 500);
        assert!(es_ngrams().bigrams.len() >= 400);
    }

    #[test]
    fn completes_everyday_spanish_words_with_tense_coherence() {
        // Palabras cotidianas que antes no existían en el diccionario de 470 palabras
        assert_eq!(
            complete_word_in_context("necesito una biblio", "", true, false).as_deref(),
            Some("teca")
        );
        // Coherencia temporal a nivel de cláusula completa
        assert!(sentence_tense_coherence(&["ayer", "probé", "el", "cambio", "y"], "funcionó") > 0);
        assert!(sentence_tense_coherence(&["ayer", "probé", "el", "cambio", "y"], "funcionará") <= -80);
        assert!(sentence_tense_coherence(&["si", "tuviera", "más", "tiempo"], "podría") > 0);
        assert!(sentence_tense_coherence(&["mañana", "vamos", "a", "ver", "si"], "funcionó") <= -80);
    }

    #[test]
    fn prefix_matches_never_truncates_frequent_words_and_includes_expanded_vocab() {
        let pro = prefix_matches("pro", 64);
        assert!(pro.iter().any(|(w, _, _)| *w == "proyecto"), "missing proyecto in pro hits");
        let des = prefix_matches("des", 64);
        assert!(des.iter().any(|(w, _, _)| *w == "después"), "missing después in des hits");
        let con = prefix_matches("con", 96);
        assert!(con.iter().any(|(w, _, _)| *w == "configuración"), "missing configuración in con hits");
        assert!(is_known_spanish_word("subagente"));
        assert!(is_known_spanish_word("worktree"));
        assert!(is_known_spanish_word("debuggear"));
        assert!(is_known_spanish_word("commit"));
        assert!(is_known_spanish_word("shader"));
        assert!(es_vocab().words.len() >= 50_000);
        assert!(complete_word_in_context("revisa el pr", "", true, false).is_some());
        assert_eq!(
            crate::predictive::predict_base_ngram("voy a pr", true).as_deref(),
            Some("obar esto ahora")
        );
        assert_eq!(
            crate::predictive::predict_base_ngram("voy a ar", true).as_deref(),
            Some("reglar este error")
        );
    }
}
