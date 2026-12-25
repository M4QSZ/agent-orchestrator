//! Estructuras `ChatTurn` y `ChatThread` con cola de mensajes, bifurcación y continuidad.

use super::*;

pub(in crate::app) struct TurnMarkdown {
    pub view: Entity<TextViewState>,
    pub choices: Option<std::sync::Arc<crate::reply_choices::Menu>>,
    complete: bool,
}

pub(in crate::app) struct ChatTurn {
    pub(in crate::app) id: usize,
    pub(in crate::app) is_user: bool,
    pub(in crate::app) user_text: String,
    pub(in crate::app) attachments: Vec<AttachmentItem>,
    pub(in crate::app) kind: AgentKind,
    pub(in crate::app) model_label: String,
    pub(in crate::app) working_dir: PathBuf,
    pub(in crate::app) status: AgentStatus,
    pub(in crate::app) status_reason: Option<String>,
    pub(in crate::app) thinking_text: String,
    pub(in crate::app) show_thinking: bool,
    pub(in crate::app) analyzed_files: Vec<String>,
    pub(in crate::app) show_analyzed: bool,
    pub(in crate::app) modified_files: Vec<ModifiedFileEntry>,
    pub(in crate::app) show_diffs: bool,
    pub(in crate::app) markdown_text: String,
    /// O(1)-clone `SharedString` (`Arc<str>` / SSO) frozen once the turn closes to cut GPUI frame allocations.
    pub(in crate::app) frozen_markdown: Option<gpui::SharedString>,
    pub(in crate::app) markdown_state: Option<TurnMarkdown>,
    pub(in crate::app) ansi_parser: Option<AnsiParser>,
    pub(in crate::app) ansi_lines: Vec<Vec<StyledSegment>>,
    pub(in crate::app) show_raw: bool,
    pub(in crate::app) tools: Vec<(String, String)>,
    pub(in crate::app) process_logs: Vec<String>,
    pub(in crate::app) show_tools: bool,
    pub(in crate::app) usage: UsageTotals,
    pub(in crate::app) error_text: Option<String>,
    pub(in crate::app) cached_image_paths: Vec<PathBuf>,
    pub(in crate::app) task_plan: Option<orchestrator_core::TaskPlan>,
    pub(in crate::app) show_tasks: bool,
    pub(in crate::app) compacted_note: Option<String>,
    pub(in crate::app) starred: bool,
}

impl ChatTurn {
    pub(in crate::app) fn ensure_markdown_state(
        &mut self,
        cx: &mut Context<AgentCockpitApp>,
    ) -> Entity<TextViewState> {
        let complete = !self.is_user && matches!(self.status, AgentStatus::Completed)
            && self.error_text.is_none();
        if let Some(existing) = &self.markdown_state
            && existing.complete == complete
        {
            return existing.view.clone();
        }
        let src = if self.is_user {
            let without_att = attachments::split_attachment_summary(&self.user_text)
                .map_or(self.user_text.as_str(), |(msg, _)| msg);
            strip_remote_source_prefix(without_att).1
        } else {
            self.frozen_markdown.as_deref().unwrap_or(&self.markdown_text)
        };
        let choices = complete.then(|| crate::reply_choices::parse(src)).flatten();
        // Retain the streamed view and its selection unless the answer became a menu.
        if let Some(existing) = &mut self.markdown_state
            && existing.choices.is_none() && choices.is_none()
        {
            existing.complete = complete;
            return existing.view.clone();
        }
        let body = choices.as_ref().map_or(src, |menu| &src[..menu.start]);
        let entity = cx.new(|cx| TextViewState::markdown(body, cx));
        self.markdown_state = Some(TurnMarkdown { view: entity.clone(), choices, complete });
        entity
    }

    /// Drops heavy GPUI markdown entities and ANSI parsers for off-screen / inactive turns
    /// so hundreds of historical turns don't pin tens of thousands of mutexes & AST nodes in RAM.
    pub(in crate::app) fn evict_heavy_ui_state(&mut self) {
        if self.status.is_active() {
            return;
        }
        self.markdown_state = None;
        self.frozen_markdown = None;
        self.ansi_parser = None;
        self.trim_console();
    }

