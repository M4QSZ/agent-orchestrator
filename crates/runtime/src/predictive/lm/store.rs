//! Almacén compacto de n-gramas (1..4) por idioma con interning `u32` y conteos de continuación KN.

use std::collections::HashMap;

use super::triggers::TriggerIndex;

pub const MAX_BIGRAM_CTXS: usize = 24_576;
pub const MAX_TRIGRAM_CTXS: usize = 36_864;
pub const MAX_FOURGRAM_CTXS: usize = 24_576;
pub const MAX_NEXT_BI: usize = 24;
pub const MAX_NEXT_TRI: usize = 16;
pub const MAX_NEXT_FOUR: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NextCount {
    pub word_id: u32,
    pub count: u32,
    pub last_used_secs: u64,
}

#[derive(Debug, Clone, Default)]
pub struct NgramStore {
    pub vocab: Vec<String>,
    pub display: Vec<String>,
    pub word_to_id: HashMap<String, u32>,
    pub unigrams: Vec<u32>,
    pub cont_left: Vec<u32>,
    pub total_tokens: u64,
    pub total_unique_bigrams: u64,
    pub bigrams: HashMap<u32, Vec<NextCount>>,
    pub trigrams: HashMap<u64, Vec<NextCount>>,
    pub fourgrams: HashMap<u64, Vec<NextCount>>,
    pub backfilled: bool,
    /// Índice en memoria de skip-grams / triggers temáticos (ventana 2..8).
    pub triggers: TriggerIndex,
}

#[inline]
pub fn pack_pair(w1: u32, w2: u32) -> u64 {
    ((w1 as u64) << 32) | (w2 as u64)
}

#[inline]
pub fn hash_triple(w1: u32, w2: u32, w3: u32) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for v in [w1 as u64, w2 as u64, w3 as u64] {
        h ^= v;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

impl NgramStore {
    pub fn intern(&mut self, key: &str, display_form: &str) -> u32 {
        if let Some(&id) = self.word_to_id.get(key) {
            let cur = &self.display[id as usize];
            let disp_has_accent = display_form.chars().any(|c| !c.is_ascii());
            let cur_has_accent = cur.chars().any(|c| !c.is_ascii());
            if disp_has_accent && !cur_has_accent {
                self.display[id as usize] = display_form.to_string();
            }
            return id;
        }
        let id = self.vocab.len() as u32;
        self.vocab.push(key.to_string());
        self.display.push(display_form.to_string());
        self.unigrams.push(0);
        self.cont_left.push(0);
        self.word_to_id.insert(key.to_string(), id);
        id
    }

    pub fn lookup(&self, key: &str) -> Option<u32> {
        self.word_to_id.get(key).copied()
    }

    pub fn observe_tokens(&mut self, tokens: &[(String, String)], weight: u32, now_secs: u64) {
        if tokens.is_empty() || weight == 0 {
            return;
        }
        let ids: Vec<u32> = tokens
            .iter()
            .map(|(k, d)| self.intern(k, d))
            .collect();
        for &id in &ids {
            self.unigrams[id as usize] = self.unigrams[id as usize].saturating_add(weight);
            self.total_tokens = self.total_tokens.saturating_add(weight as u64);
        }
        for w in ids.windows(2) {
            let added = upsert_next(&mut self.bigrams, w[0], w[1], weight, now_secs, MAX_NEXT_BI);
            if added {
                self.cont_left[w[1] as usize] = self.cont_left[w[1] as usize].saturating_add(1);
                self.total_unique_bigrams = self.total_unique_bigrams.saturating_add(1);
            }
        }
        for w in ids.windows(3) {
            let ctx = pack_pair(w[0], w[1]);
            upsert_next(&mut self.trigrams, ctx, w[2], weight, now_secs, MAX_NEXT_TRI);
        }
        for w in ids.windows(4) {
            let ctx = hash_triple(w[0], w[1], w[2]);
            upsert_next(&mut self.fourgrams, ctx, w[3], weight, now_secs, MAX_NEXT_FOUR);
        }
        self.triggers.observe_tokens(tokens, weight.min(4) as f32);
        if self.bigrams.len() > MAX_BIGRAM_CTXS {
            prune_map(&mut self.bigrams, MAX_BIGRAM_CTXS, now_secs);
        }
        if self.trigrams.len() > MAX_TRIGRAM_CTXS {
            prune_map(&mut self.trigrams, MAX_TRIGRAM_CTXS, now_secs);
        }
        if self.fourgrams.len() > MAX_FOURGRAM_CTXS {
            prune_map(&mut self.fourgrams, MAX_FOURGRAM_CTXS, now_secs);
        }
    }

    pub fn word_key(&self, id: u32) -> &str {
        self.vocab.get(id as usize).map(String::as_str).unwrap_or("")
    }

    pub fn word_display(&self, id: u32) -> &str {
        self.display.get(id as usize).map(String::as_str).unwrap_or("")
    }

    pub fn is_known_word(&self, folded_key: &str) -> bool {
        self.word_to_id
            .get(folded_key)
            .and_then(|&id| self.unigrams.get(id as usize))
            .is_some_and(|&cnt| cnt >= 2)
    }

    /// Devuelve hasta `limit` palabras frecuentes del vocabulario personal (`count >= 3`)
    /// para proteger términos propios en autocorrección y corregir typos hacia ellos.
    pub fn top_personal_words(&self, limit: usize) -> Vec<String> {
        if limit == 0 || self.vocab.is_empty() {
            return Vec::new();
        }
        let mut ranked: Vec<(u32, usize)> = self
            .unigrams
            .iter()
            .enumerate()
            .filter_map(|(ix, &cnt)| {
                if cnt >= 3 {
                    let disp = self.display.get(ix)?;
                    if disp.chars().count() >= 4 && disp.chars().all(char::is_alphabetic) {
                        return Some((cnt, ix));
                    }
                }
                None
            })
            .collect();
        ranked.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        ranked.truncate(limit);
        ranked
            .into_iter()
            .map(|(_, ix)| self.display[ix].clone())
            .collect()
    }
}

fn upsert_next<K: Eq + std::hash::Hash>(
    map: &mut HashMap<K, Vec<NextCount>>,
    ctx: K,
    word_id: u32,
    weight: u32,
    now_secs: u64,
    cap: usize,
) -> bool {
    let entries = map.entry(ctx).or_default();
    if let Some(e) = entries.iter_mut().find(|e| e.word_id == word_id) {
        e.count = e.count.saturating_add(weight);
        e.last_used_secs = e.last_used_secs.max(now_secs);
        return false;
    }
    entries.push(NextCount {
        word_id,
        count: weight,
        last_used_secs: now_secs,
    });
    if entries.len() > cap {
        entries.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| b.last_used_secs.cmp(&a.last_used_secs))
        });
        entries.truncate(cap);
    }
    true
}

fn prune_map<K: Eq + std::hash::Hash + Copy>(
    map: &mut HashMap<K, Vec<NextCount>>,
    cap: usize,
    now_secs: u64,
) {
    let target = (cap * 7) / 8;
    let mut scored: Vec<(K, u64)> = map
        .iter()
        .map(|(&k, v)| {
            let total: u64 = v.iter().map(|e| e.count as u64).sum();
            let newest = v.iter().map(|e| e.last_used_secs).max().unwrap_or(0);
            let age_days = now_secs.saturating_sub(newest) / 86_400;
            let recency = 16u64.saturating_sub(age_days.min(15));
            (k, total.saturating_mul(recency.max(1)))
        })
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, _) in scored.into_iter().skip(target) {
        map.remove(&k);
    }
}
