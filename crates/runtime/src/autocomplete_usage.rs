//! Persistencia y ranking por frecuencia + recencia (*frecency*) para autocompletado
//! de `/comandos`, `@archivos` y sugerencias *ghost-text* en el composer de Cockpit.
//!
//! Se guarda de forma atómica en `<app_data_dir>/autocomplete_usage.json` para que tus
//! comandos, archivos y frases más usadas suban siempre al #1 y nunca desaparezcan
//! aunque un chat crezca más allá de los últimos turnos.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

mod completion;
mod continuation;
mod continuation_tables;
mod curated;
mod feedback;
mod filter;
mod language;
mod learning;
mod prediction;
mod ranking;
mod similarity;
#[cfg(test)]
mod tests;
mod vocab_data;
mod words;

pub use completion::complete_word_in_context;
pub(crate) fn split_sentences_preserving_dots(text: &str) -> Vec<&str> {
    continuation::split_sentences_preserving_dots(text)
}
pub use continuation::suggest_bilingual_continuation;
pub use curated::{curated_fallback_suggestion, curated_general_fallback_suggestion};
pub use filter::{contains_secret_or_pii, extract_clean_phrase, is_synthetic_internal_prompt};
use filter::{is_known_short_acronym, is_synthetic_ngram_fragment, phrase_allowed_for_project};
pub use language::{
    detect_draft_prefer_spanish,
    is_likely_english_only_word,
    is_likely_english_prose,
    is_likely_spanish_only_word,
    is_likely_spanish_prose,
};
use learning::{prune_phrase_map, prune_usage_map};
pub use similarity::{suggest_similar_in_phrase_refs, suggest_similar_in_phrases};
use words::{
    WordMatch,
    WordSpan,
    clean_word_token,
    extract_word_spans,
    is_stopword,
    is_valid_ngram_word,
    match_word,
};
pub(crate) use words::{clean_word_token_pub, is_stopword_pub};