    // Keep a bounded, session-only tail when a turn scrolls off screen or changes tabs.
    fn trim_console(&mut self) {
        if self.show_raw || self.ansi_lines.is_empty() {
            return;
        }
        const LIMIT: usize = 96 * 1024;
        let mut remaining = LIMIT;
        // Preserve the most recent entries even when the CLI embeds a large attachment.
        self.ansi_lines.reverse();
        self.ansi_lines.retain_mut(|row| {
            let mut cost = row.iter()
                .map(|s| s.text.len() + std::mem::size_of::<StyledSegment>())
                .sum::<usize>();
            if cost > LIMIT {
                let text = row.iter().flat_map(|s| s.text.chars()).take(1024).collect::<String>();
                row.truncate(1);
                row[0].text = format!("{text}…");
                row.shrink_to_fit();
                cost = row[0].text.len() + std::mem::size_of::<StyledSegment>();
            }
            let fits = cost <= remaining;
            remaining = remaining.saturating_sub(cost);
            fits
        });
        self.ansi_lines.reverse();
        self.ansi_lines.shrink_to_fit();
    }

    pub(in crate::app) fn clone_for_fork(&self, _cx: &mut Context<AgentCockpitApp>) -> Self {
        Self {
            id: self.id,
            is_user: self.is_user,
            user_text: self.user_text.clone(),
            attachments: self.attachments.clone(),
            kind: self.kind,
            model_label: self.model_label.clone(),
            working_dir: self.working_dir.clone(),
            status: self.status,
            status_reason: self.status_reason.clone(),
            thinking_text: self.thinking_text.clone(),
            show_thinking: false,
            analyzed_files: self.analyzed_files.clone(),
            show_analyzed: false,
            modified_files: self.modified_files.clone(),
            show_diffs: false,
            markdown_text: self.markdown_text.clone(),
            frozen_markdown: self.frozen_markdown.clone(),
            markdown_state: None,
            ansi_parser: None,
            ansi_lines: Vec::new(),
            show_raw: false,
            tools: self.tools.clone(),
            process_logs: self.process_logs.clone(),
            show_tools: false,
            usage: self.usage.clone(),
            error_text: self.error_text.clone(),
            cached_image_paths: self.cached_image_paths.clone(),
            task_plan: self.task_plan.clone(),
            show_tasks: false,
            compacted_note: self.compacted_note.clone(),
            starred: false,
        }
    }

    pub(in crate::app) fn freeze_closed_turn(&mut self, release_raw_ansi: bool) {
        if !matches!(self.status, AgentStatus::Completed | AgentStatus::Error | AgentStatus::Idle) {
            return;
        }
        // Keep a single copy of the markdown in `markdown_text` (avoid duplicating it in
        // `frozen_markdown` across dozens of historical threads).
        self.frozen_markdown = None;
        self.markdown_text.shrink_to_fit();
        self.thinking_text.shrink_to_fit();
        self.user_text.shrink_to_fit();
        self.analyzed_files.shrink_to_fit();
        self.tools.shrink_to_fit();
        self.process_logs.shrink_to_fit();
        self.ansi_parser = None;
        if release_raw_ansi {
            self.trim_console();
        }
        // Calm transcript: once a turn finishes, collapse noisy thinking/tools/analyzed
        // drawers by default so the Markdown answer stays clean and prominent (1-click expandable).
        self.show_thinking = false;
        self.show_tools = false;
        self.show_analyzed = false;
    }
}


