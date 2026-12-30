use super::*;

impl AutocompleteUsage {
    pub fn record_slash(&mut self, name: &str) {
        self.record_slash_at(name, now_unix_secs());
    }

    pub fn record_slash_at(&mut self, name: &str, now_secs: u64) {
        let key = name.trim().trim_start_matches('/').to_ascii_lowercase();
        if key.is_empty() || key.len() > 80 {
            return;
        }
        let entry = self.slash.entry(key).or_insert(UsageEntry {
            count: 0,
            last_used_secs: now_secs,
        });
        entry.count = entry.count.saturating_add(1);
        entry.last_used_secs = now_secs;
        prune_usage_map(&mut self.slash, MAX_SLASH_ENTRIES, now_secs);
    }

    /// Registra un comando `/slash <args>` completo (sin secretos/PII) para predecir argumentos frecuentes.
    pub fn record_slash_phrase(&mut self, raw_line: &str) {
        self.record_slash_phrase_at(raw_line, now_unix_secs());
    }

    pub fn record_slash_phrase_at(&mut self, raw_line: &str, now_secs: u64) {
        let line = raw_line
            .lines()
            .next()
            .unwrap_or("")
            .trim();
        if !line.starts_with('/')
            || !line.contains(char::is_whitespace)
            || line.chars().count() < 5
            || line.chars().count() > 140
            || is_synthetic_internal_prompt(line)
            || contains_secret_or_pii(line)
        {
            return;
        }
        let key = fold_spanish(line);
        let entry = self.slash_phrases.entry(key).or_insert(PhraseEntry {
            text: line.to_string(),
            count: 0,
            last_used_secs: now_secs,
            project_dir: String::new(),
            dismiss_count: 0,
        });
        entry.text = line.to_string();
        entry.count = entry.count.saturating_add(1);
        entry.last_used_secs = now_secs;
        entry.dismiss_count = entry.dismiss_count.saturating_sub(1);
        prune_phrase_map(&mut self.slash_phrases, MAX_SLASH_PHRASE_ENTRIES, now_secs);
    }

    pub fn record_file(&mut self, rel_path: &str) {
        self.record_file_at(rel_path, now_unix_secs());
    }

    pub fn record_file_at(&mut self, rel_path: &str, now_secs: u64) {
        let key = rel_path
            .trim()
            .trim_start_matches('@')
            .replace('\\', "/")
            .to_ascii_lowercase();
        if key.is_empty() || key.len() > 260 {
            return;
        }
        let entry = self.files.entry(key).or_insert(UsageEntry {
            count: 0,
            last_used_secs: now_secs,
        });
        entry.count = entry.count.saturating_add(1);
        entry.last_used_secs = now_secs;
        prune_usage_map(&mut self.files, MAX_FILE_ENTRIES, now_secs);
    }

    pub fn record_phrase(&mut self, raw_prompt: &str, project_dir: &str) {
        self.record_phrase_at_with_known(raw_prompt, project_dir, now_unix_secs(), &[], &[], &[], &[]);
    }

    pub fn record_phrase_with_known(
        &mut self,
        raw_prompt: &str,
        project_dir: &str,
        known_repos: &[String],
        known_skills: &[String],
        known_bridges: &[String],
        known_branches: &[String],
    ) {
        self.record_phrase_at_with_known(
            raw_prompt,
            project_dir,
            now_unix_secs(),
            known_repos,
            known_skills,
            known_bridges,
            known_branches,
        );
    }

