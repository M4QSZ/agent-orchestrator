//! Procesamiento de eventos del runtime y deltas streaming de agentes.

use super::*;

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn contains_ascii_ci(haystack: &str, needle_lower: &[u8]) -> bool {
    haystack
        .as_bytes()
        .windows(needle_lower.len())
        .any(|w| w.eq_ignore_ascii_case(needle_lower))
}

/// Appends `to_push` to `markdown_text` and runs full `[CONTINUE_WORK]` / `blank`
/// placeholder stripping ONLY when the newly appended chunk (plus a 32-byte UTF-8-safe
/// tail overlap) can possibly introduce a marker or newly terminated placeholder line.
/// Keeps streaming sanitization O(N) instead of O(N²) across long responses.
/// Returns `(rewrote, stripped_continue_ended_with_marker)`.
pub(in crate::app) fn append_and_sanitize_stream_delta(
    markdown_text: &mut String,
    to_push: &str,
) -> (bool, Option<bool>) {
    const TAIL_OVERLAP_BYTES: usize = 32;
    let prev_len = markdown_text.len();
    markdown_text.push_str(to_push);
    let scan_start = floor_char_boundary(markdown_text, prev_len.saturating_sub(TAIL_OVERLAP_BYTES));
    let window = &markdown_text[scan_start..];
    let check_continue = window.contains("[CONTINUE_WORK]");
    let check_blank = to_push.contains('\n') && contains_ascii_ci(window, b"blank");
    let mut stripped_marker = None;
    let mut rewrote = false;
    if check_continue
        && let Some((clean_full, ended_with_marker)) =
            persistence_mode::strip_all_continue_markers(markdown_text)
    {
        *markdown_text = clean_full;
        rewrote = true;
        stripped_marker = Some(ended_with_marker);
    }
    if check_blank
        && let Some(clean_full) =
            persistence_mode::strip_completed_silent_placeholder_lines(markdown_text)
    {
        *markdown_text = clean_full;
        rewrote = true;
    }
    (rewrote, stripped_marker)
}

