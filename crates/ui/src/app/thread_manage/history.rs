use super::*;

impl AgentCockpitApp {
    // --- History import ---
    pub(in crate::app) fn open_import_history(&mut self, cx: &mut Context<Self>) {
        self.active_modal = Some(ActiveModal::ImportHistory);
        self.history_loading = true;
        cx.notify();
        let task = cx.background_spawn(async move { crate::app::history::list_recent_conversations(12) });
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
                markdown_state: None,
                ansi_parser: None,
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
                starred: false,
            });
        }
        if turns.is_empty() {
            let tid = self.alloc_turn_id();
            let note = format!(
                "*Conversación de Antigravity lista para continuar (`{}`). Escribe abajo tu siguiente mensaje.*",
                &item.session_id.chars().take(8).collect::<String>()
            );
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
                markdown_state: None,
                ansi_parser: None,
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
                starred: false,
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
                permission_profile: self.access,
                cli_sessions,
                cli_synced_turns,
                cli_epoch_start: [0, 0, 0, 0],
                cli_epoch_lean: [false; 4],
                cli_epoch_bridges: Default::default(),
                cli_epoch_effort: [None; 4],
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
                archived: false,
                archived_at: None,
                trashed_at: None,
                is_assistant_bot: false,
                assistant_context: None,
                pinned_rules: Vec::new(),
                pinned_skills: Vec::new(),
                muted_skills: Vec::new(),
                last_active_skills: Vec::new(),
                worktree: None,
                needs_attention: None,
                attention_dismissed_turns: None,
                action_plan: None,
                action_plan_collapsed: false,
            persistent_mode: None,
                marathon: None,
                compaction_anchor: None,
                epoch_base_sha: None,
                anchor_refresh_in_flight: false,
                starred_count: 0,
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
