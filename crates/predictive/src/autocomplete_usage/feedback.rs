use super::*;

impl AutocompleteUsage {
    fn rejection_key(draft: &str, suffix: &str) -> String {
        let d_fold = fold_spanish(draft.trim_start());
        let tail: String = d_fold
            .chars()
            .rev()
            .take(28)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let s_fold = fold_spanish(suffix.trim());
        format!("{tail}\x1f{s_fold}")
    }

    /// Penaliza una sugerencia rechazada explícitamente con `Esc` en TODOS los tiers (frases,
    /// Markov, mid-clause, contextual y curadas) y persiste la supresión entre reinicios.
    pub fn record_dismiss(&mut self, draft: &str, dismissed_suffix: &str) {
        self.record_dismiss_with_tier(draft, dismissed_suffix, None, now_unix_secs());
    }

    pub fn record_dismiss_with_tier(
        &mut self,
        draft: &str,
        dismissed_suffix: &str,
        tier: Option<crate::predictive::SuggestionTier>,
        now_secs: u64,
    ) {
        self.record_dismiss_at(draft, dismissed_suffix, now_secs);
        if let Some(t) = tier {
            let entry = self
                .tier_calibration
                .entry(t.as_key().to_string())
                .or_default();
            entry.decay_window_if_saturated();
            // `Esc` explícito pesa 4x frente a un rechazo implícito (`+1`, ratio 0.25x).
            entry.rejects = entry.rejects.saturating_add(4).min(5_000);
            entry.last_updated_secs = now_secs;
        }
    }

    pub fn record_dismiss_at(&mut self, draft: &str, dismissed_suffix: &str, now_secs: u64) {
        let full = format!("{}{}", draft.trim_start(), dismissed_suffix);
        let key = fold_spanish(full.trim());
        if let Some(entry) = self.phrases.get_mut(&key) {
            entry.dismiss_count = entry.dismiss_count.saturating_add(1).min(12);
        }
        if let Some(pattern) = crate::predictive::extract_template_pattern(full.trim()) {
            let tkey = fold_spanish(&pattern);
            if let Some(entry) = self.templates.get_mut(&tkey) {
                entry.dismiss_count = entry.dismiss_count.saturating_add(1).min(12);
            }
        }
        if self.session_rejected.len() >= 128 {
            self.session_rejected.clear();
        }
        let rkey = Self::rejection_key(draft, dismissed_suffix);
        self.session_rejected.insert(rkey.clone(), 3);
        let entry = self
            .persisted_rejected
            .entry(rkey)
            .or_insert(UsageEntry { count: 0, last_used_secs: now_secs });
        entry.count = entry.count.saturating_add(1).min(12);
        entry.last_used_secs = now_secs;
        prune_usage_map(
            &mut self.persisted_rejected,
            MAX_PERSISTED_REJECTED_ENTRIES,
            now_secs,
        );
        self.telemetry.dismiss_esc = self.telemetry.dismiss_esc.saturating_add(1);
        self.session_consecutive_rejects = self.session_consecutive_rejects.saturating_add(2).min(12);
    }

    /// Registra aceptación explícita (`Tab` o `Ctrl+→`) para cerrar el ciclo de retroalimentación:
    /// acumula telemetría local (KSR) y limpia cualquier supresión previa de esa sugerencia.
    pub fn record_accept(&mut self, draft: &str, accepted_suffix: &str, is_word_accept: bool) {
        self.record_accept_with_tier(draft, accepted_suffix, is_word_accept, None);
    }