impl AgentCockpitApp {
    fn expire_vpn_notice(&mut self, cx: &mut Context<Self>) {
        self.vpn_banner_task = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(super::updates::NOTICE_LIFETIME).await;
            let _ = weak.update(cx, |app, cx| {
                app.vpn_banner = None;
                cx.notify();
            });
        }));
    }

    // Each changed message replaces its old timer. Approval requests, conflicts
    // and actions awaiting a decision are separate state and never expire here.
    pub(super) fn sync_notices(&mut self, cx: &mut Context<Self>) {
        let setup = self.vpn_policy == VpnGuardPolicy::StrictAppOnly
            && self.vpn_info.service_status.available_profiles.is_empty()
            && !self.vpn_info.state.is_protected();
        if !setup {
            self.vpn_setup_notified = false;
        } else if !self.vpn_setup_notified && self.vpn_banner.is_none() {
            self.vpn_setup_notified = true;
            self.vpn_banner = Some(GuardBanner {
                blocked: true, ok: false,
                text: crate::i18n::t("Strict mode requires a Cockpit tunnel for Claude and Codex.",
                    "El modo estricto requiere un túnel de Cockpit para Claude y Codex.").to_owned(),
            });
            self.expire_vpn_notice(cx);
        }
        macro_rules! expire {
            ($($field:ident),+) => {$({
                let key = stringify!($field);
                if let Some(message) = &self.$field {
                    if self.notice_timers.get(key).is_none_or(|(seen, _)| seen != message) {
                        let timer = cx.spawn(async move |weak, cx| {
                            cx.background_executor().timer(super::updates::NOTICE_LIFETIME).await;
                            let _ = weak.update(cx, |app, cx| {
                                if let Some((seen, _)) = app.notice_timers.remove(key)
                                    && app.$field.as_ref() == Some(&seen)
                                {
                                    app.$field = None;
                                    cx.notify();
                                }
                            });
                        });
                        self.notice_timers.insert(key, (message.clone(), timer));
                    }
                } else if !self.notice_timers.is_empty() {
                    self.notice_timers.remove(key);
                }
            })+}
        }
        expire!(worktree_status_msg, attach_notice, prompt_opt_notice, git_publish_notice,
            terminal_notice, preview_notice, bot_notice, skill_notice, model_notice, profile_notice,
            account_notice, remote_notice, cloud_notice, privacy_notice, bridge_notice, colab_notice,
            bench_notice, license_notice, bug_notice, onboarding_notice);
    }

    pub(in crate::app) fn apply_runtime_events(&mut self, events: Vec<RuntimeEvent>, cx: &mut Context<Self>) {
        let mut touched_active = false;
        let mut should_notify = false;
        let mut has_terminal_event = false;
        let mut pending_md: Vec<(AgentId, String)> = Vec::new();
        for event in events {
            match event {
                RuntimeEvent::Vpn(vpn_ev) => {
                    should_notify = true;
                    match vpn_ev {
                    VpnEvent::StatusUpdated(info) => {
                        let was_connected = self.vpn_info.state
                            == orchestrator_core::VpnConnectionState::Connected;
                        let now_connected =
                            info.state == orchestrator_core::VpnConnectionState::Connected;
                        if info.state.is_protected()
                            && matches!(&self.vpn_banner, Some(b) if b.blocked)
                        {
                            self.vpn_banner = None;
                        }
                        self.vpn_info = info;
                        if !was_connected && now_connected {
                            for slot in 0..4 {
                                let stale_or_failed = match self.account_telemetry[slot].as_ref() {
                                    None => true,
                                    Some(t) => {
                                        !t.logged_in
                                            || t.windows.is_empty()
                                            || t.auth_state.as_ref().is_some_and(|s| {
                                                !matches!(s, accounts::AuthState::Connected)
                                            })
                                    }
                                };
                                if stale_or_failed {
                                    self.last_accounts_refresh_at[slot] = None;
                                }
                            }
                            self.quota_dirty = true;
                            self.refresh_all_accounts_telemetry_force(cx);
                        }
                    }
                    VpnEvent::ControlFeedback {
                        success, message, ..
                    } => {
                        self.vpn_banner = Some(GuardBanner {
                            blocked: !success,
                            ok: success,
                            text: message,
                        });
                        self.expire_vpn_notice(cx);
                    }
                    VpnEvent::AgentGuardTriggered {
                        agent_name,
                        agent_kind,
                        blocked,
                        reason,
                        ..
                    } => {
                        let prefix = if blocked { "BLOQUEADO" } else { "AVISO" };
                        self.expire_vpn_notice(cx);
                        self.vpn_banner = Some(GuardBanner {
                            blocked,
                            ok: false,
                            text: format!(
                                "{prefix}: {} ({}) — {reason}",
                                agent_name,
                                agent_kind.display_name()
                            ),
                        });
                    }
                    }
                }
                RuntimeEvent::Agent(AgentEvent::MarkdownDelta {
                    agent_id, markdown, ..
                }) => {
                    if let Some((_, buf)) = pending_md.iter_mut().find(|(id, _)| *id == agent_id) {
                        buf.push_str(&markdown);
                    } else {
                        pending_md.push((agent_id, markdown));
                    }
                }
                RuntimeEvent::Agent(agent_ev) => {
                    // Flush buffered markdown deltas BEFORE lifecycle transitions (Completed/Error/StatusChanged)
                    // so handle_completed_event always sees the full text delivered in the same 66ms batch.
                    let needs_md_flush = matches!(
                        agent_ev,
                        AgentEvent::Completed { .. }
                            | AgentEvent::Error { .. }
                            | AgentEvent::StatusChanged { .. }
                    );
                    if needs_md_flush {
                        has_terminal_event = true;
                    }
                    if needs_md_flush && !pending_md.is_empty() {
                        let (flushed_active, flushed_notify) =
                            self.flush_pending_markdown(&mut pending_md, cx);
                        touched_active |= flushed_active;
                        should_notify |= flushed_notify;
                    }
                    let sidebar_visible = matches!(
                        agent_ev,
                        AgentEvent::StatusChanged { .. }
                            | AgentEvent::Completed { .. }
                            | AgentEvent::Error { .. }
                    );
                    if self.apply_agent_event(agent_ev, cx) {
                        touched_active = true;
                        should_notify = true;
                    } else if sidebar_visible {
                        should_notify = true;
                    }
                }
            }
        }
        if !pending_md.is_empty() {
            let (flushed_active, flushed_notify) = self.flush_pending_markdown(&mut pending_md, cx);
            touched_active |= flushed_active;
            should_notify |= flushed_notify;
        }
        if touched_active
            && (self.chat_list_state.is_following_tail()
                || self.chat_list_state.max_offset_for_scrollbar().y
                    + self.chat_list_state.scroll_px_offset_for_scrollbar().y
                    <= px(48.))
        {
            self.scroll_chat_to_bottom();
        }
        if should_notify
            && self.threads.iter().any(|t| t.is_running())
            && self.last_stream_save.elapsed().as_secs() >= 25
        {
            self.last_stream_save = std::time::Instant::now();
            self.save_workspace_snapshot();
        }
        if should_notify {
            if self.remote.as_ref().is_some_and(|r| r.should_publish_snapshot()) {
                if has_terminal_event {
                    self.remote_snapshot_fp = None;
                }
                self.publish_remote_snapshot_if_due(cx);
            }
            cx.notify();
        }
    }

    fn flush_pending_markdown(
        &mut self,
        pending_md: &mut Vec<(AgentId, String)>,
        cx: &mut Context<Self>,
    ) -> (bool, bool) {
        let mut touched_active = false;
        let mut should_notify = false;
        for (agent_id, merged) in pending_md.drain(..) {
            let now_inst = std::time::Instant::now();
            self.last_event_at_by_run.insert(agent_id, now_inst);
            self.first_delta_at.entry(agent_id).or_insert(now_inst);
            let (cleaned, had_noise) = clean_internal_agent_noise(&merged);
            if had_noise {
                self.pending_md_break.insert(agent_id);
            }
            if cleaned.is_empty() {
                continue;
            }
            let need_break = self.pending_md_break.remove(&agent_id);
            if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                let t_id = thread.id;
                let turn = &mut thread.turns[turn_ix];
                if turn.markdown_text.trim().is_empty() && cleaned.trim().is_empty() {
                    continue;
                }
                let mut to_push = String::new();
                if need_break
                    && !turn.markdown_text.trim().is_empty()
                    && !turn.markdown_text.ends_with("\n\n")
                    && !cleaned.starts_with('\n')
                {
                    if turn.markdown_text.ends_with('\n') {
                        to_push.push('\n');
                    } else {
                        to_push.push_str("\n\n");
                    }
                }
                to_push.push_str(&cleaned);
                let (rewrote, stripped_marker) =
                    append_and_sanitize_stream_delta(&mut turn.markdown_text, &to_push);
                if rewrote {
                    turn.markdown_state = None;
                    turn.frozen_markdown = None;
                } else if let Some(ref md) = turn.markdown_state {
                    md.view.update(cx, |state, cx| {
                        state.push_str(&to_push, cx);
                    });
                }
                if stripped_marker == Some(true)
                    && let Some(progress) = self.persistent_runs.get_mut(&t_id)
                {
                    progress.saw_continue_marker = true;
                }
                if self.active_thread == Some(t_id) {
                    touched_active = true;
                    should_notify = true;
                }
            }
        }
        (touched_active, should_notify)
    }

    pub(in crate::app) fn find_turn_mut(&mut self, agent_id: AgentId) -> Option<(&mut ChatThread, usize)> {
        self.last_event_at_by_run.insert(agent_id, std::time::Instant::now());
        let (thread_id, turn_ix) = *self.run_to_thread.get(&agent_id)?;
        if self.dismissed_threads.contains(&thread_id) {
            return None;
        }
        let thread = self.threads.iter_mut().find(|t| t.id == thread_id)?;
        if turn_ix >= thread.turns.len() {
            return None;
        }
        Some((thread, turn_ix))
    }

    pub(in crate::app) fn apply_agent_event(&mut self, ev: AgentEvent, cx: &mut Context<Self>) -> bool {
        match ev {
            AgentEvent::Spawned {
                agent_id,
                working_dir,
                ..
            } => {
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let t_id = thread.id;
                    let turn = &mut thread.turns[turn_ix];
                    turn.working_dir = working_dir;
                    turn.status = AgentStatus::Thinking;
                    turn.status_reason = Some("Conectando…".into());
                    return self.active_thread == Some(t_id);
                }
                false
            }
            AgentEvent::SessionInitialized {
                agent_id,
                kind,
                session_id,
                ..
            } => {
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id)
                    && thread.active_turn_ix == Some(turn_ix)
                {
                    let slot = kind_slot(kind);
                    thread.cli_sessions[slot] = Some(session_id);
                    if self.last_stream_save.elapsed().as_secs() >= 4 {
                        self.last_stream_save = std::time::Instant::now();
                        self.save_workspace_snapshot();
                    }
                }
                false
            }
            AgentEvent::StatusChanged {
                agent_id,
                status,
                reason,
                ..
            } => {
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    // Prevent stale active status updates from reverting a finished/stopped turn to Thinking.
                    if status.is_active() && thread.active_run_id != Some(agent_id) {
                        return false;
                    }
                    let t_id = thread.id;
                    let turn = &mut thread.turns[turn_ix];
                    turn.status = status;
                    turn.status_reason = reason;
                    if status == AgentStatus::Idle && thread.active_run_id == Some(agent_id) {
                        thread.active_run_id = None;
                    }
                    return self.active_thread == Some(t_id);
                }
                false
            }
            AgentEvent::MarkdownDelta {
                agent_id, markdown, ..
            } => {
                let (cleaned, had_noise) = clean_internal_agent_noise(&markdown);
                if had_noise {
                    self.pending_md_break.insert(agent_id);
                }
                if cleaned.is_empty() {
                    return false;
                }
                let need_break = self.pending_md_break.remove(&agent_id);
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let t_id = thread.id;
                    let turn = &mut thread.turns[turn_ix];
                    if turn.markdown_text.trim().is_empty() && cleaned.trim().is_empty() {
                        return false;
                    }
                    let mut to_push = String::new();
                    if need_break
                        && !turn.markdown_text.trim().is_empty()
                        && !turn.markdown_text.ends_with("\n\n")
                        && !cleaned.starts_with('\n')
                    {
                        if turn.markdown_text.ends_with('\n') {
                            to_push.push('\n');
                        } else {
                            to_push.push_str("\n\n");
                        }
                    }
                    to_push.push_str(&cleaned);
                    let (rewrote, stripped_marker) =
                        append_and_sanitize_stream_delta(&mut turn.markdown_text, &to_push);
                    if rewrote {
                        turn.markdown_state = None;
                        turn.frozen_markdown = None;
                    } else if let Some(ref md) = turn.markdown_state {
                        md.view.update(cx, |state, cx| {
                            state.push_str(&to_push, cx);
                        });
                    }
                    if let Some(progress) = self.persistent_runs.get_mut(&t_id) {
                        if let Some(ended) = stripped_marker {
                            progress.saw_continue_marker = ended;
                        } else if !cleaned.trim().is_empty() {
                            progress.saw_continue_marker = false;
                        }
                    }
                    return self.active_thread == Some(t_id);
                }
                false
            }
            AgentEvent::AnsiOutput {
                agent_id,
                channel,
                raw_ansi,
                ..
            } => {
                let mut notify_active = false;
                let active = self.active_thread;
                let panel = self.right_panel_open && self.right_panel_terminal_open;
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let t_id = thread.id;
                    let turn = &mut thread.turns[turn_ix];
                    let segments = turn
                        .ansi_parser
                        .get_or_insert_with(AnsiParser::new)
                        .parse_chunk(&raw_ansi);
                    if !segments.is_empty() {
                        if turn.ansi_lines.len() >= 600 {
                            turn.ansi_lines.drain(..200);
                        }
                        turn.ansi_lines.push(segments);
                        // Refresh on stdout too, even for events without a Markdown delta.
                        notify_active = (panel || turn.show_raw || turn.ansi_lines.len() == 1)
                            && active == Some(t_id);
                    }
                    if channel == orchestrator_core::StreamChannel::Stderr {
                        let cleaned = AnsiParser::strip_ansi(&raw_ansi);
                        let trimmed = cleaned.trim();
                        if !trimmed.is_empty()
                            && !trimmed.starts_with("Warning: no stdin data")
                            && !trimmed.starts_with("Reading additional input")
                            && !trimmed.contains("UV_HANDLE_CLOSING")
                        {
                            if turn.process_logs.len() >= 200 {
                                turn.process_logs.drain(..50);
                            }
                            turn.process_logs.push(trimmed.to_string());
                            notify_active = self.active_thread == Some(t_id);
                        }
                    }
                }
                notify_active
            }
            AgentEvent::ToolActivity { agent_id, tool_name, summary, .. } => {
                self.first_delta_at
                    .entry(agent_id)
                    .or_insert_with(std::time::Instant::now);
                self.handle_tool_activity_event(agent_id, tool_name, summary, cx)
            }
            AgentEvent::ThinkingDelta {
                agent_id, thought, ..
            } => {
                self.first_delta_at
                    .entry(agent_id)
                    .or_insert_with(std::time::Instant::now);
                let mut mark_md_break = false;
                let mut active_hit = false;
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let t_id = thread.id;
                    let turn = &mut thread.turns[turn_ix];
                    mark_md_break = !turn.markdown_text.is_empty();
                    turn.thinking_text.push_str(&thought);
                    if turn.thinking_text.len() > 12_000 {
                        let cut = turn.thinking_text.len() - 10_000;
                        let safe_cut = turn
                            .thinking_text
                            .char_indices()
                            .find(|(i, _)| *i >= cut)
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                        turn.thinking_text.drain(..safe_cut);
                    }
                    if let Some(last_ln) = turn
                        .thinking_text
                        .lines()
                        .rev()
                        .map(str::trim)
                        .find(|l| !l.is_empty())
                    {
                        turn.status_reason =
                            Some(format!("Pensando… {}", clip_chars(last_ln, 56)));
                    }
                    active_hit = self.active_thread == Some(t_id);
                }
                if mark_md_break {
                    self.pending_md_break.insert(agent_id);
                }
                active_hit
            }
            AgentEvent::FileTouched {
                agent_id,
                path,
                modified,
                snippet,
                ..
            } => {
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let t_id = thread.id;
                    let turn = &mut thread.turns[turn_ix];
                    let _ = short_file_label(&path);
                    if modified {
                        turn.status_reason = Some(crate::i18n::t("Thinking…", "Pensando…").to_string());
                        if let Some(existing) = turn
                            .modified_files
                            .iter_mut()
                            .find(|e| e.path == path)
                        {
                            if let Some(sn) = snippet {
                                existing.snippet = Some(sn);
                            }
                        } else {
                            if turn.modified_files.len() >= 200 {
                                turn.modified_files.drain(..40);
                            }
                            turn.modified_files.push(ModifiedFileEntry { path, snippet });
                        }
                    } else {
                        turn.status_reason = Some(crate::i18n::t("Thinking…", "Pensando…").to_string());
                        if !turn.analyzed_files.contains(&path) {
                            if turn.analyzed_files.len() >= 200 {
                                turn.analyzed_files.drain(..40);
                            }
                            turn.analyzed_files.push(path);
                        }
                    }
                    return self.active_thread == Some(t_id);
                }
                false
            }
            AgentEvent::Usage {
                agent_id,
                input_tokens,
                output_tokens,
                cache_tokens,
                thinking_tokens,
                cost_usd,
                ..
            } => self.handle_usage_event(
                agent_id,
                input_tokens,
                output_tokens,
                cache_tokens,
                thinking_tokens,
                cost_usd,
            ),
            AgentEvent::Quota {
                agent_id, summary, ..
            } => {
                let mut turn_kind = None;
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    turn_kind = Some(thread.turns[turn_ix].kind);
                    thread.quota = Some(summary.clone());
                }
                if turn_kind == Some(AgentKind::ClaudeCode) {
                    let slot = kind_slot(AgentKind::ClaudeCode);
                    let profile = self.account_choice[slot].clone();
                    cx.spawn(async move |weak, cx| {
                        let win = cx
                            .background_executor()
                            .spawn(async move {
                                accounts::record_claude_quota_summary(profile.as_deref(), &summary)
                            })
                            .await;
                        if let Some(win) = win {
                            let _ = weak.update(cx, |this, cx| {
                                let tel = this.account_telemetry[slot].get_or_insert_with(|| {
                                    accounts::AccountTelemetry {
                                        logged_in: true,
                                        account_label: "Claude".into(),
                                        ..Default::default()
                                    }
                                });
                                accounts::upsert_claude_quota_window(&mut tel.windows, win);
                                accounts::normalize_expired_quota_windows(
                                    &mut tel.windows,
                                    chrono::Utc::now().timestamp(),
                                );
                                cx.notify();
                            });
                        }
                    })
                    .detach();
                }
                false
            }
            AgentEvent::TaskPlanUpdated {
                agent_id,
                plan,
                replace,
                ..
            } => {
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let t_id = thread.id;
                    let plan_for_thread = plan.clone();
                    let had_thread_plan = thread.action_plan.as_ref().is_some_and(|p| !p.is_empty());
                    let prev_all_done = thread.action_plan.as_ref().is_some_and(|p| {
                        let (d, t) = p.leaf_counts();
                        t > 0 && d == t && p.reopened_labels().is_empty()
                    });
                    let is_fresh_plan = !had_thread_plan || (replace && prev_all_done);
                    let keep_expanded = if is_fresh_plan {
                        true
                    } else {
                        !thread.action_plan_collapsed
                    };
                    // Fold older turns' checklists down to 1-line bars so sequence stays clean without duplication.
                    for (ix, earlier) in thread.turns.iter_mut().enumerate() {
                        if ix < turn_ix && earlier.task_plan.is_some() {
                            earlier.show_tasks = false;
                        }
                    }
                    let turn = &mut thread.turns[turn_ix];
                    let first_plan = turn.task_plan.is_none();
                    if first_plan && !replace {
                        // An ID-only update must retain the rest of this conversation's checklist.
                        turn.task_plan = thread.action_plan.clone();
                    }
                    let target = turn
                        .task_plan
                        .get_or_insert_with(orchestrator_core::TaskPlan::default);
                    target.merge_update(plan, replace);
                    if first_plan {
                        turn.show_tasks = keep_expanded;
                    }
                    let status_active = target.active_task_label();
                    let (done, total) = target.leaf_counts();
                    if let Some(active) = status_active {
                        turn.status_reason = Some(format!("Fase ({done}/{total}) · {}", clip_chars(&active, 56)));
                    }
                    // Mirror into thread-level living Action Plan so it survives turns, compaction & restarts.
                    let thread_plan = thread
                        .action_plan
                        .get_or_insert_with(orchestrator_core::TaskPlan::default);
                    thread_plan.merge_update(plan_for_thread, replace);
                    if is_fresh_plan && !thread_plan.is_empty() {
                        thread.action_plan_collapsed = false;
                    }
                    let plan_for_cluster = thread_plan.clone();
                    super::turn_plan::sync_plan_with_cluster(None, &plan_for_cluster);
                    if self.last_stream_save.elapsed().as_secs() >= 4 {
                        self.last_stream_save = std::time::Instant::now();
                        self.save_workspace_snapshot();
                    }
                    return self.active_thread == Some(t_id);
                }
                false
            }
            AgentEvent::Completed { agent_id, exit_code, .. } => {
                self.handle_completed_event(agent_id, exit_code, cx)
            }
            AgentEvent::ToolFailed {
                agent_id,
                server,
                tool,
                arguments,
                message,
                ..
            } => {
                let is_active = self
                    .run_to_thread
                    .get(&agent_id)
                    .is_some_and(|(t, _)| self.active_thread == Some(*t));
                self.record_tool_failure(agent_id, server, tool, arguments, message);
                is_active
            }
            AgentEvent::Error { agent_id, message, .. } => {
                self.handle_error_event(agent_id, message, cx)
            }
        }
    }
}