    pub fn record_phrase_at(&mut self, raw_prompt: &str, project_dir: &str, now_secs: u64) {
        self.record_phrase_at_with_known(raw_prompt, project_dir, now_secs, &[], &[], &[], &[]);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_phrase_at_with_known(
        &mut self,
        raw_prompt: &str,
        project_dir: &str,
        now_secs: u64,
        known_repos: &[String],
        known_skills: &[String],
        known_bridges: &[String],
        known_branches: &[String],
    ) {
        // Fatigue belongs to the submitted draft. Keep per-suggestion dismissals.
        self.session_consecutive_rejects = 0;
        if is_synthetic_internal_prompt(raw_prompt) || contains_secret_or_pii(raw_prompt) {
            return;
        }
        if let Some(clean) = extract_clean_phrase(raw_prompt) {
            self.style_profile.observe_prompt(&clean);
            let key = fold_spanish(&clean);
            let is_long_prompt = clean.chars().count() > MAX_SHORT_ONE_OFF_PHRASE_CHARS;
            if is_long_prompt && !self.phrases.contains_key(&key) {
                // Admisión 2-etapas (W-TinyLFU): frases largas (>88 chars) esperan en `phrase_staging`
                // hasta repetirse (`count >= 2`) antes de ocupar un slot en `phrases`.
                let promoted = if let Some(mut staged) = self.phrase_staging.remove(&key) {
                    staged.text = clean.clone();
                    staged.count = staged.count.saturating_add(1);
                    staged.last_used_secs = now_secs;
                    if !project_dir.is_empty() {
                        staged.project_dir = project_dir.to_string();
                    }
                    Some(staged)
                } else {
                    self.phrase_staging.insert(
                        key.clone(),
                        PhraseEntry {
                            text: clean.clone(),
                            count: 1,
                            last_used_secs: now_secs,
                            project_dir: project_dir.to_string(),
                            dismiss_count: 0,
                        },
                    );
                    prune_phrase_map(&mut self.phrase_staging, MAX_PHRASE_STAGING_ENTRIES, now_secs);
                    None
                };
                if let Some(promoted_entry) = promoted {
                    self.phrases.insert(key, promoted_entry);
                    prune_phrase_map(&mut self.phrases, MAX_PHRASE_ENTRIES, now_secs);
                }
                // Extraer sub-cláusulas cortas reutilizables del prompt largo hacia `phrase_staging`
                // (o promoverlas a `phrases` si ya aparecieron antes).
                for clause in crate::predictive::extract_reusable_clauses(&clean) {
                    let ckey = fold_spanish(&clause);
                    if let Some(existing) = self.phrases.get_mut(&ckey) {
                        existing.count = existing.count.saturating_add(1);
                        existing.last_used_secs = now_secs;
                    } else if let Some(mut staged) = self.phrase_staging.remove(&ckey) {
                        staged.count = staged.count.saturating_add(1);
                        staged.last_used_secs = now_secs;
                        self.phrases.insert(ckey, staged);
                        prune_phrase_map(&mut self.phrases, MAX_PHRASE_ENTRIES, now_secs);
                    } else {
                        self.phrase_staging.insert(
                            ckey,
                            PhraseEntry {
                                text: clause,
                                count: 1,
                                last_used_secs: now_secs,
                                project_dir: project_dir.to_string(),
                                dismiss_count: 0,
                            },
                        );
                        prune_phrase_map(
                            &mut self.phrase_staging,
                            MAX_PHRASE_STAGING_ENTRIES,
                            now_secs,
                        );
                    }
                }
            } else {
                let entry = self.phrases.entry(key).or_insert(PhraseEntry {
                    text: clean.clone(),
                    count: 0,
                    last_used_secs: now_secs,
                    project_dir: project_dir.to_string(),
                    dismiss_count: 0,
                });
                entry.text = clean.clone();
                entry.count = entry.count.saturating_add(1);
                entry.last_used_secs = now_secs;
                entry.dismiss_count = entry.dismiss_count.saturating_sub(1);
                if !project_dir.is_empty() {
                    entry.project_dir = project_dir.to_string();
                }
                prune_phrase_map(&mut self.phrases, MAX_PHRASE_ENTRIES, now_secs);
                // También extraer sub-cláusulas reutilizables de prompts medianos (>=32 chars)
                // para detectar frases repetidas en mitad de oración.
                if clean.chars().count() >= 32 {
                    for clause in crate::predictive::extract_reusable_clauses(&clean) {
                        let ckey = fold_spanish(&clause);
                        if ckey == fold_spanish(&clean) {
                            continue;
                        }
                        if let Some(existing) = self.phrases.get_mut(&ckey) {
                            existing.count = existing.count.saturating_add(1);
                            existing.last_used_secs = now_secs;
                        } else if let Some(mut staged) = self.phrase_staging.remove(&ckey) {
                            staged.count = staged.count.saturating_add(1);
                            staged.last_used_secs = now_secs;
                            self.phrases.insert(ckey, staged);
                            prune_phrase_map(&mut self.phrases, MAX_PHRASE_ENTRIES, now_secs);
                        } else {
                            self.phrase_staging.insert(
                                ckey,
                                PhraseEntry {
                                    text: clause,
                                    count: 1,
                                    last_used_secs: now_secs,
                                    project_dir: project_dir.to_string(),
                                    dismiss_count: 0,
                                },
                            );
                            prune_phrase_map(
                                &mut self.phrase_staging,
                                MAX_PHRASE_STAGING_ENTRIES,
                                now_secs,
                            );
                        }
                    }
                }
            }
            if let Some(pattern) = crate::predictive::extract_template_pattern_with_known(
                &clean,
                known_repos,
                known_skills,
                known_bridges,
                known_branches,
            ) {
                let tkey = fold_spanish(&pattern);
                let tent = self.templates.entry(tkey).or_insert(PhraseEntry {
                    text: pattern.clone(),
                    count: 0,
                    last_used_secs: now_secs,
                    project_dir: project_dir.to_string(),
                    dismiss_count: 0,
                });
                tent.text = pattern;
                tent.count = tent.count.saturating_add(1);
                tent.last_used_secs = now_secs;
                tent.dismiss_count = tent.dismiss_count.saturating_sub(1);
                if !project_dir.is_empty() {
                    tent.project_dir = project_dir.to_string();
                }
                prune_phrase_map(
                    &mut self.templates,
                    crate::predictive::MAX_TEMPLATE_ENTRIES,
                    now_secs,
                );
            }
        }
        // Learn n-grams even from multi-line or >160-char prompts (capped at 600 chars, split on sentences).
        let body = raw_prompt.split("\n\n[Adjuntos:").next().unwrap_or(raw_prompt);
        let sample: String = body.chars().take(600).collect();
        if !sample.trim_start().starts_with('/') {
            self.learn_ngrams(&sample, project_dir, now_secs);
            if let Ok(mut guard) = self.lm.write() {
                guard.observe_user_prompt_in_project(body, project_dir, true, now_secs);
            }
        }
    }
}

impl AutocompleteUsage {
    /// Aprende transiciones de palabras (bigramas y trigramas) respetando límites de oración
    /// y manteniendo límites estrictos de memoria (`MAX_BIGRAM_KEYS` / `MAX_TRIGRAM_KEYS` × `MAX_NEXT_WORDS_PER_KEY`).
    fn learn_ngrams(&mut self, clean_text: &str, project_dir: &str, now_secs: u64) {
        for segment in split_sentences_preserving_dots(clean_text) {
            let seg = segment.trim();
            if seg.is_empty() || seg.starts_with('/') || is_synthetic_internal_prompt(seg) {
                continue;
            }
            let words: Vec<WordSpan<'_>> = extract_word_spans(seg)
                .into_iter()
                .filter(|w| is_valid_ngram_word(w.raw) && !crate::predictive::is_likely_typo(w.raw, 1))
                .collect();
            if words.len() < 2 {
                continue;
            }
            let keys: Vec<String> = words
                .iter()
                .map(|w| crate::predictive::ngram_key_spanish(w.raw))
                .collect();
            for (w, key) in words.iter().zip(keys.iter()) {
                let is_all_upper = w.raw.chars().any(char::is_alphabetic)
                    && w.raw.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
                let safe_display = if is_all_upper && !is_known_short_acronym(&w.folded) {
                    key.clone()
                } else {
                    w.raw.to_string()
                };
                if safe_display != *key {
                    let entry = self
                        .bigram_display
                        .entry(key.clone())
                        .or_insert_with(|| safe_display.clone());
                    if !is_all_upper {
                        *entry = w.raw.to_string();
                    }
                }
            }
            for i in 0..words.len().saturating_sub(1) {
                if crate::predictive::spanish_grammar_score(None, words[i].raw, words[i + 1].raw)
                    <= -90
                {
                    continue;
                }
                upsert_next_word(
                    &mut self.next_word_bigrams,
                    keys[i].clone(),
                    words[i + 1].raw,
                    project_dir,
                    now_secs,
                );
            }
            for i in 0..words.len().saturating_sub(2) {
                if crate::predictive::spanish_grammar_score(
                    Some(words[i].raw),
                    words[i + 1].raw,
                    words[i + 2].raw,
                ) <= -90
                {
                    continue;
                }
                let key = format!("{} {}", keys[i], keys[i + 1]);
                upsert_next_word(
                    &mut self.next_word_trigrams,
                    key,
                    words[i + 2].raw,
                    project_dir,
                    now_secs,
                );
            }
        }
        prune_ngram_map(&mut self.next_word_bigrams, MAX_BIGRAM_KEYS, now_secs);
        prune_ngram_map(&mut self.next_word_trigrams, MAX_TRIGRAM_KEYS, now_secs);
        if self.bigram_display.len() > MAX_BIGRAM_KEYS * 2 {
            self.bigram_display
                .retain(|k, _| self.next_word_bigrams.contains_key(k));
        }
    }
}

fn upsert_next_word(
    map: &mut HashMap<String, Vec<NextWordEntry>>,
    key: String,
    next_word: &str,
    project_dir: &str,
    now_secs: u64,
) {
    let next_folded = fold_spanish(next_word);
    let list = map.entry(key).or_default();
    if let Some(existing) = list.iter_mut().find(|e| fold_spanish(&e.word) == next_folded) {
        existing.count = existing.count.saturating_add(1);
        existing.last_used_secs = now_secs;
        if !next_word.chars().all(|c| !c.is_lowercase() && c.is_alphabetic()) {
            existing.word = next_word.to_string();
        }
        if existing.project_dir.is_empty() {
            existing.project_dir = project_dir.to_string();
        } else if !project_dir.is_empty() && existing.project_dir != project_dir {
            // Seen across multiple projects -> treat as cross-project neutral.
            existing.project_dir.clear();
        }
    } else {
        list.push(NextWordEntry {
            word: next_word.to_string(),
            count: 1,
            last_used_secs: now_secs,
            project_dir: project_dir.to_string(),
        });
    }
    if list.len() > MAX_NEXT_WORDS_PER_KEY {
        list.sort_by(|a, b| {
            frecency_score(b.count, b.last_used_secs, now_secs)
                .cmp(&frecency_score(a.count, a.last_used_secs, now_secs))
        });
        list.truncate(MAX_NEXT_WORDS_PER_KEY);
    }
}

fn prune_ngram_map(
    map: &mut HashMap<String, Vec<NextWordEntry>>,
    max_keys: usize,
    now_secs: u64,
) {
    if map.len() <= max_keys {
        return;
    }
    // Separar claves confirmadas (`max_count >= 2`) de claves en probación (`count == 1`):
    // las confirmadas tienen prioridad absoluta (+500) y las `count == 1` no pueden ocupar >30%
    // cuando el mapa alcanza el límite, evitando el ~70% de dead keys.
    let mut confirmed: Vec<(String, i32)> = Vec::new();
    let mut probation: Vec<(String, i32)> = Vec::new();
    for (k, list) in map.iter() {
        let max_count = list.iter().map(|e| e.count).max().unwrap_or(0);
        let best_sc = list
            .iter()
            .map(|e| frecency_score(e.count, e.last_used_secs, now_secs))
            .max()
            .unwrap_or(0);
        if max_count >= 2 {
            confirmed.push((k.clone(), best_sc + 500));
        } else {
            probation.push((k.clone(), best_sc));
        }
    }
    confirmed.sort_by(|a, b| b.1.cmp(&a.1));
    probation.sort_by(|a, b| b.1.cmp(&a.1));

    let max_probation = (max_keys * 3) / 10;
    let mut keep: std::collections::HashSet<String> = confirmed
        .into_iter()
        .take(max_keys)
        .map(|(k, _)| k)
        .collect();
    let remaining = max_keys.saturating_sub(keep.len()).min(max_probation.max(max_keys.saturating_sub(keep.len()) / 2));
    for (k, _) in probation.into_iter().take(remaining) {
        keep.insert(k);
    }
    map.retain(|k, _| keep.contains(k));
}

pub(super) fn prune_usage_map(map: &mut HashMap<String, UsageEntry>, max_entries: usize, now_secs: u64) {
    if map.len() <= max_entries {
        return;
    }
    let mut ranked: Vec<(String, i32)> = map
        .iter()
        .map(|(k, v)| (k.clone(), frecency_score(v.count, v.last_used_secs, now_secs)))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let keep: std::collections::HashSet<String> = ranked
        .into_iter()
        .take(max_entries)
        .map(|(k, _)| k)
        .collect();
    map.retain(|k, _| keep.contains(k));
}

pub(super) fn prune_phrase_map(map: &mut HashMap<String, PhraseEntry>, max_entries: usize, now_secs: u64) {
    if map.len() <= max_entries {
        return;
    }
    let mut ranked: Vec<(String, i32)> = map
        .iter()
        .map(|(k, v)| {
            let dismiss_penalty = (v.dismiss_count.min(12) as i32) * 140;
            // Proteger hábitos repetidos (`count >= 2`) frente a frases de un solo uso (`count == 1`).
            let repeat_shield = if v.count >= 2 { 220 } else { 0 };
            // Penalizar frases largas `count == 1` (>55 chars) para que nunca expulsen frases cortas útiles.
            let len_chars = v.text.chars().count();
            let long_one_off_penalty = if v.count == 1 && len_chars > 55 {
                ((len_chars - 55) as i32).saturating_mul(2)
            } else {
                0
            };
            let score = frecency_score(v.count, v.last_used_secs, now_secs)
                + repeat_shield
                - dismiss_penalty
                - long_one_off_penalty;
            (k.clone(), score)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let keep: std::collections::HashSet<String> = ranked
        .into_iter()
        .take(max_entries)
        .map(|(k, _)| k)
        .collect();
    map.retain(|k, _| keep.contains(k));
}
