use super::*;

impl AgentCockpitApp {
    fn get_or_build_prediction_index(
        &self,
        key: PredictionIndexKey,
        last_ai_markdown: &str,
        active_th: Option<&ChatThread>,
        modified_files: &[String],
        analyzed_files: &[String],
        has_error_turn: bool,
        next_plan_step: Option<&str>,
    ) -> std::sync::Arc<orchestrator_runtime::predictive::TurnPredictionIndex> {
        if let Ok(guard) = self.prediction_index_cache.lock()
            && let Some((cached_key, cached_idx)) = guard.as_ref()
            && cached_key == &key
        {
            return cached_idx.clone();
        }
        let extra_ai_markdowns: Vec<String> = active_th
            .map(|th| {
                th.turns
                    .iter()
                    .rev()
                    .filter(|t| !t.is_user)
                    .skip(1)
                    .take(3)
                    .map(|t| {
                        t.frozen_markdown
                            .as_deref()
                            .unwrap_or(t.markdown_text.as_str())
                            .to_string()
                    })
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let terminal_tail = self
            .embedded_terminal
            .as_ref()
            .map(|t| t.filtered_tail_for_chat(30))
            .unwrap_or_default();
        let diff_files: Vec<String> = self
            .diff_files
            .iter()
            .take(16)
            .map(|d| d.path.clone())
            .collect();

        use orchestrator_runtime::predictive::EntityKind;
        let mut repo_names = Vec::new();
        let mut skill_names = Vec::new();
        let mut branch_names = Vec::new();
        let mut bridge_names = Vec::new();
        let mut model_names = Vec::new();
        for ent in &self.workspace_entity_index.entities {
            match ent.kind {
                EntityKind::Repo | EntityKind::Project => repo_names.push(ent.id.clone()),
                EntityKind::Skill => skill_names.push(ent.id.clone()),
                EntityKind::Branch => branch_names.push(ent.id.clone()),
                EntityKind::Bridge => bridge_names.push(ent.id.clone()),
                EntityKind::Model => model_names.push(ent.id.clone()),
                _ => {}
            }
        }
        let repo_commands = self.workspace_entity_index.repo_commands.clone();

        let mut tool_activities: Vec<(String, String)> = Vec::new();
        let mut attachment_paths: Vec<String> = Vec::new();
        let mut recent_user_texts: Vec<String> = Vec::new();
        for att in self.attachments.iter().take(12) {
            let p = att.path.to_string_lossy().to_string();
            if !p.is_empty() && !attachment_paths.contains(&p) {
                attachment_paths.push(p);
            }
        }
        if let Some(th) = active_th {
            for turn in th.turns.iter().rev().filter(|t| !t.is_user).take(4) {
                for (name, summary) in turn.tools.iter().rev().take(12) {
                    tool_activities.push((name.clone(), summary.clone()));
                    if tool_activities.len() >= 32 {
                        break;
                    }
                }
                if tool_activities.len() >= 32 {
                    break;
                }
            }
            tool_activities.reverse();
            for turn in th.turns.iter().rev().filter(|t| t.is_user).take(6) {
                for att in turn.attachments.iter().take(6) {
                    let p = att.path.to_string_lossy().to_string();
                    if !p.is_empty() && !attachment_paths.contains(&p) && attachment_paths.len() < 16
                    {
                        attachment_paths.push(p);
                    }
                }
                let snippet: String = turn.user_text.chars().take(800).collect();
                if !snippet.trim().is_empty() {
                    recent_user_texts.push(snippet);
                }
            }
        }

        let input = orchestrator_runtime::predictive::TurnPredictionInput {
            last_ai_markdown: last_ai_markdown.to_string(),
            modified_files: modified_files.to_vec(),
            diff_files,
            analyzed_files: analyzed_files.to_vec(),
            terminal_tail,
            has_error_turn,
            prefer_spanish_ui: self.ui_language != crate::i18n::UiLanguage::En,
            next_plan_step: next_plan_step.map(str::to_string),
            extra_ai_markdowns,
            repo_names,
            skill_names,
            branch_names,
            bridge_names,
            model_names,
            repo_commands,
            tool_activities,
            attachment_paths,
            recent_user_texts,
        };
        let built = std::sync::Arc::new(
            orchestrator_runtime::predictive::TurnPredictionIndex::build(&input),
        );
        if let Ok(mut guard) = self.prediction_index_cache.lock() {
            *guard = Some((key, built.clone()));
        }
        built
    }

    /// Calcula una sugerencia inline ultra-rápida (`<0.5ms`, `$0`) para completar con `Tab`
    /// devolviendo `(sufijo, vino_de_curado)` para evitar lock-in de Stage (f) sobre tiers superiores.
    #[cfg(test)]
    pub(in crate::app) fn compute_inline_ghost_suggestion(&self, text: &str, cursor: usize) -> Option<String> {
        self.compute_inline_ghost_suggestion_with_tier(text, cursor).0
    }

    pub(in crate::app) fn compute_inline_ghost_suggestion_with_tier(
        &self,
        text: &str,
        cursor: usize,
    ) -> (Option<String>, bool) {
        let (sfx, tier) = self.compute_inline_ghost_suggestion_detailed(text, cursor);
        (
            sfx,
            tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated),
        )
    }

    pub(in crate::app) fn compute_inline_ghost_suggestion_detailed(
        &self,
        text: &str,
        cursor: usize,
    ) -> (Option<String>, Option<orchestrator_runtime::predictive::SuggestionTier>) {
        if self.autocomplete.is_some() {
            return (None, None);
        }
        let mut cursor_byte = cursor.min(text.len());
        while cursor_byte > 0 && !text.is_char_boundary(cursor_byte) {
            cursor_byte -= 1;
        }
        // Solo sugiere si el cursor está al final del texto o al final de la línea actual.
        let tail_after_cursor = &text[cursor_byte..];
        if !tail_after_cursor.is_empty() && !tail_after_cursor.starts_with('\n') {
            return (None, None);
        }
        let before_cursor = &text[..cursor_byte];
        let line_start = before_cursor.rfind('\n').map_or(0, |i| i + 1);
        let current_line = &before_cursor[line_start..];
        let trimmed = current_line.trim_start();
        let trimmed_chars = trimmed.chars().count();
        if trimmed_chars < 2 {
            return (None, None);
        }

        // 1. Argumentos frecuentes y dinámicos de comandos `/slash` (ES + EN, insensible a mayúsculas, 0 I/O disco).
        if trimmed.starts_with('/') {
            let skill_names: Vec<&str> = self.skills.iter().map(|s| s.name.as_str()).collect();
            let preset_ids: Vec<&str> = self
                .workspace_entity_index
                .preset_ids
                .iter()
                .map(String::as_str)
                .collect();
            let mut recent_for_citar: Vec<String> = Vec::new();
            if let Some(th) = self.active_thread_ref() {
                for turn in th.turns.iter().rev().filter(|t| !t.is_user).take(3) {
                    for mf in &turn.modified_files {
                        let norm = mf.path.replace('\\', "/");
                        if !norm.is_empty() && !recent_for_citar.contains(&norm) {
                            recent_for_citar.push(norm);
                        }
                    }
                }
            }
            for df in &self.diff_files {
                let norm = df.path.replace('\\', "/");
                if !norm.is_empty() && !recent_for_citar.contains(&norm) {
                    recent_for_citar.push(norm);
                }
            }
            let citar_rest = strip_prefix_case_insensitive(trimmed, "/citar ")
                .or_else(|| strip_prefix_case_insensitive(trimmed, "/quote "));
            if let Some(rest) = citar_rest
                && !rest.is_empty()
                && !self.workspace_entity_index.workspace_files.is_empty()
            {
                for rel in self
                    .workspace_entity_index
                    .match_workspace_files(&rest.to_ascii_lowercase(), 48)
                {
                    if !recent_for_citar.contains(&rel) {
                        recent_for_citar.push(rel);
                    }
                }
            } else if !self.workspace_entity_index.workspace_files.is_empty() {
                for wf in self.workspace_entity_index.workspace_files.iter().take(64) {
                    if !recent_for_citar.contains(&wf.rel_path) {
                        recent_for_citar.push(wf.rel_path.clone());
                    }
                }
            } else {
                for e in self.workspace_entries.iter().filter(|e| !e.is_dir).take(64) {
                    let norm = e.rel_path.replace('\\', "/");
                    if !norm.is_empty() && !recent_for_citar.contains(&norm) {
                        recent_for_citar.push(norm);
                    }
                }
            }
            let recent_file_refs: Vec<&str> =
                recent_for_citar.iter().map(String::as_str).collect();
            let peer_names: Vec<&str> = self
                .peers
                .peers
                .iter()
                .map(|p| {
                    if !p.label.trim().is_empty() {
                        p.label.trim()
                    } else {
                        p.id.as_str()
                    }
                })
                .filter(|s| !s.is_empty())
                .collect();
            let models_rc = self.available_models_cached();
            let model_ids: Vec<&str> = models_rc.iter().map(|m| m.id.as_str()).collect();
            let slash_commands: Vec<&str> = self
                .workspace_entity_index
                .repo_commands
                .iter()
                .map(String::as_str)
                .collect();
            let learned_slash = self.autocomplete_usage.best_slash_phrase_match(
                trimmed,
                orchestrator_runtime::autocomplete_usage::now_unix_secs(),
            );
            if let Some(suffix) = complete_slash_ghost_arg_rich(
                trimmed,
                &SlashGhostContext {
                    skill_names: &skill_names,
                    preset_ids: &preset_ids,
                    recent_files: &recent_file_refs,
                    peer_names: &peer_names,
                    model_ids: &model_ids,
                    commands: &slash_commands,
                    learned_match: learned_slash,
                    prefer_spanish: self.ui_language != crate::i18n::UiLanguage::En,
                },
            ) {
                return (
                    Some(suffix),
                    Some(orchestrator_runtime::predictive::SuggestionTier::SlashArg),
                );
            }
            return (None, None);
        }

        // Contexto vivo del hilo activo (última respuesta del asistente, archivos, errores, plan).
        let active_th = self.active_thread_ref();
        let last_ai = active_th.and_then(|th| th.turns.iter().rev().find(|t| !t.is_user));
        let last_ai_text: &str = last_ai
            .map(|t| t.frozen_markdown.as_deref().unwrap_or(t.markdown_text.as_str()))
            .unwrap_or("");
        let mut recent_mod_files: Vec<String> = Vec::new();
        let mut recent_analyzed_files: Vec<String> = Vec::new();
        if let Some(th) = active_th {
            for turn in th.turns.iter().rev().filter(|t| !t.is_user).take(3) {
                for mf in &turn.modified_files {
                    let norm = mf.path.replace('\\', "/");
                    if !norm.is_empty() && !recent_mod_files.contains(&norm) {
                        recent_mod_files.push(norm);
                    }
                }
                for af in &turn.analyzed_files {
                    let norm = af.replace('\\', "/");
                    if !norm.is_empty()
                        && !recent_mod_files.contains(&norm)
                        && !recent_analyzed_files.contains(&norm)
                    {
                        recent_analyzed_files.push(norm);
                    }
                }
            }
        }

        let mut thread_user_phrases: Vec<String> = Vec::new();
        let mut prior_user_folded: HashSet<String> = HashSet::new();
        if let Some(th) = active_th {
            for turn in th.turns.iter().rev().filter(|t| t.is_user).take(24) {
                if let Some(clean) =
                    orchestrator_runtime::autocomplete_usage::extract_clean_phrase(&turn.user_text)
                {
                    let folded =
                        orchestrator_runtime::autocomplete_usage::fold_spanish(clean.trim());
                    if prior_user_folded.insert(folded) {
                        thread_user_phrases.push(clean);
                    }
                }
            }
        }

        // Fast workspace file lookup (supports cue words, cue+article/preposition like
        // `"revisa el pip"`, `"arregla el bug en pred"`, `"fix the comp"`, path segments, and
        // distinctive >=4-char filenames using pre-normalized `workspace_entity_index.workspace_files`).
        let last_tok = current_line.rsplit(|c: char| c.is_whitespace()).next().unwrap_or("");
        let last_tok_low = last_tok.trim_start_matches('@').to_ascii_lowercase();
        let before_last = if trimmed.len() > last_tok.len() {
            &trimmed[..trimmed.len() - last_tok.len()]
        } else {
            ""
        };
        let mut prev_it = before_last.split_whitespace().rev();
        let prev1_folded = prev_it
            .next()
            .map(orchestrator_runtime::autocomplete_usage::fold_spanish)
            .unwrap_or_default();
        let prev2_folded = prev_it
            .next()
            .map(orchestrator_runtime::autocomplete_usage::fold_spanish)
            .unwrap_or_default();
        let is_file_cue = (!prev1_folded.is_empty() && is_file_action_cue_word(&prev1_folded))
            || (is_file_connector_word(&prev1_folded)
                && !prev2_folded.is_empty()
                && (is_file_action_cue_word(&prev2_folded) || has_code_or_file_intent(trimmed)));
        let looks_like_file_tok = last_tok_low.contains('/')
            || last_tok_low.contains('.')
            || last_tok_low.contains('_')
            || last_tok_low.contains('-')
            || last_tok.starts_with('@');
        let distinctive_freeform_file = !is_file_cue && !looks_like_file_tok && last_tok_low.len() >= 4;
        let wants_ws_files = (is_file_cue && last_tok_low.len() >= 2)
            || (looks_like_file_tok && last_tok_low.len() >= 2)
            || distinctive_freeform_file;
        let workspace_files: Vec<String> = if wants_ws_files {
            if !self.workspace_entity_index.workspace_files.is_empty() {
                self.workspace_entity_index
                    .match_workspace_files(&last_tok_low, 48)
            } else {
                let mut prefix_hits: Vec<String> = Vec::new();
                for e in &self.workspace_entries {
                    if e.is_dir {
                        continue;
                    }
                    let norm = e.rel_path.replace('\\', "/");
                    let low = norm.to_ascii_lowercase();
                    let base = low.rsplit('/').next().unwrap_or(&low);
                    if base.starts_with(&last_tok_low) || low.starts_with(&last_tok_low) {
                        prefix_hits.push(norm);
                        if prefix_hits.len() >= 48 {
                            break;
                        }
                    }
                }
                prefix_hits
            }
        } else {
            Vec::new()
        };

        let has_error = last_ai.is_some_and(|t| {
            t.error_text.is_some() || t.status == AgentStatus::Error
        });
        let next_plan_step = last_ai
            .and_then(|t| t.task_plan.as_ref())
            .and_then(first_unfinished_plan_step);
        let term_rev = self
            .embedded_terminal
            .as_ref()
            .map_or(0, |t| t.revision());
        let tools_len: usize = active_th
            .map(|th| {
                th.turns
                    .iter()
                    .rev()
                    .filter(|t| !t.is_user)
                    .take(4)
                    .map(|t| t.tools.len())
                    .sum()
            })
            .unwrap_or(0);
        let attachments_len: usize = self.attachments.len()
            + active_th
                .map(|th| {
                    th.turns
                        .iter()
                        .rev()
                        .filter(|t| t.is_user)
                        .take(4)
                        .map(|t| t.attachments.len())
                        .sum::<usize>()
                })
                .unwrap_or(0);
        let pred_key = PredictionIndexKey {
            thread_id: active_th.map(|t| t.id),
            turn_count: active_th.map_or(0, |t| t.turns.len()),
            last_ai_status: last_ai.map(|t| match t.status {
                AgentStatus::Idle => 0,
                AgentStatus::Thinking => 1,
                AgentStatus::Waiting => 2,
                AgentStatus::Completed => 3,
                AgentStatus::Error => 4,
            }),
            last_ai_len: last_ai_text.len(),
            modified_files_len: recent_mod_files.len(),
            analyzed_files_len: recent_analyzed_files.len(),
            tools_len,
            attachments_len,
            has_error,
            diff_seq: self.diff_seq,
            terminal_rev: term_rev,
            prefer_spanish_ui: self.ui_language != crate::i18n::UiLanguage::En,
            next_plan_step: next_plan_step.clone(),
            working_dir: self.working_dir.clone(),
            entity_count: self.workspace_entity_index.entities.len(),
        };
        let turn_index = self.get_or_build_prediction_index(
            pred_key,
            last_ai_text,
            active_th,
            &recent_mod_files,
            &recent_analyzed_files,
            has_error,
            next_plan_step.as_deref(),
        );
        let is_non_dev_chat = self.simple_mode
            || active_th.is_some_and(|t| t.is_assistant_bot)
            || is_general_chat_dir(&self.working_dir);
        let project_label = (!is_general_chat_dir(&self.working_dir))
            .then(|| short_file_label(&self.working_dir.to_string_lossy()));
        let active_project_dir = if is_general_chat_dir(&self.working_dir) {
            String::new()
        } else {
            self.working_dir.to_string_lossy().to_string()
        };
        let prefer_spanish = orchestrator_runtime::autocomplete_usage::detect_draft_prefer_spanish(
            trimmed,
            "",
            self.ui_language != crate::i18n::UiLanguage::En,
        );

        let ctx = ContextualAutocompleteInput {
            trimmed,
            prefer_spanish,
            has_ai_turn: last_ai.is_some(),
            last_ai_markdown: last_ai_text,
            has_error: has_error || turn_index.has_error,
            next_plan_step: next_plan_step.as_deref(),
            modified_files: &recent_mod_files,
            analyzed_files: &recent_analyzed_files,
            project_label: project_label.as_deref(),
            prior_user_folded: &prior_user_folded,
        };
        let pipeline_input = GhostPredictionInput {
            current_line,
            trimmed,
            usage: &self.autocomplete_usage,
            active_project_dir: &active_project_dir,
            now_secs: orchestrator_runtime::autocomplete_usage::now_unix_secs(),
            thread_user_phrases: &thread_user_phrases,
            workspace_files: &workspace_files,
            contextual: &ctx,
            turn_index: Some(turn_index.as_ref()),
            entity_index: Some(self.workspace_entity_index.as_ref()),
        };
        predict_ghost_suggestion_detailed(&pipeline_input, is_non_dev_chat)
    }
}