pub(in crate::app) struct ChatThread {
    pub(in crate::app) id: ThreadId,
    pub(in crate::app) title: String,
    pub(in crate::app) working_dir: PathBuf,
    pub(in crate::app) turns: Vec<ChatTurn>,
    pub(in crate::app) active_run_id: Option<AgentId>,
    pub(in crate::app) active_turn_ix: Option<usize>,
    pub(in crate::app) interrupting: bool,
    pub(in crate::app) last_kind: AgentKind,
    pub(in crate::app) last_model_label: String,
    pub(in crate::app) model_selection: Option<SavedModelSelection>,
    pub(in crate::app) permission_profile: PermissionProfile,
    pub(in crate::app) cli_sessions: [Option<String>; 4],
    pub(in crate::app) cli_synced_turns: [usize; 4],
    pub(in crate::app) cli_epoch_start: [usize; 4],
    pub(in crate::app) cli_epoch_lean: [bool; 4],
    pub(in crate::app) cli_epoch_bridges: [Vec<String>; 4],
    /// Adaptive effort resolved on Turn 1 of each engine epoch so resumed turns keep identical
    /// `--model` / `--effort` flags instead of busting provider KV-cache mid-session.
    pub(in crate::app) cli_epoch_effort: [Option<&'static str>; 4],
    pub(in crate::app) compact_pending: bool,
    pub(in crate::app) draft_text: String,
    pub(in crate::app) draft_attachments: Vec<AttachmentItem>,
    pub(in crate::app) cached_images: Vec<ThreadImageItem>,
    pub(in crate::app) queue_paused: bool,
    pub(in crate::app) queued_prompts: Vec<QueuedPrompt>,
    pub(in crate::app) auto_resume_at: Option<i64>,
    pub(in crate::app) auto_resume_prompt: Option<String>,
    pub(in crate::app) usage: UsageTotals,
    pub(in crate::app) quota: Option<String>,
    pub(in crate::app) pinned: bool,
    pub(in crate::app) archived: bool,
    pub(in crate::app) archived_at: Option<i64>,
    pub(in crate::app) trashed_at: Option<i64>,
    pub(in crate::app) is_assistant_bot: bool,
    pub(in crate::app) assistant_context: Option<String>,
    pub(in crate::app) pinned_rules: Vec<String>,
    pub(in crate::app) pinned_skills: Vec<String>,
    pub(in crate::app) muted_skills: Vec<String>,
    pub(in crate::app) last_active_skills: Vec<String>,
    pub(in crate::app) worktree: Option<orchestrator_runtime::worktree::WorktreeInfo>,
    pub(in crate::app) needs_attention: Option<String>,
    pub(in crate::app) attention_dismissed_turns: Option<usize>,
    pub(in crate::app) action_plan: Option<orchestrator_core::TaskPlan>,
    pub(in crate::app) action_plan_collapsed: bool,
    pub(in crate::app) persistent_mode: Option<bool>,
    pub(in crate::app) marathon: Option<SavedMarathonState>,
    pub(in crate::app) compaction_anchor: Option<compact_context::CompactionAnchor>,
    pub(in crate::app) epoch_base_sha: Option<String>,
    pub(in crate::app) anchor_refresh_in_flight: bool,
    /// Cached count of `!is_user && starred` turns so `sidebar.rs` stays O(Threads) instead of
    /// scanning every turn of every thread on every frame.
    pub(in crate::app) starred_count: usize,
}

impl ChatThread {
    pub(in crate::app) fn blank(id: ThreadId, title: String, working_dir: PathBuf, kind: AgentKind, model_label: String) -> Self {
        Self {
            id,
            title,
            working_dir,
            turns: Vec::new(),
            active_run_id: None,
            active_turn_ix: None,
            interrupting: false,
            last_kind: kind,
            last_model_label: model_label,
            model_selection: None,
            permission_profile: PermissionProfile::AcceptEdits,
            cli_sessions: [None, None, None, None],
            cli_synced_turns: [0, 0, 0, 0],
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
        }
    }

    pub(in crate::app) fn recompute_starred_count(&mut self) {
        self.starred_count = self
            .turns
            .iter()
            .filter(|tu| !tu.is_user && tu.starred)
            .count();
    }

    // A fork shares the project and selected history. The original CLI session,
    // private instructions, summaries and pending work belong to its thread ID.
    pub(super) fn fork_with_turns(&self, title: String, turns: Vec<ChatTurn>) -> Self {
        let mut fork = Self::blank(
            ThreadId::new(), title, self.working_dir.clone(),
            self.last_kind, self.last_model_label.clone(),
        );
        fork.model_selection = self.model_selection.clone();
        fork.permission_profile = self.permission_profile;
        fork.turns = turns;
        fork.recompute_starred_count();
        fork
    }

    pub(super) fn mark_trashed(&mut self, timestamp: i64) {
        self.trashed_at = Some(timestamp);
        self.pinned = false;
        self.needs_attention = None;
        self.interrupting = false;
        self.active_turn_ix = None;
        self.auto_resume_at = None;
        self.auto_resume_prompt = None;
        self.queue_paused = true;
    }

    pub(super) fn timer_target(threads: &[Self], _active: Option<ThreadId>, target: &str) -> Option<ThreadId> {
        // Never transfer an unassigned timer to whichever chat happens to be open.
        let id = AgentId::from_uuid_str(target)?;
        threads.iter().find(|t| t.id == id && !t.is_trashed()).map(|t| t.id)
    }

    pub(super) fn matches_undo_target(&self, id: ThreadId, dir: &Path, turn_ids: &[usize]) -> bool {
        self.id == id && self.working_dir == dir && !self.is_trashed() && !self.is_running()
            && self.turns.iter().map(|turn| turn.id).eq(turn_ids.iter().copied())
    }

    pub(super) fn shortcut_target(threads: &[Self], one_based: usize) -> Option<ThreadId> {
        threads.iter().filter(|t| !t.is_trashed()).nth(one_based.checked_sub(1)?).map(|t| t.id)
    }

