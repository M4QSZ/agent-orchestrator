//! Conmutación automática por límite de cuota, reanudación programada y temporizadores.
// cockpit-size: Hot-failover routing, auto-resume dispatch, and long-run watchdog timers share thread recovery state.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn try_hot_failover(
        &mut self,
        thread_id: ThreadId,
        turn_ix: usize,
        failed_kind: AgentKind,
        err_text: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        self.try_hot_failover_with_prompt(thread_id, turn_ix, failed_kind, err_text, None, cx)
    }

    pub(in crate::app) fn try_hot_failover_with_prompt(
        &mut self,
        thread_id: ThreadId,
        turn_ix: usize,
        failed_kind: AgentKind,
        err_text: &str,
        prompt_override: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.threads.iter().find(|t| t.id == thread_id && !t.is_trashed())
            .and_then(|t| t.model_selection.as_ref()).is_some_and(routing::auto_enabled)
        {
            return false;
        }
        // Never hot-failover between paid engines (e.g. Gemini <-> Sol) on a network/power outage:
        // when the user's internet drops, switching providers only burns both quotas blindly.
        if is_transient_network_drop(err_text) {
            return false;
        }
        if prompt_override.is_none() && !router::is_failover_trigger(err_text) {
            return false;
        }
        // Put the failed engine on a brief cooldown if it hit a quota/usage/rate-limit wall
        // so Auto and subsequent failover attempts immediately skip it.
        let low_err = err_text.to_ascii_lowercase();
        if matches!(
            orchestrator_runtime::diagnostics::classify_failure(err_text),
            orchestrator_runtime::diagnostics::FailureKind::Quota
                | orchestrator_runtime::diagnostics::FailureKind::Credits
        ) || low_err.contains("usage limit")
            || low_err.contains("quota")
            || low_err.contains("rate limit")
            || low_err.contains("429")
            || low_err.contains("credits balance")
            || low_err.contains("out of extra usage")
        {
            let until = chrono::Utc::now().timestamp() + 300;
            let slot = kind_slot(failed_kind);
            self.engine_fail_cooldowns[slot] = Some(
                self.engine_fail_cooldowns[slot].map_or(until, |prev| prev.max(until)),
            );
        }
        let (turn_id, orig_prompt, attachments) = {
            let Some(thread) = self.threads.iter().find(|t| t.id == thread_id) else {
                return false;
            };
            let Some(turn) = thread.turns.get(turn_ix) else {
                return false;
            };
            if self.failover_attempted_turns.contains(&turn.id) {
                return false;
            }
            if turn
                .status_reason
                .as_deref()
                .is_some_and(|s| s.starts_with("⚡ Auto-Failover"))
            {
                return false;
            }
            if thread.turns.get(turn_ix + 1..).is_some_and(|rest| {
                rest.iter()
                    .any(|t| t.is_user && t.user_text.starts_with("[Auto-Failover desde "))
            }) {
                return false;
            }
            if prompt_override.is_none() && !turn.markdown_text.trim().is_empty() {
                return false;
            }
            let up_to = turn_ix.min(thread.turns.len().saturating_sub(1));
            let user_turn = thread.turns[..=up_to]
                .iter()
                .rev()
                .find(|u| u.is_user && !u.user_text.trim().is_empty());
            let (clean_prompt, atts) = if let Some(custom) = prompt_override {
                (custom, Vec::new())
            } else {
                let Some(ut) = user_turn else {
                    return false;
                };
                let cp = ut
                    .user_text
                    .split("\n\n[Adjuntos:")
                    .next()
                    .unwrap_or(&ut.user_text)
                    .trim()
                    .to_string();
                // Max 1 automatic failover hop per prompt to avoid infinite loops.
                if cp.starts_with("[Auto-Failover desde ") {
                    return false;
                }
                (cp, ut.attachments.clone())
            };
            (turn.id, clean_prompt, atts)
        };

        self.failover_attempted_turns.insert(turn_id);

        let cooldowns = self.current_engine_cooldowns();
        let Some((fb_kind, fb_id, fb_label, fb_reason)) = router::pick_failover_candidate_for_error(
            failed_kind,
            err_text,
            &orig_prompt,
            &self.account_telemetry,
            cooldowns,
            &self.benchmarks,
            &self.discovered_models,
        ) else {
            if matches!(
                failed_kind,
                AgentKind::ClaudeCode | AgentKind::CodexCli | AgentKind::Antigravity
            ) && let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id)
                && let Some(turn) = th.turns.get_mut(turn_ix)
            {
                turn.status_reason = Some(
                    "Sin otro motor de pago sano · no se degradó a IA gratis".into(),
                );
            }
            return false;
        };

        let avail = self.available_models();
        let stripped_fb = fb_id
            .strip_suffix("-low")
            .or_else(|| fb_id.strip_suffix("-medium"))
            .or_else(|| fb_id.strip_suffix("-high"))
            .or_else(|| fb_id.strip_suffix("-xhigh"))
            .unwrap_or(&fb_id);
        let Some(model) = avail
            .iter()
            .find(|m| {
                m.kind == fb_kind
                    && (m.id.eq_ignore_ascii_case(&fb_id)
                        || (fb_kind == AgentKind::Antigravity
                            && m.id.eq_ignore_ascii_case(stripped_fb)))
            })
            .or_else(|| avail.iter().find(|m| m.kind == fb_kind && !m.id.is_empty()))
            .or_else(|| avail.iter().find(|m| m.kind == fb_kind))
            .cloned()
        else {
            return false;
        };

        let from_lbl = kind_short(failed_kind).to_string();
        let to_lbl = format!("{} · {}", kind_short(model.kind), model.label);
        let qf_ev = orchestrator_runtime::telemetry::TelemetryEvent::QuotaFailover {
            ts_utc: chrono::Utc::now().timestamp(),
            from_engine: from_lbl.clone(),
            to_model: to_lbl.clone(),
            reason: clip_chars(err_text, 120),
        };
        self.telemetry_events.push(qf_ev.clone());
        std::thread::spawn(move || orchestrator_runtime::telemetry::append_event(&qf_ev));

        if let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            th.queue_paused = false;
            if let Some(turn) = th.turns.get_mut(turn_ix) {
                turn.status_reason = Some(format!("⚡ Auto-Failover ({from_lbl} → {to_lbl})"));
            }
        }

        let rescued_prompt = format!(
            "[Auto-Failover desde {from_lbl} por fallo de proveedor ({fb_label})]\n{orig_prompt}"
        );
        let mk = model.kind;
        self.dispatch_turn_in_thread(
            Some(thread_id),
            rescued_prompt,
            model,
            mk,
            kind_slot(mk),
            attachments,
            None,
            Some(format!("⚡ Auto-Failover ({from_lbl} → {to_lbl}) · {fb_reason}")),
            cx,
        );
        true
    }

    pub(in crate::app) fn try_schedule_auto_resume(
        &mut self,
        thread_id: ThreadId,
        turn_ix: usize,
        kind: AgentKind,
        err_text: &str,
    ) -> bool {
        if !self.threads.iter().any(|t| t.id == thread_id && !t.is_trashed()) {
            return false;
        }
        let windows = self.account_telemetry[kind_slot(kind)]
            .as_ref()
            .map(|t| t.windows.as_slice())
            .unwrap_or(&[]);
        let rate_limit = workspace_state::parse_rate_limit_resume_utc(err_text, windows);
        let is_net_drop = rate_limit.is_none() && is_transient_network_drop(err_text);
        if is_net_drop {
            // Do NOT blindly auto-retry in 3s on network/power drops — pause to protect quota
            // until the user explicitly resumes when power/internet is stable.
            if let Some(thread) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                thread.auto_resume_at = None;
                thread.auto_resume_prompt = None;
                thread.queue_paused = true;
                thread.needs_attention = Some(
                    "Conexión perdida · pausado para proteger cuota (usa /resume al volver)".to_string(),
                );
                if let Some(turn) = thread.turns.get_mut(turn_ix) {
                    turn.status_reason = Some(
                        "Conexión perdida · pausado para proteger cuota".to_string(),
                    );
                }
            }
            return false;
        }
        let (resume_ts, reason_label) = match rate_limit {
            Some(pair) => pair,
            None => return false,
        };
        let Some(thread) = self.threads.iter_mut().find(|t| t.id == thread_id) else {
            return false;
        };
        let up_to = turn_ix.min(thread.turns.len().saturating_sub(1));
        let last_user_prompt = if thread.turns.is_empty() {
            None
        } else {
            thread.turns[..=up_to]
                .iter()
                .rev()
                .find(|u| u.is_user && !u.user_text.trim().is_empty())
                .map(|u| {
                    u.user_text
                        .split("\n\n[Adjuntos:")
                        .next()
                        .unwrap_or(&u.user_text)
                        .trim()
                })
        };
        if is_net_drop {
            // Avoid infinite retry loops: only auto-retry once per user request, and only if no partial answer was produced.
            let already_retried = last_user_prompt
                .is_some_and(|p| p.starts_with("Reintento automático tras corte de conexión"));
            let has_partial = thread
                .turns
                .get(turn_ix)
                .is_some_and(|t| !t.markdown_text.trim().is_empty());
            if already_retried || has_partial {
                return false;
            }
        }
        let resume_prompt = if is_net_drop {
            match last_user_prompt {
                Some(orig) => format!(
                    "Reintento automático tras corte de conexión temporal.\n\nSolicitud pendiente:\n{}",
                    clip_chars(orig, 1600)
                ),
                None => "Reintento automático tras corte de conexión temporal. Continúa exactamente la tarea pendiente."
                    .to_string(),
            }
        } else {
            match last_user_prompt {
                Some(orig) if orig.starts_with("Continúa exactamente la tarea pendiente") => {
                    orig.to_string()
                }
                Some(orig) => format!(
                    "Continúa exactamente la tarea pendiente desde donde se detuvo al alcanzar el límite.\n\nContexto de tu solicitud:\n{}",
                    clip_chars(orig, 1400)
                ),
                None => "Continúa exactamente la tarea pendiente desde donde se detuvo al alcanzar el límite."
                    .to_string(),
            }
        };
        thread.auto_resume_at = Some(resume_ts);
        thread.auto_resume_prompt = Some(resume_prompt);
        if !thread.queued_prompts.is_empty() {
            thread.queue_paused = true;
        }
        if let Some(turn) = thread.turns.get_mut(turn_ix) {
            turn.status_reason = Some(if is_net_drop {
                reason_label
            } else {
                format!("Límite · {reason_label}")
            });
        }
        true
    }

    pub(in crate::app) fn tick_auto_resume(&mut self, cx: &mut Context<Self>) {
        let now = chrono::Utc::now().timestamp();
        let mut due: Vec<ThreadId> = Vec::new();
        let mut active_waiting = false;
        for t in &self.threads {
            if !t.is_trashed() && let Some(ts) = t.auto_resume_at {
                if self.active_thread == Some(t.id) {
                    active_waiting = true;
                }
                if !t.is_running() && now >= ts {
                    due.push(t.id);
                }
            }
        }
        for tid in &due {
            self.run_auto_resume_for_thread(*tid, cx);
        }
        if (active_waiting || !due.is_empty()) && !crate::tray::is_hidden_in_tray() {
            cx.notify();
        }
    }

    pub(in crate::app) fn run_auto_resume_for_thread(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == thread_id) else {
            return;
        };
        if thread.is_trashed() || thread.is_running() {
            return;
        }
        let prompt = thread.auto_resume_prompt.take().unwrap_or_else(|| {
            "Continúa exactamente la tarea pendiente desde donde se detuvo al alcanzar el límite."
                .to_string()
        });
        thread.auto_resume_at = None;
        thread.queue_paused = false;
        let last_kind = thread.last_kind;
        let last_model_label = thread.last_model_label.clone();
        let attachments = thread.turns.iter().rev().find(|turn| turn.is_user)
            .map(|turn| turn.attachments.clone()).unwrap_or_default();
        let avail = self.available_models();
        let model = avail
            .iter()
            .find(|m| m.kind == last_kind && m.label == last_model_label)
            .or_else(|| avail.iter().find(|m| m.kind == last_kind))
            .cloned()
            .unwrap_or_else(|| self.current_model());
        let kind = model.kind;
        self.engine_fail_cooldowns[kind_slot(kind)] = None;
        self.dispatch_turn_in_thread(
            Some(thread_id),
            prompt,
            model,
            kind,
            kind_slot(kind),
            attachments,
            None,
            Some("Reanudando automáticamente…".into()),
            cx,
        );
    }

    pub(in crate::app) fn fire_agent_timer(
        &mut self,
        timer: orchestrator_runtime::timers::AgentTimer,
        cx: &mut Context<Self>,
    ) {
        let target_tid = ChatThread::timer_target(&self.threads, self.active_thread, &timer.thread_id);
        let Some(thread_id) = target_tid else {
            return;
        };
        let avail = self.available_models();
        let (is_running, model) = {
            let Some(thread) = self.threads.iter().find(|t| t.id == thread_id) else {
                return;
            };
            let model = avail
                .iter()
                .find(|m| m.kind == thread.last_kind && m.label == thread.last_model_label)
                .or_else(|| avail.iter().find(|m| m.kind == thread.last_kind))
                .cloned()
                .unwrap_or_else(|| self.current_model());
            (thread.is_running(), model)
        };
        let prompt = format!("[Timer: {}]\n{}", timer.label, timer.prompt);
        if is_running {
            if let Some(thread) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                thread.queued_prompts.push(QueuedPrompt {
                    text: prompt,
                    model_kind: model.kind,
                    model_id: model.id.clone(),
                    model_label: model.label.clone(),
                    effort: None,
                    attachments: Vec::new(),
                    routing_reason: Some(format!("Timer: {}", timer.label)),
                });
                self.save_workspace_snapshot();
            }
            return;
        }
        let kind = model.kind;
        self.engine_fail_cooldowns[kind_slot(kind)] = None;
        self.dispatch_turn_in_thread(
            Some(thread_id),
            prompt,
            model,
            kind,
            kind_slot(kind),
            Vec::new(),
            None,
            Some(format!("Timer ejecutado: {}", timer.label)),
            cx,
        );
    }

    pub(in crate::app) fn alloc_turn_id(&mut self) -> usize {
        let id = self.next_turn_uid;
        self.next_turn_uid += 1;
        id
    }

    /// Watchdog silencioso para trabajos largos: si un turno lleva `SILENT_HANG_SECS` sin emitir
    /// ningún evento (o `SILENT_HANG_NATIVE_SUBAGENT_SECS` con subagentes nativos en vuelo, o
    /// `SILENT_HANG_ACTIVE_PROC_SECS` con un proceso hijo de build/script vivo) y no tiene
    /// subagentes delegados ni actividad nativa reciente en disco, lo detiene limpio, rota sesión CLI
    /// (`compact_pending = true`) y programa reanudación automática en 3s.
    pub(in crate::app) fn tick_long_run_watchdog(
        &mut self,
        busy_child_threads: &HashSet<String>,
        native_liveness: &HashMap<String, orchestrator_runtime::long_run::NativeLivenessReport>,
        cx: &mut Context<Self>,
    ) {
        let mut hung: Vec<(ThreadId, AgentId, usize, u64)> = Vec::new();
        let mut desynced: Vec<(ThreadId, AgentId)> = Vec::new();
        let mut native_status_updates: Vec<(ThreadId, usize, usize)> = Vec::new();
        for th in &self.threads {
            let Some(run_id) = th.active_run_id else {
                continue;
            };
            if !self.run_to_thread.contains_key(&run_id) {
                desynced.push((th.id, run_id));
                continue;
            }
            if th.interrupting {
                continue;
            }
            let tid_str = th.id.to_string();
            let has_active_subagent = self.delegated.iter().any(|s| {
                s.thread_id == tid_str
                    && !matches!(s.status.as_str(), "Listo" | "Interrumpido" | "Error")
            });
            if has_active_subagent {
                self.last_event_at_by_run.insert(run_id, std::time::Instant::now());
                continue;
            }
            let has_active_child = busy_child_threads.contains(&tid_str)
                || self
                    .active_processes
                    .iter()
                    .any(|p| p.thread_id.as_deref() == Some(tid_str.as_str()));
            let last_ev = self
                .last_event_at_by_run
                .get(&run_id)
                .or_else(|| self.turn_started_at.get(&run_id))
                .copied();
            let Some(ui_silence_secs) = last_ev.map(|t| t.elapsed().as_secs()) else {
                continue;
            };
            let turn_ix = th.active_turn_ix.unwrap_or_else(|| th.turns.len().saturating_sub(1));
            match orchestrator_runtime::long_run::evaluate_watchdog_timeout(
                ui_silence_secs,
                has_active_child,
                native_liveness.get(&tid_str),
            ) {
                orchestrator_runtime::long_run::WatchdogVerdict::Hung { timeout_mins } => {
                    hung.push((th.id, run_id, turn_ix, timeout_mins));
                }
                orchestrator_runtime::long_run::WatchdogVerdict::Alive {
                    active_native_subagents,
                } => {
                    if active_native_subagents > 0 && ui_silence_secs >= 60 {
                        native_status_updates.push((th.id, turn_ix, active_native_subagents));
                    }
                }
            }
        }
        let mut status_changed = false;
        for (tid, turn_ix, sub_count) in native_status_updates {
            if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid)
                && let Some(turn) = th.turns.get_mut(turn_ix)
                && turn.status.is_active()
            {
                let label = if sub_count == 1 {
                    "Subagente nativo activo (1)…".to_string()
                } else {
                    format!("Subagentes nativos activos ({sub_count})…")
                };
                if turn.status_reason.as_deref() != Some(label.as_str()) {
                    turn.status_reason = Some(label);
                    if self.active_thread == Some(tid) {
                        status_changed = true;
                    }
                }
            }
        }
        if status_changed && desynced.is_empty() && hung.is_empty() {
            cx.notify();
        }
        if !desynced.is_empty() {
            for (tid, run_id) in desynced {
                if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
                    let prev_ix = th.active_turn_ix.take();
                    th.active_run_id = None;
                    th.interrupting = false;
                    if let Some(ix) = prev_ix
                        && let Some(turn) = th.turns.get_mut(ix)
                        && turn.status.is_active()
                    {
                        turn.status = AgentStatus::Error;
                        turn.status_reason = Some("Ejecución desincronizada".into());
                    }
                }
                self.last_event_at_by_run.remove(&run_id);
                std::thread::spawn(move || {
                    orchestrator_runtime::telemetry::record_silent_failure(
                        "desynced_active_run",
                        "ui",
                        "active_run_id missing from run_to_thread",
                    );
                });
            }
            cx.notify();
        }
        if hung.is_empty() {
            return;
        }
        for (tid, run_id, turn_ix, timeout_mins) in hung {
            let retries = self.long_run_retry_counts.entry(tid).or_insert(0);
            if *retries >= 2 {
                // Abort cleanly instead of leaving a dead process stuck in running state forever.
                self.long_run_retry_counts.remove(&tid);
                self.watchdog_killed_runs.insert(run_id);
                self.orchestrator.stop_agent(run_id);
                self.last_event_at_by_run.remove(&run_id);
                self.turn_started_at.remove(&run_id);
                self.first_delta_at.remove(&run_id);
                let mut bug_meta: Option<(AgentKind, String, PathBuf)> = None;
                if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
                    th.active_run_id = None;
                    th.active_turn_ix = None;
                    th.interrupting = false;
                    th.auto_resume_at = None;
                    th.auto_resume_prompt = None;
                    if let Some(turn) = th.turns.get_mut(turn_ix) {
                        turn.status = AgentStatus::Error;
                        turn.error_text = Some(
                            "Watchdog: hang silencioso repetido (2/2 reintentos); turno abortado limpiamente.".into(),
                        );
                        turn.status_reason = Some("Watchdog · abortado (2/2)".into());
                        bug_meta = Some((turn.kind, turn.model_label.clone(), th.working_dir.clone()));
                    }
                    if self.active_thread != Some(tid) {
                        th.needs_attention = Some("Error".into());
                    }
                }
                if let Some((kind, model_label, wd)) = bug_meta {
                    let _ = orchestrator_runtime::long_run::stop_run(&wd, &tid.to_string());
                    self.record_bug_entry(
                        run_id,
                        kind,
                        model_label,
                        None,
                        "Watchdog: hang silencioso repetido (2/2); turno abortado.".into(),
                        Vec::new(),
                    );
                }
                std::thread::spawn(move || {
                    orchestrator_runtime::telemetry::record_long_run(
                        "abort",
                        2,
                        2,
                        false,
                        "watchdog_max_retries",
                    );
                });
                self.sync_tray_attention_badge();
                continue;
            }
            *retries += 1;
            let retry_num = *retries;
            self.watchdog_killed_runs.insert(run_id);
            self.orchestrator.stop_agent(run_id);
            self.last_event_at_by_run.remove(&run_id);
            self.turn_started_at.remove(&run_id);
            self.first_delta_at.remove(&run_id);
            if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
                th.active_run_id = None;
                th.active_turn_ix = None;
                th.compact_pending = true;
                if let Some(turn) = th.turns.get_mut(turn_ix) {
                    turn.status = AgentStatus::Error;
                    turn.error_text = Some(format!(
                        "Watchdog: hang silencioso (>{timeout_mins} min sin actividad · intento {retry_num}/2); reanudando en sesión limpia…"
                    ));
                    turn.status_reason = Some(format!("Watchdog ({retry_num}/2) · reanudando en 3s"));
                }
                let orig = th
                    .turns
                    .iter()
                    .rev()
                    .find(|u| u.is_user && !u.user_text.trim().is_empty())
                    .map(|u| {
                        let base = orchestrator_runtime::long_run::strip_auto_recovery_prefix(
                            &u.user_text,
                        );
                        clip_chars(base, 1600)
                    })
                    .unwrap_or_else(|| "Continúa la tarea pendiente.".into());
                th.auto_resume_at = Some(chrono::Utc::now().timestamp() + 3);
                th.auto_resume_prompt = Some(format!(
                    "Recuperación automática tras hang silencioso ({retry_num}/2). Verifica lo ya escrito en disco y continúa sin repetir trabajo hecho:\n\n{orig}"
                ));
            }
            std::thread::spawn(move || {
                orchestrator_runtime::telemetry::record_long_run(
                    "watchdog",
                    retry_num,
                    2,
                    false,
                    "silent_hang_recovery",
                );
            });
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Motor de continuidad para trabajos largos (`/goal`) y recuperación automática en chats normales
    /// ante cortes recuperables (`exit 2` >1000 pasos, reinicio de servidor, corte temporal).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn handle_long_run_turn_finished(
        &mut self,
        thread_id: ThreadId,
        turn_ix: usize,
        turn_kind: AgentKind,
        turn_ok: bool,
        manually_stopped: bool,
        err_hint: Option<&str>,
        already_recovering: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        use orchestrator_runtime::long_run;

        let Some((working_dir, tid_str, last_md, modified_files, plan_summary, thread_action_plan)) =
            self.threads.iter().find(|t| t.id == thread_id).map(|th| {
                let md = th
                    .turns
                    .get(turn_ix)
                    .map(|t| t.markdown_text.clone())
                    .unwrap_or_default();
                let mods: Vec<String> = th
                    .turns
                    .get(turn_ix)
                    .map(|t| t.modified_files.iter().map(|m| m.path.clone()).collect())
                    .unwrap_or_default();
                let plan_ctx = th
                    .action_plan
                    .as_ref()
                    .and_then(|p| p.prompt_context_summary(false));
                (
                    th.working_dir.clone(),
                    th.id.to_string(),
                    md,
                    mods,
                    plan_ctx,
                    th.action_plan.clone(),
                )
            })
        else {
            return false;
        };

        if let Some(mut run_state) = long_run::load_run(&working_dir, &tid_str).filter(|r| r.active) {
            if manually_stopped {
                let _ = long_run::stop_run(&working_dir, &tid_str);
                return false;
            }
            if already_recovering {
                return true;
            }
            if !turn_ok {
                run_state.consecutive_failures = run_state.consecutive_failures.saturating_add(1);
                run_state.last_error = err_hint.map(|s| clip_chars(s, 220));
                run_state.updated_at_utc = chrono::Utc::now().timestamp();
                let is_agy_400 = turn_kind == AgentKind::Antigravity
                    && err_hint.is_some_and(super::runtime_events_complete::is_agy_stale_session_error);
                let max_fail = if is_agy_400 { 2 } else { 3 };
                if run_state.consecutive_failures > max_fail {
                    run_state.active = false;
                    let _ = long_run::save_run(&working_dir, &run_state);
                    let (it, max_it) = (run_state.iteration, run_state.max_iterations);
                    std::thread::spawn(move || {
                        orchestrator_runtime::telemetry::record_long_run(
                            "abort",
                            it,
                            max_it,
                            false,
                            "max_consecutive_failures",
                        );
                    });
                    return false;
                }
                let _ = long_run::save_run(&working_dir, &run_state);
                let mut next_prompt = long_run::build_part_execution_prompt(
                    &run_state,
                    plan_summary.as_deref(),
                    &modified_files,
                    None,
                    err_hint,
                );
                if is_agy_400 {
                    next_prompt = format!(
                        "[Recovery after AGY HTTP 400 INVALID_ARGUMENT] Keep each tool call compact (<1200 chars) and launch at most 2 concise delegations per step.\n\n{next_prompt}"
                    );
                }
                let failover_fired = if run_state.consecutive_failures >= 2 {
                    self.try_hot_failover_with_prompt(
                        thread_id,
                        turn_ix,
                        turn_kind,
                        err_hint.unwrap_or("long_run_retry"),
                        Some(next_prompt.clone()),
                        cx,
                    )
                } else {
                    false
                };
                if !failover_fired
                    && let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id)
                {
                    th.compact_pending = true;
                    th.queue_paused = false;
                    th.auto_resume_at = Some(chrono::Utc::now().timestamp() + 3);
                    th.auto_resume_prompt = Some(next_prompt);
                    if let Some(turn) = th.turns.get_mut(turn_ix) {
                        turn.status_reason = Some(format!(
                            "Trabajo largo · reintento {}/3 en 3s",
                            run_state.consecutive_failures
                        ));
                    }
                }
                return true;
            }

            // Turno completado OK dentro de una misión `/goal`: resetea contador watchdog.
            self.long_run_retry_counts.remove(&thread_id);
            run_state.consecutive_failures = 0;
            run_state.last_error = None;

            // Extrae o actualiza el Plan Maestro concreto (Partes -> Pasos).
            let allow_replace_plan = run_state.plan.is_none()
                || run_state.stage == long_run::LongRunStage::Planning
                || (run_state.iteration == 1
                    && run_state
                        .plan
                        .as_ref()
                        .is_some_and(|p| p.parts.iter().all(|pt| pt.iterations_spent == 0)));
            if allow_replace_plan
                && let Some(extracted) = long_run::GoalPlan::extract_from_response(
                    &run_state.goal,
                    &last_md,
                    thread_action_plan.as_ref(),
                )
            {
                run_state.plan = Some(extracted);
            }
            if let Some(plan) = run_state.plan.as_mut() {
                if let Some(ref tp) = thread_action_plan {
                    plan.sync_progress_from_task_plan(tp);
                }
                plan.sync_progress_from_markdown(&last_md);
                if let Some(cur) = plan.current_part_mut() {
                    cur.iterations_spent = cur.iterations_spent.saturating_add(1);
                }
                self.sync_goal_plan_to_thread(thread_id, plan);
            }

            // Fase 0 con dudas reales: pausa 1 sola vez esperando respuesta del usuario.
            if run_state.stage == long_run::LongRunStage::Planning
                && run_state.ask_clarifications
                && long_run::response_needs_clarification(&last_md)
            {
                run_state.stage = long_run::LongRunStage::AwaitingAnswers;
                run_state.updated_at_utc = chrono::Utc::now().timestamp();
                let _ = long_run::save_run(&working_dir, &run_state);
                let _ = long_run::save_plan_markdown(&working_dir, &run_state);
                if let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    th.needs_attention =
                        Some("Plan Maestro listo · responde dudas para arrancar".into());
                    if let Some(turn) = th.turns.get_mut(turn_ix) {
                        turn.status_reason =
                            Some("Esperando respuestas para arrancar el plan".into());
                    }
                }
                self.save_workspace_snapshot();
                return false;
            }

            run_state.stage = long_run::LongRunStage::Executing;
            let signaled_done = long_run::response_signals_completion(&last_md);
            let signaled_part_done = long_run::response_signals_part_done(&last_md);
            let part_steps_done = run_state
                .plan
                .as_ref()
                .is_some_and(long_run::GoalPlan::is_current_part_steps_all_done);
            let has_more_parts_after_current = run_state.plan.as_ref().is_some_and(|p| {
                p.parts
                    .iter()
                    .enumerate()
                    .any(|(ix, part)| ix != p.current_part_ix && part.status != long_run::GoalPartStatus::Done)
            });
            let wants_advance_part = run_state.plan.is_some()
                && (signaled_part_done
                    || part_steps_done
                    || (signaled_done && has_more_parts_after_current));
            let wants_finish_all = signaled_done && !has_more_parts_after_current;
            let handoff_note = long_run::extract_part_handoff_summary(&last_md);
            let at_max_iter = run_state.iteration >= run_state.max_iterations;

            // Persiste el progreso actual del plan antes de decidir verificación o continuación.
            run_state.updated_at_utc = chrono::Utc::now().timestamp();
            let _ = long_run::save_run(&working_dir, &run_state);
            let _ = long_run::save_plan_markdown(&working_dir, &run_state);

            // Comando de verificación aplicable: el de la Parte actual al cerrarla, o el global.
            let part_verify_cmd = if wants_advance_part {
                run_state
                    .plan
                    .as_ref()
                    .and_then(|p| p.current_part())
                    .and_then(|pt| pt.verify_cmd.clone())
            } else {
                None
            };
            let effective_verify_cmd = if run_state.plan.is_some() {
                part_verify_cmd.or_else(|| {
                    if wants_finish_all || (wants_advance_part && !has_more_parts_after_current) {
                        run_state.verify_cmd.clone()
                    } else {
                        None
                    }
                })
            } else {
                run_state.verify_cmd.clone()
            }
            .or_else(|| {
                if (wants_advance_part || wants_finish_all)
                    && turn_verify::has_verifiable_code_files(&modified_files)
                {
                    Some("__AUTO_RTS__".to_string())
                } else {
                    None
                }
            });

            if let Some(verify_cmd) = effective_verify_cmd {
                let dir_bg = working_dir.clone();
                let tid_bg = tid_str.clone();
                let cmd_bg = verify_cmd.clone();
                let verify_label = if verify_cmd == "__AUTO_RTS__" {
                    "RTS automático".to_string()
                } else {
                    verify_cmd.clone()
                };
                let plan_bg = plan_summary.clone();
                let mods_bg = modified_files.clone();
                let handoff_bg = handoff_note.clone();
                cx.spawn(async move |weak, cx| {
                    let verify_res = cx
                        .background_executor()
                        .spawn(async move {
                            let tampering =
                                orchestrator_runtime::hooks::audit_diff_reward_hacking(&dir_bg);
                            if !tampering.is_empty() {
                                return Err(format!(
                                    "Anti-reward-hacking bloqueó el cierre (restaura los tests reales sin silenciarlos):\n- {}",
                                    tampering.join("\n- ")
                                ));
                            }
                            if cmd_bg == "__AUTO_RTS__" {
                                orchestrator_runtime::rts::run_rts(&dir_bg).map(|_| ())
                            } else {
                                long_run::run_verify_cmd(&dir_bg, &cmd_bg)
                            }
                        })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        let Some(mut st) =
                            long_run::load_run(&working_dir, &tid_bg).filter(|r| r.active)
                        else {
                            return;
                        };
                        if this
                            .threads
                            .iter()
                            .find(|t| t.id == thread_id)
                            .is_none_or(ChatThread::is_running)
                        {
                            return;
                        }
                        let is_last = st.iteration >= st.max_iterations;
                        match verify_res {
                            Ok(()) if wants_advance_part => {
                                let more_parts = st
                                    .plan
                                    .as_mut()
                                    .is_some_and(|p| p.advance_current_part(handoff_bg.clone()));
                                if let Some(ref p) = st.plan {
                                    this.sync_goal_plan_to_thread(thread_id, p);
                                }
                                if !more_parts {
                                    st.stage = long_run::LongRunStage::Completed;
                                    st.active = false;
                                    st.updated_at_utc = chrono::Utc::now().timestamp();
                                    let _ = long_run::save_run(&working_dir, &st);
                                    let _ = long_run::save_plan_markdown(&working_dir, &st);
                                    let (it, max_it) = (st.iteration, st.max_iterations);
                                    let (_, pt) = st
                                        .plan
                                        .as_ref()
                                        .map(long_run::GoalPlan::parts_counts)
                                        .unwrap_or((1, 1));
                                    std::thread::spawn(move || {
                                        orchestrator_runtime::telemetry::record_long_run("verify_ok", it, max_it, true, "done");
                                        orchestrator_runtime::telemetry::record_long_run("done", it, max_it, true, "verified");
                                    });
                                    this.command_result(
                                        format!("✓ Plan Maestro completado ({pt}/{pt} partes) y verificado (`{verify_label}`) en {it} iteración(es)."),
                                        cx,
                                    );
                                    this.spawn_blind_critic_check(
                                        thread_id,
                                        working_dir.clone(),
                                        st.goal.clone(),
                                        cx,
                                    );
                                } else if is_last {
                                    st.active = false;
                                    st.updated_at_utc = chrono::Utc::now().timestamp();
                                    let _ = long_run::save_run(&working_dir, &st);
                                    let _ = long_run::save_plan_markdown(&working_dir, &st);
                                    let (pd, pt) = st
                                        .plan
                                        .as_ref()
                                        .map(long_run::GoalPlan::parts_counts)
                                        .unwrap_or((0, 0));
                                    this.command_result(
                                        format!("✓ Parte verificada (`{verify_label}`), pero se alcanzó el límite de {} iteraciones ({pd}/{pt} partes completadas).", st.max_iterations),
                                        cx,
                                    );
                                } else {
                                    if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id) {
                                        th.compact_pending = true;
                                    }
                                    st.iteration += 1;
                                    st.updated_at_utc = chrono::Utc::now().timestamp();
                                    let _ = long_run::save_run(&working_dir, &st);
                                    let _ = long_run::save_plan_markdown(&working_dir, &st);
                                    let cont = long_run::build_part_execution_prompt(
                                        &st,
                                        plan_bg.as_deref(),
                                        &mods_bg,
                                        None,
                                        None,
                                    );
                                    this.schedule_long_run_continuation_state(thread_id, cont, &st, cx);
                                }
                            }
                            Ok(()) if wants_finish_all => {
                                st.stage = long_run::LongRunStage::Completed;
                                st.active = false;
                                st.updated_at_utc = chrono::Utc::now().timestamp();
                                let _ = long_run::save_run(&working_dir, &st);
                                let _ = long_run::save_plan_markdown(&working_dir, &st);
                                let (it, max_it) = (st.iteration, st.max_iterations);
                                std::thread::spawn(move || {
                                    orchestrator_runtime::telemetry::record_long_run("verify_ok", it, max_it, true, "done");
                                    orchestrator_runtime::telemetry::record_long_run("done", it, max_it, true, "verified");
                                });
                                this.command_result(
                                    format!("✓ Trabajo largo completado y verificado (`{verify_label}`) tras {} iteración(es).", st.iteration),
                                    cx,
                                );
                                this.spawn_blind_critic_check(
                                    thread_id,
                                    working_dir.clone(),
                                    st.goal.clone(),
                                    cx,
                                );
                            }
                            Ok(()) if is_last => {
                                st.active = false;
                                st.updated_at_utc = chrono::Utc::now().timestamp();
                                let _ = long_run::save_run(&working_dir, &st);
                                let _ = long_run::save_plan_markdown(&working_dir, &st);
                                let (it, max_it) = (st.iteration, st.max_iterations);
                                std::thread::spawn(move || {
                                    orchestrator_runtime::telemetry::record_long_run("verify_ok", it, max_it, true, "max_iterations");
                                    orchestrator_runtime::telemetry::record_long_run("done", it, max_it, true, "max_iterations_verified");
                                });
                                this.command_result(
                                    format!("✓ Verificación OK (`{verify_label}`) al cerrar el límite de {max_it} iteraciones."),
                                    cx,
                                );
                            }
                            Ok(()) => {
                                st.iteration += 1;
                                st.updated_at_utc = chrono::Utc::now().timestamp();
                                let _ = long_run::save_run(&working_dir, &st);
                                let _ = long_run::save_plan_markdown(&working_dir, &st);
                                let (it, max_it) = (st.iteration, st.max_iterations);
                                std::thread::spawn(move || {
                                    orchestrator_runtime::telemetry::record_long_run("verify_ok", it, max_it, true, "continuing");
                                });
                                let cont = long_run::build_part_execution_prompt(
                                    &st,
                                    plan_bg.as_deref(),
                                    &mods_bg,
                                    None,
                                    None,
                                );
                                this.schedule_long_run_continuation_state(thread_id, cont, &st, cx);
                            }
                            Err(verr) if is_last => {
                                st.active = false;
                                st.last_error = Some(clip_chars(&verr, 220));
                                st.updated_at_utc = chrono::Utc::now().timestamp();
                                let _ = long_run::save_run(&working_dir, &st);
                                let _ = long_run::save_plan_markdown(&working_dir, &st);
                                let (it, max_it) = (st.iteration, st.max_iterations);
                                std::thread::spawn(move || {
                                    orchestrator_runtime::telemetry::record_long_run("verify_fail", it, max_it, false, "max_iterations");
                                    orchestrator_runtime::telemetry::record_long_run("abort", it, max_it, false, "verify_failed_at_limit");
                                });
                                this.command_result(
                                    format!("✗ Trabajo largo alcanzó {max_it} iteraciones y la verificación (`{verify_label}`) falló:\n{verr}"),
                                    cx,
                                );
                            }
                            Err(verr) => {
                                st.iteration += 1;
                                st.last_error = Some(clip_chars(&verr, 220));
                                st.updated_at_utc = chrono::Utc::now().timestamp();
                                let _ = long_run::save_run(&working_dir, &st);
                                let _ = long_run::save_plan_markdown(&working_dir, &st);
                                let (it, max_it) = (st.iteration, st.max_iterations);
                                std::thread::spawn(move || {
                                    orchestrator_runtime::telemetry::record_long_run("verify_fail", it, max_it, false, "retrying");
                                });
                                let cont = long_run::build_part_execution_prompt(
                                    &st,
                                    plan_bg.as_deref(),
                                    &mods_bg,
                                    Some(&verr),
                                    None,
                                );
                                this.schedule_long_run_continuation_state(thread_id, cont, &st, cx);
                            }
                        }
                    });
                })
                .detach();
                return true;
            }

            if wants_advance_part {
                let more_parts = run_state
                    .plan
                    .as_mut()
                    .is_some_and(|p| p.advance_current_part(handoff_note));
                if let Some(ref p) = run_state.plan {
                    self.sync_goal_plan_to_thread(thread_id, p);
                }
                if !more_parts {
                    run_state.stage = long_run::LongRunStage::Completed;
                    run_state.active = false;
                    run_state.updated_at_utc = chrono::Utc::now().timestamp();
                    let _ = long_run::save_run(&working_dir, &run_state);
                    let _ = long_run::save_plan_markdown(&working_dir, &run_state);
                    let (it, max_it) = (run_state.iteration, run_state.max_iterations);
                    let (_, pt) = run_state
                        .plan
                        .as_ref()
                        .map(long_run::GoalPlan::parts_counts)
                        .unwrap_or((1, 1));
                    std::thread::spawn(move || {
                        orchestrator_runtime::telemetry::record_long_run("done", it, max_it, true, "plan_parts_done");
                    });
                    self.command_result(
                        format!("✓ Plan Maestro completado ({pt}/{pt} partes) en {it} iteración(es)."),
                        cx,
                    );
                    return false;
                }
                if at_max_iter {
                    run_state.active = false;
                    run_state.updated_at_utc = chrono::Utc::now().timestamp();
                    let _ = long_run::save_run(&working_dir, &run_state);
                    let _ = long_run::save_plan_markdown(&working_dir, &run_state);
                    let (it, max_it) = (run_state.iteration, run_state.max_iterations);
                    std::thread::spawn(move || {
                        orchestrator_runtime::telemetry::record_long_run("abort", it, max_it, false, "max_iterations");
                    });
                    return false;
                }
                if let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    th.compact_pending = true;
                }
                run_state.iteration += 1;
                run_state.updated_at_utc = chrono::Utc::now().timestamp();
                let _ = long_run::save_run(&working_dir, &run_state);
                let _ = long_run::save_plan_markdown(&working_dir, &run_state);
                let cont = long_run::build_part_execution_prompt(
                    &run_state,
                    plan_summary.as_deref(),
                    &modified_files,
                    None,
                    None,
                );
                self.schedule_long_run_continuation_state(thread_id, cont, &run_state, cx);
                return true;
            }

            if wants_finish_all {
                run_state.stage = long_run::LongRunStage::Completed;
                run_state.active = false;
                run_state.updated_at_utc = chrono::Utc::now().timestamp();
                let _ = long_run::save_run(&working_dir, &run_state);
                let _ = long_run::save_plan_markdown(&working_dir, &run_state);
                let (it, max_it) = (run_state.iteration, run_state.max_iterations);
                std::thread::spawn(move || {
                    orchestrator_runtime::telemetry::record_long_run("done", it, max_it, true, "signaled_done");
                });
                return false;
            }
            if at_max_iter {
                run_state.active = false;
                run_state.updated_at_utc = chrono::Utc::now().timestamp();
                let _ = long_run::save_run(&working_dir, &run_state);
                let _ = long_run::save_plan_markdown(&working_dir, &run_state);
                let (it, max_it) = (run_state.iteration, run_state.max_iterations);
                std::thread::spawn(move || {
                    orchestrator_runtime::telemetry::record_long_run("abort", it, max_it, false, "max_iterations");
                });
                return false;
            }

            run_state.iteration += 1;
            run_state.updated_at_utc = chrono::Utc::now().timestamp();
            let _ = long_run::save_run(&working_dir, &run_state);
            let _ = long_run::save_plan_markdown(&working_dir, &run_state);
            let cont = long_run::build_part_execution_prompt(
                &run_state,
                plan_summary.as_deref(),
                &modified_files,
                None,
                None,
            );
            self.schedule_long_run_continuation_state(thread_id, cont, &run_state, cx);
            return true;
        }

        // Chat normal (sin `/goal`): auto-recupera silenciosamente fallos internos recuperables
        // (como `exit 2` por sesión muy larga o reinicio de servidor) rotando a sesión limpia.
        if turn_ok {
            self.long_run_retry_counts.remove(&thread_id);
            return false;
        }
        if !normal_chat_auto_recovery_allowed(
            turn_ok,
            manually_stopped,
            already_recovering,
            &last_md,
        ) {
            return false;
        }
        let Some(err_str) = err_hint else {
            return false;
        };
        if !long_run::is_recoverable_long_run_error(err_str) {
            return false;
        }
        let retries = self.long_run_retry_counts.entry(thread_id).or_insert(0);
        if *retries >= 2 {
            return false;
        }
        *retries += 1;
        let retry_num = *retries;
        if let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            let orig = th
                .turns
                .iter()
                .rev()
                .find(|u| u.is_user && !u.user_text.trim().is_empty())
                .map(|u| {
                    let clean =
                        orchestrator_runtime::long_run::strip_auto_recovery_prefix(&u.user_text);
                    clean
                        .split("\n\n[Adjuntos:")
                        .next()
                        .unwrap_or(clean)
                        .trim()
                        .to_string()
                })
                .unwrap_or_else(|| "Continúa la tarea pendiente.".into());
            th.compact_pending = true;
            th.queue_paused = false;
            th.auto_resume_at = Some(chrono::Utc::now().timestamp() + 3);
            th.auto_resume_prompt = Some(format!(
                "Reanudación automática ({retry_num}/2) tras corte interno ({}). Verifica el estado actual en disco y continúa sin perder avance:\n\n{}",
                clip_chars(err_str, 140),
                clip_chars(&orig, 1600)
            ));
            if let Some(turn) = th.turns.get_mut(turn_ix) {
                turn.status_reason = Some(format!("Auto-recuperación ({retry_num}/2) en 3s…"));
            }
            return true;
        }
        false
    }

    fn sync_goal_plan_to_thread(
        &mut self,
        thread_id: ThreadId,
        plan: &orchestrator_runtime::long_run::GoalPlan,
    ) {
        let task_plan = plan.to_task_plan();
        if let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            th.action_plan = Some(task_plan.clone());
            th.action_plan_collapsed = false;
            if let Some(last_ai) = th.turns.iter_mut().rev().find(|tu| !tu.is_user) {
                last_ai.task_plan = Some(task_plan);
                last_ai.show_tasks = true;
            }
        }
    }

    fn schedule_long_run_continuation_state(
        &mut self,
        thread_id: ThreadId,
        prompt: String,
        state: &orchestrator_runtime::long_run::LongRunState,
        cx: &mut Context<Self>,
    ) {
        let Some((last_kind, last_model_label)) = self
            .threads
            .iter()
            .find(|t| t.id == thread_id)
            .map(|t| (t.last_kind, t.last_model_label.clone()))
        else {
            return;
        };
        let avail = self.available_models();
        let model = avail
            .iter()
            .find(|m| m.kind == last_kind && m.label == last_model_label)
            .or_else(|| avail.iter().find(|m| m.kind == last_kind))
            .cloned()
            .unwrap_or_else(|| self.current_model());
        let kind = model.kind;
        let hint = if let Some(plan) = state.plan.as_ref().filter(|p| !p.is_empty()) {
            let total_parts = plan.parts.len();
            let cur_num = (plan.current_part_ix + 1).min(total_parts);
            let cur_title = plan
                .current_part()
                .map(|p| clip_chars(&p.title, 34))
                .unwrap_or_default();
            format!("Plan · Parte {cur_num}/{total_parts} · {cur_title}")
        } else {
            format!("Trabajo largo · fase {}/{}", state.iteration, state.max_iterations)
        };
        self.dispatch_turn_in_thread(
            Some(thread_id),
            prompt,
            model,
            kind,
            kind_slot(kind),
            Vec::new(),
            None,
            Some(hint),
            cx,
        );
    }

}

