use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn handle_error_event(
        &mut self,
        agent_id: AgentId,
        message: String,
        cx: &mut Context<Self>,
    ) -> bool {
                orchestrator_runtime::diagnostics::clear_recovery_async(agent_id);
                if self.watchdog_killed_runs.remove(&agent_id) {
                    self.finish_usage(agent_id, false);
                    self.turn_started_at.remove(&agent_id);
                    self.first_delta_at.remove(&agent_id);
                    self.last_tool_at.remove(&agent_id);
                    self.last_event_at_by_run.remove(&agent_id);
                    self.turn_model_ids.remove(&agent_id);
                    self.pending_md_break.remove(&agent_id);
                    self.delegation_logged.remove(&agent_id);
                    return false;
                }
                let mut pending_bug: Option<(AgentKind, String, Vec<String>)> = None;
                let mut err_meta: Option<(ThreadId, usize, AgentKind, String, String)> = None;
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    if thread.active_run_id == Some(agent_id) && thread.interrupting {
                        // Ignora errores transitorios del proceso al matarse durante "Interrumpir y enviar":
                        // el evento `Completed` inmediato avanzará la cola limpiamente.
                        return false;
                    }
                    if thread.active_run_id != Some(agent_id)
                        && !thread.turns[turn_ix].status.is_active()
                    {
                        return false;
                    }
                    let t_id = thread.id;
                    if thread.active_run_id == Some(agent_id) {
                        thread.active_run_id = None;
                        thread.interrupting = false;
                    }
                    if !thread.queued_prompts.is_empty() {
                        thread.queue_paused = true;
                    }
                    let turn = &mut thread.turns[turn_ix];
                    if !turn.is_user
                        && let Some(cleaned) =
                            persistence_mode::strip_silent_placeholder_lines(&turn.markdown_text)
                    {
                        turn.markdown_text = cleaned;
                        turn.frozen_markdown = None;
                        turn.markdown_state = None;
                    }
                    let turn_kind = turn.kind;
                    let turn_model = turn.model_label.clone();
                    turn.status = AgentStatus::Error;
                    turn.status_reason = None;
                    let mut chosen = prefer_failure_text(Some(&message), turn.error_text.as_deref())
                        .unwrap_or(&message).to_owned();
                    if turn_kind == AgentKind::Antigravity && is_agy_interrupted_error(&chosen) {
                        // Self-heal stale AGY conversation_id so retries don't loop `interrupted` 10x.
                        thread.cli_sessions[kind_slot(turn_kind)] = None;
                        thread.compact_pending = true;
                        chosen = "Antigravity devolvió 'interrupted' en la sesión previa; sesión reiniciada automáticamente (pulsa Continuar donde quedó o escribe para retomar en sesión limpia).".into();
                    } else if turn_kind == AgentKind::Antigravity && is_agy_stale_session_error(&chosen) {
                        // Self-heal broken AGY conversation_id on INVALID_ARGUMENT / code 400.
                        thread.cli_sessions[kind_slot(turn_kind)] = None;
                        thread.compact_pending = true;
                    } else if turn_kind == AgentKind::OpenCode && is_opencode_drain_session_error(&chosen) {
                        // Self-heal stale OpenCode session ID so the automatic retry runs on a fresh session.
                        thread.cli_sessions[kind_slot(turn_kind)] = None;
                    } else if (chosen.contains("UNAUTHENTICATED")
                        || chosen.contains("Eligibility check failed"))
                        && !is_transient_network_drop(&chosen)
                    {
                        chosen = format!(
                            "{chosen} — Sesión AGY expirada en este equipo: ejecuta `agy auth login` o reconecta tu cuenta en Cuentas."
                        );
                    }
                    if turn.error_text.as_deref() != Some(chosen.as_str()) && !is_usage_failure(&chosen) {
                        let tail = collect_turn_ansi_tail(&turn.ansi_lines, 12);
                        pending_bug = Some((turn.kind, turn.model_label.clone(), tail));
                    }
                    turn.error_text = Some(chosen.clone());
                    err_meta = Some((t_id, turn_ix, turn_kind, turn_model, chosen));
                }
                if let Some((t_id, turn_ix, turn_kind, turn_model, msg_for_limit)) = err_meta {
                    self.finish_usage(agent_id, false);
                    let is_active = self.active_thread == Some(t_id);
                    self.last_tool_at.remove(&agent_id);
                    self.last_event_at_by_run.remove(&agent_id);
                    self.first_delta_at.remove(&agent_id);
                    self.pending_md_break.remove(&agent_id);
                    let mut err_ms = 0u64;
                    if let (Some(started), Some((mk, mid, mlabel))) = (
                        self.turn_started_at.remove(&agent_id),
                        self.turn_model_ids.remove(&agent_id),
                    ) {
                        let ms = started.elapsed().as_millis() as u64;
                        err_ms = ms;
                        router::record_turn_observation(
                            &mut self.benchmarks,
                            mk,
                            &mid,
                            &mlabel,
                            ms,
                            0,
                            false,
                            Some(msg_for_limit.chars().take(90).collect()),
                        );
                        let snap = self.benchmarks.clone();
                        std::thread::spawn(move || {
                            let _ = router::save_benchmarks(&snap);
                        });
                    }
                    if is_invalid_model_selection_error(&msg_for_limit) {
                        if turn_kind == AgentKind::Antigravity {
                            orchestrator_runtime::accounts::invalidate_agy_models_cache();
                        }
                        self.sync_discovered_models_async(cx);
                    }
                    let _ = is_active;
                    if let Some(th) = self.threads.iter_mut().find(|t| t.id == t_id) {
                        th.attention_dismissed_turns = None;
                        th.needs_attention = Some("Error".into());
                    }
                    self.sync_tray_attention_badge();
                    let err_trace = orchestrator_runtime::telemetry::TrajectoryTrace {
                        ts_utc: chrono::Utc::now().timestamp(),
                        engine: kind_short(turn_kind).to_string(),
                        model: turn_model,
                        task_class: "Error".into(),
                        read_only: self.thread_access(t_id) == PermissionProfile::SafeReadOnly,
                        tool_sequence: Vec::new(),
                        tool_failures: 1,
                        thinking_chars: 0,
                        thinking_aborted: false,
                        loop_aborted: false,
                        modified_files_count: 0,
                        input_tokens: 0,
                        output_tokens: 0,
                        latency_ms: err_ms,
                        cost_usd: None,
                        success: false,
                        failure_signature: orchestrator_runtime::telemetry::classify_failure_signature(
                            &[],
                            1,
                            false,
                            false,
                            msg_for_limit.to_ascii_lowercase().contains("timeout")
                                || msg_for_limit.to_ascii_lowercase().contains("silencio"),
                            false,
                        ),
                    };
                    std::thread::spawn(move || {
                        orchestrator_runtime::telemetry::append_trajectory_trace(&err_trace);
                    });
                    let retried_oc = self.try_retry_stale_session(
                        t_id,
                        turn_ix,
                        turn_kind,
                        &msg_for_limit,
                        cx,
                    );
                    if !retried_oc
                        && let Some((k, m_label, tail)) = pending_bug
                    {
                        self.record_bug_entry(agent_id, k, m_label, None, msg_for_limit.clone(), tail);
                    }
                    let failed_over = !retried_oc
                        && self.try_hot_failover(t_id, turn_ix, turn_kind, &msg_for_limit, cx);
                    let scheduled_resume = !retried_oc
                        && !failed_over
                        && self.try_schedule_auto_resume(t_id, turn_ix, turn_kind, &msg_for_limit);
                    let _ = self.handle_long_run_turn_finished(
                        t_id,
                        turn_ix,
                        turn_kind,
                        false,
                        false,
                        Some(&msg_for_limit),
                        retried_oc || failed_over || scheduled_resume,
                        cx,
                    );
                    if !retried_oc && !failed_over && !scheduled_resume {
                        if self.bot_for_thread(t_id).is_some() {
                            desktop_pet::chat_manager::clear_pet_notice(cx, t_id);
                            desktop_pet::status::record_outcome(cx, t_id, true, is_active);
                        }
                        self.notify_desktop_turn_outcome(
                            t_id,
                            turn_ix,
                            is_active,
                            true,
                            Some(&msg_for_limit),
                        );
                        self.on_managed_thread_finished(
                            t_id,
                            turn_ix,
                            true,
                            Some(&msg_for_limit),
                            cx,
                        );
                        self.on_chat_relay_turn_finished(
                            t_id,
                            turn_ix,
                            true,
                            Some(&msg_for_limit),
                            cx,
                        );
                    }
                    self.save_workspace_snapshot();
                    return is_active;
                }
                false
    }
}