    pub(in crate::app) fn is_trashed(&self) -> bool {
        self.trashed_at.is_some()
    }

    pub(in crate::app) fn refresh_cached_images(&mut self) {
        let mut user_attached: HashSet<String> = HashSet::new();
        let mut user_text_imgs: Vec<PathBuf> = Vec::new();
        for turn in &self.turns {
            if turn.is_user {
                for att in &turn.attachments {
                    if att.is_image {
                        user_attached.insert(normalize_image_key(&att.path));
                    }
                }
                user_text_imgs.clear();
                extract_image_paths_from_text(&turn.user_text, &mut user_text_imgs);
                for p in &user_text_imgs {
                    user_attached.insert(normalize_image_key(p));
                }
            }
        }
        for turn in &mut self.turns {
            if !turn.is_user {
                let mut imgs = extract_turn_image_paths(turn);
                imgs.retain(|p| !user_attached.contains(&normalize_image_key(p)));
                turn.cached_image_paths = imgs;
            }
        }
        self.cached_images = collect_thread_images(self);
    }

    pub(in crate::app) fn status(&self) -> Option<AgentStatus> {
        self.active_turn_ix
            .and_then(|ix| self.turns.get(ix))
            .map(|t| t.status)
            .or_else(|| self.turns.last().map(|t| t.status))
    }

    pub(in crate::app) fn is_running(&self) -> bool {
        self.active_run_id.is_some()
    }

    pub(in crate::app) fn reported_total(&self) -> u64 {
        let codex_breakdown: u64 = self.turns.iter()
            .filter(|turn| turn.kind == AgentKind::CodexCli)
            .map(|turn| turn.usage.cache + turn.usage.thinking)
            .sum();
        self.usage.total().saturating_sub(codex_breakdown)
    }

    pub(in crate::app) fn should_enqueue_message(&self) -> bool {
        self.is_running() || self.auto_resume_at.is_some() || !self.queued_prompts.is_empty()
    }

    pub(super) fn update_queued_draft(&mut self, index: usize, text: String, files: &mut Vec<AttachmentItem>) -> bool {
        if self.is_trashed() || text.trim().is_empty() {
            return false;
        }
        let Some(item) = self.queued_prompts.get_mut(index) else { return false; };
        item.text = text;
        item.attachments = std::mem::take(files);
        true
    }

    pub(in crate::app) fn take_next_queued(&mut self) -> Option<QueuedPrompt> {
        if self.is_trashed() || self.is_running() || self.auto_resume_at.is_some() || self.queued_prompts.is_empty() {
            return None;
        }
        self.queue_paused = false;
        Some(self.queued_prompts.remove(0))
    }

    pub(in crate::app) fn model_index(&self, models: &[ActiveModel]) -> Option<usize> {
        if let Some(selection) = &self.model_selection {
            return models.iter().position(|m| m.kind == selection.kind && m.id == selection.id);
        }
        models.iter().position(|m| m.kind == self.last_kind && m.label == self.last_model_label)
            .or_else(|| models.iter().position(|m| m.kind == self.last_kind))
    }

    pub(in crate::app) fn prioritize_queued(&mut self, index: usize) -> bool {
        if self.interrupting || index >= self.queued_prompts.len() {
            return false;
        }
        self.queued_prompts[..=index].rotate_right(1);
        self.auto_resume_at = None;
        self.auto_resume_prompt = None;
        self.queue_paused = false;
        true
    }

    pub(in crate::app) fn preview_continuity(&self, model: &ActiveModel) -> (Option<RebaseReason>, bool, u64, u64) {
        let slot = kind_slot(model.kind);
        let native = self.cli_sessions[slot].as_ref();
        let rebase = if self.compact_pending && !self.turns.is_empty() {
            Some(RebaseReason::Requested)
        } else if native.is_some() {
            self.context_rebase(model, slot)
        } else {
            None
        };
        let has_resume = native.is_some() && rebase.is_none();
        let synced = if has_resume { self.cli_synced_turns[slot].min(self.turns.len()) } else { 0 };
        if synced >= self.turns.len() && rebase.is_none() {
            return (None, has_resume, 0, 0);
        }
        let original_bytes = self.turns[synced..].iter().fold(0u64, |sum, t| {
            sum.saturating_add((if t.is_user { t.user_text.len() } else { t.markdown_text.len() }) as u64)
        });
        let original_tokens = original_bytes.div_ceil(3);
        let est_tokens = if rebase.is_some() {
            (self.rebase_handoff_capsule_with_io(model, "", false, false).estimated_tokens() as u64)
                .min(original_tokens)
        } else {
            original_bytes.min(4_200).div_ceil(3)
        };
        (rebase, has_resume, est_tokens, original_tokens)
    }

