//! Mezclador interpolado por idioma:
//! `λ_project · P_project + λ_personal · P_KN + λ_cache · P_cache + λ_base · P_base + trigger_boost`.

use std::collections::HashMap;

use super::cache::SessionCache;
use super::kneser_ney::{prob_next, top_candidates};
use super::langid::{Lang, normalize_key};
use super::store::NgramStore;
use crate::predictive::base_ngrams::predict_base_ngram_candidates_for_lang;

#[derive(Debug, Clone, Copy)]
pub struct MixWeights {
    pub project: f32,
    pub personal: f32,
    pub cache: f32,
    pub base: f32,
}

impl MixWeights {
    pub fn for_store(store: &NgramStore, has_cache: bool, has_project: bool) -> Self {
        let base_w: f32 = if store.total_tokens >= 2_000 {
            0.08
        } else if store.total_tokens >= 200 {
            0.14
        } else {
            0.34
        };
        let cache_w: f32 = if !has_cache {
            0.0
        } else if store.total_tokens >= 200 {
            0.34
        } else {
            0.42
        };
        let project_w: f32 = if has_project { 0.24 } else { 0.0 };
        let personal = (1.0 - cache_w - base_w - project_w).max(0.15);
        Self {
            project: project_w,
            personal,
            cache: cache_w,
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

fn contiguous_ctx_ids(store: &NgramStore, ctx_keys: &[String]) -> Vec<u32> {
    let mut ctx_ids: Vec<u32> = Vec::with_capacity(3);
    for k in ctx_keys.iter().rev().take(3) {
        if let Some(id) = store.lookup(k) {
            ctx_ids.push(id);
        } else {
            break;
        }
    }
    ctx_ids.reverse();
    ctx_ids
}

/// Mezcla candidatos de siguiente palabra (o completado por prefijo) del store personal KN,
/// el mini-store del proyecto activo, la caché/skip-grams de la conversación y n-gramas base.
#[allow(clippy::too_many_arguments)]
pub fn mixed_next_candidates(
    store: &NgramStore,
    project_store: Option<&NgramStore>,
    cache: Option<&SessionCache>,
    ctx_keys: &[String],
    prefix_folded: Option<&str>,
    raw_draft_for_base: Option<&str>,
    lang: Lang,
    limit: usize,
) -> Vec<MixedCandidate> {
    let has_cache = cache.is_some_and(|c| c.total_uni > 0.0);
    let has_project = project_store.is_some_and(|p| p.total_tokens >= 4);
    let weights = MixWeights::for_store(store, has_cache, has_project);

    let ctx_ids = contiguous_ctx_ids(store, ctx_keys);
    let proj_ctx_ids = project_store.map(|p| contiguous_ctx_ids(p, ctx_keys));
    let prev1 = ctx_keys.last().map(String::as_str);
    let prev2 = if ctx_keys.len() >= 2 {
        Some(ctx_keys[ctx_keys.len() - 2].as_str())
    } else {
        None
    };

    let mut merged: HashMap<String, MixedCandidate> = HashMap::new();

    // 1. Personal Kneser-Ney (global)
    for (id, p_kn) in top_candidates(store, &ctx_ids, prefix_folded, lang, limit * 2) {
        let key = store.word_key(id).to_string();
        let disp = store.word_display(id).to_string();
        let p_cache = cache.map_or(0.0, |c| c.prob(prev2, prev1, &key));
        let p_proj = project_store
            .zip(proj_ctx_ids.as_ref())
            .and_then(|(ps, pids)| ps.lookup(&key).map(|pid| prob_next(ps, pids, pid, lang)))
            .unwrap_or(0.0);
        let prob = weights.personal * p_kn + weights.project * p_proj + weights.cache * p_cache;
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

    // 1b. Proyecto activo (evita contaminación cruzada entre repos)
    if let (Some(ps), Some(pids)) = (project_store, proj_ctx_ids.as_ref()) {
        for (pid, p_proj) in top_candidates(ps, pids, prefix_folded, lang, limit * 2) {
            let key = ps.word_key(pid).to_string();
            let disp = ps.word_display(pid).to_string();
            let p_kn = store
                .lookup(&key)
                .map_or(0.0, |id| prob_next(store, &ctx_ids, id, lang));
            let p_cache = cache.map_or(0.0, |c| c.prob(prev2, prev1, &key));
            let prob = weights.personal * p_kn + weights.project * p_proj + weights.cache * p_cache;
            merged
                .entry(key.clone())
                .and_modify(|e| {
                    e.prob = e.prob.max(prob);
                    e.from_personal = true;
                })
                .or_insert(MixedCandidate {
                    key,
                    display: disp,
                    prob,
                    from_personal: true,
                    from_cache: p_cache > 0.01,
                });
        }
    }

    // 2. Caché del hilo actual
    if let Some(c) = cache {
        for (key, disp, p_cache) in c.candidates(prev2, prev1, prefix_folded, limit * 2) {
            let p_kn = store
                .lookup(&key)
                .map_or(0.0, |id| prob_next(store, &ctx_ids, id, lang));
            let p_proj = project_store
                .zip(proj_ctx_ids.as_ref())
                .and_then(|(ps, pids)| ps.lookup(&key).map(|pid| prob_next(ps, pids, pid, lang)))
                .unwrap_or(0.0);
            let prob = weights.personal * p_kn + weights.project * p_proj + weights.cache * p_cache;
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
                    from_personal: p_kn > 0.01 || p_proj > 0.01,
                    from_cache: true,
                });
        }
    }

    // 2b. Memoria temática por skip-grams / triggers (ventana 2..8 palabras atrás)
    let best_pre_trigger = merged.values().map(|c| c.prob).fold(0.0f32, f32::max);
    if ctx_keys.len() >= 2 {
        for cand in merged.values_mut() {
            let boost_cache = cache.map_or(0.0, |c| c.triggers.topic_boost(ctx_keys, &cand.key));
            let boost_proj = project_store.map_or(0.0, |p| p.triggers.topic_boost(ctx_keys, &cand.key));
            let boost_store = store.triggers.topic_boost(ctx_keys, &cand.key);
            let boost = (boost_cache + 0.6 * boost_proj + 0.4 * boost_store).min(0.18);
            if boost > 0.0 {
                cand.prob = (cand.prob + boost).min(1.0);
            }
        }
        // Inyectar candidatos temáticos solo cuando los n-gramas contiguos se cortaron (OOV / baja confianza).
        if merged.len() < limit || best_pre_trigger < 0.28 {
            let trigger_sources = [
                cache.map(|c| &c.triggers),
                project_store.map(|p| &p.triggers),
                Some(&store.triggers),
            ];
            for src in trigger_sources.into_iter().flatten() {
                for (key, disp, p_trig) in src.candidates(ctx_keys, prefix_folded, 4) {
                    merged
                        .entry(key.clone())
                        .and_modify(|e| e.prob = (e.prob + p_trig * 0.5).min(1.0))
                        .or_insert(MixedCandidate {
                            key,
                            display: disp,
                            prob: p_trig,
                            from_personal: false,
                            from_cache: true,
                        });
                }
            }
        }
    }

    // 3. Semilla base embebida multi-candidato (cold start / desempate con decaimiento por rango).
    let best_learned_prob = merged
        .values()
        .map(|c| c.prob)
        .fold(0.0f32, f32::max);
    if best_learned_prob < 0.34
        && let Some(raw_draft) = raw_draft_for_base
    {
        for (rank_idx, base_sfx) in
            predict_base_ngram_candidates_for_lang(raw_draft, lang == Lang::Es, 4)
                .into_iter()
                .enumerate()
        {
            let Some(first_word) = base_sfx.split_whitespace().next() else {
                continue;
            };
            let full_word = match prefix_folded {
                Some(pref) => format!("{pref}{first_word}"),
                None => first_word.to_string(),
            };
            let key = normalize_key(&full_word, lang);
            if key.is_empty()
                || prefix_folded.is_some_and(|p| !key.starts_with(p) || key.len() <= p.len())
            {
                continue;
            }
            let rank_decay = 1.0 / (1.0 + 0.30 * rank_idx as f32);
            let base_p = weights.base * 0.45 * rank_decay;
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
    out.sort_by(|a, b| b.prob.total_cmp(&a.prob).then_with(|| a.key.cmp(&b.key)));
    out.truncate(limit);
    out
}
