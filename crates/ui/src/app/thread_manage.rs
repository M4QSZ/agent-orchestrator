//! Gestión de hilos (renombrar, fijar, borrar, detener), autocompletado e importación.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn start_rename_thread(
        &mut self,
        thread_id: ThreadId,
        section: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(title) = self.threads.iter().find(|t| t.id == thread_id).map(|t| t.title.clone()) else {
            return;
        };
        self.renaming_thread = Some((thread_id, section));
        self.rename_thread_input.update(cx, |input, cx| {
            input.set_value(title, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(in crate::app) fn commit_rename_thread(&mut self, cx: &mut Context<Self>) {
        let Some((tid, _)) = self.renaming_thread.take() else {
            return;
        };
        let raw = self.rename_thread_input.read(cx).value().trim().to_string();
        if !raw.is_empty()
            && let Some(t) = self.threads.iter_mut().find(|t| t.id == tid)
        {
            t.title = raw.chars().take(80).collect();
            self.save_workspace_snapshot();
        }
        cx.notify();
    }

    pub(in crate::app) fn cancel_rename_thread(&mut self, cx: &mut Context<Self>) {
        if self.renaming_thread.take().is_some() {
            cx.notify();
        }
    }

    pub(in crate::app) fn toggle_pin_thread(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            t.pinned = !t.pinned;
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    /// Mueve un chat existente dentro de un proyecto específico o fuera de proyectos
    /// (por ejemplo a `general_chat_dir()`), actualizando `working_dir`, estado de `long_run`
    /// y forzando compactación segura de sesión CLI para el nuevo directorio.
    pub(in crate::app) fn move_thread_to_dir(
        &mut self,
        thread_id: ThreadId,
        target_dir: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let Some(pos) = self.threads.iter().position(|t| t.id == thread_id) else {
            return;
        };
        if self.threads[pos].working_dir == target_dir {
            return;
        }
        let old_dir = self.threads[pos].working_dir.clone();
        let tid_s = thread_id.to_string();
        let _ = orchestrator_runtime::long_run::move_run(&old_dir, &target_dir, &tid_s);

        self.threads[pos].working_dir = target_dir.clone();
        // Reset CLI session resume binding safely so the next turn carries context into the new cwd.
        self.threads[pos].cli_sessions = [None, None, None, None];
        self.threads[pos].compact_pending = !self.threads[pos].turns.is_empty();

        if !is_general_chat_dir(&target_dir) {
            self.ensure_project_open(&target_dir);
            self.collapsed_folders.remove(&target_dir);
        }
        if self.active_thread == Some(thread_id) {
            self.working_dir = target_dir;
            self.refresh_workspace_entries(cx);
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn delete_thread(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        self.dismissed_threads.insert(thread_id);
        if self.renaming_thread.is_some_and(|(id, _)| id == thread_id) {
            self.renaming_thread = None;
        }
        if self.split_thread == Some(thread_id) {
            self.split_thread = None;
        }
        let Some(pos) = self.threads.iter().position(|t| t.id == thread_id) else {
            return;
        };
        if let Some(run_id) = self.threads[pos].active_run_id {
            self.orchestrator.stop_agent(run_id);
            self.run_to_thread.remove(&run_id);
            self.last_event_at_by_run.remove(&run_id);
            self.turn_started_at.remove(&run_id);
            self.first_delta_at.remove(&run_id);
            self.last_tool_at.remove(&run_id);
            self.turn_model_ids.remove(&run_id);
            self.watchdog_killed_runs.remove(&run_id);
            self.pending_md_break.remove(&run_id);
            self.delegation_logged.remove(&run_id);
        }
        let removed = self.threads.remove(pos);
        let _ = orchestrator_runtime::long_run::stop_run(&removed.working_dir, &thread_id.to_string());
        orchestrator_runtime::pinned_rules::remove_thread_rules(&thread_id.to_string());
        self.long_run_retry_counts.remove(&thread_id);
        self.pending_steer_attachments.remove(&thread_id);
        {
            let mut steps_map = self.steps_scroll_handles.borrow_mut();
            let mut copy_map = self.copy_parts_cache.borrow_mut();
            self.turn_verify_auto_retries.remove(&thread_id);
            for turn in removed.turns {
                self.expanded_user_turns.remove(&turn.id);
                self.expanded_subagent_stacks.remove(&turn.id);
                self.expanded_failures.remove(&turn.id);
                self.turn_checks.remove(&turn.id);
                self.turn_run_ids.remove(&turn.id);
                self.failover_attempted_turns.remove(&turn.id);
                steps_map.remove(&turn.id);
                copy_map.retain(|(tid, _), _| *tid != turn.id);
            }
        }
        if self.active_thread == Some(thread_id) {
            self.active_thread = self
                .threads
                .get(pos)
                .or_else(|| self.threads.last())
                .map(|t| t.id);
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn clear_all_threads(&mut self, cx: &mut Context<Self>) {
        self.renaming_thread = None;
        self.split_thread = None;
        for t in &self.threads {
            self.dismissed_threads.insert(t.id);
            if let Some(run_id) = t.active_run_id {
                self.orchestrator.stop_agent(run_id);
            }
            let _ = orchestrator_runtime::long_run::stop_run(&t.working_dir, &t.id.to_string());
        }
        self.threads.clear();
        self.expanded_user_turns.clear();
        self.expanded_subagent_stacks.clear();
        self.expanded_failures.clear();
        self.turn_checks.clear();
        self.turn_verify_auto_retries.clear();
        self.turn_run_ids.clear();
        self.failover_attempted_turns.clear();
        self.run_to_thread.clear();
        self.last_event_at_by_run.clear();
        self.turn_started_at.clear();
        self.first_delta_at.clear();
        self.last_tool_at.clear();
        self.turn_model_ids.clear();
        self.watchdog_killed_runs.clear();
        self.long_run_retry_counts.clear();
        self.pending_md_break.clear();
        self.delegation_logged.clear();
        self.pending_steer_attachments.clear();
        self.steps_scroll_handles.borrow_mut().clear();
        self.copy_parts_cache.borrow_mut().clear();
        self.active_thread = None;
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn stop_active_thread(&mut self, cx: &mut Context<Self>) {
        let Some(run_id) = self.active_thread_ref().and_then(|t| t.active_run_id) else {
            return;
        };
        self.orchestrator.stop_agent(run_id);
        self.run_to_thread.remove(&run_id);
        self.turn_model_ids.remove(&run_id);
        self.last_event_at_by_run.remove(&run_id);
        self.turn_started_at.remove(&run_id);
        self.first_delta_at.remove(&run_id);
        self.last_tool_at.remove(&run_id);
        self.watchdog_killed_runs.remove(&run_id);
        self.pending_md_break.remove(&run_id);
        self.delegation_logged.remove(&run_id);
        let mut stopped_tid: Option<(ThreadId, PathBuf)> = None;
        if let Some(t) = self.active_thread_mut() {
            stopped_tid = Some((t.id, t.working_dir.clone()));
            t.active_run_id = None;
            t.interrupting = false;
            if !t.queued_prompts.is_empty() {
                t.queue_paused = true;
            }
            if let Some(ix) = t.active_turn_ix.take()
                && let Some(turn) = t.turns.get_mut(ix)
            {
                turn.status = AgentStatus::Idle;
                turn.status_reason = Some("Detenido".into());
            }
        }
        if let Some((tid, dir)) = stopped_tid {
            self.long_run_retry_counts.remove(&tid);
            let _ = orchestrator_runtime::long_run::stop_run(&dir, &tid.to_string());
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn pick_working_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Selecciona la carpeta del proyecto".into()),
        });
        cx.spawn(async move |weak_self, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = weak_self.update(cx, |this, cx| {
                    this.ensure_project_open(&dir);
                    this.working_dir = dir.clone();
                    if let Some(t) = this.active_thread_mut() {
                        let old_dir = t.working_dir.clone();
                        let tid_s = t.id.to_string();
                        if old_dir != dir {
                            let _ = orchestrator_runtime::long_run::move_run(&old_dir, &dir, &tid_s);
                        }
                        t.working_dir = dir;
                    }
                    this.refresh_workspace_entries(cx);
                    this.save_workspace_snapshot();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(in crate::app) fn refresh_workspace_entries(&mut self, cx: &mut Context<Self>) {
        let dir = self.working_dir.clone();
        cx.spawn(async move |weak, cx| {
            let (entries, skills_list) = cx
                .background_executor()
                .spawn(async move {
                    (scan_workspace_entries(&dir), skills::discover_skills(&dir))
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.workspace_entries = entries;
                this.skills = skills_list;
                if this.autocomplete.is_some() {
                    this.refresh_autocomplete(cx);
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn refresh_autocomplete(&mut self, cx: &mut Context<Self>) -> bool {
        let had_ac = self.autocomplete.is_some();
        let (text, cursor) = {
            let input = self.prompt_input.read(cx);
            (input.value().to_string(), input.cursor())
        };

        if let Some((start, end, query)) = extract_trigger_at_cursor(&text, cursor, '@') {
            if self.workspace_entries.is_empty() {
                self.refresh_workspace_entries(cx);
            }
            let recent_files: HashSet<String> = self
                .active_thread_ref()
                .map(|th| {
                    th.turns
                        .iter()
                        .rev()
                        .take(8)
                        .flat_map(|tu| {
                            tu.modified_files
                                .iter()
                                .map(|m| m.path.replace('\\', "/").to_ascii_lowercase())
                                .chain(
                                    tu.analyzed_files
                                        .iter()
                                        .map(|p| p.replace('\\', "/").to_ascii_lowercase()),
                                )
                        })
                        .collect()
                })
                .unwrap_or_default();

            let now_secs = orchestrator_runtime::autocomplete_usage::now_unix_secs();
            let in_general = is_general_chat_dir(&self.working_dir);
            let virtuals: &[&str] = if in_general {
                &["errors", "last"]
            } else {
                &["diff", "errors", "last"]
            };
            let mut scored: Vec<(i32, WorkspaceEntry)> = Vec::new();
            for &virt in virtuals {
                if let Some(sc) = fuzzy_match_score(&query, virt) {
                    let bonus = self.autocomplete_usage.file_bonus(virt, now_secs);
                    scored.push((
                        sc + bonus + if query.is_empty() { 10 } else { 45 },
                        WorkspaceEntry {
                            rel_path: virt.to_string(),
                            is_dir: false,
                        },
                    ));
                }
            }
            for e in &self.workspace_entries {
                if let Some(mut sc) = fuzzy_match_score(&query, &e.rel_path) {
                    let norm = e.rel_path.replace('\\', "/").to_ascii_lowercase();
                    if recent_files.contains(&norm) {
                        sc += 65;
                    }
                    sc += self.autocomplete_usage.file_bonus(&norm, now_secs);
                    scored.push((sc, e.clone()));
                }
            }
            scored.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.1.rel_path.len().cmp(&b.1.rel_path.len()))
                    .then_with(|| a.1.rel_path.cmp(&b.1.rel_path))
            });
            let items: Vec<WorkspaceEntry> = scored.into_iter().take(10).map(|(_, e)| e).collect();
            if !in_general && items.iter().any(|e| e.rel_path == "diff") {
                let dir = self.working_dir.clone();
                let stale = self
                    .cached_git_diff_stat
                    .get(&dir)
                    .is_none_or(|(ts, _)| ts.elapsed() >= std::time::Duration::from_secs(20));
                if stale {
                    cx.spawn(async move |weak, cx| {
                        let stat_out = cx
                            .background_executor()
                            .spawn(async move {
                                let mut cmd = std::process::Command::new("git");
                                cmd.args(["diff", "--stat"]).current_dir(&dir);
                                #[cfg(target_os = "windows")]
                                {
                                    use std::os::windows::process::CommandExt as _;
                                    cmd.creation_flags(0x0800_0000);
                                }
                                cmd.output()
                                    .ok()
                                    .filter(|o| o.status.success())
                                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                                    .unwrap_or_default()
                            })
                            .await;
                        let _ = weak.update(cx, |this, _| {
                            let d = this.working_dir.clone();
                            this.cached_git_diff_stat
                                .insert(d, (std::time::Instant::now(), stat_out));
                        });
                    })
                    .detach();
                }
            }
            self.autocomplete = Some(AutocompleteKind::AtFiles {
                start,
                end,
                selected_ix: 0,
                items,
            });
            self.inline_ghost_suggestion = None;
        } else if let Some((start, end, query)) = extract_trigger_at_cursor(&text, cursor, '/') {
            let now_secs = orchestrator_runtime::autocomplete_usage::now_unix_secs();
            let native_commands = orchestrator_runtime::slash::autocomplete();
            let mut scored: Vec<(i32, SkillInfo)> = native_commands
                .iter()
                .chain(self.skills.iter())
                .filter_map(|s| {
                    let name_sc = fuzzy_match_score(&query, &s.name).map(|v| v + 40);
                    let desc_sc = fuzzy_match_score(&query, &s.description);
                    let best = match (name_sc, desc_sc) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (a, b) => a.or(b),
                    }?;
                    let freq_bonus = self.autocomplete_usage.slash_bonus(&s.name, now_secs);
                    Some((best + freq_bonus, s.clone()))
                })
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
            let items: Vec<SkillInfo> = scored.into_iter().take(10).map(|(_, s)| s).collect();
            self.autocomplete = Some(AutocompleteKind::SlashSkills {
                start,
                end,
                selected_ix: 0,
                items,
            });
            self.inline_ghost_suggestion = None;
        } else {
            self.autocomplete = None;
        }
        if had_ac || self.autocomplete.is_some() {
            cx.notify();
            true
        } else {
            false
        }
    }

    pub(in crate::app) fn move_autocomplete_selection(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        let Some(ac) = self.autocomplete.as_mut() else {
            return false;
        };
        let (sel, len) = match ac {
            AutocompleteKind::AtFiles { selected_ix, items, .. } => (selected_ix, items.len()),
            AutocompleteKind::SlashSkills { selected_ix, items, .. } => (selected_ix, items.len()),
        };
        if len == 0 {
            return false;
        }
        let next = (*sel as isize + delta).rem_euclid(len as isize) as usize;
        if *sel != next {
            *sel = next;
            cx.notify();
        }
        true
    }

    pub(in crate::app) fn accept_selected_autocomplete(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let token = match self.autocomplete.as_ref() {
            Some(AutocompleteKind::AtFiles { selected_ix, items, .. }) => items
                .get((*selected_ix).min(items.len().saturating_sub(1)))
                .map(|e| format!("@{}", e.rel_path)),
            Some(AutocompleteKind::SlashSkills { selected_ix, items, .. }) => items
                .get((*selected_ix).min(items.len().saturating_sub(1)))
                .map(|s| format!("/{}", s.name)),
            None => None,
        };
        if let Some(tok) = token {
            self.apply_autocomplete_token(tok, window, cx);
            true
        } else {
            false
        }
    }

    /// Calcula una sugerencia inline ultra-rápida (`<0.5ms`, `$0`) para completar con `Tab`:
    /// 1) argumentos de comandos `/slash`, 2) archivos/rutas del proyecto en mitad de frase,
    /// 3) continuación desde historial reciente del usuario (insensible a mayúsculas y tildes).
    pub(in crate::app) fn compute_inline_ghost_suggestion(&self, text: &str, cursor: usize) -> Option<String> {
        if self.autocomplete.is_some() {
            return None;
        }
        let mut cursor_byte = cursor.min(text.len());
        while cursor_byte > 0 && !text.is_char_boundary(cursor_byte) {
            cursor_byte -= 1;
        }
        // Solo sugiere si el cursor está al final del texto o al final de la línea actual.
        let tail_after_cursor = &text[cursor_byte..];
        if !tail_after_cursor.is_empty() && !tail_after_cursor.starts_with('\n') {
            return None;
        }
        let before_cursor = &text[..cursor_byte];
        let line_start = before_cursor.rfind('\n').map_or(0, |i| i + 1);
        let current_line = &before_cursor[line_start..];
        let trimmed = current_line.trim_start();
        let trimmed_chars = trimmed.chars().count();
        if trimmed_chars < 2 {
            return None;
        }

        // 1. Argumentos frecuentes de comandos `/slash` (insensible a mayúsculas, sin slicing crudo de bytes).
        const SLASH_ARGS: &[(&str, &[&str])] = &[
            ("/effort ", &["low", "medium", "high", "xhigh", "max", "auto"]),
            ("/goal ", &["--no-ask ", "--verify \"cargo test\" ", "--max 20 ", "status", "stop"]),
            ("/compact ", &["nuevo", "ia"]),
            ("/juego ", &["on", "off"]),
            ("/memoria ", &["guardar ", "buscar ", "listar", "borrar "]),
            ("/nota ", &["listar", "leer ", "titulo :: "]),
            ("/recordar ", &["15 ", "30 ", "60 ", "listar", "hecho "]),
            ("/agenda ", &["7", "agregar ", "hoy"]),
            ("/undo ", &["confirmar", "editar"]),
            ("/sync-skills ", &["push", "pull", "status"]),
            ("/recover ", &["24", "72", "168"]),
            ("/verify-play ", &["UI y consola sin errores", "perf y memoria"]),
            ("/marathon ", &["stop", "status"]),
        ];
        for &(prefix, options) in SLASH_ARGS {
            if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
                for &opt in options {
                    if let Some(suffix) = strip_prefix_case_insensitive_suffix(opt, rest) {
                        return Some(suffix);
                    }
                }
                return None;
            }
        }
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/model ") {
            if !rest.is_empty() {
                for m in self.available_models() {
                    let cand = m.id.as_str();
                    if let Some(suffix) = strip_prefix_case_insensitive_suffix(cand, rest) {
                        return Some(suffix);
                    }
                    if let Some((_, short)) = cand.rsplit_once('/')
                        && let Some(suffix) = strip_prefix_case_insensitive_suffix(short, rest)
                    {
                        return Some(suffix);
                    }
                }
            }
            return None;
        }

        // 2. Autocompletado de nombres/rutas de archivo del workspace en mitad de una frase (sin `@`).
        let last_word = current_line
            .rsplit(|c: char| c.is_whitespace())
            .next()
            .unwrap_or("");
        let last_word_chars = last_word.chars().count();
        let looks_like_file_token = last_word_chars >= 3
            && !last_word.starts_with('/')
            && !last_word.starts_with('@')
            && (last_word.contains('_')
                || last_word.contains('.')
                || last_word.contains('/')
                || last_word.contains('-'));
        if looks_like_file_token && !self.workspace_entries.is_empty() {
            let mut best_file: Option<(i32, String)> = None;
            for entry in &self.workspace_entries {
                if entry.is_dir {
                    continue;
                }
                let rel = entry.rel_path.replace('\\', "/");
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(&rel, last_word) {
                    let score = 200 - (rel.len().min(120) as i32);
                    if best_file.as_ref().is_none_or(|(b, _)| score > *b) {
                        best_file = Some((score, suffix));
                    }
                    continue;
                }
                let base = rel.rsplit('/').next().unwrap_or(&rel);
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(base, last_word) {
                    let score = 160 - (base.len().min(80) as i32);
                    if best_file.as_ref().is_none_or(|(b, _)| score > *b) {
                        best_file = Some((score, suffix));
                    }
                }
            }
            if let Some((_, suffix)) = best_file {
                return Some(suffix);
            }
        }

        if trimmed_chars < 3 {
            return None;
        }

        // 3. Coincidencia por prefijo rankeada por frecuencia + recencia (persistida en
        // `autocomplete_usage.json` + hasta 120 turnos del chat activo y 40 por hilo).
        let now_secs = orchestrator_runtime::autocomplete_usage::now_unix_secs();
        let folded_query = orchestrator_runtime::autocomplete_usage::fold_spanish(trimmed);
        let active_proj = self.working_dir.to_string_lossy().to_string();
        let mut best: Option<(i32, String)> = self.autocomplete_usage.best_phrase_match(
            &folded_query,
            trimmed_chars,
            &active_proj,
            now_secs,
        );
        // Conteo agregado en hilos abiertos para capturar frases repetidas aún no persistidas.
        let mut history_tally: HashMap<String, (i32, String)> = HashMap::new();
        for th in self.threads.iter().take(40) {
            let is_active_th = self.active_thread == Some(th.id);
            let same_proj = th.working_dir == self.working_dir;
            let turn_limit = if is_active_th { 120 } else { 40 };
            for (rank, turn) in th
                .turns
                .iter()
                .rev()
                .filter(|t| t.is_user)
                .take(turn_limit)
                .enumerate()
            {
                let Some(first_line) =
                    orchestrator_runtime::autocomplete_usage::extract_clean_phrase(&turn.user_text)
                else {
                    continue;
                };
                let line_chars = first_line.chars().count();
                if line_chars <= trimmed_chars + 2 {
                    continue;
                }
                let folded_line =
                    orchestrator_runtime::autocomplete_usage::fold_spanish(&first_line);
                if !folded_line.starts_with(&folded_query) {
                    continue;
                }
                let suffix: String = first_line.chars().skip(trimmed_chars).collect();
                if suffix.is_empty() {
                    continue;
                }
                let recency_pts = (36 - (rank as i32 / 3)).max(4);
                let scope_pts = if is_active_th {
                    20
                } else if same_proj {
                    12
                } else {
                    0
                };
                let entry = history_tally
                    .entry(folded_line)
                    .or_insert_with(|| (scope_pts + recency_pts, suffix.clone()));
                entry.0 += 18;
            }
        }
        for (_, (score, suffix)) in history_tally {
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, suffix));
            }
        }
        best.map(|(_, suffix)| suffix)
    }

    fn set_composer_text_and_cursor(
        &mut self,
        next: String,
        cursor_byte: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut clamped = cursor_byte.min(next.len());
        while clamped > 0 && !next.is_char_boundary(clamped) {
            clamped -= 1;
        }
        self.draft_was_empty = next.trim().is_empty();
        self.prompt_input.update(cx, |input, cx| {
            input.replace_all(next, window, cx);
            input.set_selected_range(clamped..clamped, cx);
            input.focus(window, cx);
        });
    }

    pub(in crate::app) fn accept_inline_ghost_suggestion(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(suffix) = self.inline_ghost_suggestion.take() else {
            return false;
        };
        let (current, cursor) = {
            let input = self.prompt_input.read(cx);
            (input.value().to_string(), input.cursor())
        };
        let mut insert_at = cursor.min(current.len());
        while insert_at > 0 && !current.is_char_boundary(insert_at) {
            insert_at -= 1;
        }
        let next = format!("{}{}{}", &current[..insert_at], suffix, &current[insert_at..]);
        let next_cursor = insert_at + suffix.len();
        let proj = self.working_dir.to_string_lossy().to_string();
        self.autocomplete_usage.record_phrase(&next, &proj);
        self.autocomplete_usage.save();
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        self.inline_ghost_suggestion = self.compute_inline_ghost_suggestion(&next, next_cursor);
        cx.notify();
        true
    }

    /// Acepta una sola palabra del ghost suggestion (`Ctrl+→`) para completar por partes.
    pub(in crate::app) fn accept_inline_ghost_word(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(suffix) = self.inline_ghost_suggestion.take() else {
            return false;
        };
        let mut split_at = suffix.len();
        let mut saw_non_ws = false;
        for (idx, ch) in suffix.char_indices() {
            if ch.is_whitespace() {
                if saw_non_ws {
                    split_at = idx + ch.len_utf8();
                    break;
                }
            } else {
                saw_non_ws = true;
            }
        }
        let chunk = &suffix[..split_at];
        let (current, cursor) = {
            let input = self.prompt_input.read(cx);
            (input.value().to_string(), input.cursor())
        };
        let mut insert_at = cursor.min(current.len());
        while insert_at > 0 && !current.is_char_boundary(insert_at) {
            insert_at -= 1;
        }
        let next = format!("{}{}{}", &current[..insert_at], chunk, &current[insert_at..]);
        let next_cursor = insert_at + chunk.len();
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        let rest = &suffix[split_at..];
        self.inline_ghost_suggestion = if rest.is_empty() {
            self.compute_inline_ghost_suggestion(&next, next_cursor)
        } else {
            Some(rest.to_string())
        };
        cx.notify();
        true
    }

    #[allow(dead_code)]
    pub(in crate::app) fn trigger_symbol(&mut self, sym: char, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_workspace_entries(cx);
        let current = self.prompt_input.read(cx).value().to_string();
        let needs_new = match (&self.autocomplete, sym) {
            (Some(AutocompleteKind::AtFiles { .. }), '@')
            | (Some(AutocompleteKind::SlashSkills { .. }), '/') => false,
            _ => true,
        };
        if needs_new {
            let next = if current.is_empty() || current.ends_with(char::is_whitespace) {
                format!("{current}{sym}")
            } else {
                format!("{current} {sym}")
            };
            let end = next.len();
            self.set_composer_text_and_cursor(next, end, window, cx);
        } else {
            self.prompt_input.update(cx, |input, cx| input.focus(window, cx));
        }
        self.refresh_autocomplete(cx);
    }

    pub(in crate::app) fn apply_autocomplete_token(
        &mut self,
        replacement: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project_hub_dir.is_some() {
            let current = self.project_hub_prompt_input.read(cx).value().to_string();
            let sep = if current.is_empty() || current.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let next = format!("{current}{sep}{replacement} ");
            if let Some(cmd) = replacement.strip_prefix('/') {
                self.autocomplete_usage.record_slash(cmd);
                self.autocomplete_usage.save();
            }
            self.project_hub_prompt_input.update(cx, |i, cx| {
                i.set_value(next, window, cx);
                i.focus(window, cx);
            });
            cx.notify();
            return;
        }
        let current = self.prompt_input.read(cx).value().to_string();
        let bounds = match &self.autocomplete {
            Some(AutocompleteKind::AtFiles { start, end, .. })
            | Some(AutocompleteKind::SlashSkills { start, end, .. }) => Some((*start, *end)),
            None => None,
        };
        let (next, next_cursor) = if let Some((start, end)) = bounds
            && start <= end
            && end <= current.len()
            && current.is_char_boundary(start)
            && current.is_char_boundary(end)
        {
            let head = &current[..start];
            let tail = current[end..].trim_start();
            let inserted_end = start + replacement.len() + 1;
            if tail.is_empty() {
                (format!("{head}{replacement} "), inserted_end)
            } else {
                (format!("{head}{replacement} {tail}"), inserted_end)
            }
        } else {
            let sep = if current.is_empty() || current.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let out = format!("{current}{sep}{replacement} ");
            let pos = out.len();
            (out, pos)
        };
        if let Some(cmd) = replacement.strip_prefix('/') {
            self.autocomplete_usage.record_slash(cmd);
            self.autocomplete_usage.save();
        } else if let Some(file) = replacement.strip_prefix('@') {
            self.autocomplete_usage.record_file(file);
            self.autocomplete_usage.save();
        }
        self.autocomplete = None;
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        self.inline_ghost_suggestion = self.compute_inline_ghost_suggestion(&next, next_cursor);
        cx.notify();
    }

    // --- History import ---
    pub(in crate::app) fn open_import_history(&mut self, cx: &mut Context<Self>) {
        self.active_modal = Some(ActiveModal::ImportHistory);
        self.history_loading = true;
        cx.notify();
        let task = cx.background_spawn(async move { history::list_recent_conversations(12) });
        cx.spawn(async move |weak_self, cx| {
            let items = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.history_items = items;
                this.history_loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn import_conversation(&mut self, item: ImportedConversation, cx: &mut Context<Self>) {
        let thread_id = ThreadId::new();
        let cwd = item
            .working_dir
            .clone()
            .filter(|p| p.exists())
            .unwrap_or_else(|| self.working_dir.clone());
        let mut turns = Vec::with_capacity(item.turns.len());
        let model_label = self
            .available_models()
            .into_iter()
            .find(|model| model.kind == item.kind && !model.id.is_empty())
            .map(|m| m.label)
            .unwrap_or_else(|| item.kind.display_name().to_string());

        for t in item.turns {
            let tid = self.alloc_turn_id();
            let (user_text, markdown_text) = if t.is_user {
                (t.text, String::new())
            } else {
                (String::new(), t.text)
            };
            let md = cx.new(|cx| TextViewState::markdown(&markdown_text, cx));
            turns.push(ChatTurn {
                id: tid,
                is_user: t.is_user,
                user_text,
                attachments: Vec::new(),
                kind: item.kind,
                model_label: model_label.clone(),
                working_dir: cwd.clone(),
                status: AgentStatus::Completed,
                status_reason: None,
                thinking_text: String::new(),
                show_thinking: false,
                analyzed_files: Vec::new(),
                show_analyzed: false,
                modified_files: Vec::new(),
                show_diffs: false,
                frozen_markdown: (!markdown_text.is_empty()).then(|| gpui::SharedString::from(markdown_text.clone())),
                markdown_text,
                markdown_state: md,
                ansi_parser: AnsiParser::new(),
                ansi_lines: Vec::new(),
                show_raw: false,
                tools: Vec::new(),
                process_logs: Vec::new(),
                show_tools: false,
                usage: UsageTotals::default(),
                error_text: None,
                cached_image_paths: Vec::new(),
                task_plan: None,
                show_tasks: true,
                compacted_note: None,
            });
        }
        if turns.is_empty() {
            let tid = self.alloc_turn_id();
            let note = format!(
                "*Conversación de Antigravity lista para continuar (`{}`). Escribe abajo tu siguiente mensaje.*",
                &item.session_id.chars().take(8).collect::<String>()
            );
            let md = cx.new(|cx| TextViewState::markdown(&note, cx));
            turns.push(ChatTurn {
                id: tid,
                is_user: false,
                user_text: String::new(),
                attachments: Vec::new(),
                kind: item.kind,
                model_label: model_label.clone(),
                working_dir: cwd.clone(),
                status: AgentStatus::Completed,
                status_reason: None,
                thinking_text: String::new(),
                show_thinking: false,
                analyzed_files: Vec::new(),
                show_analyzed: false,
                modified_files: Vec::new(),
                show_diffs: false,
                frozen_markdown: Some(gpui::SharedString::from(note.clone())),
                markdown_text: note,
                markdown_state: md,
                ansi_parser: AnsiParser::new(),
                ansi_lines: Vec::new(),
                show_raw: false,
                tools: Vec::new(),
                process_logs: Vec::new(),
                show_tools: false,
                usage: UsageTotals::default(),
                error_text: None,
                cached_image_paths: Vec::new(),
                task_plan: None,
                show_tasks: true,
                compacted_note: None,
            });
        }

        let mut cli_sessions = [None, None, None, None];
        let mut cli_synced_turns = [0, 0, 0, 0];
        let slot = kind_slot(item.kind);
        cli_sessions[slot] = Some(item.session_id);
        cli_synced_turns[slot] = turns.len();

        self.ensure_project_open(&cwd);
        self.threads.insert(
            0,
            ChatThread {
                id: thread_id,
                title: item.title,
                working_dir: cwd.clone(),
                turns,
                active_run_id: None,
                active_turn_ix: None,
                interrupting: false,
                last_kind: item.kind,
                last_model_label: model_label,
                model_selection: None,
                permission_profile: PermissionProfile::AcceptEdits,
                cli_sessions,
                cli_synced_turns,
                cli_epoch_start: [0, 0, 0, 0],
                cli_epoch_lean: [false; 4],
                compact_pending: false,
                draft_text: String::new(),
                draft_attachments: Vec::new(),
                cached_images: Vec::new(),
                queue_paused: false,
                queued_prompts: Vec::new(),
                auto_resume_at: None,
                auto_resume_prompt: None,
                usage: UsageTotals::default(),
                quota: None,
                pinned: false,
                is_assistant_bot: false,
                pinned_rules: Vec::new(),
                worktree: None,
                needs_attention: None,
                action_plan: None,
                action_plan_collapsed: false,
                marathon: None,
                compaction_anchor: None,
                epoch_base_sha: None,
                anchor_refresh_in_flight: false,
            },
        );
        self.working_dir = cwd;
        self.active_thread = Some(thread_id);
        self.active_modal = None;
        self.refresh_workspace_entries(cx);
        self.save_workspace_snapshot();
        self.scroll_chat_to_bottom();
        cx.notify();
    }
}

/// Strips `prefix` from `text` using Unicode case-insensitive matching, always slicing on
/// verified UTF-8 character boundaries of `text` (never panics on uppercase/Unicode length changes).
pub(in crate::app) fn strip_prefix_case_insensitive<'a>(
    text: &'a str,
    prefix: &str,
) -> Option<&'a str> {
    let p_folded: Vec<char> = prefix.chars().flat_map(char::to_lowercase).collect();
    if p_folded.is_empty() {
        return Some(text);
    }
    let mut matched = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            if matched >= p_folded.len() || p_folded[matched] != lc {
                return None;
            }
            matched += 1;
        }
        if matched == p_folded.len() {
            return text.get(byte_idx + ch.len_utf8()..);
        }
    }
    None
}

/// Returns the non-empty suffix of `candidate` after stripping `prefix` case-insensitively.
pub(in crate::app) fn strip_prefix_case_insensitive_suffix(
    candidate: &str,
    prefix: &str,
) -> Option<String> {
    strip_prefix_case_insensitive(candidate, prefix)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Puntuación fuzzy en Rust puro (`<0.2ms` sobre 1200 archivos): prefijo exacto > nombre base >
/// iniciales de segmento (`dh` -> `delegate_handler.rs`) > subcadena > subsecuencia ordenada.
pub(in crate::app) fn fuzzy_match_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(10);
    }
    let cand = candidate.to_lowercase();
    if cand == q {
        return Some(240);
    }
    if cand.starts_with(&q) {
        return Some(190 - (cand.chars().count().min(60) as i32) / 4);
    }
    let basename = cand.rsplit(['/', '\\']).next().unwrap_or(&cand);
    if basename.starts_with(&q) {
        return Some(170 - (basename.chars().count().min(50) as i32) / 4);
    }
    if let Some(pos) = basename.find(&q) {
        return Some(135 - pos.min(40) as i32);
    }
    if let Some(pos) = cand.find(&q) {
        return Some(105 - (pos.min(60) as i32) / 2);
    }

    let q_chars: Vec<char> = q.chars().collect();
    let c_chars: Vec<char> = cand.chars().collect();
    let mut qi = 0usize;
    let mut score: i32 = 40;
    let mut prev_match: Option<usize> = None;
    for (ci, &cc) in c_chars.iter().enumerate() {
        if qi < q_chars.len() && cc == q_chars[qi] {
            let is_boundary = ci == 0
                || matches!(c_chars[ci - 1], '/' | '\\' | '_' | '-' | '.' | ' ');
            if is_boundary {
                score += 18;
            }
            if prev_match == Some(ci.saturating_sub(1)) {
                score += 10;
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }
    (qi == q_chars.len()).then_some(score - (c_chars.len().min(80) as i32) / 5)
}