const MAX_SLASH_ENTRIES: usize = 160;
const MAX_SLASH_PHRASE_ENTRIES: usize = 96;
const MAX_FILE_ENTRIES: usize = 300;
const MAX_PHRASE_ENTRIES: usize = 240;
const MAX_PHRASE_STAGING_ENTRIES: usize = 64;
const MAX_SHORT_ONE_OFF_PHRASE_CHARS: usize = 88;
const MAX_BIGRAM_KEYS: usize = 768;
const MAX_TRIGRAM_KEYS: usize = 768;
const MAX_NEXT_WORDS_PER_KEY: usize = 6;
const MAX_ENTROPY_CHAIN_BITS: f32 = 1.85;
const MIN_TOP1_PROB_CHAIN: f32 = 0.45;
const MIN_PHRASE_CHARS: usize = 8;
const MAX_PHRASE_CHARS: usize = 160;
const MAX_PERSISTED_REJECTED_ENTRIES: usize = 64;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PredictiveTelemetry {
    #[serde(default)]
    pub accept_full: u64,
    #[serde(default)]
    pub accept_word: u64,
    #[serde(default)]
    pub dismiss_esc: u64,
    #[serde(default)]
    pub implicit_reject: u64,
    #[serde(default)]
    pub chars_saved: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsageEntry {
    pub count: u32,
    pub last_used_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhraseEntry {
    pub text: String,
    pub count: u32,
    pub last_used_secs: u64,
    #[serde(default)]
    pub project_dir: String,
    #[serde(default)]
    pub dismiss_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NextWordEntry {
    pub word: String,
    pub count: u32,
    pub last_used_secs: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutocompleteUsage {
    #[serde(default)]
    pub slash: HashMap<String, UsageEntry>,
    /// Comandos `/slash <args>` completos usados repetidamente para predicción rápida de argumentos.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub slash_phrases: HashMap<String, PhraseEntry>,
    #[serde(default)]
    pub files: HashMap<String, UsageEntry>,
    #[serde(default)]
    pub phrases: HashMap<String, PhraseEntry>,
    /// Buffer efímero de admisión (W-TinyLFU, TTL 48h) para frases largas `count == 1` (>88 chars)
    /// y sub-cláusulas: solo se promueven a `phrases` si se repiten (`count >= 2`).
    #[serde(default)]
    pub phrase_staging: HashMap<String, PhraseEntry>,
    #[serde(default)]
    pub next_word_bigrams: HashMap<String, Vec<NextWordEntry>>,
    #[serde(default)]
    pub next_word_trigrams: HashMap<String, Vec<NextWordEntry>>,
    /// Plantillas parametrizadas con slots (`{FILE}`, `{CMD}`, `{SYM}`, `{ERR}`) minadas de prompts repetidos.
    #[serde(default)]
    pub templates: HashMap<String, PhraseEntry>,
    /// Display spelling (preserving Spanish accents / capitalization) for folded bigram keys.
    #[serde(default)]
    pub bigram_display: HashMap<String, String>,
    /// Persisted explicit `Esc` rejections (TTL 14d, capped at 64) so dismissed Markov/entity/curated
    /// suggestions stay quiet across restarts.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub persisted_rejected: HashMap<String, UsageEntry>,
    /// Local acceptance / dismissal counters for offline KSR & Precision@Show diagnostics.
    #[serde(default)]
    pub telemetry: PredictiveTelemetry,
    /// Calibración adaptativa Beta-Bernoulli por tier de sugerencia (`phrase_prefix`, `markov`, etc.).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub tier_calibration: HashMap<String, crate::predictive::TierCalibrationEntry>,
    /// Perfil ligero de estilo del usuario (mayúsculas/minúsculas y longitud preferida).
    #[serde(default)]
    pub style_profile: crate::predictive::PredictiveStyleProfile,
    /// In-memory session suppression counts (explicit `Esc` = 3, typed-past ignore = +1)
    /// keyed by `(folded_tail, folded_suffix)` so unwanted suggestions across ALL tiers stay silent.
    #[serde(skip)]
    pub session_rejected: HashMap<String, u8>,
    /// Rechazos consecutivos en la sesión actual (sube el umbral de confianza para respetar flujo).
    #[serde(skip)]
    pub session_consecutive_rejects: u8,
    /// Modelo estadístico bilingüe ES/EN (Kneser-Ney 1..4 gramas + persistencia binaria `CKLM`).
    #[serde(skip)]
    pub lm: std::sync::Arc<std::sync::RwLock<crate::predictive::lm::BilingualLm>>,
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Normaliza a minúsculas sin tildes españolas (incluyendo `ñ -> n`) para coincidencia tolerante
/// de prefijos y detección robusta de secretos/PII (`contraseña` -> `contrasena`).
pub fn fold_spanish(s: &str) -> String {
    s.chars()
        .map(|c| match c.to_lowercase().next().unwrap_or(c) {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// Calcula puntuación *frecency* (frecuencia × decaimiento por recencia).
pub fn frecency_score(count: u32, last_used_secs: u64, now_secs: u64) -> i32 {
    if count == 0 {
        return 0;
    }
    let age_secs = now_secs.saturating_sub(last_used_secs);
    let decay_mult = if age_secs < 86_400 {
        4 // < 24h
    } else if age_secs < 86_400 * 7 {
        3 // < 7d
    } else if age_secs < 86_400 * 30 {
        2 // < 30d
    } else {
        1 // histórico: nunca desaparece
    };
    let capped = count.min(60) as i32;
    // Garantiza que incluso 1 uso reciente (+16) supere el orden alfabético plano,
    // mientras 10+ usos frecuentes escalan hasta ~+360 sin romper coincidencias exactas.
    capped * 3 * decay_mult + decay_mult * 2
}

pub fn usage_path_in(base_dir: &Path) -> PathBuf {
    base_dir.join("autocomplete_usage.json")
}

impl AutocompleteUsage {
    pub fn load() -> Self {
        let usage = Self::load_in(&app_data_dir());
        crate::predictive::lm::BilingualLm::spawn_background_backfill(usage.lm.clone(), true);
        usage
    }

    pub fn load_in(base_dir: &Path) -> Self {
        let path = usage_path_in(base_dir);
        let mut usage: Self = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        usage.sanitize_loaded();
        let mut lm = crate::predictive::lm::BilingualLm::load_in(base_dir);
        if lm.migrate_from_usage_if_empty(&usage, true) > 0 {
            lm.save_in(base_dir);
        }
        lm.seed_project_stores(&usage.phrases, true);
        usage.lm = std::sync::Arc::new(std::sync::RwLock::new(lm));
        usage
    }

    pub fn lm_tokens_for(&self, prefer_spanish: bool) -> u64 {
        self.lm
            .read()
            .map(|g| g.total_tokens_for(prefer_spanish))
            .unwrap_or(0)
    }

    pub fn lm_stats(&self) -> (u64, usize, u64, usize) {
        self.lm
            .read()
            .map(|g| {
                (
                    g.es.total_tokens,
                    g.es.vocab.len(),
                    g.en.total_tokens,
                    g.en.vocab.len(),
                )
            })
            .unwrap_or((0, 0, 0, 0))
    }

    pub fn top_personal_lm_words(&self, prefer_spanish: bool, limit: usize) -> Vec<String> {
        self.lm
            .read()
            .map(|g| g.top_personal_words(prefer_spanish, limit))
            .unwrap_or_default()
    }

    pub fn predict_bilingual_lm(
        &self,
        current_line: &str,
        thread_user_phrases: &[String],
        last_ai_markdown: &str,
        prefer_spanish: bool,
    ) -> Option<crate::predictive::lm::LmPrediction> {
        self.predict_bilingual_lm_in_project(
            current_line,
            "",
            thread_user_phrases,
            last_ai_markdown,
            prefer_spanish,
        )
    }

    pub fn predict_bilingual_lm_in_project(
        &self,
        current_line: &str,
        active_project_dir: &str,
        thread_user_phrases: &[String],
        last_ai_markdown: &str,
        prefer_spanish: bool,
    ) -> Option<crate::predictive::lm::LmPrediction> {
        let lang = crate::predictive::lm::detect_sentence_lang(current_line, prefer_spanish);
        let cache = crate::predictive::lm::SessionCache::cached_for_turn(
            thread_user_phrases,
            last_ai_markdown,
            lang,
        );
        let guard = self.lm.read().ok()?;
        guard.predict_in_project(current_line, active_project_dir, cache.as_deref(), prefer_spanish)
    }

    /// Limpia contaminación heredada (prompts sintéticos, secretos/PII, residuos en n-gramas,
    /// entradas `count == 1` caducadas >7d, redundantes `k == v` en `bigram_display` y mayúsculas erróneas).
    pub fn sanitize_loaded(&mut self) {
        let now = now_unix_secs();
        let stale_one_off_cutoff = now.saturating_sub(86_400 * 7);
        let stale_long_one_off_cutoff = now.saturating_sub(86_400 * 2);
        self.phrases.retain(|_, entry| {
            let too_long_stale = entry.count == 1
                && entry.text.chars().count() > MAX_SHORT_ONE_OFF_PHRASE_CHARS
                && entry.last_used_secs < stale_long_one_off_cutoff;
            !is_synthetic_internal_prompt(&entry.text)
                && !contains_secret_or_pii(&entry.text)
                && !too_long_stale
                && (entry.count >= 2 || entry.last_used_secs >= stale_one_off_cutoff)
        });
        self.phrase_staging.retain(|_, entry| {
            !is_synthetic_internal_prompt(&entry.text)
                && !contains_secret_or_pii(&entry.text)
                && entry.last_used_secs >= stale_long_one_off_cutoff
        });
        self.slash_phrases.retain(|_, entry| {
            !is_synthetic_internal_prompt(&entry.text)
                && !contains_secret_or_pii(&entry.text)
                && (entry.count >= 2 || entry.last_used_secs >= stale_one_off_cutoff)
        });
        self.templates.retain(|_, entry| {
            !is_synthetic_internal_prompt(&entry.text)
                && !contains_secret_or_pii(&entry.text)
                && (entry.count >= 2 || entry.last_used_secs >= stale_one_off_cutoff)
        });
        // Backfill de plantillas desde `phrases` ya existentes si `templates` está vacío.
        if self.templates.is_empty() && !self.phrases.is_empty() {
            for entry in self.phrases.values() {
                if let Some(pattern) = crate::predictive::extract_template_pattern(&entry.text) {
                    let tkey = fold_spanish(&pattern);
                    let tent = self.templates.entry(tkey).or_insert(PhraseEntry {
                        text: pattern.clone(),
                        count: 0,
                        last_used_secs: entry.last_used_secs,
                        project_dir: entry.project_dir.clone(),
                        dismiss_count: 0,
                    });
                    tent.count = tent.count.saturating_add(entry.count);
                    tent.last_used_secs = tent.last_used_secs.max(entry.last_used_secs);
                }
            }
            prune_phrase_map(
                &mut self.templates,
                crate::predictive::MAX_TEMPLATE_ENTRIES,
                now,
            );
        }
        for list in self.next_word_bigrams.values_mut() {
            list.retain(|e| {
                !is_synthetic_ngram_fragment(&e.word)
                    && !contains_secret_or_pii(&e.word)
                    && !crate::predictive::is_likely_typo(&e.word, e.count)
                    && (e.count >= 2 || e.last_used_secs >= stale_one_off_cutoff)
            });
        }
        self.next_word_bigrams
            .retain(|k, list| !list.is_empty() && !is_synthetic_ngram_fragment(k));
        for list in self.next_word_trigrams.values_mut() {
            list.retain(|e| {
                !is_synthetic_ngram_fragment(&e.word)
                    && !contains_secret_or_pii(&e.word)
                    && !crate::predictive::is_likely_typo(&e.word, e.count)
                    && (e.count >= 2 || e.last_used_secs >= stale_one_off_cutoff)
            });
        }
        self.next_word_trigrams
            .retain(|k, list| !list.is_empty() && !is_synthetic_ngram_fragment(k));
        self.bigram_display.retain(|k, v| {
            if is_synthetic_ngram_fragment(k) || crate::predictive::is_likely_typo(v, 1) {
                return false;
            }
            let has_bad_diacritic = v.chars().any(|c| {
                !c.is_ascii()
                    && !matches!(
                        c,
                        'á' | 'é' | 'í' | 'ó' | 'ú' | 'ü' | 'ñ' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú'
                            | 'Ü' | 'Ñ'
                    )
            });
            if has_bad_diacritic {
                return false;
            }
            let is_all_upper = v.chars().any(char::is_alphabetic)
                && v.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
            if is_all_upper && !is_known_short_acronym(k) {
                return false;
            }
            // Drop redundant identity mappings (`"que" => "que"`) to shrink JSON on disk.
            v != k
        });
        let rejected_cutoff = now.saturating_sub(86_400 * 14);
        self.persisted_rejected
            .retain(|_, e| e.count >= 1 && e.last_used_secs >= rejected_cutoff);
        prune_usage_map(&mut self.persisted_rejected, MAX_PERSISTED_REJECTED_ENTRIES, now);
        // Heal legacy per-keystroke implicit_reject inflation on non-curated tiers so
        // pre-existing autocomplete_usage.json files recover relative tier ordering cleanly.
        for (tier_key, entry) in &mut self.tier_calibration {
            if tier_key != "curated"
                && entry.rejects > 40
                && entry.rejects > entry.accepts.saturating_mul(6).saturating_add(16)
            {
                entry.rejects = (entry.rejects / 6)
                    .max(entry.accepts.saturating_add(4))
                    .min(32);
            }
        }
    }

    pub fn save(&self) {
        self.save_in(&app_data_dir());
    }

    /// Persiste de forma asíncrona y coalescida en segundo plano sin bloquear el hilo de UI.
    pub fn save_async(&self) {
        static TX: std::sync::OnceLock<std::sync::mpsc::Sender<AutocompleteUsage>> =
            std::sync::OnceLock::new();
        let tx = TX.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<AutocompleteUsage>();
            let _ = std::thread::Builder::new()
                .name("cockpit-ac-usage".into())
                .spawn(move || {
                    while let Ok(mut latest) = rx.recv() {
                        while let Ok(newer) = rx.try_recv() {
                            latest = newer;
                        }
                        latest.save();
                    }
                });
            tx
        });
        let _ = tx.send(self.clone());
    }

    pub fn save_in(&self, base_dir: &Path) {
        let path = usage_path_in(base_dir);
        if let Ok(bytes) = serde_json::to_vec(self) {
            let _ = atomic_write_bytes(&path, &bytes);
        }
        if let Ok(guard) = self.lm.read() {
            guard.save_in(base_dir);
        }
    }
}
