//! Interpolated Modified Kneser-Ney (1..4 gramas) con backoff morfológico para español.

use super::langid::Lang;
use super::store::{NextCount, NgramStore, hash_triple, pack_pair};
use crate::predictive::morphology::lemmatize_verb;

const D1: f32 = 0.55;
const D2: f32 = 0.75;
const D3_PLUS: f32 = 0.85;

#[inline]
fn discount(c: u32) -> f32 {
    match c {
        0 => 0.0,
        1 => D1,
        2 => D2,
        _ => D3_PLUS,
    }
}

/// Probabilidad de continuación de orden 1: `P_cont(w) = N1+(• w) / N1+(• •)`.
pub fn prob_continuation(store: &NgramStore, word_id: u32) -> f32 {
    let denom = store.total_unique_bigrams.max(1) as f32;
    let cont = store.cont_left.get(word_id as usize).copied().unwrap_or(0) as f32;
    if cont > 0.0 {
        (cont / denom).clamp(1e-6, 1.0)
    } else {
        let uni = store.unigrams.get(word_id as usize).copied().unwrap_or(0) as f32;
        ((uni + 0.25) / (store.total_tokens.max(1) as f32 + 1.0)).clamp(1e-6, 1.0)
    }
}

fn kn_step(entries: &[NextCount], word_id: u32, lower_prob: f32) -> f32 {
    let mut total: u32 = 0;
    let mut n1: u32 = 0;
    let mut n2: u32 = 0;
    let mut n3p: u32 = 0;
    let mut c_w: u32 = 0;
    for e in entries {
        total = total.saturating_add(e.count);
        match e.count {
            1 => n1 += 1,
            2 => n2 += 1,
            3.. => n3p += 1,
            _ => {}
        }
        if e.word_id == word_id {
            c_w = e.count;
        }
    }
    if total == 0 {
        return lower_prob;
    }
    let total_f = total as f32;
    let mass = (D1 * n1 as f32 + D2 * n2 as f32 + D3_PLUS * n3p as f32) / total_f;
    let lambda = mass.clamp(0.05, 0.95);
    let direct = if c_w > 0 {
        ((c_w as f32) - discount(c_w)).max(0.0) / total_f
    } else {
        0.0
    };
    (direct + lambda * lower_prob).clamp(1e-6, 1.0)
}

/// Evalúa `P_KN(word_id | ctx)` donde `ctx` son los últimos 0..=3 IDs de palabra.
pub fn prob_next(store: &NgramStore, ctx: &[u32], word_id: u32, lang: Lang) -> f32 {
    let mut p = prob_continuation(store, word_id);
    if let Some(&w1) = ctx.last() {
        if let Some(entries) = store.bigrams.get(&w1) {
            p = kn_step(entries, word_id, p);
        } else if lang == Lang::Es {
            if let Some(lemma_id) = spanish_lemma_id(store, w1)
                && let Some(entries) = store.bigrams.get(&lemma_id)
            {
                p = 0.8 * kn_step(entries, word_id, p) + 0.2 * p;
            }
        }
    }
    if ctx.len() >= 2 {
        let w2 = ctx[ctx.len() - 2];
        let w1 = ctx[ctx.len() - 1];
        if let Some(entries) = store.trigrams.get(&pack_pair(w2, w1)) {
            p = kn_step(entries, word_id, p);
        }
    }
    if ctx.len() >= 3 {
        let h = hash_triple(ctx[ctx.len() - 3], ctx[ctx.len() - 2], ctx[ctx.len() - 1]);
        if let Some(entries) = store.fourgrams.get(&h) {
            p = kn_step(entries, word_id, p);
        }
    }
    p
}

fn spanish_lemma_id(store: &NgramStore, word_id: u32) -> Option<u32> {
    let key = store.word_key(word_id);
    let lemma = lemmatize_verb(key)?;
    if lemma == key {
        return None;
    }
    store.lookup(lemma)
}

/// Recolecta los mejores candidatos `word_id` desde 4-gramas, 3-gramas, 2-gramas (y vocab si hay prefijo).
pub fn top_candidates(
    store: &NgramStore,
    ctx: &[u32],
    prefix_folded: Option<&str>,
    lang: Lang,
    limit: usize,
) -> Vec<(u32, f32)> {
    let mut pool: Vec<u32> = Vec::with_capacity(24);
    if ctx.len() >= 3 {
        let h = hash_triple(ctx[ctx.len() - 3], ctx[ctx.len() - 2], ctx[ctx.len() - 1]);
        if let Some(entries) = store.fourgrams.get(&h) {
            pool.extend(entries.iter().map(|e| e.word_id));
        }
    }
    if ctx.len() >= 2 {
        let key = pack_pair(ctx[ctx.len() - 2], ctx[ctx.len() - 1]);
        if let Some(entries) = store.trigrams.get(&key) {
            pool.extend(entries.iter().map(|e| e.word_id));
        }
    }
    if let Some(&w1) = ctx.last() {
        if let Some(entries) = store.bigrams.get(&w1) {
            pool.extend(entries.iter().map(|e| e.word_id));
        } else if lang == Lang::Es
            && let Some(lid) = spanish_lemma_id(store, w1)
            && let Some(entries) = store.bigrams.get(&lid)
        {
            pool.extend(entries.iter().map(|e| e.word_id));
        }
    }
    if let Some(pref) = prefix_folded
        && pref.chars().count() >= 2
    {
        if let Some(p2) = super::store::prefix2_key(pref)
            && let Some(bucket) = store.prefix2.get(&p2)
        {
            for &id in bucket {
                let idx = id as usize;
                let word = &store.vocab[idx];
                if word.len() > pref.len()
                    && word.starts_with(pref)
                    && store.unigrams[idx] >= 2
                {
                    pool.push(id);
                }
            }
        } else if store.prefix2.is_empty() {
            for (idx, word) in store.vocab.iter().enumerate() {
                if word.len() > pref.len()
                    && word.starts_with(pref)
                    && store.unigrams[idx] >= 2
                {
                    pool.push(idx as u32);
                }
            }
        }
    }
    pool.sort_unstable();
    pool.dedup();
    let mut scored: Vec<(u32, f32)> = pool
        .into_iter()
        .filter(|&id| {
            prefix_folded.is_none_or(|p| {
                let w = store.word_key(id);
                w.starts_with(p) && w.chars().count() > p.chars().count()
            })
        })
        .map(|id| (id, prob_next(store, ctx, id, lang)))
        .collect();
    scored.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| store.word_key(a.0).cmp(store.word_key(b.0)))
    });
    scored.truncate(limit);
    scored
}
