//! Persistencia atómica del espacio de trabajo, borradores por hilo y atajos de atención.

use super::*;

impl AgentCockpitApp {
    pub(crate) fn save_workspace_on_close(&self, cx: &gpui::App) {
        let live_draft = self.prompt_input.read(cx).value().to_string();
        workspace_state::save_composer_draft(&live_draft);
        let mut snap = self.build_workspace_snapshot();
        if let Some(tid) = self.active_thread {
            let tid_s = tid.to_string();
            if let Some(t) = snap.threads.iter_mut().find(|t| t.id == tid_s) {
                t.draft_text = live_draft;
            }
        } else {
            snap.new_chat_draft = live_draft;
        }
        workspace_state::save_workspace_state_durable(&snap);
    }

    pub(in crate::app) fn build_app_settings_snapshot(
        &self,
    ) -> orchestrator_runtime::app_settings::AppSettingsSnapshot {
        let model = self.current_model();
        let profile = match self.current_access() {
            PermissionProfile::SafeReadOnly => "read_only",
            PermissionProfile::AcceptEdits => "accept_edits",
            PermissionProfile::FullAutoBypass => "full_access",
        };
        orchestrator_runtime::app_settings::AppSettingsSnapshot {
            simple_mode: self.simple_mode,
            simple_fast_mode: self.simple_fast_mode,
            auto_mode: self.automatic_model(),
            coordinator_mode: self.coordinator_mode,
            auto_include_go: self.auto_include_go,
            game_mode: self.game_mode,
            caveman_mode: self.caveman_mode,
            lean_mcp: self.lean_mcp,
            browser: self.browser,
            pc_control: self.pc_control,
            sidebar_open: self.sidebar_open,
            right_panel_open: self.right_panel_open,
            isolate_next_chat_worktree: self.isolate_next_chat_worktree,
            theme_preset: self.theme_preset.id().to_string(),
            theme_monochrome_accent: self.theme_monochrome_accent,
            theme_high_contrast: self.theme_high_contrast,
            theme_glass: self.theme_glass,
            theme_glass_opacity_pct: crate::theme::clamp_glass_opacity_pct(self.theme_glass_opacity_pct),
            ui_language: self.ui_language.code().to_string(),
            permission_profile: profile.to_string(),
            effort: self.current_effort().unwrap_or("auto").to_string(),
            model_id: model.id.to_string(),
            model_label: model.label.to_string(),
            active_preset_id: self.active_preset_id.clone(),
        }
    }

    pub(in crate::app) fn save_workspace_snapshot(&self) {
        self.sync_history_search();
        workspace_state::save_workspace_state_async(self.build_workspace_snapshot());
    }

    pub(super) fn persist_history_edit(&self, id: ThreadId, cx: &mut Context<Self>) {
        self.sync_history_search();
        let result = workspace_state::save_history_edit_async(self.build_workspace_snapshot(), id.to_string());
        cx.spawn(async move |view, cx| {
            if !matches!(result.recv_async().await, Ok(Ok(()))) {
                let _ = view.update(cx, |this, cx| {
                    this.attach_notice = Some(crate::i18n::t(
                        "Could not save the edited history to disk. Check free space and permissions.",
                        "No se pudo guardar el historial editado. Revisa el espacio y los permisos."
                    ).into());
                    cx.notify();
                });
            }
        }).detach();
    }

