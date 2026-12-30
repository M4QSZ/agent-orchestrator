//! Calibración adaptativa por tier, gate de coste de interacción y perfil de estilo personal (`$0`).
//!
//! Aprende localmente cuándo conviene mostrar una sugerencia *ghost-text* (Beta-Bernoulli por tier
//! + fatiga de sesión por rechazos consecutivos) y cómo prefiere escribir el usuario (longitud de
//! cláusula y capitalización inicial), manteniendo latencia `<5 µs` y cero dependencias externas.

use serde::{Deserialize, Serialize};

use crate::autocomplete_usage::PredictiveTelemetry;
use crate::predictive::MAX_GHOST_CLAUSE_CHARS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionTier {
    SlashArg,
    PhrasePrefix,
    ThreadPhrase,
    Template,
    Entity,
    FileCue,
    Contextual,
    SimilarPhrase,
    BilingualLm,
    Markov,
    Morphology,
    Bilingual,
    DomainWord,
    BaseNgram,
    RecentPhrase,
    Curated,
}

impl SuggestionTier {
    pub const fn is_curated(self) -> bool {
        matches!(self, Self::Curated)
    }

    pub const fn as_key(self) -> &'static str {
        match self {
            Self::SlashArg => "slash_arg",
            Self::PhrasePrefix => "phrase_prefix",
            Self::ThreadPhrase => "thread_phrase",
            Self::Template => "template",
            Self::Entity => "entity",
            Self::FileCue => "file_cue",
            Self::Contextual => "contextual",
            Self::SimilarPhrase => "similar_phrase",
            Self::BilingualLm => "bilingual_lm",
            Self::Markov => "markov",
            Self::Morphology => "morphology",
            Self::Bilingual => "bilingual",
            Self::DomainWord => "domain_word",
            Self::BaseNgram => "base_ngram",
            Self::RecentPhrase => "recent_phrase",
            Self::Curated => "curated",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TierCalibrationEntry {
    #[serde(default)]
    pub accepts: u32,
    #[serde(default)]
    pub rejects: u32,
    #[serde(default)]
    pub last_updated_secs: u64,
}

impl TierCalibrationEntry {
    /// Media posterior Beta(2, 9) calibrada a tasa real de aceptación inline (~18%).
    pub fn posterior_accept_prob(&self) -> f32 {
        let a = self.accepts as f32 + 2.0;
        let b = self.rejects as f32 + 9.0;
        a / (a + b)
    }

    pub fn total_events(&self) -> u32 {
        self.accepts.saturating_add(self.rejects)
    }

    /// Decaimiento exponencial suave para que rechazos históricos antiguos no congelen el tier.
    pub fn decay_window_if_saturated(&mut self) {
        if self.total_events() >= 200 {
            self.accepts /= 2;
            self.rejects /= 2;
        }
    }

    /// Ajuste de puntuación en `[-55, +65]` centrado en la línea base real (~18.2%) y escalado por confianza.
    pub fn score_adjustment(&self) -> i32 {
        let total = self.total_events();
        if total == 0 {
            return 0;
        }
        let confidence = (total as f32 / 8.0).min(1.0);
        let delta = self.posterior_accept_prob() - (2.0 / 11.0);
        let raw = if delta >= 0.0 {
            delta * 200.0 * confidence
        } else {
            delta * 580.0 * confidence
        };
        raw.round().clamp(-55.0, 65.0) as i32
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PredictiveStyleProfile {
    #[serde(default)]
    pub lowercase_starts: u32,
    #[serde(default)]
    pub uppercase_starts: u32,
}

impl PredictiveStyleProfile {
    pub fn observe_prompt(&mut self, clean_prompt: &str) {
        let Some(first) = clean_prompt.trim_start().chars().next() else {
            return;
        };
        if !first.is_alphabetic() {
            return;
        }
        if first.is_lowercase() {
            self.lowercase_starts = self.lowercase_starts.saturating_add(1).min(10_000);
        } else if first.is_uppercase() {
            self.uppercase_starts = self.uppercase_starts.saturating_add(1).min(10_000);
        }
    }

    pub fn prefers_lowercase(&self) -> bool {
        self.lowercase_starts >= 4 && self.lowercase_starts >= self.uppercase_starts.saturating_mul(2)
    }

    /// Longitud máxima efectiva de cláusula según hábito de aceptación (`Ctrl+→` vs `Tab`) y descartes.
    pub fn effective_max_clause_chars(&self, telemetry: &PredictiveTelemetry) -> usize {
        let total_accepts = telemetry.accept_full.saturating_add(telemetry.accept_word);
        if telemetry.accept_word >= 4 && telemetry.accept_word.saturating_mul(2) > total_accepts {
            return 42;
        }
        if telemetry.dismiss_esc >= 4 && telemetry.dismiss_esc > total_accepts {
            return 48;
        }
        MAX_GHOST_CLAUSE_CHARS
    }

    /// Ajusta capitalización inicial en sugerencias genéricas/contextuales si el usuario escribe
    /// habitualmente en minúsculas y preserva MAYÚSCULAS si el borrador entero está en ALLCAPS.
    pub fn adapt_suffix_casing(&self, draft: &str, suffix: &str, tier: SuggestionTier) -> String {
        if !matches!(
            tier,
            SuggestionTier::SlashArg | SuggestionTier::Entity | SuggestionTier::FileCue
        ) {
            let mut alpha = 0usize;
            let mut upper = 0usize;
            for c in draft.chars() {
                if c.is_alphabetic() {
                    alpha += 1;
                    if c.is_uppercase() {
                        upper += 1;
                    }
                }
            }
            let suffix_looks_like_code =
                suffix.contains('_') || suffix.contains("::") || suffix.contains('/');
            if alpha >= 4 && upper == alpha && !suffix_looks_like_code {
                return suffix.to_uppercase();
            }
        }
        if !self.prefers_lowercase()
            || !matches!(tier, SuggestionTier::Curated | SuggestionTier::Contextual)
        {
            return suffix.to_string();
        }
        let starts_new_clause = draft.ends_with(". ") || draft.ends_with("? ") || draft.ends_with("! ");
        if !starts_new_clause {
            return suffix.to_string();
        }
        let mut chars = suffix.chars();
        let Some(first) = chars.next() else {
            return String::new();
        };
        let rest: String = chars.collect();
        let second_is_upper = rest.chars().next().is_some_and(char::is_uppercase);
        let looks_like_code = rest.contains('_') || rest.contains("::") || rest.contains('.');
        if first.is_uppercase() && !second_is_upper && !looks_like_code {
            format!("{}{rest}", first.to_lowercase())
        } else {
            suffix.to_string()
        }
    }
}

/// Gate de coste de interacción: decide si mostrar el candidato #1 o guardar silencio.
/// Silencio > sugerencia ruidosa cuando hay fatiga de sesión o un tier tiene tasa baja de aceptación.
pub fn passes_interaction_cost_gate(
    tier: SuggestionTier,
    adjusted_score: i32,
    suffix_chars: usize,
    consecutive_rejects: u8,
    tier_entry: Option<&TierCalibrationEntry>,
) -> bool {
    if suffix_chars == 0 {
        return false;
    }
    // 1 carácter en fallbacks genéricos ahorra 0 pulsaciones netas (Tab cuesta 1 tecla).
    if suffix_chars <= 1 && matches!(tier, SuggestionTier::Curated | SuggestionTier::BaseNgram) {
        return false;
    }
    let adjustment = tier_entry.map_or(0, TierCalibrationEntry::score_adjustment);
    let raw_score = adjusted_score - adjustment;
    // The LM already pays the rejection penalty in ranking. Avoid a second
    // penalty that makes even strong continuations impossible to show.
    if matches!(tier, SuggestionTier::BilingualLm) && suffix_chars >= 3 && raw_score >= 310 {
        return true;
    }
    // Dictionary word completions saving >= 2 net keystrokes should not starve under legacy penalties.
    if matches!(tier, SuggestionTier::DomainWord) && suffix_chars >= 3 && raw_score >= 255 {
        return true;
    }
    // Bajo fatiga (>=3 rechazos seguidos), silenciar fallbacks fríos de baja confianza
    // (Curated, BaseNgram 1-palabra o sufijos cortos de diccionario genérico).
    if consecutive_rejects >= 3
        && ((matches!(tier, SuggestionTier::Curated | SuggestionTier::BaseNgram)
            && raw_score <= 240)
            || (matches!(tier, SuggestionTier::DomainWord)
                && raw_score <= 255
                && suffix_chars <= 2))
    {
        return false;
    }
    let min_score = if consecutive_rejects >= 2 {
        140 + ((consecutive_rejects.min(4) as i32) - 1) * 23
    } else {
        140
    };
    if adjusted_score < min_score {
        return false;
    }
    // Solo bloquear permanentemente por baja tasa de aceptación el fallback genérico `Curated`;
    // los demás tiers se reordenan por `score_adjustment()` sin morir por escritura normal.
    if matches!(tier, SuggestionTier::Curated)
        && let Some(entry) = tier_entry
        && entry.total_events() >= 6
        && entry.posterior_accept_prob() < 0.12
        && adjusted_score < 340
    {
        return false;
    }
    true
}
