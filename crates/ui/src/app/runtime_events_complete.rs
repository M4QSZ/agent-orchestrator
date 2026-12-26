//! Manejadores de finalización (`Completed`) y fallo (`Error`) de turnos de agente.

use super::*;

const OPENCODE_DRAIN_RETRY_REASON: &str = "⚡ OpenCode · sesión reiniciada (reintentando en sesión limpia)";
const AGY_STALE_SESSION_RETRY_REASON: &str = "⚡ Antigravity · sesión reiniciada (reintentando en sesión limpia)";
pub(in crate::app) const SHORT_NARRATION_RETRY_LIMIT_CHARS: usize = 400;

pub(in crate::app) fn is_opencode_drain_session_error(message: &str) -> bool {
    message.to_ascii_lowercase().contains("failed to drain session")
}

pub(in crate::app) fn is_agy_stale_session_error(message: &str) -> bool {
    let low = message.to_ascii_lowercase();
    low.contains("invalid_argument")
        || low.contains("invalid argument")
        || low.contains("code 400")
        || low.contains("code: 400")
        || low.contains("status 400")
}

pub(in crate::app) fn is_invalid_model_selection_error(message: &str) -> bool {
    let low = message.to_ascii_lowercase();
    low.contains("model unavailable")
        || low.contains("model not found")
        || low.contains("invalid model")
        || low.contains("not recognized as a known model")
        || low.contains("unsupported model")
        || low.contains("unknown model")
        || low.contains("not available")
}

pub(in crate::app) fn is_agy_interrupted_error(message: &str) -> bool {
    let trimmed = message.trim().to_ascii_lowercase();
    trimmed == "interrupted"
        || trimmed.ends_with(": interrupted")
        || trimmed.contains("devolvió 'interrupted'")
        || trimmed.contains("returned 'interrupted'")
}

pub(in crate::app) fn stale_session_retry_allowed(
    turn_kind: AgentKind,
    err_text: &str,
    markdown_text: &str,
) -> bool {
    let trimmed_chars = markdown_text.trim().chars().count();
    match turn_kind {
        AgentKind::OpenCode if is_opencode_drain_session_error(err_text) => trimmed_chars == 0,
        AgentKind::Antigravity
            if is_agy_stale_session_error(err_text) || is_agy_interrupted_error(err_text) =>
        {
            trimmed_chars < SHORT_NARRATION_RETRY_LIMIT_CHARS
        }
        _ => false,
    }
}

pub(in crate::app) fn cache_hit_ratio_pct(kind: AgentKind, input: u64, cache: u64) -> f32 {
    let denom = if kind == AgentKind::CodexCli {
        input.max(cache)
    } else {
        input.saturating_add(cache)
    };
    if denom > 0 {
        ((cache as f64 / denom as f64) * 100.0).clamp(0.0, 100.0) as f32
    } else {
        0.0
    }
}

pub(in crate::app) fn is_valid_silent_persistent_step(
    is_user: bool,
    exit_code: Option<i32>,
    has_error_text: bool,
    markdown_text: &str,
    executed_work: bool,
    persistent_mode: bool,
    has_actionable_plan: bool,
) -> bool {
    !is_user
        && exit_code == Some(0)
        && !has_error_text
        && markdown_text.trim().is_empty()
        && executed_work
        && persistent_mode
        && has_actionable_plan
}

/// Decide si al terminar un turno debe despacharse inmediatamente el siguiente mensaje en cola.
///
/// - Cuando el usuario pulsa **Enviar de una vez / Interrumpir y enviar** (`interrupted = true`),
///   `manually_stopped` también es `true` (para suprimir errores falsos), pero **sí** debe avanzar
///   la cola inmediatamente.
/// - Cuando el usuario pulsa **Detener** (`manually_stopped = true`, `interrupted = false`),
///   la cola queda en pausa y NO avanza.
pub(in crate::app) fn should_advance_queue_on_complete(
    interrupted: bool,
    manually_stopped: bool,
    queue_paused: bool,
    editing_queue: bool,
    has_queued: bool,
    scheduled_resume: bool,
    failed_over: bool,
) -> bool {
    has_queued
        && !editing_queue
        && !scheduled_resume
        && !failed_over
        && (interrupted || (!manually_stopped && !queue_paused))
}

