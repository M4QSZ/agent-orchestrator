//! Modelo de caché de sesión con decaimiento exponencial por turno de la conversación activa.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use super::langid::{
    Lang, detect_sentence_lang, is_shared_code_token, strip_fenced_code_blocks, tokenize_sentence,
};
use super::triggers::TriggerIndex;

const TURN_DECAY: f32 = 0.85;
const USER_WEIGHT: f32 = 1.0;
const ASSISTANT_WEIGHT: f32 = 0.35;

#[derive(Debug, Clone, Default)]
pub struct SessionCache {
    pub unigrams: HashMap<String, f32>,
    pub total_uni: f32,
    pub bigrams: HashMap<String, HashMap<String, f32>>,
    pub trigrams: HashMap<(String, String), HashMap<String, f32>>,
    pub display: HashMap<String, String>,
    pub triggers: TriggerIndex,
}

impl SessionCache {
    pub fn clear(&mut self) {
        self.unigrams.clear();
        self.total_uni = 0.0;
        self.bigrams.clear();
        self.trigrams.clear();
        self.display.clear();
        self.triggers.clear();
    }

    /// Construye la caché desde los turnos recientes del hilo activo (orden cronológico: antiguo -> reciente).
    pub fn from_thread_turns(
        user_turns: &[String],
        assistant_turns: &[String],
        lang: Lang,
    ) -> Self {
        Self::from_recent(user_turns.iter().rev(), assistant_turns.iter().rev(), lang)
    }