    fn sync_history_search(&self) {
        let settings_snap = self.build_app_settings_snapshot();
        workspace_state::save_app_settings_async(settings_snap);
        // Indexa el hilo activo en SQLite FTS5 en segundo plano solo cuando no está en streaming
        // y hubo cambios reales en los turnos (evita reescribir FTS5 cada 12s en disco).
        if let Some(active_id) = self.active_thread
            && let Some(th) = self.threads.iter().find(|t| t.id == active_id)
            && !th.is_running()
        {
            static LAST_FTS_FP: std::sync::OnceLock<std::sync::Mutex<HashMap<String, (usize, usize)>>> =
                std::sync::OnceLock::new();
            let tid_s = th.id.to_string();
            let total_bytes: usize = th
                .turns
                .iter()
                .map(|tu| if tu.is_user { tu.user_text.len() } else { tu.markdown_text.len() })
                .sum();
            let fp = (th.turns.len(), total_bytes);
            let changed = LAST_FTS_FP
                .get_or_init(|| std::sync::Mutex::new(HashMap::new()))
                .lock()
                .map(|mut map| {
                    if map.get(&tid_s) == Some(&fp) {
                        false
                    } else {
                        map.insert(tid_s.clone(), fp);
                        true
                    }
                })
                .unwrap_or(true);
            if changed {
                let title = th.title.clone();
                let proj = th
                    .working_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| th.working_dir.display().to_string());
                let turns: Vec<(usize, String, String)> = th
                    .turns
                    .iter()
                    .enumerate()
                    .map(|(ix, tu)| {
                        let role = if tu.is_user {
                            "Tú".to_string()
                        } else {
                            tu.model_label.clone()
                        };
                        let body = if tu.is_user {
                            tu.user_text.clone()
                        } else {
                            tu.markdown_text.clone()
                        };
                        (ix, role, body)
                    })
                    .collect();
                // Preserve save order so an older indexing job cannot resurrect
                // deleted messages after a newer one finishes.
                type IndexUpdate = (String, String, String, Vec<(usize, String, String)>);
                static INDEX: std::sync::OnceLock<std::sync::mpsc::Sender<IndexUpdate>> = std::sync::OnceLock::new();
                let writer = INDEX.get_or_init(|| {
                    let (sender, receiver) = std::sync::mpsc::channel::<IndexUpdate>();
                    std::thread::spawn(move || {
                        for (id, title, project, turns) in receiver {
                            let _ = orchestrator_runtime::memory_db::sync_thread_turns(&id, &title, &project, &turns);
                        }
                    });
                    sender
                });
                let _ = writer.send((tid_s, title, proj, turns));
            }
        }
    }

    pub(in crate::app) fn build_workspace_snapshot(&self) -> SavedWorkspaceState {
        let mut projects: Vec<String> = self
            .open_projects
            .iter()
            .filter(|p| !is_general_chat_dir(p))
            .map(|p| p.display().to_string())
            .collect();
        let active_dir_str = self.working_dir.display().to_string();
        if !is_general_chat_dir(&self.working_dir) && !projects.contains(&active_dir_str) {
            projects.insert(0, active_dir_str.clone());
        }
        let saved_threads: Vec<SavedThread> = self
            .threads
            .iter()
            .map(|t| SavedThread {
                id: t.id.to_string(),
                title: t.title.clone(),
                working_dir: t.working_dir.display().to_string(),
                last_kind: t.last_kind,
                last_model_label: t.last_model_label.clone(),
                model_selection: t.model_selection.clone(),
                permission_profile: Some(t.permission_profile),
                cli_sessions: t.cli_sessions.clone(),
                cli_synced_turns: t.cli_synced_turns,
                cli_epoch_start: t.cli_epoch_start,
                cli_epoch_lean: t.cli_epoch_lean,
                compact_pending: t.compact_pending,
                draft_text: t.draft_text.clone(),
                queue_paused: t.queue_paused,
                auto_resume_at: t.auto_resume_at,
                auto_resume_prompt: t.auto_resume_prompt.clone(),
                queued_prompts: t
                    .queued_prompts
                    .iter()
                    .map(|q| SavedQueuedPrompt {
                        text: q.text.clone(),
                        attachments: q
                            .attachments
                            .iter()
                            .map(SavedAttachment::from)
                            .collect(),
                        model_kind: q.model_kind,
                        model_id: q.model_id.clone(),
                        model_label: q.model_label.clone(),
                        effort: q.effort.map(str::to_owned),
                        routing_reason: q.routing_reason.clone(),
                    })
                    .collect(),
                usage: SavedUsageTotals {
                    input: t.usage.input,
                    output: t.usage.output,
                    cache: t.usage.cache,
                    thinking: t.usage.thinking,
                    cost: t.usage.cost,
                    has_cost: t.usage.has_cost,
                    turns: t.usage.turns,
                },
                pinned: t.pinned,
                archived: t.archived,
                archived_at: t.archived_at,
                trashed_at: t.trashed_at,
                is_assistant_bot: t.is_assistant_bot,
                pinned_rules: t.pinned_rules.clone(),
                worktree: t.worktree.clone(),
                action_plan: t.action_plan.clone(),
                action_plan_collapsed: t.action_plan_collapsed,
                marathon: t.marathon.clone(),
                compaction_anchor: t.compaction_anchor.clone(),
                epoch_base_sha: t.epoch_base_sha.clone(),
                turns: t
                    .turns
                    .iter()
                    .map(|tu| SavedTurn {
                        id: tu.id,
                        is_user: tu.is_user,
                        user_text: tu.user_text.clone(),
                        attachments: tu.attachments.iter().map(SavedAttachment::from).collect(),
                        markdown_text: tu.markdown_text.clone(),
                        kind: tu.kind,
                        model_label: tu.model_label.clone(),
                        working_dir: tu.working_dir.display().to_string(),
                        was_active: tu.status.is_active(),
                        thinking_text: tu.thinking_text.clone(),
                        analyzed_files: tu.analyzed_files.clone(),
                        modified_files: tu
                            .modified_files
                            .iter()
                            .map(|m| SavedModifiedFile {
                                path: m.path.clone(),
                                snippet: m.snippet.clone(),
                            })
                            .collect(),
                        tools: tu.tools.clone(),
                        usage: SavedUsageTotals {
                            input: tu.usage.input,
                            output: tu.usage.output,
                            cache: tu.usage.cache,
                            thinking: tu.usage.thinking,
                            cost: tu.usage.cost,
                            has_cost: tu.usage.has_cost,
                            turns: tu.usage.turns,
                        },
                        error_text: tu.error_text.clone(),
                        task_plan: tu.task_plan.clone(),
                        starred: tu.starred,
                    })
                    .collect(),
            })
            .collect();

        SavedWorkspaceState {
            open_projects: projects,
            project_sections: self.project_sections.clone(),
            active_working_dir: active_dir_str,
            active_thread_id: self.active_thread.map(|id| id.to_string()),
            collapsed_folders: self
                .collapsed_folders
                .iter()
                .map(|p| p.display().to_string())
                .collect(),
            new_chat_draft: self.new_chat_draft.clone(),
            selected_model_ix: self.selected_model_ix,
            new_chat_model: Some(self.new_chat_selection()),
            auto_mode: self.auto_mode,
            coordinator_mode: self.coordinator_mode,
            auto_include_go: self.auto_include_go,
            simple_mode: self.simple_mode,
            simple_fast_mode: self.simple_fast_mode,
            enter_starts_new_line: self.enter_starts_new_line,
            theme_preset: self.theme_preset.id().to_string(),
            theme_monochrome_accent: self.theme_monochrome_accent,
            theme_high_contrast: self.theme_high_contrast,
            theme_glass: self.theme_glass,
            theme_glass_opacity_pct: crate::theme::clamp_glass_opacity_pct(self.theme_glass_opacity_pct),
            ui_language: self.ui_language.code().to_string(),
            todos: self.todos.clone(),
            trashed_projects: self.trashed_projects.clone(),
            threads: saved_threads,
        }
    }

    pub(in crate::app) fn on_prompt_draft_changed(&mut self, cx: &mut Context<Self>) {
        let (is_empty, may_trigger_ac, text_snap, cursor_snap) = {
            let input = self.prompt_input.read(cx);
            let text = input.value();
            let cursor = input.cursor();
            let empty = text.is_empty() || text.chars().all(char::is_whitespace);
            let mut ac = self.autocomplete.is_some();
            if !ac && !empty {
                let mut byte_end = cursor.min(text.len());
                while byte_end > 0 && !text.is_char_boundary(byte_end) {
                    byte_end -= 1;
                }
                let before = &text[..byte_end];
                let mut token_first: Option<char> = None;
                for (steps, ch) in before.chars().rev().enumerate() {
                    if steps >= 96 || ch.is_whitespace() {
                        break;
                    }
                    token_first = Some(ch);
                }
                ac = matches!(token_first, Some('@' | '/'));
            }
            (empty, ac, text.to_string(), cursor)
        };

        let was_empty = self.draft_was_empty;
        self.draft_was_empty = is_empty;

        let ac_notified = if may_trigger_ac {
            self.refresh_autocomplete(cx)
        } else {
            false
        };
        let next_ghost = if self.autocomplete.is_none() && !is_empty {
            self.compute_inline_ghost_suggestion(&text_snap, cursor_snap)
        } else {
            None
        };
        let ghost_changed = self.inline_ghost_suggestion != next_ghost;
        if ghost_changed {
            self.inline_ghost_suggestion = next_ghost;
        }
        if !ac_notified && (ghost_changed || was_empty != is_empty) {
            // Always notify when empty <-> non-empty changes so the unified Voice/Send
            // action button and the prompt structurer button update in every chat.
            cx.notify();
        }

        self.draft_revision = self.draft_revision.wrapping_add(1);
        if self.draft_save_task.is_none() {
            let mut seen = self.draft_revision;
            self.draft_save_task = Some(cx.spawn(async move |weak, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(1200))
                        .await;
                    let mut done = true;
                    let _ = weak.update(cx, |this, cx| {
                        if this.draft_revision != seen {
                            seen = this.draft_revision;
                            done = false;
                            return;
                        }
                        let draft = this.prompt_input.read(cx).value().to_string();
                        if let Some(tid) = this.active_thread
                            && let Some(t) = this.threads.iter_mut().find(|x| x.id == tid)
                        {
                            t.draft_text = draft.clone();
                        } else {
                            this.new_chat_draft = draft.clone();
                        }
                        workspace_state::save_composer_draft_async(draft);
                        this.draft_save_task = None;
                    });
                    if done {
                        break;
                    }
                }
            }));
        }
    }

    pub(in crate::app) fn ensure_project_open(&mut self, dir: &Path) {
        if is_general_chat_dir(dir) {
            return;
        }
        let p = dir.to_path_buf();
        if !self.open_projects.contains(&p) {
            self.open_projects.push(p);
        }
    }

    pub(in crate::app) fn close_project(&mut self, dir: &Path, cx: &mut Context<Self>) {
        if self.open_projects.len() <= 1 {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let dir_str = dir.display().to_string();
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| dir_str.clone());
        let mut prev_section_id = None;
        for sec in &mut self.project_sections {
            if sec.projects.iter().any(|p| p == &dir_str) {
                prev_section_id = Some(sec.id.clone());
                sec.projects.retain(|p| p != &dir_str);
            }
        }
        self.trashed_projects.retain(|p| p.path != dir_str);
        self.trashed_projects.insert(
            0,
            orchestrator_runtime::workspace_state::TrashedProject {
                path: dir_str,
                name,
                section_id: prev_section_id,
                trashed_at: now,
            },
        );
        // Move any active threads belonging to this project to Trash too so they recover together.
        for t in &mut self.threads {
            if !t.is_assistant_bot && !t.is_trashed() && t.working_dir == dir {
                t.trashed_at = Some(now);
                t.pinned = false;
                t.needs_attention = None;
            }
        }
        if let Some(active_id) = self.active_thread
            && self
                .threads
                .iter()
                .any(|t| t.id == active_id && t.is_trashed())
        {
            self.active_thread = self
                .threads
                .iter()
                .find(|t| !t.is_trashed() && !t.archived && !t.is_assistant_bot)
                .map(|t| t.id);
        }
        self.open_projects.retain(|p| p != dir);
        self.collapsed_folders.remove(dir);
        if self.working_dir == dir
            && let Some(next_dir) = self.open_projects.first().cloned()
        {
            self.working_dir = next_dir;
            self.refresh_workspace_entries(cx);
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn store_current_draft_before_switch(&mut self, cx: &mut Context<Self>) {
        self.suggested_pin_rule = None;
        let current_txt = self.prompt_input.read(cx).value().to_string();
        let current_atts = std::mem::take(&mut self.attachments);
        if let Some(tid) = self.active_thread
            && let Some(t) = self.threads.iter_mut().find(|x| x.id == tid)
        {
            t.draft_text = current_txt;
            t.draft_attachments = current_atts;
        } else {
            self.new_chat_draft = current_txt;
            self.new_chat_attachments = current_atts;
        }
    }

    pub(in crate::app) fn restore_draft_into_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (target, atts) = if let Some(tid) = self.active_thread
            && let Some(t) = self.threads.iter().find(|x| x.id == tid)
        {
            (t.draft_text.clone(), t.draft_attachments.clone())
        } else {
            (self.new_chat_draft.clone(), self.new_chat_attachments.clone())
        };
        self.attachments = atts;
        self.draft_was_empty = target.trim().is_empty();
        workspace_state::save_composer_draft_async(target.clone());
        self.prompt_input.update(cx, |i, cx| {
            i.set_value(&target, window, cx);
        });
        self.sync_live_voice_context();
    }

    pub(in crate::app) fn sync_tray_attention_badge(&self) {
        let count = self.threads.iter().filter(|t| t.needs_attention.is_some()).count();
        crate::tray::set_attention_badge(count);
    }

    pub(in crate::app) fn jump_next_attention_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let attention_ids: Vec<ThreadId> = self
            .threads
            .iter()
            .filter(|t| t.needs_attention.is_some())
            .map(|t| t.id)
            .collect();
        if let Some(next_id) = attention_ids.first().copied() {
            self.switch_to_thread(next_id, window, cx);
        }
    }

    pub(in crate::app) fn jump_thread_by_shortcut(
        &mut self,
        one_based: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tid) = self.threads.get(one_based.saturating_sub(1)).map(|t| t.id) {
            self.switch_to_thread(tid, window, cx);
        }
    }

}