impl AgentCockpitApp {
    pub(in crate::app) fn handle_completed_event(
        &mut self,
        agent_id: AgentId,
        exit_code: Option<i32>,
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
                let mut pending_bug: Option<(AgentKind, String, String, Vec<String>)> = None;
                let mut trace_payload: Option<(
                    AgentKind,
                    String,
                    String,
                    Vec<String>,
                    u32,
                    usize,
                    usize,
                    u64,
                    u64,
                    u64,
                    Option<f64>,
                )> = None;
                let mut meta: Option<(
                    ThreadId,
                    usize,
                    AgentKind,
                    bool,
                    Option<String>,
                    bool,
                    bool,
                    u64,
                    Option<String>,
                )> = None;
                let thread_is_persistent = self
                    .run_to_thread
                    .get(&agent_id)
                    .and_then(|(tid, _)| self.threads.iter().find(|t| t.id == *tid))
                    .is_some_and(|th| {
                        self.is_thread_persistent(th)
                            && !th.marathon.as_ref().is_some_and(|m| m.active)
                            && self
                                .persistent_runs
                                .get(&th.id)
                                .is_some_and(|p| p.matches_run(agent_id))
                    });
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    if thread.active_run_id != Some(agent_id)
                        && !thread.turns[turn_ix].status.is_active()
                    {
                        return false;
                    }
                    let t_id = thread.id;
                    let mut interrupted = false;
                    if thread.active_run_id == Some(agent_id) {
                        thread.active_run_id = None;
                        interrupted = std::mem::take(&mut thread.interrupting);
                    }
                    if !thread.turns[turn_ix].is_user
                        && let Some(cleaned) = persistence_mode::strip_silent_placeholder_lines(
                            &thread.turns[turn_ix].markdown_text,
                        )
                    {
                        let turn = &mut thread.turns[turn_ix];
                        turn.markdown_text = cleaned;
                        turn.frozen_markdown = None;
                        turn.markdown_state = None;
                    }
                    let has_actionable_plan = thread.turns[turn_ix]
                        .task_plan
                        .as_ref()
                        .or(thread.action_plan.as_ref())
                        .is_some_and(persistence_mode::actionable);
                    let turn = &mut thread.turns[turn_ix];
                    let turn_kind = turn.kind;
                    let manually_stopped = interrupted || turn.status_reason.as_deref() == Some("Stopped by user")
                        || turn.status_reason.as_deref() == Some("Detenido");
                    let executed_work = turn.tools.iter().any(|(k, _)| k != STEER_TOOL_KEY)
                        || !turn.modified_files.is_empty();
                    let silent_persistent_step = is_valid_silent_persistent_step(
                        turn.is_user,
                        exit_code,
                        turn.error_text.is_some(),
                        &turn.markdown_text,
                        executed_work,
                        thread_is_persistent,
                        has_actionable_plan,
                    );
                    // `agy.exe` can exit with code 2 after finishing `agent_response: DONE` (e.g. a non-fatal
                    // denied action in `accept-edits` or a long resumed conversation). When text was already
                    // delivered and no explicit error was reported, treat the turn as completed instead of a crash.
                    let agy_completed_with_exit2 = turn_kind == AgentKind::Antigravity
                        && exit_code == Some(2)
                        && turn.error_text.is_none()
                        && !turn.markdown_text.trim().is_empty();
                    if manually_stopped {
                        turn.status = AgentStatus::Idle;
                    } else if turn.status.is_active() || turn.status == AgentStatus::Idle {
                        turn.status = if exit_code == Some(0) || exit_code.is_none() || agy_completed_with_exit2 {
                            AgentStatus::Completed
                        } else {
                            AgentStatus::Error
                        };
                    }
                    let err_hint = if !manually_stopped
                        && !agy_completed_with_exit2
                        && (turn.status == AgentStatus::Error
                            || turn.error_text.is_some()
                            || exit_code.is_some_and(|c| c != 0)
                            || (!turn.is_user
                                && !silent_persistent_step
                                && turn.markdown_text.trim().is_empty()))
                    {
                        if exit_code == Some(0) && turn.markdown_text.trim().is_empty() && turn.error_text.is_none() {
                            let eng = format!("{turn_kind:?}");
                            orchestrator_runtime::telemetry::record_silent_failure(
                                "empty_response",
                                &eng,
                                "exit 0 with empty markdown and no explicit error",
                            );
                        }
                        let tail = collect_turn_ansi_tail(&turn.ansi_lines, 40);
                        let message = prefer_failure_text(
                            turn.error_text.as_deref(),
                            tail.iter().rev().map(String::as_str),
                        ).map(str::to_owned).unwrap_or_else(|| match (turn_kind, exit_code) {
                            (AgentKind::Antigravity, Some(2)) => "Antigravity cerró con código 2 sin texto final (acción bloqueada en 'Editar archivos' o hilo muy largo >1000 pasos — usa Compactar o Acceso total).".to_string(),
                            (_, Some(code)) => format!("El agente terminó sin completar la respuesta (código {code})."),
                            (_, None) => "El agente terminó sin completar la respuesta.".to_string(),
                        });
                        if turn.error_text.as_deref() != Some(message.as_str()) && !is_usage_failure(&message) {
                            pending_bug = Some((turn_kind, turn.model_label.clone(), message.clone(), tail));
                        }
                        turn.status = AgentStatus::Error;
                        turn.error_text = Some(message.clone());
                        Some(message)
                    } else {
                        None
                    };
                    let turn_ok = !manually_stopped
                        && turn.status == AgentStatus::Completed
                        && (!turn.markdown_text.trim().is_empty() || silent_persistent_step);
                    let turn_tok = turn.usage.input + turn.usage.output;
                    let turn_model_key = format!("{} · {}", kind_short(turn_kind), turn.model_label);
                    let turn_proj = thread
                        .working_dir
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let now_ts = chrono::Utc::now().timestamp();
                    if turn_ok && !turn.modified_files.is_empty() {
                        let df = orchestrator_runtime::telemetry::TelemetryEvent::DiffFeedback {
                            ts_utc: now_ts,
                            model_key: turn_model_key.clone(),
                            accepted: true,
                            hunks: turn.modified_files.len() as u32,
                        };
                        orchestrator_runtime::telemetry::append_event(&df);
                    }
                    // Exclude cached input tokens and scale baseline by tool steps so high-cache
                    // multi-tool turns don't trigger false burn-anomaly alarms.
                    let uncached_in = if matches!(turn_kind, AgentKind::CodexCli | AgentKind::Antigravity) {
                        turn.usage.input.saturating_sub(turn.usage.cache)
                    } else {
                        turn.usage.input
                    };
                    let effective_burn_tok = uncached_in.saturating_add(turn.usage.output);
                    let dynamic_baseline = 45_000u64.saturating_add((turn.tools.len() as u64).saturating_mul(8_000));
                    if let Some(reason) = orchestrator_runtime::telemetry::detect_turn_anomaly(
                        effective_burn_tok,
                        dynamic_baseline,
                        turn.tools.len() as u32,
                        turn.modified_files.len() as u32,
                    ) {
                        let anom = orchestrator_runtime::telemetry::TelemetryEvent::BurnAnomaly {
                            ts_utc: now_ts,
                            model_key: turn_model_key.clone(),
                            tokens: effective_burn_tok,
                            tool_calls: turn.tools.len() as u32,
                            modified_files: turn.modified_files.len() as u32,
                            reason,
                        };
                        orchestrator_runtime::telemetry::append_event(&anom);
                    }
                    if let Some(err_txt) = err_hint.as_deref() {
                        let eval_case = orchestrator_runtime::telemetry::EvalCase {
                            ts_utc: now_ts,
                            project: turn_proj,
                            model_key: turn_model_key,
                            category: format!("{:?}", classify_failure(err_txt)),
                            prompt_preview: clip_chars(&thread.title, 160),
                            error_summary: clip_chars(err_txt, 180),
                        };
                        orchestrator_runtime::telemetry::append_eval_case(&eval_case);
                    }
                    let turn_err_short = turn
                        .error_text
                        .as_deref()
                        .map(|s| s.chars().take(90).collect::<String>());
                    if !manually_stopped || interrupted {
                        turn.status_reason = interrupted.then(|| "Interrumpido para enviar otro mensaje".into());
                    }
                    let mut parsed_plan_to_fold = false;
                    if turn.task_plan.is_none()
                        && !turn.markdown_text.is_empty()
                        && let Some(parsed) = orchestrator_core::TaskPlan::from_markdown_checklists(&turn.markdown_text)
                            .filter(|p| p.leaf_counts().1 >= 3)
                    {
                        let had_thread_plan = thread.action_plan.as_ref().is_some_and(|p| !p.is_empty());
                        let prev_all_done = thread.action_plan.as_ref().is_some_and(|p| {
                            let (d, t) = p.leaf_counts();
                            t > 0 && d == t && p.reopened_labels().is_empty()
                        });
                        if !had_thread_plan || prev_all_done {
                            thread.action_plan = Some(parsed.clone());
                            thread.action_plan_collapsed = false;
                        }
                        turn.task_plan = Some(parsed);
                        turn.show_tasks = true;
                        parsed_plan_to_fold = true;
                    }
                    let slot = kind_slot(turn_kind);
                    if turn_ok && err_hint.is_none() && thread.active_turn_ix == Some(turn_ix)
                        && thread.cli_sessions[slot].is_some()
                    {
                        thread.cli_synced_turns[slot] = turn_ix + 1;
                    }
                    if let Some(error) = err_hint.as_deref() {
                        if turn_kind == AgentKind::OpenCode && is_opencode_drain_session_error(error) {
                            // Clear stale OpenCode session ID so retries start on a clean session.
                            thread.cli_sessions[slot] = None;
                        } else if turn_kind == AgentKind::Antigravity
                            && (is_agy_stale_session_error(error) || is_agy_interrupted_error(error))
                        {
                            // Clear broken AGY conversation_id on INVALID_ARGUMENT / 400 / interrupted and force compaction.
                            thread.cli_sessions[slot] = None;
                            thread.compact_pending = true;
                        }
                        if !thread.queued_prompts.is_empty() {
                            thread.queue_paused = true;
                        }
                        if thread.active_turn_ix == Some(turn_ix) && classify_failure(error) != FailureKind::Quota {
                            thread.auto_resume_at = None;
                            thread.auto_resume_prompt = None;
                        }
                    }
                    let tool_seq: Vec<String> = turn
                        .tools
                        .iter()
                        .filter(|(k, _)| k != STEER_TOOL_KEY)
                        .take(32)
                        .map(|(k, _)| k.clone())
                        .collect();
                    let tool_fails = turn
                        .tools
                        .iter()
                        .filter(|(k, _)| k.starts_with('⚠'))
                        .count() as u32;
                    let tr_model_lbl = turn.model_label.clone();
                    let tr_think_len = turn.thinking_text.len();
                    let tr_mods_len = turn.modified_files.len();
                    let tr_in = turn.usage.input;
                    let tr_out = turn.usage.output;
                    let tr_cache = turn.usage.cache;
                    let tr_cost = turn.usage.has_cost.then_some(turn.usage.cost);
                    let prev_user_prompt = thread.turns[..turn_ix]
                        .iter()
                        .rev()
                        .find(|t| t.is_user)
                        .map(|t| t.user_text.as_str())
                        .unwrap_or(&thread.title);
                    let task_class_label = format!(
                        "{:?}",
                        router::classify_prompt(prev_user_prompt, false)
                    );
                    if parsed_plan_to_fold {
                        for (ix, earlier) in thread.turns.iter_mut().enumerate() {
                            if ix < turn_ix && earlier.task_plan.is_some() {
                                earlier.show_tasks = false;
                            }
                        }
                    }
                    trace_payload = Some((
                        turn_kind,
                        tr_model_lbl,
                        task_class_label,
                        tool_seq,
                        tool_fails,
                        tr_think_len,
                        tr_mods_len,
                        tr_in,
                        tr_out,
                        tr_cache,
                        tr_cost,
                    ));
                    meta = Some((
                        t_id,
                        turn_ix,
                        turn_kind,
                        interrupted,
                        err_hint,
                        manually_stopped,
                        turn_ok,
                        turn_tok,
                        turn_err_short,
                    ));
                }
                if !self.threads.iter().any(ChatThread::is_running) {
                    orchestrator_runtime::pc_overlay::notify_stop_pc_control(false);
                }
                if let Some((
                    t_id,
                    turn_ix,
                    turn_kind,
                    interrupted,
                    err_hint,
                    manually_stopped,
                    turn_ok,
                    turn_tok,
                    turn_err_short,
                )) = meta
                {
                    self.finish_usage(agent_id, turn_ok);
                    // Feed agent-touched & analyzed files into `autocomplete_usage.files` so `@file`
                    // and ghost-text file frecency work automatically even without manual `@` prompts.
                    if let Some(th) = self.threads.iter().find(|t| t.id == t_id)
                        && let Some(tu) = th.turns.get(turn_ix)
                    {
                        let mut recorded_any = false;
                        for f in tu
                            .modified_files
                            .iter()
                            .map(|m| m.path.as_str())
                            .take(8)
                            .chain(tu.analyzed_files.iter().map(String::as_str).take(6))
                        {
                            let trimmed = f.trim();
                            if !trimmed.is_empty() {
                                self.autocomplete_usage.record_file(trimmed);
                                recorded_any = true;
                            }
                        }
                        if recorded_any {
                            self.autocomplete_usage.save_async();
                        }
                    }
                    self.sync_thread_plan_from_tasks_jsonl_async(t_id, cx);
                    let is_active = self.active_thread == Some(t_id);
                    let started_opt = self.turn_started_at.remove(&agent_id);
                    let first_delta_opt = self.first_delta_at.remove(&agent_id);
                    self.last_tool_at.remove(&agent_id);
                    self.last_event_at_by_run.remove(&agent_id);
                    self.pending_md_break.remove(&agent_id);
                    let mod_opt = self.turn_model_ids.remove(&agent_id);
                    let elapsed_ms = started_opt
                        .map(|s| s.elapsed().as_millis() as u64)
                        .unwrap_or(0);
                    if !manually_stopped
                        && let (Some(started), Some((mk, mid, mlabel))) = (started_opt, mod_opt)
                    {
                        let ms = started.elapsed().as_millis() as u64;
                        router::record_turn_observation(
                            &mut self.benchmarks,
                            mk,
                            &mid,
                            &mlabel,
                            ms,
                            turn_tok,
                            turn_ok,
                            turn_err_short.clone(),
                        );
                        let snap = self.benchmarks.clone();
                        std::thread::spawn(move || {
                            let _ = router::save_benchmarks(&snap);
                        });
                        if let Some((
                            tr_kind,
                            tr_model,
                            tr_class,
                            tr_tools,
                            tr_tool_fails,
                            tr_think_chars,
                            tr_mods,
                            tr_in,
                            tr_out,
                            tr_cache,
                            tr_cost,
                        )) = trace_payload.take()
                        {
                            let ttft_ms = first_delta_opt
                                .map(|fd| fd.saturating_duration_since(started).as_millis() as u64)
                                .unwrap_or(ms);
                            let secs = (ms as f64 / 1000.0).max(0.05);
                            let tps = (tr_out as f64 / secs) as f32;
                            let cache_pct = cache_hit_ratio_pct(tr_kind, tr_in, tr_cache);
                            let eng_lbl = kind_short(tr_kind).to_string();
                            let mkey = format!("{eng_lbl} · {tr_model}");
                            let tt_ev = orchestrator_runtime::telemetry::TelemetryEvent::TurnTiming {
                                ts_utc: chrono::Utc::now().timestamp(),
                                engine: eng_lbl.clone(),
                                model_key: mkey.clone(),
                                ttft_ms,
                                total_ms: ms,
                                tokens_per_sec: tps,
                                cache_hit_ratio_pct: cache_pct.clamp(0.0, 100.0),
                            };
                            self.telemetry_events.push(tt_ev);
                            let timed_out = err_hint.as_deref().is_some_and(|e| {
                                let l = e.to_ascii_lowercase();
                                l.contains("timeout") || l.contains("silencio")
                            });
                            let fail_sig = orchestrator_runtime::telemetry::classify_failure_signature(
                                &tr_tools,
                                tr_tool_fails,
                                false,
                                false,
                                timed_out,
                                turn_ok,
                            );
                            let read_only = self.thread_access(t_id) == PermissionProfile::SafeReadOnly;
                            let trace = orchestrator_runtime::telemetry::TrajectoryTrace {
                                ts_utc: chrono::Utc::now().timestamp(),
                                engine: eng_lbl.clone(),
                                model: tr_model,
                                task_class: tr_class,
                                read_only,
                                tool_sequence: tr_tools,
                                tool_failures: tr_tool_fails,
                                thinking_chars: tr_think_chars,
                                thinking_aborted: false,
                                loop_aborted: false,
                                modified_files_count: tr_mods,
                                input_tokens: tr_in,
                                output_tokens: tr_out,
                                latency_ms: elapsed_ms,
                                cost_usd: tr_cost,
                                success: turn_ok,
                                failure_signature: fail_sig,
                            };
                            orchestrator_runtime::telemetry::record_turn_timing(
                                &eng_lbl,
                                &mkey,
                                ttft_ms,
                                ms,
                                tps,
                                cache_pct,
                            );
                            orchestrator_runtime::telemetry::append_trajectory_trace(&trace);
                        }
                    }
                    // Fallback: a CLI may print the blocked-delegation error only on stderr.
                    if !self.delegation_logged.remove(&agent_id) {
                        let blocked = self.find_turn_mut(agent_id).and_then(|(thread, ix)| {
                            collect_turn_ansi_tail(&thread.turns[ix].ansi_lines, 400)
                                .into_iter()
                                .find(|line| is_stderr_blocked_delegation_line(line))
                        });
                        if let Some(line) = blocked {
                            self.record_tool_failure(agent_id, "mcp".into(), "delegación".into(), String::new(), line);
                            self.delegation_logged.remove(&agent_id);
                        }
                    }
                    self.quota_dirty = true;
                    self.refresh_account_telemetry_after_turn(turn_kind, cx);
                    if err_hint.as_deref().is_some_and(is_invalid_model_selection_error) {
                        if turn_kind == AgentKind::Antigravity {
                            orchestrator_runtime::accounts::invalidate_agy_models_cache();
                        }
                        self.sync_discovered_models_async(cx);
                    }
                    if let Some(th) = self.threads.iter_mut().find(|t| t.id == t_id) {
                        if !is_active && !manually_stopped {
                            if err_hint.is_some() {
                                th.needs_attention = Some("Error".into());
                            } else if turn_ok {
                                th.needs_attention = Some("Terminó".into());
                            }
                        }
                    }
                    self.refresh_thread_images_async(t_id, cx);
                    if is_active && turn_ok && self.active_preset_id.as_deref() == Some("canva-studio")
                        && let Some(canva_preview) = self.threads.iter().find(|t| t.id == t_id).and_then(|th| {
                            th.cached_images
                                .iter()
                                .rev()
                                .find(|it| {
                                    let n = it
                                        .path
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("")
                                        .to_ascii_lowercase();
                                    n.contains("before_after")
                                        || n.contains("contact_sheet")
                                        || n.contains("sales_mockup")
                                        || n.contains("cutout")
                                })
                                .map(|it| it.path.clone())
                        })
                    {
                        self.media_view = Some(canva_preview);
                        self.subagent_view = None;
                        self.right_panel_menu_open = false;
                        self.right_panel_changes_open = false;
                        self.right_panel_roblox_open = false;
                        self.right_panel_terminal_open = false;
                        self.right_panel_preview_open = false;
                        self.right_panel_media_open = true;
                        self.right_panel_open = true;
                    }
                    self.sync_tray_attention_badge();
                    let retried_oc = !manually_stopped
                        && err_hint.as_deref().is_some_and(|hint| {
                            self.try_retry_stale_session(t_id, turn_ix, turn_kind, hint, cx)
                        });
                    if !retried_oc
                        && let Some((k, m_label, msg, tail)) = pending_bug
                    {
                        self.record_bug_entry(agent_id, k, m_label, exit_code, msg, tail);
                    }
                    let failed_over = !manually_stopped
                        && !retried_oc
                        && err_hint.as_deref().is_some_and(|hint| {
                            self.try_hot_failover(t_id, turn_ix, turn_kind, hint, cx)
                        });
                    let scheduled_resume = !retried_oc
                        && !failed_over
                        && err_hint.as_deref().is_some_and(|hint| {
                            self.try_schedule_auto_resume(t_id, turn_ix, turn_kind, hint)
                        });
                    let long_run_handled = self.handle_long_run_turn_finished(
                        t_id,
                        turn_ix,
                        turn_kind,
                        turn_ok,
                        manually_stopped,
                        err_hint.as_deref(),
                        retried_oc || failed_over || scheduled_resume,
                        cx,
                    );
                    // Guaranteed Guiar fallback: if the user steered mid-turn but the engine only
                    // used native tools (never calling Cockpit MCP), auto-enqueue the pending steer
                    // note at the front so the correction is NEVER silently dropped or stranded.
                    if !manually_stopped && !scheduled_resume {
                        let might_have_steer = self.remote.is_some()
                            || self.pending_steer_attachments.contains_key(&t_id)
                            || self.threads.iter().find(|t| t.id == t_id && !t.is_trashed())
                                .is_some_and(|t| t.turns.iter().any(turn_steer_fork::pending_steer));
                        let mut steers = if might_have_steer {
                            self.threads.iter().find(|t| t.id == t_id && !t.is_trashed())
                                .map(turn_steer_fork::take_steers).unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        // If the async peer_inbox write hadn't flushed yet when the turn ended,
                        // fall back to the pending Guiar bubble text so nothing is lost.
                        if steers.is_empty()
                            && let Some(th) = self.threads.iter().find(|t| t.id == t_id && !t.is_trashed())
                        {
                            for turn in th.turns.iter().filter(|tu| turn_steer_fork::pending_steer(tu)) {
                                if !turn.user_text.trim().is_empty() {
                                    steers.push(turn.user_text.clone());
                                }
                            }
                        }
                        if !steers.is_empty() {
                            let combined = steers.join("\n");
                            let steer_model = self.thread_model(t_id);
                            let steer_atts = self
                                .pending_steer_attachments
                                .remove(&t_id)
                                .unwrap_or_default();
                            if let Some(th) = self.threads.iter_mut().find(|t| t.id == t_id) {
                                for turn in &mut th.turns {
                                    // Unread inline steer moves to queued_prompts as its own next turn below,
                                    // so strip any legacy inline marker from the finished turn to avoid duplication.
                                    turn.tools.retain(|(k, v)| {
                                        !(k == STEER_TOOL_KEY && v.starts_with("pending|"))
                                    });
                                }
                                // Remove unread pending Guiar placeholder user bubbles so the promoted
                                // queued follow-up turn renders cleanly once with zero duplication.
                                th.turns.retain(|turn| !turn_steer_fork::pending_steer(turn));
                                self.composers.edits.prepend(
                                    th,
                                    QueuedPrompt {
                                        text: format!("[Corrección en vivo del usuario]\n{combined}"),
                                        attachments: steer_atts,
                                        model_kind: steer_model.kind,
                                        model_id: steer_model.id.to_string(),
                                        model_label: steer_model.label.to_string(),
                                        effort: th.model_selection.as_ref().and_then(|s| saved_effort(s.effort.as_deref())),
                                        routing_reason: Some("Guiar (aplicado al cerrar paso)".into()),
                                    },
                                );
                            }
                        }
                    }
                    let user_stopped = manually_stopped && !interrupted;
                    if user_stopped
                        && let Some(th) = self.threads.iter_mut().find(|t| t.id == t_id)
                        && let Some(m) = th.marathon.as_mut()
                    {
                        m.active = false;
                    }
                    if !manually_stopped && !scheduled_resume && !failed_over && !retried_oc {
                        // Modo Maratón continuo: si no hay mensajes en cola y el maratón sigue activo,
                        // verifica [MARATHON_DONE]/[MARATHON_BLOCKED], auto-compacta contexto periódicamente
                        // para evitar degradación y encola el siguiente paso sin esperar confirmación humana.
                        let maybe_next_step = self
                            .threads
                            .iter()
                            .find(|t| t.id == t_id)
                            .and_then(|th| {
                                if th.queue_paused || !th.queued_prompts.is_empty() {
                                    return None;
                                }
                                let m = th.marathon.as_ref().filter(|m| m.active)?;
                                let last_ai = th
                                    .turns
                                    .iter()
                                    .rev()
                                    .find(|turn| !turn.is_user);
                                let last_md = last_ai
                                    .map(|turn| turn.markdown_text.as_str())
                                    .unwrap_or("");
                                let last_ctx_tok = last_ai
                                    .map(dispatch_turns::turn_context_tokens_per_step)
                                    .unwrap_or(0);
                                Some((
                                    m.goal.clone(),
                                    m.step_count,
                                    m.max_steps,
                                    m.rebase_every_steps.max(4),
                                    last_md.contains("[MARATHON_DONE]"),
                                    last_md.contains("[MARATHON_BLOCKED"),
                                    last_ctx_tok,
                                ))
                            });
                        if let Some((goal, step_count, max_steps, rebase_every, is_done, is_blocked, last_ctx_tok)) = maybe_next_step {
                            if is_done || is_blocked || step_count >= max_steps {
                                if let Some(th) = self.threads.iter_mut().find(|t| t.id == t_id) {
                                    if let Some(m) = th.marathon.as_mut() {
                                        m.active = false;
                                    }
                                    th.needs_attention = Some(if is_done {
                                        format!("Maratón completado en {step_count} pasos")
                                    } else if is_blocked {
                                        "Maratón pausado: requiere tu decisión".into()
                                    } else {
                                        format!("Maratón alcanzó el tope de {max_steps} pasos")
                                    });
                                }
                            } else {
                                let next_step = step_count + 1;
                                let need_rebase = (next_step % rebase_every == 0) || last_ctx_tok > 110_000;
                                let automatic = self.threads.iter().find(|t| t.id == t_id)
                                    .and_then(|t| t.model_selection.as_ref()).is_some_and(routing::auto_enabled);
                                let next_model = automatic.then(|| self.live_routing_preview(&goal, false)).flatten()
                                    .and_then(|dec| {
                                        self.available_models()
                                            .into_iter()
                                            .find(|m| m.kind == dec.kind && m.id == dec.model_id)
                                    })
                                    .unwrap_or_else(|| self.thread_model(t_id));
                                if let Some(th) = self.threads.iter_mut().find(|t| t.id == t_id) {
                                    if let Some(m) = th.marathon.as_mut() {
                                        m.step_count = next_step;
                                    }
                                    if need_rebase {
                                        th.compact_pending = true;
                                    }
                                    let rebase_note = if need_rebase {
                                        " (sesión recién compactada para contexto limpio: revisa `cockpit_tasks` y `.cockpit/marathon_state.md`)"
                                    } else {
                                        ""
                                    };
                                    th.queued_prompts.push(QueuedPrompt {
                                        text: format!(
                                            "[Maratón paso {next_step}/{max_steps}{rebase_note}]\n\
                                             Objetivo: {goal}\n\
                                             Continúa con el siguiente paso pendiente sin pedir confirmación, verifica tu avance y actualiza `cockpit_tasks` / `.cockpit/marathon_state.md`. \
                                             Solo termina con `[MARATHON_DONE]` cuando todo esté 100% verificado, o `[MARATHON_BLOCKED: <motivo>]` si requieres decisión humana."
                                        ),
                                        attachments: Vec::new(),
                                        model_kind: next_model.kind,
                                        model_id: next_model.id.to_string(),
                                        model_label: next_model.label.to_string(),
                                        effort: th
                                            .model_selection
                                            .as_ref()
                                            .and_then(|s| saved_effort(s.effort.as_deref())),
                                        routing_reason: Some(format!("Maratón {next_step}/{max_steps}")),
                                    });
                                }
                            }
                        }
                    }
                    let mut persistent_delay_secs: Option<u64> = None;
                    if turn_ok && !manually_stopped && !interrupted && !long_run_handled
                        && !scheduled_resume && !failed_over && !retried_oc
                        && self.composers.edits.get(t_id).is_none()
                    {
                        persistent_delay_secs = self.advance_persistent(t_id, agent_id, turn_ix);
                    }
                    if turn_ok && !manually_stopped && !interrupted {
                        self.maybe_refresh_compaction_anchor_bg(t_id, cx);
                    }
                    let (queue_paused, has_queued) = self
                        .threads
                        .iter()
                        .find(|t| t.id == t_id)
                        .map(|th| (th.queue_paused, !th.queued_prompts.is_empty()))
                        .unwrap_or((true, false));
                    let editing_queue = self.composers.edits.get(t_id).is_some();
                    if let Some(delay) = persistent_delay_secs.filter(|&d| d > 0)
                        && should_advance_queue_on_complete(
                            interrupted,
                            manually_stopped,
                            queue_paused,
                            editing_queue,
                            has_queued,
                            scheduled_resume,
                            retried_oc || failed_over,
                        )
                    {
                        cx.spawn(async move |weak_self, cx| {
                            cx.background_executor()
                                .timer(Duration::from_secs(delay))
                                .await;
                            let _ = weak_self.update(cx, |this, cx| {
                                let can_run = this
                                    .threads
                                    .iter()
                                    .find(|t| t.id == t_id)
                                    .is_some_and(|th| {
                                        !th.is_trashed()
                                            && !th.archived
                                            && !th.queue_paused
                                            && th.active_run_id.is_none()
                                            && !th.queued_prompts.is_empty()
                                    })
                                    && this.composers.edits.get(t_id).is_none();
                                if can_run {
                                    this.pop_and_run_next_queued(t_id, cx);
                                }
                            });
                        })
                        .detach();
                    } else if should_advance_queue_on_complete(
                        interrupted,
                        manually_stopped,
                        queue_paused,
                        editing_queue,
                        has_queued,
                        scheduled_resume,
                        retried_oc || failed_over,
                    ) {
                        self.pop_and_run_next_queued(t_id, cx);
                    } else {
                        // Stop-Gate automático post-turno: si el agente editó código verificable
                        // en un chat normal (fuera de `/goal` o Maratón) y no hay cola pendiente,
                        // verifica compilación/JSON + anti-reward-hacking y auto-repara hasta 1 vez.
                        let auto_gate_target = if turn_ok
                            && !manually_stopped
                            && !scheduled_resume
                            && !failed_over
                            && !retried_oc
                            && !long_run_handled
                        {
                            self.threads.iter().find(|t| t.id == t_id).and_then(|th| {
                                if th.permission_profile == PermissionProfile::SafeReadOnly
                                    || th.marathon.as_ref().is_some_and(|m| m.active)
                                {
                                    return None;
                                }
                                let turn = th.turns.get(turn_ix)?;
                                let files: Vec<String> = turn
                                    .modified_files
                                    .iter()
                                    .map(|m| m.path.clone())
                                    .collect();
                                turn_verify::has_verifiable_code_files(&files)
                                    .then(|| (turn.id, th.working_dir.clone(), files))
                            })
                        } else {
                            None
                        };
                        if let Some((turn_id_gate, gate_cwd, gate_files)) = auto_gate_target {
                            self.run_turn_verification_with_gate(
                                Some(t_id),
                                turn_id_gate,
                                gate_cwd,
                                gate_files,
                                true,
                                cx,
                            );
                        }
                        if !manually_stopped
                            && !interrupted
                            && !retried_oc
                            && !failed_over
                            && !scheduled_resume
                            && !long_run_handled
                        {
                            self.notify_desktop_turn_outcome(
                                t_id,
                                turn_ix,
                                is_active,
                                !turn_ok,
                                err_hint.as_deref(),
                            );
                        }
                        self.save_workspace_snapshot_durable();
                    }
                    return is_active;
                }
                false
    }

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
                    if !is_active
                        && let Some(th) = self.threads.iter_mut().find(|t| t.id == t_id)
                    {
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
                        self.notify_desktop_turn_outcome(
                            t_id,
                            turn_ix,
                            is_active,
                            true,
                            Some(&msg_for_limit),
                        );
                    }
                    self.save_workspace_snapshot();
                    return is_active;
                }
                false
    }

    /// Dispara una notificación nativa del sistema operativo (Windows, macOS y Linux)
    /// cuando un chat termina o requiere atención mientras la ventana está inactiva,
    /// oculta en la bandeja o el usuario está mirando otro chat.
    fn notify_desktop_turn_outcome(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        is_active: bool,
        is_error: bool,
        error_hint: Option<&str>,
    ) {
        let should_notify = !self.window_active || crate::tray::is_hidden_in_tray() || !is_active;
        let focused_and_active = !should_notify;
        let cue = if is_error {
            orchestrator_runtime::ui_sounds::SoundCue::TurnError
        } else {
            orchestrator_runtime::ui_sounds::SoundCue::TurnComplete
        };
        let played_in_app =
            orchestrator_runtime::ui_sounds::play_for_event(cue, focused_and_active);
        if !should_notify {
            return;
        }
        let Some(th) = self.threads.iter().find(|t| t.id == thread_id) else {
            return;
        };
        let english = matches!(self.ui_language, crate::i18n::UiLanguage::En);
        let raw_title = th.title.trim();
        let chat_name = if raw_title.is_empty() {
            if english { "Chat" } else { "Chat" }
        } else {
            raw_title
        };
        let title = if is_error {
            if english {
                format!("Attention · {chat_name}")
            } else {
                format!("Atención · {chat_name}")
            }
        } else if english {
            format!("Chat complete · {chat_name}")
        } else {
            format!("Chat completado · {chat_name}")
        };
        let preview = error_hint
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                th.turns.get(turn_ix).and_then(|tu| {
                    tu.markdown_text
                        .lines()
                        .map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', '`', ' ']))
                        .find(|l| !l.is_empty())
                })
            })
            .unwrap_or(if is_error {
                if english {
                    "The turn ended with an error."
                } else {
                    "El turno terminó con un error."
                }
            } else if english {
                "Your agent has finished replying."
            } else {
                "Tu agente terminó de responder."
            });
        crate::tray::send_desktop_notification_with_sound(
            &title,
            preview,
            is_error,
            !played_in_app,
        );
    }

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

    /// Nivel B: precalcula en segundo plano (`$0`, 0ms al enviar) el `CompactionAnchor`
    /// incremental y captura `epoch_base_sha` para micro-diffs tras commits intermedios.
    pub(in crate::app) fn maybe_refresh_compaction_anchor_bg(
        &mut self,
        thread_id: ThreadId,
        cx: &mut Context<Self>,
    ) {
        let game_mode = self.game_mode;
        let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id) else {
            return;
        };
        if th.anchor_refresh_in_flight {
            return;
        }
        let need_sha = th.epoch_base_sha.is_none();
        let total_turns = th.turns.len();
        let total_bytes: usize = th.turns.iter().fold(0usize, |acc, t| {
            acc.saturating_add(if t.is_user {
                t.user_text.len()
            } else {
                t.markdown_text.len()
            })
        });
        // Refresh Level-B `$0` semantic compaction anchor for both Auto and manual long chats.
        let need_anchor = !game_mode
            && compact_context::should_refresh_anchor(
                th.compaction_anchor.as_ref(),
                total_turns,
                total_bytes,
            );
        if !need_sha && !need_anchor {
            return;
        }
        th.anchor_refresh_in_flight = true;

        let cwd = th.working_dir.clone();
        let prev_anchor = th.compaction_anchor.clone();
        let delta: Vec<compact_context::AnchorTurnInput> = if need_anchor {
            let prev_synced = prev_anchor
                .as_ref()
                .map_or(0, |a| a.synced_turns)
                .min(total_turns);
            let start = prev_synced.max(total_turns.saturating_sub(12));
            th.turns[start..]
                .iter()
                .map(|t| compact_context::AnchorTurnInput {
                    is_user: t.is_user,
                    text: if t.is_user {
                        t.user_text.clone()
                    } else {
                        t.markdown_text.clone()
                    },
                    error: t.error_text.clone(),
                    edited_files: t.modified_files.iter().map(|m| m.path.clone()).collect(),
                    tools: t.tools.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };

        cx.spawn(async move |weak, cx| {
            let (head_sha, anchor_res) = cx
                .background_executor()
                .spawn(async move {
                    let sha = if need_sha {
                        compact_context::current_git_head_sha(&cwd)
                    } else {
                        None
                    };
                    let res = if need_anchor && !delta.is_empty() {
                        Some(compact_context::update_compaction_anchor_bg(
                            prev_anchor,
                            delta,
                            total_turns,
                            cwd,
                            None,
                        ))
                    } else {
                        None
                    };
                    (sha, res)
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                let mut changed = false;
                if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id) {
                    th.anchor_refresh_in_flight = false;
                    // History controls also wait for a no-op or failed refresh.
                    if this.active_thread == Some(thread_id) {
                        cx.notify();
                    }
                    if th.epoch_base_sha.is_none() && head_sha.is_some() {
                        th.epoch_base_sha = head_sha;
                        changed = true;
                    }
                    if let Some(Ok(new_anchor)) = anchor_res {
                        let cur_synced =
                            th.compaction_anchor.as_ref().map_or(0, |a| a.synced_turns);
                        if new_anchor.synced_turns >= cur_synced {
                            th.compaction_anchor = Some(new_anchor);
                            changed = true;
                        }
                    }
                }
                if changed {
                    this.save_workspace_snapshot();
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod opencode_recovery_tests {
    use super::*;

    #[test]
    fn detects_opencode_failed_to_drain_session_case_insensitively() {
        assert!(is_opencode_drain_session_error("Failed to drain Session"));
        assert!(is_opencode_drain_session_error(
            "Error: failed to drain session (exit 1)"
        ));
        assert!(!is_opencode_drain_session_error("rate limit exceeded"));
    }

    #[test]
    fn detects_agy_invalid_argument_and_code_400_errors() {
        assert!(is_agy_stale_session_error("API error: INVALID_ARGUMENT (code 400)"));
        assert!(is_agy_stale_session_error("rpc error: code: 400 bad request"));
        assert!(is_agy_stale_session_error("HTTP status 400 invalid argument"));
        assert!(!is_agy_stale_session_error("rate limit exceeded (429)"));
        assert!(!is_agy_stale_session_error("timeout after 4000ms"));
        assert!(is_invalid_model_selection_error(
            "invalid model selection (--model \"gemini-4-neon-xhigh\" --effort \"\"): model gemini-4-neon-xhigh is not recognized as a known model"
        ));
        assert!(!is_invalid_model_selection_error("connection reset by peer"));
    }

    #[test]
    fn detects_agy_interrupted_and_allows_short_narration_retries() {
        assert!(is_agy_interrupted_error("interrupted"));
        assert!(is_agy_interrupted_error("  Interrupted  "));
        assert!(is_agy_interrupted_error(
            "Antigravity devolvió 'interrupted' en la sesión previa; sesión reiniciada automáticamente"
        ));
        assert!(!is_agy_interrupted_error("Stopped by user"));
        assert!(!is_agy_interrupted_error("interrupted by user"));

        let short_narration = "Voy a inspeccionar los archivos y ejecutar la verificación.";
        let long_narration = "x".repeat(SHORT_NARRATION_RETRY_LIMIT_CHARS);

        // AGY HTTP 400 retries with empty text or short narration (< 400 chars), not >= 400 chars.
        assert!(stale_session_retry_allowed(
            AgentKind::Antigravity,
            "API error: INVALID_ARGUMENT (code 400)",
            ""
        ));
        assert!(stale_session_retry_allowed(
            AgentKind::Antigravity,
            "API error: INVALID_ARGUMENT (code 400)",
            short_narration
        ));
        assert!(!stale_session_retry_allowed(
            AgentKind::Antigravity,
            "API error: INVALID_ARGUMENT (code 400)",
            &long_narration
        ));

        // AGY "interrupted" retries 1x on clean session with empty or short narration.
        assert!(stale_session_retry_allowed(
            AgentKind::Antigravity,
            "interrupted",
            ""
        ));
        assert!(stale_session_retry_allowed(
            AgentKind::Antigravity,
            "Antigravity devolvió 'interrupted' en la sesión previa",
            short_narration
        ));
        assert!(!stale_session_retry_allowed(
            AgentKind::Antigravity,
            "interrupted",
            &long_narration
        ));

        // OpenCode drain still requires empty markdown.
        assert!(stale_session_retry_allowed(
            AgentKind::OpenCode,
            "Failed to drain Session",
            ""
        ));
        assert!(!stale_session_retry_allowed(
            AgentKind::OpenCode,
            "Failed to drain Session",
            short_narration
        ));
    }

    #[test]
    fn codex_cache_hit_ratio_does_not_double_count_cached_tokens() {
        // Codex input already includes cache: 90k cached out of 100k input = 90%.
        let codex_pct = cache_hit_ratio_pct(AgentKind::CodexCli, 100_000, 90_000);
        assert!((codex_pct - 90.0).abs() < 0.01);

        // Claude/AGY/OpenCode report uncached input + cached tokens separately: 90k / (10k + 90k) = 90%.
        let claude_pct = cache_hit_ratio_pct(AgentKind::ClaudeCode, 10_000, 90_000);
        assert!((claude_pct - 90.0).abs() < 0.01);

        assert_eq!(cache_hit_ratio_pct(AgentKind::CodexCli, 0, 0), 0.0);
    }

    #[test]
    fn silent_exit0_tool_turn_with_active_plan_is_valid_intermediate_step() {
        // Valid silent persistent step: exit 0, no error, empty markdown, executed tools, persistent, actionable plan.
        assert!(is_valid_silent_persistent_step(
            false,
            Some(0),
            false,
            "   ",
            true,
            true,
            true
        ));
        // Empty response with NO tools and NO file changes remains an error.
        assert!(!is_valid_silent_persistent_step(
            false,
            Some(0),
            false,
            "",
            false,
            true,
            true
        ));
        // Non-zero exit or non-persistent mode or inactive plan does not qualify.
        assert!(!is_valid_silent_persistent_step(
            false,
            Some(1),
            false,
            "",
            true,
            true,
            true
        ));
        assert!(!is_valid_silent_persistent_step(
            false,
            Some(0),
            false,
            "",
            true,
            false,
            true
        ));
        assert!(!is_valid_silent_persistent_step(
            false,
            Some(0),
            false,
            "",
            true,
            true,
            false
        ));
    }
}