#[cfg(test)]
mod streaming_sanitize_tests {
    use super::*;

    #[test]
    fn split_continue_marker_and_blank_placeholders_are_stripped_linearly() {
        let mut buf = String::new();
        assert_eq!(append_and_sanitize_stream_delta(&mut buf, "Hola mundo\n[CONT"), (false, None));
        assert_eq!(
            append_and_sanitize_stream_delta(&mut buf, "INUE_WORK]"),
            (true, Some(true))
        );
        assert_eq!(buf, "Hola mundo");

        // Split placeholder terminated by newline must strip once newline arrives.
        assert_eq!(append_and_sanitize_stream_delta(&mut buf, "\n(bla"), (false, None));
        assert_eq!(append_and_sanitize_stream_delta(&mut buf, "nk)"), (false, None));
        assert_eq!(append_and_sanitize_stream_delta(&mut buf, "\nSiguiente"), (true, None));
        assert_eq!(buf, "Hola mundo\nSiguiente");

        // Partial word "blank" + "et\n" must NOT be stripped.
        assert_eq!(append_and_sanitize_stream_delta(&mut buf, "\nblank"), (false, None));
        assert_eq!(append_and_sanitize_stream_delta(&mut buf, "et\n"), (false, None));
        assert_eq!(buf, "Hola mundo\nSiguiente\nblanket\n");
    }

    #[test]
    fn utf8_multibyte_overlap_and_long_stream_never_panic_or_stall() {
        let mut buf = String::from("Intro con blanket y emojis 🚀🔥✨ — texto largo inicial.\n");
        let chunk = "Áéíóú ñandú 🚀 línea de respuesta normal sin marcadores.\n";
        for _ in 0..2_000 {
            let (rewrote, marker) = append_and_sanitize_stream_delta(&mut buf, chunk);
            assert!(!rewrote);
            assert_eq!(marker, None);
        }
        assert!(buf.len() > 100_000);
        // Marker appended after 100KB still strips cleanly.
        let (rewrote, marker) = append_and_sanitize_stream_delta(&mut buf, "[CONTINUE_WORK]\n");
        assert!(rewrote);
        assert_eq!(marker, Some(true));
        assert!(!buf.contains("[CONTINUE_WORK]"));
    }
}
