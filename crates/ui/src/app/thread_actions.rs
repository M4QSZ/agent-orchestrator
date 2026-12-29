// cockpit-size: Las acciones de hilo comparten los identificadores y los cierres GPUI de enrutamiento de comandos.
//! Acciones de hilo: envío de prompts, citas de código, rollback, nuevos chats y cola.

use super::*;

fn restore_quote_content(quote: &mut attachments::CodeQuote) -> bool {
    let Ok(fresh) = attachments::quote_file_range(
        Path::new(""), &quote.path.to_string_lossy(), quote.start_line, quote.end_line,
    ) else { return false; };
    if fresh.start_line != quote.start_line || fresh.end_line != quote.end_line || fresh.hash != quote.hash {
        return false;
    }
    quote.content = fresh.content;
    quote.stale = false;
    true
}

#[test]
fn draft_quote_reload_requires_exact_unchanged_source() {
    let root = std::env::temp_dir();
    let name = format!("quote-{}.rs", ThreadId::new());
    let path = root.join(&name);
    std::fs::write(&path, "first\nprivate sample").unwrap();
    let saved = attachments::quote_file_range(&root, &name, 2, 2).unwrap();
    let data = serde_json::to_string(&saved).unwrap();
    assert!(!data.contains("private sample"));
    let mut restored: attachments::CodeQuote = serde_json::from_str(&data).unwrap();
    assert!(restore_quote_content(&mut restored));
    assert_eq!(restored, saved);
    std::fs::write(&path, "first\nchanged").unwrap();
    assert!(!restore_quote_content(&mut restored));
    std::fs::remove_file(path).unwrap();
    assert!(!restore_quote_content(&mut restored));
}

fn should_redirect_missing_dir_to_general(
    simple_mode: bool,
    dir: &Path,
    open_projects: &[PathBuf],
) -> bool {
    if !simple_mode || is_general_chat_dir(dir) || usable_working_dir(dir) {
        return false;
    }
    // Never silently hijack an explicitly tracked project folder into general-chats when missing on disk.
    !open_projects.iter().any(|p| p == dir)
}

#[test]
fn simple_mode_never_hijacks_tracked_missing_project_to_general_chats() {
    let missing = std::env::temp_dir().join(format!("cockpit-missing-{}", ThreadId::new()));
    assert!(!missing.exists());
    let tracked = vec![missing.clone()];
    assert!(!should_redirect_missing_dir_to_general(true, &missing, &tracked));
    assert!(should_redirect_missing_dir_to_general(true, &missing, &[]));
    assert!(!should_redirect_missing_dir_to_general(false, &missing, &[]));
}

