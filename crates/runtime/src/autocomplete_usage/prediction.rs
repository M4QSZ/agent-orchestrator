use super::*;

impl AutocompleteUsage {
    /// Predictor Markov personal (trigramas -> bigramas + *frecency*):
    /// a partir de las últimas 1–2 palabras del borrador (o una palabra parcial tras otra conocida),
    /// encadena de forma voraz 1–4 palabras probables devolviendo el sufijo ghost-text exacto.
    pub fn predict_next_phrase(&self, draft: &str, now_secs: u64) -> Option<String> {
        self.predict_next_phrase_in_project(draft, "", now_secs)
    }

    /// Variante consciente del proyecto activo: prioriza transiciones Markov aprendidas en el
    /// mismo proyecto (`+24`) y atenúa las exclusivas de otros proyectos (`-14`).
    pub fn predict_next_phrase_in_project(
        &self,
        draft: &str,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<String> {
        self.predict_next_phrase_contextual_scored(draft, active_project_dir, None, now_secs)
            .map(|(_, s)| s)
    }

    /// Predictor Markov 2026 con interpolación trigrama+bigrama, boost por vocabulario del turno
    /// activo (`TurnPredictionIndex`) y score de confianza calibrado (`260..=395`).
    pub fn predict_next_phrase_contextual_scored(
        &self,
        draft: &str,
        active_project_dir: &str,
        turn_index: Option<&crate::predictive::TurnPredictionIndex>,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        if self.next_word_bigrams.is_empty() && self.next_word_trigrams.is_empty() {
            return None;
        }
        let trimmed = draft.trim_start();
        if trimmed.is_empty() {
            return None;
        }
        let ends_with_space = trimmed.ends_with(char::is_whitespace);
        let spans = extract_word_spans(trimmed);
        if spans.is_empty() {
            return None;
        }

        let mut used_folded = std::collections::HashSet::<String>::new();
        for s in spans.iter().rev().take(3) {
            used_folded.insert(s.folded.clone());
        }

        if ends_with_space {
            let mut prev1 = crate::predictive::ngram_key_spanish(spans.last()?.raw);
            let mut prev2 = if spans.len() >= 2 {
                Some(crate::predictive::ngram_key_spanish(
                    spans[spans.len() - 2].raw,
                ))
            } else {
                None
            };
            let mut chain: Vec<String> = Vec::with_capacity(6);
            let mut first_meta: Option<(bool, bool, f32)> = None;
            for step in 0..6 {
                let Some((word, from_trigram, strong, top1_p)) = self.pick_best_next_word(
                    prev2.as_deref(),
                    &prev1,
                    None,
                    active_project_dir,
                    turn_index,
                    now_secs,
                ) else {
                    break;
                };
                if step > 0 && !strong {
                    break;
                }
                if step >= 4 && top1_p < 0.55 {
                    break;
                }
                if first_meta.is_none() {
                    first_meta = Some((from_trigram, strong, top1_p));
                }
                let folded_w = fold_spanish(&word);
                if !used_folded.insert(folded_w) {
                    break;
                }
                let next_key = crate::predictive::ngram_key_spanish(&word);
                chain.push(word);
                prev2 = Some(prev1);
                prev1 = next_key;
            }
            if chain.is_empty() {
                return None;
            }
            let (from_tri, strong, top1_p) = first_meta.unwrap_or((false, false, 0.4));
            let score = markov_confidence_score(from_tri, strong, top1_p, chain.len().saturating_sub(1));
            Some((score, chain.join(" ")))
        } else {
            let partial = spans.last()?;
            // Never append a word completion after trailing punctuation (e.g. `"revisa esto."` -> `"s"`).
            if partial.end_byte != trimmed.len() {
                return None;
            }
            let partial_chars = partial.raw.chars().count();
            if partial_chars == 0 {
                return None;
            }
            if spans.len() < 2 {
                // Single partial word >= 2 chars: require repeated habit (`total_uses >= 2`) so
                // one-off typos (`teroria`, `otpmizado`) never pollute single-word completions.
                if partial_chars < 2 {
                    return None;
                }
                let mut best_key: Option<(i32, &str)> = None;
                for (key, entries) in &self.next_word_bigrams {
                    if key.chars().count() <= partial_chars || !key.starts_with(&partial.folded) {
                        continue;
                    }
                    let total_uses: u32 = entries.iter().map(|e| e.count).sum();
                    if total_uses < 2 {
                        continue;
                    }
                    let top_sc = entries
                        .iter()
                        .map(|e| {
                            frecency_score(e.count, e.last_used_secs, now_secs)
                                + ngram_project_bonus(&e.project_dir, active_project_dir)
                        })
                        .max()
                        .unwrap_or(0);
                    if best_key.as_ref().is_none_or(|(b, _)| top_sc > *b) {
                        best_key = Some((top_sc, key.as_str()));
                    }
                }
                let (_, matched_key) = best_key?;
                let display_word = self
                    .bigram_display
                    .get(matched_key)
                    .map(String::as_str)
                    .unwrap_or(matched_key);
                let word_suffix: String = display_word.chars().skip(partial_chars).collect();
                if word_suffix.is_empty() {
                    return None;
                }
                used_folded.insert(matched_key.to_string());
                let mut cur_prev2: Option<String> = None;
                let mut cur_prev1 = matched_key.to_string();
                let mut rest: Vec<String> = Vec::with_capacity(5);
                for step in 0..5 {
                    let Some((word, _from_trigram, strong, top1_p)) = self.pick_best_next_word(
                        cur_prev2.as_deref(),
                        &cur_prev1,
                        None,
                        active_project_dir,
                        turn_index,
                        now_secs,
                    ) else {
                        break;
                    };
                    if step > 0 && !strong {
                        break;
                    }
                    if step >= 3 && top1_p < 0.55 {
                        break;
                    }
                    let folded_w = fold_spanish(&word);
                    if !used_folded.insert(folded_w) {
                        break;
                    }
                    let next_key = crate::predictive::ngram_key_spanish(&word);
                    rest.push(word);
                    cur_prev2 = Some(cur_prev1);
                    cur_prev1 = next_key;
                }
                let score = markov_confidence_score(false, !rest.is_empty(), 0.55, rest.len());
                return if rest.is_empty() {
                    Some((score, word_suffix))
                } else {
                    Some((score, format!("{word_suffix} {}", rest.join(" "))))
                };
            }
            let prev1 = crate::predictive::ngram_key_spanish(spans[spans.len() - 2].raw);
            let prev2 = if spans.len() >= 3 {
                Some(crate::predictive::ngram_key_spanish(
                    spans[spans.len() - 3].raw,
                ))
            } else {
                None
            };
            let (first_word, first_tri, first_strong, first_top1_p) = self.pick_best_next_word(
                prev2.as_deref(),
                &prev1,
                Some((&partial.folded, partial_chars)),
                active_project_dir,
                turn_index,
                now_secs,
            )?;
            let word_suffix: String = first_word.chars().skip(partial_chars).collect();
            if word_suffix.is_empty() {
                return None;
            }
            let first_folded = fold_spanish(&first_word);
            used_folded.insert(first_folded);

            let mut cur_prev2 = Some(prev1);
            let mut cur_prev1 = crate::predictive::ngram_key_spanish(&first_word);
            let mut rest: Vec<String> = Vec::with_capacity(5);
            for step in 0..5 {
                let Some((word, _from_trigram, strong, top1_p)) = self.pick_best_next_word(
                    cur_prev2.as_deref(),
                    &cur_prev1,
                    None,
                    active_project_dir,
                    turn_index,
                    now_secs,
                ) else {
                    break;
                };
                if !strong || (step >= 3 && top1_p < 0.55) {
                    break;
                }
                let folded_w = fold_spanish(&word);
                if !used_folded.insert(folded_w) {
                    break;
                }
                let next_key = crate::predictive::ngram_key_spanish(&word);
                rest.push(word);
                cur_prev2 = Some(cur_prev1);
                cur_prev1 = next_key;
            }
            let score = markov_confidence_score(first_tri, first_strong, first_top1_p, rest.len());
            if rest.is_empty() {
                Some((score, word_suffix))
            } else {
                Some((score, format!("{word_suffix} {}", rest.join(" "))))
            }
        }
    }

    fn pick_best_next_word(
        &self,
        prev2: Option<&str>,
        prev1: &str,
        partial_prefix: Option<(&str, usize)>,
        active_project_dir: &str,
        turn_index: Option<&crate::predictive::TurnPredictionIndex>,
        now_secs: u64,
    ) -> Option<(String, bool, bool, f32)> {
        let bi_entries_opt = self.next_word_bigrams.get(prev1).or_else(|| {
            let folded = fold_spanish(prev1);
            (folded != prev1)
                .then(|| self.next_word_bigrams.get(&folded))
                .flatten()
        });
        // 1. Trigram lookup first (interpolado con bigrama + contexto del turno activo).
        if let Some(p2) = prev2 {
            let tri_key = format!("{p2} {prev1}");
            let entries_opt = self.next_word_trigrams.get(&tri_key).or_else(|| {
                let folded = format!("{} {}", fold_spanish(p2), fold_spanish(prev1));
                (folded != tri_key)
                    .then(|| self.next_word_trigrams.get(&folded))
                    .flatten()
            });
            if let Some(entries) = entries_opt
                && let Some(best) = best_entry_matching(
                    entries,
                    bi_entries_opt.map(Vec::as_slice),
                    Some(p2),
                    prev1,
                    partial_prefix,
                    active_project_dir,
                    turn_index,
                    now_secs,
                )
                && (best.count >= 2 || partial_prefix.is_some())
            {
                let (entropy, top1_p) = distribution_entropy_and_top1_prob(entries, best.count);
                let strong = best.count >= 2
                    && entropy <= MAX_ENTROPY_CHAIN_BITS
                    && top1_p >= MIN_TOP1_PROB_CHAIN;
                return Some((best.word.clone(), true, strong, top1_p));
            }
        }
        // 2. Backoff to bigram lookup (require >= 2 occurrences so one-off typos/rants never chain).
        if let Some(entries) = bi_entries_opt
            && let Some(best) = best_entry_matching(
                entries,
                None,
                prev2,
                prev1,
                partial_prefix,
                active_project_dir,
                turn_index,
                now_secs,
            )
            && best.count >= 2
        {
            let (entropy, top1_p) = distribution_entropy_and_top1_prob(entries, best.count);
            let strong = best.count >= 2
                && entropy <= MAX_ENTROPY_CHAIN_BITS
                && top1_p >= MIN_TOP1_PROB_CHAIN;
            return Some((best.word.clone(), false, strong, top1_p));
        }
        // 3. Backoff O(k) por lema verbal (`corre los tests` -> `está corriendo ` sugiere `los tests`).
        if let Some(lemma) = crate::predictive::morphology::lemmatize_verb(prev1) {
            let p1_folded = fold_spanish(prev1);
            let mut best_lemma: Option<(i32, String, bool)> = None;
            for form in crate::predictive::morphology::verb_forms_for_lemma(lemma) {
                let form_key = crate::predictive::ngram_key_spanish(form);
                if form_key == prev1 || fold_spanish(&form_key) == p1_folded {
                    continue;
                }
                // No degradar `dé` (dar subj) a `de` (preposición).
                let entries_opt = if form_key == "dé" {
                    self.next_word_bigrams.get(&form_key)
                } else {
                    self.next_word_bigrams.get(&form_key).or_else(|| {
                        let fk = fold_spanish(&form_key);
                        (fk != form_key)
                            .then(|| self.next_word_bigrams.get(&fk))
                            .flatten()
                    })
                };
                let Some(entries) = entries_opt else {
                    continue;
                };
                for e in entries {
                    if e.count < 2 {
                        continue;
                    }
                    if let Some((prefix, prefix_chars)) = partial_prefix {
                        let w_fold = fold_spanish(&e.word);
                        if !w_fold.starts_with(prefix) || e.word.chars().count() <= prefix_chars {
                            continue;
                        }
                    }
                    let gram = crate::predictive::spanish_grammar::bilingual_grammar_score(
                        prev2,
                        prev1,
                        &e.word,
                    );
                    if gram <= -80 {
                        continue;
                    }
                    // Penalización suave (-15) respecto a coincidencia literal.
                    let sc = frecency_score(e.count, e.last_used_secs, now_secs)
                        + ngram_project_bonus(&e.project_dir, active_project_dir)
                        + gram
                        - 15;
                    let (entropy, top1_p) = distribution_entropy_and_top1_prob(entries, e.count);
                    let strong = e.count >= 2
                        && entropy <= MAX_ENTROPY_CHAIN_BITS
                        && top1_p >= MIN_TOP1_PROB_CHAIN;
                    if best_lemma.as_ref().is_none_or(|(b, _, _)| sc > *b) {
                        best_lemma = Some((sc, e.word.clone(), strong));
                    }
                }
            }
            if let Some((_, word, strong)) = best_lemma {
                return Some((word, false, strong, 0.45));
            }
        }
        None
    }
}

fn markov_confidence_score(from_trigram: bool, strong: bool, top1_p: f32, extra_words: usize) -> i32 {
    let tri_bonus = if from_trigram { 35 } else { 0 };
    let strong_bonus = if strong { 25 } else { 0 };
    let prob_bonus = (top1_p.clamp(0.0, 1.0) * 30.0).round() as i32;
    let chain_bonus = (extra_words.min(3) as i32) * 14;
    260 + tri_bonus + strong_bonus + prob_bonus + chain_bonus
}

fn context_word_bonus(word: &str, turn_index: Option<&crate::predictive::TurnPredictionIndex>) -> i32 {
    let Some(tidx) = turn_index else {
        return 0;
    };
    let folded = fold_spanish(word);
    if folded.len() < 3 {
        return 0;
    }
    if tidx.domain_words.iter().any(|(w, _, _)| w == &folded) {
        return 24;
    }
    if tidx
        .backtick_symbols
        .iter()
        .any(|s| fold_spanish(s) == folded)
    {
        return 28;
    }
    if tidx.recent_files.iter().any(|p| {
        let base = p.rsplit('/').next().unwrap_or(p);
        let stem = base.split('.').next().unwrap_or(base);
        fold_spanish(stem) == folded
    }) {
        return 26;
    }
    0
}

fn distribution_entropy_and_top1_prob(entries: &[NextWordEntry], best_count: u32) -> (f32, f32) {
    let total: u32 = entries.iter().map(|e| e.count).sum();
    if total == 0 {
        return (f32::MAX, 0.0);
    }
    let total_f = total as f32;
    let mut entropy = 0.0f32;
    for e in entries {
        if e.count > 0 {
            let p = (e.count as f32) / total_f;
            entropy -= p * p.log2();
        }
    }
    let top1_p = (best_count as f32) / total_f;
    (entropy, top1_p)
}

fn ngram_project_bonus(entry_project: &str, active_project_dir: &str) -> i32 {
    if active_project_dir.is_empty() || entry_project.is_empty() {
        return 0;
    }
    if entry_project == active_project_dir {
        24
    } else {
        -14
    }
}

fn best_entry_matching<'a>(
    entries: &'a [NextWordEntry],
    bigram_interp: Option<&[NextWordEntry]>,
    prev2: Option<&str>,
    prev1: &str,
    partial_prefix: Option<(&str, usize)>,
    active_project_dir: &str,
    turn_index: Option<&crate::predictive::TurnPredictionIndex>,
    now_secs: u64,
) -> Option<&'a NextWordEntry> {
    let mut best: Option<(i32, &NextWordEntry)> = None;
    for e in entries {
        if crate::predictive::is_likely_typo(&e.word, e.count) {
            continue;
        }
        if let Some((folded_pref, pref_chars)) = partial_prefix {
            if e.word.chars().count() <= pref_chars {
                continue;
            }
            if !fold_spanish(&e.word).starts_with(folded_pref) {
                continue;
            }
        }
        let gram = crate::predictive::spanish_grammar::bilingual_grammar_score(prev2, prev1, &e.word);
        if gram <= -90 {
            continue;
        }
        let interp_bonus = bigram_interp.map_or(0, |bi| {
            let e_fold = fold_spanish(&e.word);
            bi.iter()
                .find(|b| fold_spanish(&b.word) == e_fold)
                .map_or(0, |b| (b.count.min(5) as i32 * 18) / 5)
        });
        let sc = frecency_score(e.count, e.last_used_secs, now_secs)
            + gram
            + ngram_project_bonus(&e.project_dir, active_project_dir)
            + interp_bonus
            + context_word_bonus(&e.word, turn_index);
        if best.as_ref().is_none_or(|(b, _)| sc > *b) {
            best = Some((sc, e));
        }
    }
    best.map(|(_, e)| e)
}