    pub(in crate::app) fn handoff_draft(
        &self,
        model: &ActiveModel,
        request: &str,
        disabled: &HashSet<String>,
    ) -> compact_context::HandoffDraft {
        let slot = kind_slot(model.kind);
        let native = self.cli_sessions[slot].as_ref();
        let rebase = if self.compact_pending && !self.turns.is_empty() {
            Some(RebaseReason::Requested)
        } else if native.is_some() {
            self.context_rebase(model, slot)
        } else {
            None
        };
        let has_resume = native.is_some() && rebase.is_none();
        let synced = if has_resume {
            self.cli_synced_turns[slot].min(self.turns.len())
        } else {
            0
        };
        if synced >= self.turns.len() && rebase.is_none() {
            return compact_context::HandoffDraft::default();
        }
        let records = self
            .turns
            .iter()
            .map(|turn| HistoryTurn {
                user: turn.is_user,
                text: if turn.is_user {
                    &turn.user_text
                } else {
                    &turn.markdown_text
                },
                error: turn.error_text.as_deref(),
                edited_file: turn.modified_files.last().map(|file| file.path.as_str()),
            })
            .collect::<Vec<_>>();
        compact_context::build_handoff_draft(&records, synced, request, disabled)
    }

    pub(in crate::app) fn prepare_context_filtered(
        &self,
        model: &ActiveModel,
        request: &str,
        disabled: &HashSet<String>,
    ) -> TurnContext {
        if disabled.is_empty() {
            return self.prepare_context(model, request);
        }
        let mut ctx = self.prepare_context(model, request);
        let draft = self.handoff_draft(model, request, disabled);
        if !draft.sections.is_empty() {
            let transcript_line = ctx
                .capsule
                .text
                .lines()
                .find(|l| l.starts_with("TRANSCRIPT: "))
                .map(str::to_owned);
            let mut rendered = draft.render_enabled();
            if let Some(line) = transcript_line
                && !rendered.text.is_empty()
                && !rendered.text.contains("TRANSCRIPT: ")
            {
                rendered.text.push_str(&line);
                rendered.text.push('\n');
            }
            ctx.capsule = rendered;
        }
        ctx
    }

