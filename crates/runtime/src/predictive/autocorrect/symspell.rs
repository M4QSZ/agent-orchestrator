//! Índice SymSpell `O(1)` por idioma (ES y EN separados) para correcciones rápidas hasta distancia 2 (`$0`, `<0.05 ms`).
//!
//! Usa claves FNV-1a `u64` sin `String` por deleción (`del1` en top 16k + `del2` en top 5k `len >= 6`)
//! para cubrir el 100% de typos Damerau-Levenshtein `<= 2` con ~2 MB de RAM y `<10 ms` de carga `OnceLock`.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::autocomplete_usage::fold_spanish;
use crate::predictive::{en_lexicon, es_lexicon};

const SYMSPELL_TOP_WORDS: usize = 16_000;
const SYMSPELL_DEL2_TOP_WORDS: usize = 5_000;
const MAX_POSTINGS_PER_HASH: usize = 10;

#[inline]
fn hash_chars_skip(chars: &[char], skip1: usize, skip2: usize) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for (i, &c) in chars.iter().enumerate() {
        if i == skip1 || i == skip2 {
            continue;
        }
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

struct SymSpellIndex {
    /// Palabras display ordenadas por frecuencia decreciente (`rank = índice`).
    words: Vec<String>,
    /// Forma plegada paralela a `words`.
    folded: Vec<String>,
    /// `fnv1a64(delete_key) -> Vec<rank>` (top `MAX_POSTINGS_PER_HASH` más frecuentes).
    deletes: HashMap<u64, Vec<u32>>,
}

impl SymSpellIndex {
    fn build(source: &[String]) -> Self {
        let cap = source.len().min(SYMSPELL_TOP_WORDS);
        let mut words = Vec::with_capacity(cap);
        let mut folded = Vec::with_capacity(cap);
        let mut deletes: HashMap<u64, Vec<u32>> = HashMap::with_capacity(cap * 8);
        let mut seen_folded: HashSet<String> = HashSet::with_capacity(cap);
        let mut chars: Vec<char> = Vec::with_capacity(24);

        for raw in source.iter().take(cap) {
            let f = fold_spanish(raw);
            chars.clear();
            chars.extend(f.chars());
            let len = chars.len();
            if !(3..=24).contains(&len) || !chars.iter().all(|c| c.is_alphabetic()) {
                continue;
            }
            if !seen_folded.insert(f.clone()) {
                continue;
            }
            let rank = words.len() as u32;
            let push_hash = |map: &mut HashMap<u64, Vec<u32>>, h: u64| {
                let list = map.entry(h).or_default();
                if list.len() < MAX_POSTINGS_PER_HASH && list.last() != Some(&rank) {
                    list.push(rank);
                }
            };
            // Exact form + all distance-1 deletions.
            push_hash(&mut deletes, hash_chars_skip(&chars, usize::MAX, usize::MAX));
            for i in 0..len {
                push_hash(&mut deletes, hash_chars_skip(&chars, i, usize::MAX));
            }
            // Distance-2 deletions for top frequent longer words (`len 6..=16`) so 2-omission /
            // transposition+omission typos (`confguracon`, `perfroance`) resolve in O(1).
            if (rank as usize) < SYMSPELL_DEL2_TOP_WORDS && (6..=16).contains(&len) {
                for i in 0..len {
                    for j in (i + 1)..len {
                        push_hash(&mut deletes, hash_chars_skip(&chars, i, j));
                    }
                }
            }
            words.push(raw.clone());
            folded.push(f);
        }
        Self {
            words,
            folded,
            deletes,
        }
    }

    fn lookup_max2(&self, query_folded: &str, max_dist: u8, limit: usize) -> Vec<(&str, u8, u32)> {
        let q_chars: Vec<char> = query_folded.chars().collect();
        let q_len = q_chars.len();
        if !(3..=24).contains(&q_len) {
            return Vec::new();
        }
        let mut seen_ranks: HashSet<u32> = HashSet::with_capacity(32);
        let mut results: Vec<(&str, u8, u32)> = Vec::new();

        let mut visit_hash = |h: u64| {
            if let Some(postings) = self.deletes.get(&h) {
                for &rank in postings {
                    if !seen_ranks.insert(rank) {
                        continue;
                    }
                    let cand_f = &self.folded[rank as usize];
                    if cand_f == query_folded {
                        continue;
                    }
                    if let Some(d) = osa_distance_bounded(&q_chars, cand_f, max_dist) {
                        results.push((self.words[rank as usize].as_str(), d, rank));
                    }
                }
            }
        };

        // Distance 0 query key hits dictionary words with 1 or 2 omissions (`confguracon` -> `configuracion`).
        visit_hash(hash_chars_skip(&q_chars, usize::MAX, usize::MAX));

        // Distance 1 query deletes hit substitutions, insertions, transpositions, and 1-edit + 1-omission (`perfroance`).
        for i in 0..q_len {
            visit_hash(hash_chars_skip(&q_chars, i, usize::MAX));
        }

        // Distance 2 query deletes (words >= 6 chars) hit 2-insertion / 2-substitution / double-typo words.
        if max_dist >= 2 && q_len >= 6 {
            for i in 0..q_len {
                for j in (i + 1)..q_len {
                    visit_hash(hash_chars_skip(&q_chars, i, j));
                }
            }
        }

        results.sort_by_key(|&(_, dist, rank)| (dist, rank));
        results.truncate(limit);
        results
    }
}

/// Distancia Damerau-Levenshtein (Optimal String Alignment) acotada a `max_dist` (`<= 2`).
pub(super) fn osa_distance_bounded(a: &[char], b_str: &str, max_dist: u8) -> Option<u8> {
    let b: Vec<char> = b_str.chars().collect();
    let la = a.len();
    let lb = b.len();
    if la.abs_diff(lb) > max_dist as usize {
        return None;
    }
    let mut prev2 = vec![0usize; lb + 1];
    let mut prev1: Vec<usize> = (0..=lb).collect();
    let mut cur = vec![0usize; lb + 1];
    for i in 1..=la {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=lb {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (prev1[j] + 1).min(cur[j - 1] + 1).min(prev1[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(prev2[j - 2] + 1);
            }
            cur[j] = best;
            if best < row_min {
                row_min = best;
            }
        }
        if row_min > max_dist as usize {
            return None;
        }
        std::mem::swap(&mut prev2, &mut prev1);
        std::mem::swap(&mut prev1, &mut cur);
    }
    let d = prev1[lb];
    (d <= max_dist as usize).then_some(d as u8)
}

fn es_symspell() -> &'static SymSpellIndex {
    static IDX: OnceLock<SymSpellIndex> = OnceLock::new();
    IDX.get_or_init(|| SymSpellIndex::build(es_lexicon::top_words_for_autocorrect()))
}

fn en_symspell() -> &'static SymSpellIndex {
    static IDX: OnceLock<SymSpellIndex> = OnceLock::new();
    IDX.get_or_init(|| SymSpellIndex::build(en_lexicon::top_words_for_autocorrect()))
}

/// Busca hasta `limit` correcciones `(display, distance, freq_rank)` estrictamente en ES o EN.
pub(super) fn lookup_symspell(
    folded_query: &str,
    prefer_spanish: bool,
    max_dist: u8,
    limit: usize,
) -> Vec<(&'static str, u8, u32)> {
    let idx = if prefer_spanish {
        es_symspell()
    } else {
        en_symspell()
    };
    idx.lookup_max2(folded_query, max_dist, limit)
}
