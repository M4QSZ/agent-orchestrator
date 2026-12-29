//! Mezclador interpolado por idioma: `λ_personal · P_KN + λ_cache · P_cache + λ_base · P_base`.

use std::collections::HashMap;

use super::cache::SessionCache;
use super::kneser_ney::{prob_next, top_candidates};
use super::langid::{Lang, normalize_key};
use super::store::NgramStore;
use crate::predictive::base_ngrams::predict_base_ngram;

#[derive(Debug, Clone, Copy)]
pub struct MixWeights {
    pub personal: f32,
    pub cache: f32,
    pub base: f32,
}

impl MixWeights {
    pub fn for_store(store: &NgramStore, has_cache: bool) -> Self {
        let base_w: f32 = if store.total_tokens >= 2_000 {
            0.08
        } else if store.total_tokens >= 200 {
            0.14
        } else {
            0.34
        };
        if !has_cache {
            let personal = (1.0 - base_w).max(0.15);
            return Self {
                personal,
                cache: 0.0,
                base: base_w,
            };
        }
        let cache: f32 = if store.total_tokens >= 200 { 0.36 } else { 0.44 };
        let personal = (1.0 - cache - base_w).max(0.15);
        Self {
            personal,
            cache,
            base: base_w,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MixedCandidate {
    pub key: String,
    pub display: String,
    pub prob: f32,
    pub from_personal: bool,
    pub from_cache: bool,
}

/// Mezcla candidatos de siguiente palabra (o completado por prefijo) del store personal KN,
/// la caché de la conversación activa y el modelo base embebido.
pub fn mixed_next_candidates(
    store: &NgramStore,
    cache: Option<&SessionCache>,
    ctx_keys: &[String],
    prefix_folded: Option<&str>,
    raw_draft_for_base: Option<&str>,
    lang: Lang,
    limit: usize,
) -> Vec<MixedCandidate> {
    let has_cache = cache.is_some_and(|c| c.total_uni > 0.0);
    let weights = MixWeights::for_store(store, has_cache);

    // Walk backwards contiguously: never skip an OOV `prev1` and accidentally use `prev2` as `prev1`.
    let mut ctx_ids: Vec<u32> = Vec::with_capacity(3);
    for k in ctx_keys.iter().rev().take(3) {
        if let Some(id) = store.lookup(k) {
            ctx_ids.push(id);
        } else {
            break;
        }
    }
    ctx_ids.reverse();
    let prev1 = ctx_keys.last().map(String::as_str);
    let prev2 = if ctx_keys.len() >= 2 {
        Some(ctx_keys[ctx_keys.len() - 2].as_str())
    } else {
        None
    };

    let mut merged: HashMap<String, MixedCandidate> = HashMap::new();

    // 1. Personal Kneser-Ney
    for (id, p_kn) in top_candidates(store, &ctx_ids, prefix_folded, lang, limit * 2) {
        let key = store.word_key(id).to_string();
        let disp = store.word_display(id).to_string();
        let p_cache = cache.map_or(0.0, |c| c.prob(prev2, prev1, &key));
        let prob = weights.personal * p_kn + weights.cache * p_cache;
        merged.insert(
            key.clone(),
            MixedCandidate {
                key,
                display: disp,
                prob,
                from_personal: true,
                from_cache: p_cache > 0.01,
            },
        );
    }

    // 2. Caché del hilo actual
    if let Some(c) = cache {
        for (key, disp, p_cache) in c.candidates(prev2, prev1, prefix_folded, limit * 2) {
            let p_kn = store
                .lookup(&key)
                .map_or(0.0, |id| prob_next(store, &ctx_ids, id, lang));
            let prob = weights.personal * p_kn + weights.cache * p_cache;
            merged
                .entry(key.clone())
                .and_modify(|e| {
                    e.prob = e.prob.max(prob);
                    e.from_cache = true;
                })
                .or_insert(MixedCandidate {
                    key,
                    display: disp,
                    prob,
                    from_personal: p_kn > 0.01,
                    from_cache: true,
                });
        }
    }

    // 3. Semilla base embebida (cold start / desempate suave; omitir si personal/caché ya domina).
    let best_learned_prob = merged
        .values()
        .map(|c| c.prob)
        .fold(0.0f32, f32::max);
    if best_learned_prob < 0.30
        && let Some(raw_draft) = raw_draft_for_base
        && let Some(base_sfx) = predict_base_ngram(raw_draft, lang == Lang::Es)
        && let Some(first_word) = base_sfx.split_whitespace().next()
    {
        let full_word = match prefix_folded {
            Some(pref) => format!("{pref}{first_word}"),
            None => first_word.to_string(),
        };
        let key = normalize_key(&full_word, lang);
        if !key.is_empty()
            && prefix_folded.is_none_or(|p| key.starts_with(p) && key.len() > p.len())
        {
            let base_p = weights.base * 0.45;
            merged
                .entry(key.clone())
                .and_modify(|e| e.prob = (e.prob + base_p).min(1.0))
                .or_insert(MixedCandidate {
                    key,
                    display: full_word,
                    prob: base_p,
                    from_personal: false,
                    from_cache: false,
                });
        }
    }

    let mut out: Vec<MixedCandidate> = merged.into_values().collect();
    out.sort_by(|a, b| b.prob.total_cmp(&a.prob));
    out.truncate(limit);
    out
}