    pub(in crate::app) fn prepare_context_nonblocking(
        &self,
        model: &ActiveModel,
        request: &str,
        disabled: &HashSet<String>,
    ) -> (TurnContext, PendingContextIo) {
        let slot = kind_slot(model.kind);
        let native = self.cli_sessions[slot].as_ref();
        let rebase = if self.compact_pending && !self.turns.is_empty() {
            Some(RebaseReason::Requested)
        } else if native.is_some() {
            self.context_rebase(model, slot)
        } else {
            None
        };
        let resume_id = native.filter(|_| rebase.is_none()).cloned();
        let synced = if resume_id.is_some() { self.cli_synced_turns[slot].min(self.turns.len()) } else { 0 };
        let is_rebase = rebase.is_some() && !self.turns.is_empty();
        let mut capsule = if is_rebase {
            self.rebase_handoff_capsule_with_io(model, request, false, false)
        } else {
            let mut history = self.history_capsule_with_io(synced, request, false);
            if resume_id.is_none() && self.compaction_anchor.is_some()
                && self.only_protected_history()
            {
                let memory = self.retained_history_memory();
                history.original_bytes = history.original_bytes.saturating_add(memory.original_bytes);
                history.text.insert_str(0, &memory.text);
            }
            history
        };
        if !disabled.is_empty() {
            let draft = self.handoff_draft(model, request, disabled);
            if !draft.sections.is_empty() {
                capsule = draft.render_enabled();
            }
        }
        let mut edited_files: Vec<String> = Vec::new();
        let max_files = if is_rebase {
            let profile = compact_context::CompactionProfile::for_model(model.kind, &model.id, &model.label);
            if profile.rich_handoff { 12 } else { 8 }
        } else {
            8
        };
        for t in self.turns.iter().rev() {
            for f in t.modified_files.iter().rev() {
                if !edited_files.contains(&f.path) {
                    edited_files.push(f.path.clone());
                    if edited_files.len() >= max_files {
                        break;
                    }
                }
            }
            if edited_files.len() >= max_files {
                break;
            }
        }
        let snapshot_turns = if is_rebase {
            self.turns
                .iter()
                .map(|turn| {
                    (
                        turn.is_user,
                        if turn.is_user {
                            turn.user_text.clone()
                        } else {
                            turn.markdown_text.clone()
                        },
                        turn.error_text.clone(),
                        turn.modified_files.last().map(|f| f.path.clone()),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        let diff_budget = if is_rebase {
            let profile = compact_context::CompactionProfile::for_model(model.kind, &model.id, &model.label);
            if profile.rich_handoff { 1_200 } else { 600 }
        } else {
            600
        };
        let pending_io = PendingContextIo {
            should_snapshot: is_rebase,
            thread_id: self.id.to_string(),
            title: self.title.clone(),
            cwd: self.working_dir.clone(),
            epoch_base_sha: self.epoch_base_sha.clone(),
            edited_files,
            diff_budget,
            snapshot_turns,
        };
        (TurnContext { resume_id, capsule, rebase }, pending_io)
    }

    pub(in crate::app) fn prepare_context(&self, model: &ActiveModel, request: &str) -> TurnContext {
        let slot = kind_slot(model.kind);
        let native = self.cli_sessions[slot].as_ref();
        let rebase = if self.compact_pending && !self.turns.is_empty() {
            Some(RebaseReason::Requested)
        } else if native.is_some() {
            self.context_rebase(model, slot)
        } else {
            None
        };
        let resume_id = native.filter(|_| rebase.is_none()).cloned();
        let synced = if resume_id.is_some() { self.cli_synced_turns[slot].min(self.turns.len()) } else { 0 };
        let capsule = if rebase.is_some() && !self.turns.is_empty() {
            self.rebase_handoff_capsule(model, request, true)
        } else {
            let mut history = self.history_capsule(synced, request);
            // The first fresh session after clearing can have zero visible turns
            // or just protected exchanges. Never restore an old CLI transcript.
            if resume_id.is_none() && self.compaction_anchor.is_some()
                && self.only_protected_history()
            {
                let memory = self.retained_history_memory();
                history.original_bytes = history.original_bytes.saturating_add(memory.original_bytes);
                history.text.insert_str(0, &memory.text);
            }
            history
        };
        TurnContext { resume_id, capsule, rebase }
    }

    pub(in crate::app) fn rebase_handoff_capsule(
        &self,
        model: &ActiveModel,
        request: &str,
        persist_snapshot: bool,
    ) -> Capsule {
        self.rebase_handoff_capsule_with_io(model, request, persist_snapshot, true)
    }

    pub(in crate::app) fn rebase_handoff_capsule_with_io(
        &self,
        model: &ActiveModel,
        request: &str,
        persist_snapshot: bool,
        run_git_diff: bool,
    ) -> Capsule {
        let profile = compact_context::CompactionProfile::for_model(
            model.kind,
            &model.id,
            &model.label,
        );
        let records = self
            .turns
            .iter()
            .map(|turn| HistoryTurn {
                user: turn.is_user,
                text: if turn.is_user {
                    &turn.user_text
                } else {
                    &turn.markdown_text
                },
                error: turn.error_text.as_deref(),
                edited_file: turn.modified_files.last().map(|file| file.path.as_str()),
            })
            .collect::<Vec<_>>();
        let max_files = if profile.rich_handoff { 12 } else { 8 };
        let mut files: Vec<&str> = Vec::new();
        for t in self.turns.iter().rev() {
            for f in t.modified_files.iter().rev() {
                if !files.contains(&f.path.as_str()) {
                    files.push(f.path.as_str());
                    if files.len() >= max_files {
                        break;
                    }
                }
            }
            if files.len() >= max_files {
                break;
            }
        }
        let snapshot_path = if persist_snapshot {
            let tid = self.id.to_string();
            compact_context::write_pre_compact_snapshot(
                &tid,
                &self.title,
                Some(&self.working_dir),
                &records,
            )
        } else {
            None
        };
        let verified_commands = self.collect_verified_commands();
        let open_tasks = self.collect_open_plan_tasks();
        compact_context::build_rebase_handoff_with_signals(
            &records,
            &files,
            request,
            run_git_diff.then_some(self.working_dir.as_path()),
            profile,
            snapshot_path.as_deref(),
            compact_context::HandoffSignals {
                verified_commands: &verified_commands,
                open_tasks: &open_tasks,
                dead_ends: &[],
                anchor: self.compaction_anchor.as_ref(),
                epoch_base_sha: self.epoch_base_sha.as_deref(),
            },
        )
    }

    fn collect_verified_commands(&self) -> Vec<String> {
        const CMD_NEEDLES: &[&str] = &[
            "cargo test",
            "cargo check",
            "cargo build",
            "cargo clippy",
            "npm test",
            "pnpm test",
            "yarn test",
            "pytest",
            "go test",
            "tsc ",
            "vitest",
            "jest",
            "git commit",
        ];
        let mut out = Vec::new();
        for turn in self.turns.iter().rev().filter(|t| !t.is_user).take(8) {
            for (tool_name, detail) in turn.tools.iter().rev() {
                let tn = tool_name.to_ascii_lowercase();
                let is_exec = tn.contains("command")
                    || tn.contains("bash")
                    || tn.contains("shell")
                    || tn.contains("exec")
                    || tn.contains("rts")
                    || tn.contains("rebuild");
                let low = detail.to_lowercase();
                if !is_exec && !CMD_NEEDLES.iter().any(|n| low.contains(n)) {
                    continue;
                }
                if !CMD_NEEDLES.iter().any(|n| low.contains(n)) {
                    continue;
                }
                let compact: String = detail.split_whitespace().collect::<Vec<_>>().join(" ");
                let short: String = compact.chars().take(80).collect();
                let tag = if turn.error_text.is_some() { "FAIL" } else { "ok" };
                let entry = format!("{short} ({tag})");
                if !out.contains(&entry) {
                    out.push(entry);
                    if out.len() >= 3 {
                        return out;
                    }
                }
            }
        }
        out
    }

    fn collect_open_plan_tasks(&self) -> Vec<String> {
        fn walk(nodes: &[orchestrator_core::TaskNode], out: &mut Vec<String>) {
            for node in nodes {
                if !node.children.is_empty() {
                    walk(&node.children, out);
                    continue;
                }
                if node.status != orchestrator_core::TaskStatus::Completed {
                    let prefix = match node.status {
                        orchestrator_core::TaskStatus::InProgress => "[in_progress] ",
                        orchestrator_core::TaskStatus::Blocked => "[blocked] ",
                        _ => "",
                    };
                    let title = node.title.trim();
                    if !title.is_empty() {
                        let entry = format!("{prefix}{title}");
                        if !out.contains(&entry) && out.len() < 5 {
                            out.push(entry);
                        }
                    }
                }
            }
        }
        let mut out = Vec::new();
        if let Some(plan) = self.action_plan.as_ref() {
            walk(&plan.tasks, &mut out);
        }
        if out.is_empty()
            && let Some(plan) = self
                .turns
                .iter()
                .rev()
                .find_map(|t| t.task_plan.as_ref())
        {
            walk(&plan.tasks, &mut out);
        }
        out
    }

    pub(in crate::app) fn history_capsule(&self, synced: usize, request: &str) -> Capsule {
        self.history_capsule_with_io(synced, request, true)
    }

    pub(in crate::app) fn history_capsule_with_io(
        &self,
        synced: usize,
        request: &str,
        run_git_diff: bool,
    ) -> Capsule {
        if synced >= self.turns.len() {
            return Capsule::default();
        }
        let records = self.turns.iter().map(|turn| HistoryTurn {
            user: turn.is_user,
            text: if turn.is_user { &turn.user_text } else { &turn.markdown_text },
            error: turn.error_text.as_deref(),
            edited_file: turn.modified_files.last().map(|file| file.path.as_str()),
        }).collect::<Vec<_>>();
        compact_context::build_with_cwd(
            &records,
            synced,
            request,
            run_git_diff.then_some(self.working_dir.as_path()),
        )
    }

    pub(in crate::app) fn context_rebase(&self, model: &ActiveModel, slot: usize) -> Option<RebaseReason> {
        let epoch = &self.turns[self.cli_epoch_start[slot].min(self.turns.len())..];
        let profile = compact_context::CompactionProfile::for_model(
            model.kind,
            &model.id,
            &model.label,
        );
        let has_unresolved_error = epoch
            .iter()
            .rev()
            .find(|t| !t.is_user && t.kind == model.kind)
            .is_some_and(|t| {
                t.status == AgentStatus::Error
                    || t.error_text
                        .as_deref()
                        .is_some_and(|e| !e.trim().is_empty())
            });
        let mut samples = epoch.iter().rev().filter(|turn| {
            !turn.is_user && turn.kind == model.kind && turn.model_label == model.label
                && turn.status == AgentStatus::Completed
                && turn.usage.input.saturating_add(turn.usage.cache) > 0
        }).map(|turn| {
            let usage = &turn.usage;
            let real_tool_count = turn
                .tools
                .iter()
                .filter(|(k, _)| k != STEER_TOOL_KEY)
                .count();
            let steps = if usage.turns >= 2 {
                u64::from(usage.turns)
            } else {
                (real_tool_count as u64).saturating_add(1).max(1)
            };
            let fresh_total = if model.kind == AgentKind::CodexCli {
                usage.input.saturating_sub(usage.cache)
            } else {
                usage.input
            };
            (fresh_total / steps, usage.cache / steps)
        });
        if let (Some(newest), Some(previous)) = (samples.next(), samples.next()) {
            let reason = compact_context::rebase_reason_with_profile(
                [newest, previous],
                model.context_window,
                profile,
            );
            if has_unresolved_error {
                let hard_cap = profile.hard_error_threshold(model.context_window);
                let at_hard = [newest, previous]
                    .iter()
                    .all(|(f, c)| f.saturating_add(*c) >= hard_cap);
                return at_hard.then_some(RebaseReason::NearWindow);
            }
            return reason;
        }
        let has_usage_telemetry = epoch.iter().any(|t| {
            !t.is_user
                && t.kind == model.kind
                && t.usage.input.saturating_add(t.usage.cache) > 0
        });
        if model.kind == AgentKind::Antigravity && !has_usage_telemetry {
            let epoch_steps: usize = epoch.iter().map(|t| t.tools.len() + 1).sum();
            let assistant_turns = epoch.iter().filter(|t| !t.is_user).count();
            let (step_limit, turn_limit) = profile.fallback_limits(has_unresolved_error);
            if epoch_steps >= step_limit || assistant_turns >= turn_limit {
                return Some(RebaseReason::NearWindow);
            }
        }
        let cap = if has_unresolved_error {
            profile.hard_error_threshold(model.context_window)
        } else {
            profile.near_window_threshold(model.context_window)
        };
        let visible_bytes = epoch.iter().filter(|turn| turn.kind == model.kind).fold(0u64, |sum, turn| {
            sum.saturating_add(if turn.is_user { turn.user_text.len() } else { turn.markdown_text.len() } as u64)
        });
        (visible_bytes.div_ceil(3) >= cap).then_some(RebaseReason::NearWindow)
    }
}

pub(in crate::app) struct PendingContextIo {
    pub should_snapshot: bool,
    pub thread_id: String,
    pub title: String,
    pub cwd: PathBuf,
    pub epoch_base_sha: Option<String>,
    pub edited_files: Vec<String>,
    pub diff_budget: usize,
    pub snapshot_turns: Vec<(bool, String, Option<String>, Option<String>)>,
}

impl PendingContextIo {
    /// Runs blocking filesystem/git enrichment (`write_pre_compact_snapshot` + `git diff`)
    /// on a background thread and appends the resulting blocks to `capsule_text`.
    pub(in crate::app) fn enrich_capsule(&self, capsule_text: &mut String) {
        if capsule_text.is_empty() {
            return;
        }
        if self.should_snapshot && !capsule_text.contains("TRANSCRIPT: ") && !self.snapshot_turns.is_empty() {
            let records: Vec<HistoryTurn<'_>> = self
                .snapshot_turns
                .iter()
                .map(|(user, text, err, edited)| HistoryTurn {
                    user: *user,
                    text: text.as_str(),
                    error: err.as_deref(),
                    edited_file: edited.as_deref(),
                })
                .collect();
            if let Some(snap) = compact_context::write_pre_compact_snapshot(
                &self.thread_id,
                &self.title,
                Some(&self.cwd),
                &records,
            ) {
                if !capsule_text.ends_with('\n') {
                    capsule_text.push('\n');
                }
                capsule_text.push_str(&format!(
                    "TRANSCRIPT: {} (full pre-compaction log with TOC; read only if exact detail needed)\n",
                    snap.display().to_string().replace('\\', "/")
                ));
            }
        }
        if !self.edited_files.is_empty() && !capsule_text.contains("\nDIFF:\n") {
            let refs: Vec<&str> = self.edited_files.iter().map(String::as_str).collect();
            let micro = compact_context::structural_micro_diff_with_base(
                &self.cwd,
                &refs,
                self.epoch_base_sha.as_deref(),
                self.diff_budget,
            );
            if !micro.is_empty() {
                if !capsule_text.ends_with('\n') {
                    capsule_text.push('\n');
                }
                capsule_text.push_str("DIFF:\n");
                capsule_text.push_str(&micro);
                if !capsule_text.ends_with('\n') {
                    capsule_text.push('\n');
                }
            }
        }
    }
}
