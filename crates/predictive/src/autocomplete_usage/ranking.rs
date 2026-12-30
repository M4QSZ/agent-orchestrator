use super::*;

impl AutocompleteUsage {
    pub fn slash_bonus(&self, name: &str, now_secs: u64) -> i32 {
        let key = name.trim().trim_start_matches('/').to_ascii_lowercase();
        self.slash
            .get(&key)
            .map_or(0, |e| frecency_score(e.count, e.last_used_secs, now_secs))
    }

    /// Devuelve el mejor comando `/slash <args>` previamente usado que coincida por prefijo.
    pub fn best_slash_phrase_match(&self, trimmed: &str, now_secs: u64) -> Option<String> {
        if !trimmed.starts_with('/') || !trimmed.contains(char::is_whitespace) {
            return None;
        }
        let query_chars = trimmed.chars().count();
        let folded_query = fold_spanish(trimmed);
        let mut best: Option<(i32, String)> = None;
        for (folded_key, entry) in &self.slash_phrases {
            if entry.count == 1 && now_secs.saturating_sub(entry.last_used_secs) > 14 * 86_400 {
                continue;
            }
            if entry.text.chars().count() <= query_chars + 1 || !folded_key.starts_with(&folded_query)
            {
                continue;
            }
            let suffix: String = entry.text.chars().skip(query_chars).collect();
            if suffix.is_empty() {
                continue;
            }
            let dismiss_penalty = (entry.dismiss_count as i32).saturating_mul(55);
            let score = frecency_score(entry.count, entry.last_used_secs, now_secs)
                + if entry.count >= 2 { 40 } else { 0 }
                - dismiss_penalty;
            if score > 0 && best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, suffix));
            }
        }
        best.map(|(_, s)| s)
    }

    pub fn file_bonus(&self, rel_path: &str, now_secs: u64) -> i32 {
        let key = rel_path.replace('\\', "/").to_ascii_lowercase();
        self.files
            .get(&key)
            .map_or(0, |e| frecency_score(e.count, e.last_used_secs, now_secs))
    }

    /// Tier 1: Devuelve el mejor sufijo ghost-text por prefijo exacto/sin tildes desde frases
    /// persistidas ordenadas por *frecency*, aislando proyectos y filtrando frases rechazadas.
    pub fn best_phrase_match(
        &self,
        folded_query: &str,
        query_chars: usize,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        self.best_phrase_match_min_count(folded_query, query_chars, active_project_dir, now_secs, 1)
    }

    /// Variante con umbral mínimo de repeticiones (`min_count = 2` para priorizar hábitos reales
    /// sobre respuestas contextuales, o `min_count = 1` solo para frases recientes del mismo proyecto).
    pub fn best_phrase_match_min_count(
        &self,
        folded_query: &str,
        query_chars: usize,
        active_project_dir: &str,
        now_secs: u64,
        min_count: u32,
    ) -> Option<(i32, String)> {
        let mut best: Option<(i32, String)> = None;
        for (folded_key, entry) in &self.phrases {
            if entry.count < min_count {
                continue;
            }
            if !phrase_allowed_for_project(
                folded_key,
                &entry.project_dir,
                entry.count,
                active_project_dir,
            ) {
                continue;
            }
            if entry.count == 1 && now_secs.saturating_sub(entry.last_used_secs) > 7 * 86_400 {
                continue;
            }
            let line_chars = entry.text.chars().count();
            if line_chars <= query_chars + 2 {
                continue;
            }
            if !folded_key.starts_with(folded_query) {
                continue;
            }
            let suffix: String = entry.text.chars().skip(query_chars).collect();
            if suffix.is_empty()
                || similarity::suffix_has_noise_or_typo(&suffix, entry.count)
            {
                continue;
            }
            let same_proj_bonus = if !active_project_dir.is_empty()
                && entry.project_dir == active_project_dir
            {
                28
            } else {
                0
            };
            let repeat_bonus = if entry.count >= 2 { 40 } else { 0 };
            let dismiss_penalty = (entry.dismiss_count as i32).saturating_mul(55);
            let score = frecency_score(entry.count, entry.last_used_secs, now_secs)
                + same_proj_bonus
                + repeat_bonus
                - dismiss_penalty;
            if score <= 0 {
                continue;
            }
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, suffix));
            }
        }
        best
    }

    /// Busca coincidencia de prefijo sobre la cláusula final tras `,`, `;`, `.`, `?`, `!` para
    /// completar frases repetidas incluso a mitad de una oración más larga.
    pub fn best_trailing_clause_match(
        &self,
        current_line: &str,
        active_project_dir: &str,
        now_secs: u64,
        min_count: u32,
    ) -> Option<(i32, String)> {
        let clause = continuation::trailing_clause_preserving_dots(current_line).trim_start();
        if clause.len() == current_line.trim_start().len() {
            return None;
        }
        let clause_chars = clause.chars().count();
        if clause_chars < 3 {
            return None;
        }
        let folded_clause = fold_spanish(clause);
        self.best_phrase_match_min_count(
            &folded_clause,
            clause_chars,
            active_project_dir,
            now_secs,
            min_count,
        )
    }

    /// Tier 2: Coincidencia por similitud (palabras omitidas, typos de distancia 1 en palabras >=4,
    /// prefijos por palabra y continuación por ancla de últimas 2–3 palabras en mitad de una frase).
    /// Solo usa frases repetidas (`count >= 2`) o del mismo proyecto recientes (< 24h) no descartadas.
    pub fn suggest_similar_phrase(
        &self,
        draft: &str,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        if self.phrases.is_empty() {
            return None;
        }
        let phrases: Vec<(&str, i32)> = self
            .phrases
            .iter()
            .filter_map(|(folded_key, entry)| {
                if !phrase_allowed_for_project(
                    folded_key,
                    &entry.project_dir,
                    entry.count,
                    active_project_dir,
                ) {
                    return None;
                }
                let same_project = active_project_dir.is_empty()
                    || (!entry.project_dir.is_empty() && entry.project_dir == active_project_dir);
                let is_recent_same_proj = entry.count == 1
                    && same_project
                    && entry.dismiss_count == 0
                    && now_secs.saturating_sub(entry.last_used_secs) <= 86_400;
                if entry.count < 2 && !is_recent_same_proj {
                    return None;
                }
                if similarity::suffix_has_noise_or_typo(&entry.text, entry.count) {
                    return None;
                }
                let same_proj_bonus = if !active_project_dir.is_empty()
                    && entry.project_dir == active_project_dir
                {
                    28
                } else {
                    0
                };
                let dismiss_penalty = (entry.dismiss_count as i32).saturating_mul(55);
                let base = frecency_score(entry.count, entry.last_used_secs, now_secs)
                    + same_proj_bonus
                    - dismiss_penalty;
                (base > 0).then_some((entry.text.as_str(), base))
            })
            .collect();
        if phrases.is_empty() {
            return None;
        }
        suggest_similar_in_phrase_refs(draft, &phrases)
    }

    /// Combina Tier 1 (prefijo exacto/sin tildes) y Tier 2 (similitud / ancla en mitad de frase).
    pub fn suggest_phrase(
        &self,
        draft: &str,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        let trimmed = draft.trim_start();
        let query_chars = trimmed.chars().count();
        if query_chars >= 3 {
            let folded = fold_spanish(trimmed);
            if let Some(hit) =
                self.best_phrase_match(&folded, query_chars, active_project_dir, now_secs)
            {
                return Some(hit);
            }
        }
        self.suggest_similar_phrase(trimmed, active_project_dir, now_secs)
    }
}