    pub fn record_accept_with_tier(
        &mut self,
        draft: &str,
        accepted_suffix: &str,
        is_word_accept: bool,
        tier: Option<crate::predictive::SuggestionTier>,
    ) {
        let trimmed_sfx = accepted_suffix.trim();
        if trimmed_sfx.is_empty() {
            return;
        }
        if is_word_accept {
            self.telemetry.accept_word = self.telemetry.accept_word.saturating_add(1);
        } else {
            self.telemetry.accept_full = self.telemetry.accept_full.saturating_add(1);
        }
        self.telemetry.chars_saved = self
            .telemetry
            .chars_saved
            .saturating_add(accepted_suffix.chars().count() as u64);
        self.session_consecutive_rejects = 0;

        if let Some(t) = tier {
            let entry = self
                .tier_calibration
                .entry(t.as_key().to_string())
                .or_default();
            entry.decay_window_if_saturated();
            entry.accepts = entry.accepts.saturating_add(1).min(5_000);
            entry.last_updated_secs = now_unix_secs();
        }

        let rkey = Self::rejection_key(draft, accepted_suffix);
        self.session_rejected.remove(&rkey);
        self.persisted_rejected.remove(&rkey);

        let full = format!("{}{}", draft.trim_start(), accepted_suffix);
        let key = fold_spanish(full.trim());
        if let Some(entry) = self.phrases.get_mut(&key) {
            entry.dismiss_count = entry.dismiss_count.saturating_sub(1);
        }
        if let Some(pattern) = crate::predictive::extract_template_pattern(full.trim()) {
            let tkey = fold_spanish(&pattern);
            if let Some(entry) = self.templates.get_mut(&tkey) {
                entry.dismiss_count = entry.dismiss_count.saturating_sub(1);
            }
        }
    }

    /// Registra un rechazo implícito cuando el usuario escribe divergiendo de la sugerencia mostrada.
    pub fn record_implicit_reject(&mut self, draft: &str, shown_suffix: &str) {
        self.record_implicit_reject_with_tier(draft, shown_suffix, None);
    }

    pub fn record_implicit_reject_with_tier(
        &mut self,
        draft: &str,
        shown_suffix: &str,
        tier: Option<crate::predictive::SuggestionTier>,
    ) {
        if shown_suffix.trim().is_empty() {
            return;
        }
        self.telemetry.implicit_reject = self.telemetry.implicit_reject.saturating_add(1);
        self.session_consecutive_rejects = self.session_consecutive_rejects.saturating_add(1).min(12);
        if let Some(t) = tier {
            let entry = self
                .tier_calibration
                .entry(t.as_key().to_string())
                .or_default();
            entry.decay_window_if_saturated();
            entry.rejects = entry.rejects.saturating_add(1).min(5_000);
            entry.last_updated_secs = now_unix_secs();
        }
        if self.session_rejected.len() >= 128 {
            self.session_rejected.retain(|_, v| *v >= 2);
            if self.session_rejected.len() >= 128 {
                self.session_rejected.clear();
            }
        }
        let rkey = Self::rejection_key(draft, shown_suffix);
        let count = self.session_rejected.entry(rkey).or_insert(0);
        *count = count.saturating_add(1).min(6);
    }

    /// Recupera la fatiga de sesión al cerrar palabra (`-2`) o nueva cláusula/oración (`0`).
    pub fn recover_fatigue_on_boundary(&mut self, is_clause_boundary: bool) {
        if is_clause_boundary {
            self.session_consecutive_rejects = 0;
        } else {
            self.session_consecutive_rejects =
                self.session_consecutive_rejects.saturating_sub(2);
        }
    }

    pub fn tier_calibration_entry(
        &self,
        tier: crate::predictive::SuggestionTier,
    ) -> Option<&crate::predictive::TierCalibrationEntry> {
        self.tier_calibration.get(tier.as_key())
    }

    pub fn tier_score_adjustment(&self, tier: crate::predictive::SuggestionTier) -> i32 {
        self.tier_calibration_entry(tier)
            .map_or(0, crate::predictive::TierCalibrationEntry::score_adjustment)
    }

    /// Devuelve `true` si la sugerencia `(draft, suffix)` fue descartada con `Esc` o ignorada
    /// repetidamente en esta sesión, persiste rechazada en disco, o acumula rechazos en `phrases`.
    pub fn is_suggestion_suppressed(&self, draft: &str, suffix: &str) -> bool {
        let rkey = Self::rejection_key(draft, suffix);
        if self.session_rejected.get(&rkey).copied().unwrap_or(0) >= 2 {
            return true;
        }
        if self
            .persisted_rejected
            .get(&rkey)
            .is_some_and(|e| e.count >= 1)
        {
            return true;
        }
        let full = format!("{}{}", draft.trim_start(), suffix);
        let pkey = fold_spanish(full.trim());
        self.phrases
            .get(&pkey)
            .is_some_and(|e| e.dismiss_count >= 2 && e.dismiss_count >= e.count)
    }
}