impl AgentCockpitApp {
    pub(in crate::app) fn add_code_quote(&mut self, spec: &str, cx: &mut Context<Self>) {
        let Some((file, start, end)) = attachments::parse_quote_spec(spec) else {
            self.attach_notice = Some(crate::i18n::t("Invalid format. Use /citar file:L10-L25", "Formato inválido. Usa /citar archivo:L10-L25").into());
            cx.notify();
            return;
        };
        let root = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        match attachments::quote_file_range(&root, &file, start, end) {
            Ok(quote) => {
                if !self.code_quotes.iter().any(|q| {
                    q.path == quote.path
                        && q.start_line == quote.start_line
                        && q.end_line == quote.end_line
                }) {
                    self.attach_notice = Some(crate::i18n::format_text!(
                        "Quote added · {} (~{} tok · #{})",
                        "Cita añadida: {} (~{} tok · #{})",
                        quote.label(),
                        quote.estimated_tokens(),
                        quote.hash
                    ));
                    self.code_quotes.push(quote);
                    self.schedule_draft_write(false, cx);
                } else {
                    self.attach_notice = Some(crate::i18n::format_text!("Quote already attached · {}", "Cita ya adjunta: {}", quote.label()));
                }
            }
            Err(err) => {
                self.attach_notice = Some(err);
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn refresh_code_quote(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(old) = self.code_quotes.get(index).cloned() else {
            return;
        };
        let root = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        match attachments::quote_file_range(
            &root,
            &old.path.to_string_lossy(),
            old.start_line,
            old.end_line,
        ) {
            Ok(fresh) => {
                self.code_quotes[index] = fresh;
                self.schedule_draft_write(false, cx);
                self.attach_notice = Some(crate::i18n::format_text!("Quote updated · {}", "Cita actualizada: {}", old.label()));
            }
            Err(err) => {
                self.attach_notice = Some(err);
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn rollback_and_edit_last_turn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_submit_draft() || self.pending_attachments != 0 || self.editing_queue_item().is_some() {
            return;
        }
        let Some(thread) = self.active_thread_ref() else {
            self.attach_notice = Some(crate::i18n::t("No active chat to undo.", "No hay un chat activo para deshacer.").into());
            cx.notify();
            return;
        };
        let tid = thread.id;
        let dir = thread.working_dir.clone();
        if self.threads.iter().any(|t| t.working_dir == dir && t.is_running()) {
            self.attach_notice = Some(crate::i18n::t("Wait for the current turn to finish before undoing.", "Espera a que termine el turno actual antes de deshacer.").into());
            cx.notify();
            return;
        }
        let Some(last_user_ix) = thread.turns.iter().rposition(|t| t.is_user) else {
            self.attach_notice = Some(crate::i18n::t("No user message to recover.", "No hay un turno de usuario para recuperar.").into());
            cx.notify();
            return;
        };
        let raw_prompt = thread.turns[last_user_ix].user_text.clone();
        let recovered_text = attachments::split_attachment_summary(&raw_prompt)
            .map(|(msg, _)| msg.to_string())
            .unwrap_or(raw_prompt);
        let recovered_attachments = thread.turns[last_user_ix].attachments.clone();
        let undo_model_key = thread.turns[last_user_ix..]
            .iter()
            .rev()
            .find(|t| !t.is_user)
            .map(|t| format!("{} · {}", kind_short(t.kind), t.model_label))
            .unwrap_or_else(|| format!("{} · {}", kind_short(thread.last_kind), thread.last_model_label));
        let undo_hunks: u32 = thread.turns[last_user_ix..]
            .iter()
            .filter(|t| !t.is_user)
            .map(|t| t.modified_files.len() as u32)
            .sum();
        let undo_project = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let undo_preview = clip_chars(&recovered_text, 160);
        let thread_key = tid.to_string();
        let has_cp = orchestrator_runtime::checkpoints::has_pending(&thread_key);

        if has_cp {
            let turn_ids: Vec<_> = thread.turns.iter().map(|turn| turn.id).collect();
            let draft = self.prompt_input.read(cx).value().to_string();
            let files: Vec<_> = self.attachments.iter().map(|file| file.path.clone()).collect();
            let quotes = self.code_quotes.clone();
            self.attach_notice = Some(crate::i18n::t("Restoring the Git checkpoint and recovering the prompt…", "Restaurando checkpoint Git y recuperando prompt…").into());
            cx.notify();
            let window_handle = window.window_handle();
            cx.spawn(async move |weak, cx| {
                let res = cx
                    .background_executor()
                    .spawn(async move { orchestrator_runtime::checkpoints::undo(&thread_key, true) })
                    .await;
                let _ = cx.update_window(window_handle, |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        match res {
                            Ok(msg) => {
                                // The checkpoint operation already finished. Never truncate a
                                // changed conversation or replace a different live draft.
                                if !this.can_submit_draft()
                                    || this.editing_queue_item().is_some()
                                    || !this.active_thread_ref().is_some_and(|t| t.matches_undo_target(tid, &dir, &turn_ids))
                                    || this.pending_attachments != 0
                                    || this.prompt_input.read(cx).value().as_ref() != draft.as_str()
                                    || !this.attachments.iter().map(|file| &file.path).eq(files.iter())
                                    || this.code_quotes != quotes
                                {
                                    this.attach_notice = Some(crate::i18n::t(
                                        "Checkpoint restored. The chat or draft changed, so the messages were kept.",
                                        "Se restauró el punto de control. El chat o borrador cambió y se conservaron los mensajes.",
                                    ).into());
                                    cx.notify();
                                    return;
                                }
                                let now_ts = chrono::Utc::now().timestamp();
                                let df = orchestrator_runtime::telemetry::TelemetryEvent::DiffFeedback {
                                    ts_utc: now_ts,
                                    model_key: undo_model_key.clone(),
                                    accepted: false,
                                    hunks: undo_hunks.max(1),
                                };
                                let ev = orchestrator_runtime::telemetry::EvalCase {
                                    ts_utc: now_ts,
                                    project: undo_project.clone(),
                                    model_key: undo_model_key.clone(),
                                    category: "UserUndo".into(),
                                    prompt_preview: undo_preview.clone(),
                                    error_summary: "Usuario deshizo checkpoint y editó el último turno".into(),
                                };
                                this.telemetry_events.push(df.clone());
                                this.eval_cases.push(ev.clone());
                                std::thread::spawn(move || {
                                    orchestrator_runtime::telemetry::append_event(&df);
                                    orchestrator_runtime::telemetry::append_eval_case(&ev);
                                });
                                if let Some(t) = this.threads.iter_mut().find(|x| x.id == tid) {
                                    t.turns.truncate(last_user_ix);
                                    for synced in &mut t.cli_synced_turns {
                                        *synced = (*synced).min(t.turns.len());
                                    }
                                    t.refresh_cached_images();
                                }
                                this.prompt_input.update(cx, |i, cx| {
                                    i.set_value(recovered_text.clone(), window, cx);
                                    i.focus(window, cx);
                                });
                                this.attachments = recovered_attachments.clone();
                                this.attach_notice = Some(crate::i18n::format_text!("Undone and ready to edit · {msg}", "Deshecho y listo para editar · {msg}"));
                                this.save_workspace_snapshot();
                            }
                            Err(err) => {
                                this.attach_notice = Some(crate::i18n::format_text!("Could not restore the checkpoint. {err}", "No se restauró checkpoint: {err}"));
                            }
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
        } else {
            // No Git checkpoint (e.g. read-only turn or non-git project): still recover prompt cleanly.
            let now_ts = chrono::Utc::now().timestamp();
            let ev = orchestrator_runtime::telemetry::EvalCase {
                ts_utc: now_ts,
                project: undo_project,
                model_key: undo_model_key.clone(),
                category: "UserUndo".into(),
                prompt_preview: undo_preview,
                error_summary: "Usuario revirtió el último turno al borrador".into(),
            };
            self.eval_cases.push(ev.clone());
            let df_opt = (undo_hunks > 0).then(|| {
                let df = orchestrator_runtime::telemetry::TelemetryEvent::DiffFeedback {
                    ts_utc: now_ts,
                    model_key: undo_model_key,
                    accepted: false,
                    hunks: undo_hunks,
                };
                self.telemetry_events.push(df.clone());
                df
            });
            std::thread::spawn(move || {
                if let Some(df) = df_opt {
                    orchestrator_runtime::telemetry::append_event(&df);
                }
                orchestrator_runtime::telemetry::append_eval_case(&ev);
            });
            if let Some(t) = self.threads.iter_mut().find(|x| x.id == tid) {
                t.turns.truncate(last_user_ix);
                for synced in &mut t.cli_synced_turns {
                    *synced = (*synced).min(t.turns.len());
                }
                t.refresh_cached_images();
            }
            self.prompt_input.update(cx, |i, cx| {
                i.set_value(recovered_text, window, cx);
                i.focus(window, cx);
            });
            self.attachments = recovered_attachments;
            self.attach_notice = Some(crate::i18n::t("Restored the message to drafts. No pending Git changes.", "Turno revertido al borrador (sin cambios Git pendientes).").into());
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn send_diff_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.diff_line_comments.is_empty() {
            return;
        }
        let mut lines = vec![
            "Revisión de cambios (corrige estos puntos en un solo turno):".to_string(),
        ];
        for (file, line_no, note) in self.diff_line_comments.drain(..) {
            lines.push(format!("- `{file}:L{line_no}`: {note}"));
        }
        self.diff_comment_target = None;
        let prompt = lines.join("\n");
        self.quick_send(&prompt, window, cx);
    }

    pub(in crate::app) fn switch_to_thread(
        &mut self,
        tid: ThreadId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.threads.iter().any(|t| t.id == tid && self.visible_chat(t) && !t.is_trashed()) {
            return;
        }
        self.reset_timeline_hover();
        if self.active_thread != Some(tid) {
            self.timeline_selection.reset();
            crate::chat_clipboard::clear_text_selection(window, cx);
        }
        let was_in_hub = self.project_hub_dir.take().is_some();
        if self.active_thread == Some(tid) && !was_in_hub {
            if self.active_modal.is_some() {
                self.active_modal = None;
                cx.notify();
            }
            return;
        }
        self.active_modal = None;
        let prev_tid = self.active_thread;
        self.store_current_draft_before_switch(cx);
        if let Some(prev) = prev_tid {
            if let Some(prev_th) = self.threads.iter_mut().find(|x| x.id == prev) {
                if prev_th.active_run_id.is_none() {
                    for turn in &mut prev_th.turns {
                        turn.freeze_closed_turn(true);
                        turn.evict_heavy_ui_state();
                    }
                }
            }
        }
        self.active_thread = Some(tid);
        orchestrator_runtime::ui_sounds::play(
            orchestrator_runtime::ui_sounds::SoundCue::ChatSwitch,
        );
        desktop_pet::status::acknowledge(cx, tid);
        self.media_view = None;
        self.media_visible_limit = media_panel::MEDIA_PAGE_SIZE;
        self.media_favorites_only = false;
        self.handoff_preview_open = false;
        self.handoff_disabled_sections.clear();
        if let Some(th) = self.threads.iter_mut().find(|x| x.id == tid) {
            th.needs_attention = None;
            let dir = th.working_dir.clone();
            self.ensure_project_open(&dir);
            self.reveal_project_in_sidebar(&dir);
            if self.working_dir != dir {
                self.working_dir = dir;
                self.refresh_workspace_entries(cx);
            }
        }
        self.ensure_thread_images_indexed_async(tid, cx);
        self.sync_thread_plan_from_tasks_jsonl_async(tid, cx);
        self.sync_tray_attention_badge();
        self.restore_draft_into_input(window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Offloads `.cockpit/tasks.jsonl` metadata + parse off the UI thread so switching threads,
    /// tool activity bursts, and turn completions never stall GPUI on disk I/O.
    pub(in crate::app) fn sync_thread_plan_from_tasks_jsonl_async(
        &mut self,
        tid: ThreadId,
        cx: &mut Context<Self>,
    ) {
        let Some((working_dir, has_plan)) = self.threads.iter().find(|t| t.id == tid).and_then(|t| {
            if t.permission_profile == PermissionProfile::SafeReadOnly {
                return None;
            }
            Some((
                t.working_dir.clone(),
                t.action_plan.as_ref().is_some_and(|p| !p.is_empty()),
            ))
        }) else {
            return;
        };
        let path = working_dir.join(".cockpit").join("tasks.jsonl");
        let cached_mtime = self.tasks_jsonl_mtimes.get(&(tid, path.clone())).copied();
        cx.spawn(async move |weak, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    let meta = std::fs::metadata(&path).ok()?;
                    let mtime = meta.modified().ok()?;
                    if cached_mtime == Some(mtime) && has_plan {
                        return None;
                    }
                    let disk_plan = read_tasks_jsonl_for_thread(&working_dir, tid);
                    Some((path, mtime, disk_plan))
                })
                .await;
            let Some((path, mtime, disk_plan)) = loaded else {
                return;
            };
            let _ = weak.update(cx, |this, cx| {
                this.tasks_jsonl_mtimes.insert((tid, path), mtime);
                let Some(disk_plan) = disk_plan else {
                    return;
                };
                if let Some(th) = this.threads.iter_mut().find(|t| t.id == tid) {
                    let had_plan = th.action_plan.as_ref().is_some_and(|p| !p.is_empty());
                    if th.action_plan.as_ref() != Some(&disk_plan) {
                        th.action_plan = Some(disk_plan);
                        if !had_plan {
                            th.action_plan_collapsed = false;
                        }
                        if this.active_thread == Some(tid) {
                            cx.notify();
                        }
                    }
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.active_modal = None;
        self.project_hub_dir = None;
        self.store_current_draft_before_switch(cx);
        if self.spaces.current().mode.is_simple()
            || !self.in_space(&self.working_dir)
            || should_redirect_missing_dir_to_general(
                self.simple_mode,
                &self.working_dir,
                &self.open_projects,
            )
        {
            self.working_dir = self.space_chat_dir();
        } else if !is_general_chat_dir(&self.working_dir) && !usable_working_dir(&self.working_dir) {
            self.attach_notice = Some(unavailable_project(crate::i18n::current()).into());
        }
        self.active_thread = None;
        orchestrator_runtime::ui_sounds::play(
            orchestrator_runtime::ui_sounds::SoundCue::ChatCreate,
        );
        self.composer_dock_anim_at = None;
        self.welcome_scroll.set_offset(gpui::point(px(0.), px(0.)));
        let cur_dir = self.working_dir.clone();
        self.apply_project_defaults_for_new_chat(&cur_dir);
        self.media_view = None;
        self.autocomplete = None;
        self.restore_draft_into_input(window, cx);
        self.prompt_input.update(cx, |i, cx| i.focus(window, cx));
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn new_chat_in_folder(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.active_modal = None;
        self.project_hub_dir = None;
        self.store_current_draft_before_switch(cx);
        self.ensure_project_open(&dir);
        self.working_dir = dir.clone();
        self.reveal_project_in_sidebar(&dir);
        if !is_general_chat_dir(&dir) && !usable_working_dir(&dir) {
            self.attach_notice = Some(unavailable_project(crate::i18n::current()).into());
        }
        self.active_thread = None;
        orchestrator_runtime::ui_sounds::play(
            orchestrator_runtime::ui_sounds::SoundCue::ChatCreate,
        );
        self.composer_dock_anim_at = None;
        self.welcome_scroll.set_offset(gpui::point(px(0.), px(0.)));
        self.apply_project_defaults_for_new_chat(&dir);
        self.media_view = None;
        self.autocomplete = None;
        self.refresh_workspace_entries(cx);
        self.restore_draft_into_input(window, cx);
        self.prompt_input.update(cx, |i, cx| i.focus(window, cx));
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn add_project_folder_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Añadir proyecto abierto para agrupar conversaciones".into()),
        });
        let w_input = self.prompt_input.clone();
        let _ = window;
        cx.spawn(async move |weak_self, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = weak_self.update(cx, |this, cx| {
                    this.ensure_project_open(&dir);
                    if !this.in_space(&dir) {
                        this.attach_notice = Some(crate::i18n::t("This project belongs to another space.", "Este proyecto pertenece a otro espacio.").into());
                        cx.notify();
                        return;
                    }
                    this.working_dir = dir.clone();
                    this.reveal_project_in_sidebar(&dir);
                    this.active_thread = None;
                    this.refresh_workspace_entries(cx);
                    this.save_workspace_snapshot();
                    cx.notify();
                });
            }
            let _ = w_input;
        })
        .detach();
    }

    fn with_draft_quotes(&mut self, mut final_text: String, cx: &mut Context<Self>) -> Option<String> {
        // Verify exact code quote hashes before sending to catch drifted lines.
        if !self.code_quotes.is_empty() {
            let mut newly_stale: Vec<String> = Vec::new();
            for quote in &mut self.code_quotes {
                if quote.content.is_empty() {
                    // A restored chip carries no code. Only load the exact original range.
                    if !restore_quote_content(quote) {
                        quote.stale = true;
                        self.attach_notice = Some(crate::i18n::t(
                            "The saved quote changed or is missing. Refresh or remove it before sending.",
                            "La cita guardada cambió o falta. Actualízala o quítala antes de enviar.",
                        ).into());
                        cx.notify();
                        return None;
                    }
                }
                if !quote.stale {
                    match attachments::verify_quote_freshness(quote) {
                        Ok(true) => {}
                        Ok(false) | Err(_) => {
                            quote.stale = true;
                            newly_stale.push(quote.label());
                        }
                    }
                }
            }
            if !newly_stale.is_empty() {
                self.attach_notice = Some(crate::i18n::format_text!(
                    "⚠ {} changed on disk. Click Refresh on the chip or send again to confirm.",
                    "⚠ {} cambió en disco. Pulsa Actualizar en el chip o reenvía para confirmar.",
                    newly_stale.join(", ")
                ));
                cx.notify();
                return None;
            }
            let quotes_block = self
                .code_quotes
                .iter()
                .map(attachments::format_quote_for_prompt)
                .collect::<Vec<_>>()
                .join("\n\n");
            final_text = format!("{quotes_block}\n\n{final_text}");
        }
        Some(final_text)
    }

    pub(in crate::app) fn submit_prompt(&mut self, interrupt: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_submit_draft() || self.pending_attachments != 0
            || (interrupt && self.active_thread_ref().is_some_and(|thread| thread.interrupting))
        {
            return;
        }
        let text = self.prompt_input.read(cx).value().to_string();
        let trimmed = text.trim().to_string();
        if let Some((q_tid, q_ix)) = self.editing_queue_item() {
            if self.active_thread != Some(q_tid) || trimmed.is_empty() {
                return;
            }
            let Some(text) = self.with_draft_quotes(trimmed, cx) else { return; };
            let edit = self.composers.edits.get(q_tid);
            let saved = self.threads.iter_mut().find(|t| t.id == q_tid).is_some_and(|thread| {
                edit.is_some_and(|edit| edit.matches(&thread.queued_prompts))
                    && thread.update_queued_draft(q_ix, text, &mut self.attachments)
            });
            if !saved {
                self.attach_notice = Some(crate::i18n::t(
                    "The queued message changed. Copy your edits before cancelling.",
                    "El mensaje en cola cambió. Copia tus cambios antes de cancelar.",
                ).into());
                cx.notify();
                return;
            }
            self.finish_queue_edit(false, window, cx);
            // If the active turn finished while the user was editing, send the updated
            // queued message right away now that editing is complete.
            let ready_to_resume = self.threads.iter().find(|x| x.id == q_tid).is_some_and(|t| {
                !t.is_running()
                    && !t.queue_paused
                    && t.auto_resume_at.is_none()
                    && !t.queued_prompts.is_empty()
            });
            if ready_to_resume {
                self.pop_and_run_next_queued(q_tid, cx);
            } else {
                self.save_workspace_snapshot();
                cx.notify();
            }
            return;
        }
        if trimmed.is_empty() && self.attachments.is_empty() && self.code_quotes.is_empty() {
            return;
        }
        let final_text = if trimmed.is_empty() {
            if !self.code_quotes.is_empty() {
                "Revisa las citas de código adjuntas.".to_string()
            } else {
                "Analiza las imágenes o archivos adjuntos.".to_string()
            }
        } else {
            trimmed
        };
        if self.execute_slash(&final_text, window, cx) {
            self.autocomplete_usage.record_slash_phrase(&final_text);
            self.autocomplete_usage.save_async();
            return;
        }
        if let Some(tid) = self.active_thread
            && self.active_thread_ref().is_some_and(|t| !usable_working_dir(&t.working_dir))
        {
            let is_simple_space = self.spaces.current().mode.is_simple();
            let thread_dir = self
                .active_thread_ref()
                .map(|t| t.working_dir.clone())
                .unwrap_or_default();
            if is_general_chat_dir(&thread_dir) {
                let _ = std::fs::create_dir_all(&thread_dir);
            }
            let still_unusable = self
                .active_thread_ref()
                .is_some_and(|t| !usable_working_dir(&t.working_dir));
            if still_unusable && is_simple_space {
                let fallback = self.space_chat_dir();
                if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
                    th.working_dir = fallback.clone();
                }
                self.working_dir = fallback;
            } else if still_unusable {
                self.attach_notice = Some(unavailable_project(crate::i18n::current()).into());
                cx.notify();
                return;
            }
        }
        // Modo Juego / Offload: `self.game_mode` stays synced via `/juego`, settings IPC, and
        // background ticks (no synchronous disk read on the UI thread when sending a prompt).
        if self.game_mode
            && self.game_mode_routing.any_scope_enabled()
            && self.coordinating()
            && let Some(peer) = self
                .game_mode_routing
                .target_peer_id
                .as_deref()
                .and_then(|id| self.peers.peers.iter().find(|p| p.id == id))
                .or_else(|| self.peers.peers.iter().find(|p| p.trusted))
                .or_else(|| self.peers.peers.first())
                .cloned()
        {
            // Remote Game mode accepts plain text only. Keep local material
            // in the original draft rather than submitting a partial request.
            if !self.attachments.is_empty() || !self.code_quotes.is_empty() {
                self.attach_notice = Some(crate::i18n::t(
                    "Game mode only sends text. Turn it off to send files or code quotes.",
                    "El modo Juego solo envía texto. Desactívalo para enviar archivos o citas de código.",
                ).into());
                cx.notify();
                return;
            }
            let project_name = self
                .active_thread_ref()
                .map(|t| t.working_dir.clone())
                .unwrap_or_else(|| self.working_dir.clone())
                .file_name()
                .map(|n| n.to_string_lossy().to_string());
            let prompt_body = final_text.clone();
            let target_thread = self
                .peers
                .live
                .get(&peer.id)
                .and_then(|l| l.state.as_ref())
                .and_then(|s| s.active.clone())
                .unwrap_or_else(|| AgentId::new().to_string());
            let prof = peer.trusted.then_some(self.current_access());
            self.prompt_input.update(cx, |i, cx| {
                i.set_value("", window, cx);
                i.focus(window, cx);
            });
            self.draft_was_empty = true;
            let peer_label = peer.label.clone();
            self.prompt_opt_notice = Some(crate::i18n::format_text!("Game mode · Sending task to {peer_label}…", "Modo Juego: enviando tarea a {peer_label}…"));
            cx.notify();
            cx.spawn(async move |weak, cx| {
                let res = cx
                    .background_executor()
                    .spawn(async move {
                        orchestrator_runtime::remote_client::send_prompt(
                            &peer,
                            AgentId::from_uuid_str(&target_thread).unwrap_or_else(AgentId::new),
                            &prompt_body,
                            project_name.as_deref(),
                            prof,
                        )
                    })
                    .await;
                let _ = weak.update(cx, |this, cx| {
                    this.prompt_opt_notice = Some(match res {
                        Ok(_) => format!("Modo Juego: tarea delegada a {peer_label} (tu PC sigue libre)."),
                        Err(e) => format!("Modo Juego: no se pudo enviar a {peer_label}: {e}"),
                    });
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        let Some(final_text) = self.with_draft_quotes(final_text, cx) else { return; };
        if self.active_thread.is_none() && !usable_working_dir(&self.working_dir) {
            if is_general_chat_dir(&self.working_dir) {
                let _ = std::fs::create_dir_all(&self.working_dir);
            }
            if !usable_working_dir(&self.working_dir) {
                if self.spaces.current().mode.is_simple()
                    || should_redirect_missing_dir_to_general(
                        self.simple_mode,
                        &self.working_dir,
                        &self.open_projects,
                    )
                {
                    self.working_dir = self.space_chat_dir();
                } else if !is_general_chat_dir(&self.working_dir)
                    && self.open_projects.contains(&self.working_dir)
                {
                    self.attach_notice = Some(unavailable_project(crate::i18n::current()).into());
                    cx.notify();
                    return;
                } else {
                    self.attach_notice = Some(crate::i18n::t("Open a project folder with the Project button before sending.", "Abre una carpeta de proyecto con el botón Proyecto antes de enviar.").into());
                    cx.notify();
                    return;
                }
            }
        }
        self.launch_message(final_text, interrupt, window, cx);
    }


    pub(in crate::app) fn show_command_queue(&mut self, cx: &mut Context<Self>) {
        use orchestrator_runtime::resource_guard;
        let owner = self.active_thread.map(|id| id.to_string());
        let rows = resource_guard::jobs_for_thread(owner.as_deref()).into_iter().rev().take(8).map(|job|
            format!("{} · {}\n{}\n{}", job.state, job.command, job.id, clip_chars(&job.output, 2500)))
            .collect::<Vec<_>>().join("\n\n");
        self.command_result(format!("{}\n\n{}", resource_guard::snapshot().label(), rows), cx);
    }

    pub(in crate::app) fn command_result(&mut self, text: String, cx: &mut Context<Self>) {
        self.command_output = text;
        self.active_modal = Some(ActiveModal::Commands);
        cx.notify();
    }

    pub(in crate::app) fn render_commands(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_3()
            .child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, surface, pal.hairline))
                    .child(modal_section_label("SALIDA Y COLA DE COMANDOS", muted))
                    .child(
                        div()
                            .id("command-output")
                            .max_h(crate::readability::ui_px(440.))
                            .overflow_y_scroll()
                            .font_family(crate::theme::MONO_FONT)
                            .text_size(crate::readability::ui_px(11.5))
                            .text_color(fg)
                            .whitespace_normal()
                            .children(self.command_output.lines().map(|line| div().child(line.to_string()))),
                    ),
            )
            .child(
                h_flex().gap_1p5().children(
                    [("Ayuda", "/help"), ("Estado", "/status"), ("Cambios", "/diff")]
                        .into_iter()
                        .map(|(label, command)| {
                            Button::new(label)
                                .xsmall()
                                .outline()
                                .label(label)
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    this.execute_slash(command, w, cx);
                                }))
                        }),
                ),
            )
    }

}