    /// El compositor entrega primero los mensajes más recientes.
    pub(crate) fn from_recent<'a>(
        users: impl Iterator<Item = &'a String>,
        assistants: impl Iterator<Item = &'a String>,
        lang: Lang,
    ) -> Self {
        let mut cache = Self::default();
        for (i, text) in users.take(12).enumerate() {
            let decay = TURN_DECAY.powi(i as i32) * USER_WEIGHT;
            cache.observe_text(text, lang, decay);
        }
        for (i, text) in assistants.take(6).enumerate() {
            let prose = strip_fenced_code_blocks(text);
            let decay = TURN_DECAY.powi(i as i32) * ASSISTANT_WEIGHT;
            cache.observe_text(&prose, lang, decay);
        }
        cache
    }

    pub fn observe_text(&mut self, text: &str, lang: Lang, weight: f32) {
        if weight <= 0.0 {
            return;
        }
        let sample: String = text.chars().take(1600).collect();
        let want_es = lang == Lang::Es;
        for seg in crate::autocomplete_usage::split_sentences_preserving_dots(&sample) {
            let trimmed_seg = seg.trim();
            if trimmed_seg.is_empty() {
                continue;
            }
            let toks = tokenize_sentence(trimmed_seg, lang);
            if toks.is_empty() {
                continue;
            }
            let seg_lang = detect_sentence_lang(trimmed_seg, want_es);
            if seg_lang != lang {
                // Opposite-language sentence (e.g. English logs/reply in Spanish chat):
                // retain ONLY shared code tokens/filenames/symbols, never opposite-language prose.
                for (k, d) in &toks {
                    if is_shared_code_token(d) {
                        *self.unigrams.entry(k.clone()).or_insert(0.0) += weight;
                        self.total_uni += weight;
                        self.display.entry(k.clone()).or_insert_with(|| d.clone());
                    }
                }
                continue;
            }
            for (k, d) in &toks {
                *self.unigrams.entry(k.clone()).or_insert(0.0) += weight;
                self.total_uni += weight;
                self.display.entry(k.clone()).or_insert_with(|| d.clone());
            }
            for w in toks.windows(2) {
                *self
                    .bigrams
                    .entry(w[0].0.clone())
                    .or_default()
                    .entry(w[1].0.clone())
                    .or_insert(0.0) += weight;
            }
            for w in toks.windows(3) {
                *self
                    .trigrams
                    .entry((w[0].0.clone(), w[1].0.clone()))
                    .or_default()
                    .entry(w[2].0.clone())
                    .or_insert(0.0) += weight;
            }
            self.triggers.observe_tokens(&toks, weight);
        }
    }

    /// Probabilidad interpolada `P_cache(word | prev2, prev1)`.
    pub fn prob(&self, prev2: Option<&str>, prev1: Option<&str>, word: &str) -> f32 {
        if self.total_uni <= 0.0 {
            return 0.0;
        }
        let p_uni = self.unigrams.get(word).copied().unwrap_or(0.0) / self.total_uni;
        let p_bi = prev1
            .and_then(|p1| self.bigrams.get(p1))
            .map(|m| {
                let sum: f32 = m.values().sum();
                if sum > 0.0 {
                    m.get(word).copied().unwrap_or(0.0) / sum
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);
        let p_tri = match (prev2, prev1) {
            (Some(p2), Some(p1)) => self
                .trigrams
                .get(&(p2.to_string(), p1.to_string()))
                .map(|m| {
                    let sum: f32 = m.values().sum();
                    if sum > 0.0 {
                        m.get(word).copied().unwrap_or(0.0) / sum
                    } else {
                        0.0
                    }
                })
                .unwrap_or(0.0),
            _ => 0.0,
        };
        (0.50 * p_tri + 0.35 * p_bi + 0.15 * p_uni).clamp(0.0, 1.0)
    }

    /// Candidatos del hilo actual para el contexto y prefijo opcional.
    pub fn candidates(
        &self,
        prev2: Option<&str>,
        prev1: Option<&str>,
        prefix: Option<&str>,
        limit: usize,
    ) -> Vec<(String, String, f32)> {
        let mut keys: Vec<&String> = Vec::new();
        if let (Some(p2), Some(p1)) = (prev2, prev1)
            && let Some(m) = self.trigrams.get(&(p2.to_string(), p1.to_string()))
        {
            keys.extend(m.keys());
        }
        if let Some(p1) = prev1
            && let Some(m) = self.bigrams.get(p1)
        {
            keys.extend(m.keys());
        }
        if let Some(pref) = prefix
            && pref.chars().count() >= 2
        {
            for k in self.unigrams.keys() {
                if k.starts_with(pref) && k.chars().count() > pref.chars().count() {
                    keys.push(k);
                }
            }
        }
        keys.sort_unstable();
        keys.dedup();
        // Condition on a distinctive prefix even when the preceding word is new.
        let prefix_mass = prefix
            .filter(|p| p.chars().count() >= 4)
            .map(|p| {
                keys.iter()
                    .filter(|k| k.starts_with(p))
                    .filter_map(|k| self.unigrams.get(*k))
                    .sum::<f32>()
            })
            .unwrap_or_default();
        let mut out: Vec<(String, String, f32)> = keys
            .into_iter()
            .filter(|k| {
                prefix.is_none_or(|p| k.starts_with(p) && k.chars().count() > p.chars().count())
            })
            .map(|k| {
                let mut p = self.prob(prev2, prev1, k);
                if prefix_mass > 0.0 {
                    let count = self.unigrams.get(k).copied().unwrap_or_default();
                    p = p.max(0.50 * count / prefix_mass);
                }
                let disp = self.display.get(k).cloned().unwrap_or_else(|| k.clone());
                (k.clone(), disp, p)
            })
            .filter(|(_, _, p)| *p > 1e-4)
            .collect();
        out.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        out.truncate(limit);
        out
    }

    /// Devuelve una `Arc<SessionCache>` memorizada por idioma y firma del hilo activo (`<1 µs` en hit),
    /// evitando clonar `last_ai_markdown` y reconstruir HashMaps en cada pulsación de tecla.
    pub fn cached_for_turn(
        thread_user_phrases: &[String],
        last_ai_markdown: &str,
        lang: Lang,
    ) -> Option<Arc<Self>> {
        if thread_user_phrases.is_empty() && last_ai_markdown.is_empty() {
            return None;
        }
        let key = session_cache_fingerprint(thread_user_phrases, last_ai_markdown, lang);
        static SLOTS: OnceLock<Mutex<[Option<(SessionCacheKey, Arc<SessionCache>)>; 2]>> =
            OnceLock::new();
        let slot_idx = if lang == Lang::Es { 0 } else { 1 };
        let lock = SLOTS.get_or_init(|| Mutex::new([None, None]));
        if let Ok(guard) = lock.lock()
            && let Some((cached_key, cached)) = guard[slot_idx].as_ref()
            && *cached_key == key
        {
            return Some(cached.clone());
        }
        let assistant_turns: Vec<String> = if last_ai_markdown.is_empty() {
            Vec::new()
        } else {
            let capped: String = if last_ai_markdown.len() <= 4_096 {
                last_ai_markdown.to_string()
            } else {
                let mut start = last_ai_markdown.len() - 4_096;
                while start < last_ai_markdown.len() && !last_ai_markdown.is_char_boundary(start) {
                    start += 1;
                }
                last_ai_markdown[start..].to_string()
            };
            vec![capped]
        };
        let built = Arc::new(Self::from_recent(
            thread_user_phrases.iter(),
            assistant_turns.iter(),
            lang,
        ));
        if let Ok(mut guard) = lock.lock() {
            guard[slot_idx] = Some((key, built.clone()));
        }
        Some(built)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SessionCacheKey {
    lang: Lang,
    user_count: usize,
    user_hash: u64,
    ai_len: usize,
    ai_hash: u64,
}

fn session_cache_fingerprint(
    thread_user_phrases: &[String],
    last_ai_markdown: &str,
    lang: Lang,
) -> SessionCacheKey {
    let mut uh = std::collections::hash_map::DefaultHasher::new();
    for p in thread_user_phrases.iter().take(12) {
        p.len().hash(&mut uh);
        p.as_bytes().get(..48).unwrap_or(p.as_bytes()).hash(&mut uh);
    }
    let mut ah = std::collections::hash_map::DefaultHasher::new();
    let ab = last_ai_markdown.as_bytes();
    ab.get(..128).unwrap_or(ab).hash(&mut ah);
    if ab.len() > 128 {
        ab[ab.len().saturating_sub(256)..].hash(&mut ah);
    }
    SessionCacheKey {
        lang,
        user_count: thread_user_phrases.len(),
        user_hash: uh.finish(),
        ai_len: ab.len(),
        ai_hash: ah.finish(),
    }
}