impl AgentCockpitApp {
    /// Al recibir `Failed to drain Session` (OpenCode) o `INVALID_ARGUMENT / code 400 / interrupted` (AGY),
    /// limpia el ID de sesión obsoleto y reintenta automáticamente una sola vez el mismo turno
    /// en una sesión limpia (con compactación pendiente para AGY).
    pub(in crate::app) fn try_retry_stale_session(
        &mut self,
        thread_id: ThreadId,
        turn_ix: usize,
        turn_kind: AgentKind,
        err_text: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let (retry_reason, dispatch_reason, force_compact) = match turn_kind {
            AgentKind::OpenCode if is_opencode_drain_session_error(err_text) => (
                OPENCODE_DRAIN_RETRY_REASON,
                "OpenCode · sesión limpia (reintento 1/1)",
                false,
            ),
            AgentKind::Antigravity if is_agy_stale_session_error(err_text) => (
                AGY_STALE_SESSION_RETRY_REASON,
                "Antigravity · sesión limpia (reintento 1/1)",
                true,
            ),
            AgentKind::Antigravity if is_agy_interrupted_error(err_text) => (
                AGY_STALE_SESSION_RETRY_REASON,
                "Antigravity · sesión limpia tras 'interrupted' (reintento 1/1)",
                true,
            ),
            _ => return false,
        };
        let (turn_id, model_label, orig_prompt, attachments) = {
            let Some(thread) = self.threads.iter().find(|t| t.id == thread_id && !t.is_trashed()) else {
                return false;
            };
            let Some(turn) = thread.turns.get(turn_ix) else {
                return false;
            };
            if self.failover_attempted_turns.contains(&turn.id)
                || !stale_session_retry_allowed(turn_kind, err_text, &turn.markdown_text)
                || turn.status_reason.as_deref() == Some(retry_reason)
            {
                return false;
            }
            let already_retried = thread.turns[..turn_ix]
                .iter()
                .rev()
                .find(|t| !t.is_user)
                .is_some_and(|prev| prev.status_reason.as_deref() == Some(retry_reason));
            if already_retried {
                return false;
            }
            let up_to = turn_ix.min(thread.turns.len().saturating_sub(1));
            let Some(ut) = thread.turns[..=up_to]
                .iter()
                .rev()
                .find(|u| u.is_user && !u.user_text.trim().is_empty())
            else {
                return false;
            };
            let clean_prompt = ut
                .user_text
                .split("\n\n[Adjuntos:")
                .next()
                .unwrap_or(&ut.user_text)
                .trim()
                .to_string();
            if clean_prompt.is_empty() {
                return false;
            }
            (turn.id, turn.model_label.clone(), clean_prompt, ut.attachments.clone())
        };

        self.failover_attempted_turns.insert(turn_id);
        let slot = kind_slot(turn_kind);
        if let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            th.cli_sessions[slot] = None;
            if force_compact && !th.turns.is_empty() {
                th.compact_pending = true;
            }
            th.queue_paused = false;
            if let Some(turn) = th.turns.get_mut(turn_ix) {
                turn.status_reason = Some(retry_reason.into());
            }
        }

        let model = self
            .available_models()
            .into_iter()
            .find(|m| m.kind == turn_kind && m.label == model_label)
            .unwrap_or_else(|| self.thread_model(thread_id));
        self.dispatch_turn_in_thread(
            Some(thread_id),
            orig_prompt,
            model,
            turn_kind,
            slot,
            attachments,
            None,
            Some(dispatch_reason.into()),
            cx,
        );
        true
    }
}
