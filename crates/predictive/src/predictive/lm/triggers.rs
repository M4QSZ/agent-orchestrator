//! Memoria temática por skip-grams / triggers de ventana (distancia 2..8, `$0`, `<0.05 ms`).
//!
//! Mantiene vivo el tema del prompt aunque el usuario inserte palabras intermedias o términos OOV
//! que cortan el contexto contiguo de 3 palabras en Kneser-Ney (ej. `"arregla el bug raro de la ..."`
//! recuerda `"arregla"` + `"bug"` al predecir las siguientes palabras).

use std::collections::HashMap;

use crate::autocomplete_usage::is_stopword_pub;

const MAX_TRIGGER_ANCHORS: usize = 512;
const MAX_TARGETS_PER_ANCHOR: usize = 16;
const MIN_SKIP_DIST: usize = 2;
const MAX_SKIP_DIST: usize = 8;

#[derive(Debug, Clone, Default)]
pub struct TriggerIndex {
    /// `anchor_key -> (target_key -> weighted_cooccurrence)`
    links: HashMap<String, HashMap<String, f32>>,
    /// Display spelling (with accents/casing) for target keys.
    display: HashMap<String, String>,
}

impl TriggerIndex {
    pub fn clear(&mut self) {
        self.links.clear();
        self.display.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    /// Observa pares `(anchor -> target)` a distancia `2..=8` dentro de una oración o turno.
    pub fn observe_tokens(&mut self, tokens: &[(String, String)], weight: f32) {
        if tokens.len() < 3 || weight <= 0.0 {
            return;
        }
        for i in 0..tokens.len() {
            let anchor = &tokens[i].0;
            if anchor.chars().count() < 3 || is_stopword_pub(anchor) {
                continue;
            }
            let max_j = (i + MAX_SKIP_DIST + 1).min(tokens.len());
            for j in (i + MIN_SKIP_DIST)..max_j {
                let (target, disp) = &tokens[j];
                if target == anchor || target.chars().count() < 3 || is_stopword_pub(target) {
                    continue;
                }
                let dist = (j - i) as f32;
                let w = weight / (1.0 + 0.35 * (dist - 1.0));
                let entry = self.links.entry(anchor.clone()).or_default();
                *entry.entry(target.clone()).or_insert(0.0) += w;
                self.display
                    .entry(target.clone())
                    .or_insert_with(|| disp.clone());
                if entry.len() > MAX_TARGETS_PER_ANCHOR * 2 {
                    prune_targets(entry, MAX_TARGETS_PER_ANCHOR);
                }
            }
        }
        if self.links.len() > MAX_TRIGGER_ANCHORS {
            prune_anchors(&mut self.links, MAX_TRIGGER_ANCHORS);
        }
    }

    /// Devuelve un bono temático acotado `[0.0, 0.16]` para `candidate_key` dados los tokens
    /// anteriores en `ctx_keys` (ventana de los últimos 10 tokens excluyendo el inmediato `prev1`).
    pub fn topic_boost(&self, ctx_keys: &[String], candidate_key: &str) -> f32 {
        if self.links.is_empty() || ctx_keys.len() < 2 {
            return 0.0;
        }
        let end = ctx_keys.len().saturating_sub(1);
        let start = end.saturating_sub(10);
        let mut total = 0.0f32;
        let mut hits = 0u32;
        for anchor in &ctx_keys[start..end] {
            if let Some(targets) = self.links.get(anchor)
                && let Some(&w) = targets.get(candidate_key)
            {
                let sum: f32 = targets.values().sum::<f32>().max(1e-4);
                total += (w / sum).clamp(0.0, 1.0);
                hits += 1;
            }
        }
        if hits == 0 {
            0.0
        } else {
            ((total / hits as f32) * 0.16).clamp(0.0, 0.16)
        }
    }

    /// Propone candidatos temáticos `(key, display, prob)` disparados por palabras anteriores
    /// de la oración (útil cuando `prev1` es conector genérico o palabra OOV).
    pub fn candidates(
        &self,
        ctx_keys: &[String],
        prefix: Option<&str>,
        limit: usize,
    ) -> Vec<(String, String, f32)> {
        if self.links.is_empty() || ctx_keys.len() < 2 || limit == 0 {
            return Vec::new();
        }
        let end = ctx_keys.len().saturating_sub(1);
        let start = end.saturating_sub(8);
        let mut scores: HashMap<&str, f32> = HashMap::new();
        for (offset, anchor) in ctx_keys[start..end].iter().rev().enumerate() {
            let Some(targets) = self.links.get(anchor) else {
                continue;
            };
            let sum: f32 = targets.values().sum::<f32>().max(1e-4);
            let recency = 1.0 / (1.0 + 0.25 * offset as f32);
            for (target, &w) in targets {
                if prefix.is_some_and(|p| {
                    !target.starts_with(p) || target.chars().count() <= p.chars().count()
                }) {
                    continue;
                }
                if ctx_keys.iter().rev().take(4).any(|k| k == target) {
                    continue;
                }
                let contrib = (w / sum) * recency * 0.22;
                *scores.entry(target.as_str()).or_insert(0.0) += contrib;
            }
        }
        let mut out: Vec<(String, String, f32)> = scores
            .into_iter()
            .filter(|(_, p)| *p >= 0.045)
            .map(|(k, p)| {
                let disp = self
                    .display
                    .get(k)
                    .cloned()
                    .unwrap_or_else(|| k.to_string());
                (k.to_string(), disp, p.clamp(0.0, 0.24))
            })
            .collect();
        out.sort_by(|a, b| b.2.total_cmp(&a.2));
        out.truncate(limit);
        out
    }
}

fn prune_targets(map: &mut HashMap<String, f32>, cap: usize) {
    let mut ranked: Vec<(String, f32)> = map.drain().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked.truncate(cap);
    for (k, v) in ranked {
        map.insert(k, v);
    }
}

fn prune_anchors(map: &mut HashMap<String, HashMap<String, f32>>, cap: usize) {
    let mut ranked: Vec<(String, f32)> = map
        .iter()
        .map(|(k, m)| (k.clone(), m.values().sum::<f32>()))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let drop_keys: Vec<String> = ranked.into_iter().skip(cap).map(|(k, _)| k).collect();
    for k in drop_keys {
        map.remove(&k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_gram_triggers_remember_earlier_topic_across_intervening_words() {
        let mut idx = TriggerIndex::default();
        let toks: Vec<(String, String)> = [
            "arregla", "el", "bug", "de", "latencia", "en", "pipeline.rs", "con", "tests",
        ]
        .iter()
        .map(|s| ((*s).to_string(), (*s).to_string()))
        .collect();
        idx.observe_tokens(&toks, 1.0);
        idx.observe_tokens(&toks, 1.0);

        let ctx: Vec<String> = ["arregla", "el", "bug", "raro", "que", "sale", "en"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        assert!(idx.topic_boost(&ctx, "pipeline.rs") > 0.01);
        let cands = idx.candidates(&ctx, Some("pipe"), 4);
        assert!(cands.iter().any(|(k, _, _)| k == "pipeline.rs"), "got {cands:?}");
    }
}