pub(in crate::app) fn normal_chat_auto_recovery_allowed(
    turn_ok: bool,
    manually_stopped: bool,
    already_recovering: bool,
    markdown_text: &str,
) -> bool {
    !turn_ok
        && !manually_stopped
        && !already_recovering
        && markdown_text.trim().chars().count()
            < super::runtime_events_complete::SHORT_NARRATION_RETRY_LIMIT_CHARS
}

#[cfg(test)]
mod auto_recovery_tests {
    use super::normal_chat_auto_recovery_allowed;

    #[test]
    fn allows_auto_recovery_with_empty_or_short_narration_only() {
        assert!(normal_chat_auto_recovery_allowed(false, false, false, ""));
        assert!(normal_chat_auto_recovery_allowed(
            false,
            false,
            false,
            "Revisando archivos antes de aplicar el parche..."
        ));
        let long = "a".repeat(super::super::runtime_events_complete::SHORT_NARRATION_RETRY_LIMIT_CHARS);
        assert!(!normal_chat_auto_recovery_allowed(false, false, false, &long));
        assert!(!normal_chat_auto_recovery_allowed(true, false, false, ""));
        assert!(!normal_chat_auto_recovery_allowed(false, true, false, ""));
        assert!(!normal_chat_auto_recovery_allowed(false, false, true, ""));
    }
}
