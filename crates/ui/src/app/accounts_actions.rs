//! Acciones de cuentas, telemetría de cuotas en vivo, VPN y registro de diagnósticos.
// cockpit-size: Account login flows, telemetry refresh, and VPN/profile actions share AgentCockpitApp state transitions.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn mode_label(&self) -> String {
        self.mode_label_for_thread(self.active_thread)
    }

    pub(in crate::app) fn mode_label_for_thread(&self, tid: Option<ThreadId>) -> String {
        let (automatic, coordinator) = match tid.and_then(|id| self.threads.iter().find(|t| t.id == id)) {
            Some(thread) => thread.model_selection.as_ref()
                .map_or((false, false), |pin| (routing::auto_enabled(pin), pin.coordinator)),
            None => (self.auto_mode && self.coordinator_mode, self.coordinator_mode),
        };
        let access = tid.map(|id| self.thread_access(id)).unwrap_or_else(|| self.current_access());
        let mut parts = vec![if automatic { "Automático" } else { "Manual" }];
        if coordinator {
            parts.push("Coordinador");
        }
        parts.push(match access {
            PermissionProfile::SafeReadOnly => "Solo lectura",
            PermissionProfile::AcceptEdits => "Editar archivos",
            PermissionProfile::FullAutoBypass => "Turbo",
        });
        parts.join(" · ")
    }

    pub(in crate::app) fn current_project(&self) -> PathBuf {
        self.active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone())
    }

    /// Project folder and user prompt of the turn that `agent_id` is running.
    pub(in crate::app) fn turn_context(&self, agent_id: AgentId) -> (String, String) {
        let found = self.run_to_thread.get(&agent_id).and_then(|(thread_id, turn_ix)| {
            let thread = self.threads.iter().find(|t| t.id == *thread_id)?;
            let turn = thread.turns.get(*turn_ix)?;
            let prompt = thread.turns[..=*turn_ix]
                .iter()
                .rev()
                .find(|t| t.is_user)
                .map(|t| t.user_text.clone())
                .unwrap_or_default();
            Some((turn.working_dir.display().to_string(), prompt))
        });
        found.unwrap_or_else(|| (self.current_project().display().to_string(), String::new()))
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn push_diagnostic(
        &mut self,
        agent_id: AgentId,
        kind: AgentKind,
        model_label: String,
        category: orchestrator_runtime::diagnostics::Category,
        tool: Option<(String, String)>,
        exit_code: Option<i32>,
        message: String,
        raw_tail: Vec<String>,
    ) {
        let (project, turn_prompt) = self.turn_context(agent_id);
        let run_thread = self.run_to_thread.get(&agent_id).map(|(tid, _)| *tid);
        let (tool, arguments) = match tool {
            Some((name, args)) => (Some(name), (!args.is_empty()).then_some(args)),
            None => (None, None),
        };
        let diag = orchestrator_runtime::diagnostics::Entry {
            timestamp: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            category,
            engine: kind_short(kind).to_string(),
            model: model_label,
            mode: self.mode_label_for_thread(run_thread.or(self.active_thread)),
            project,
            tool,
            arguments,
            message,
            turn_prompt: clip_chars(turn_prompt.trim(), 300),
            exit_code,
            raw_tail,
        };
        if run_thread.is_some() {
            orchestrator_runtime::diagnostics::queue_recovery_async(agent_id, diag.clone());
        }
        orchestrator_runtime::diagnostics::append_async(diag.clone());
        let id = self.alloc_turn_id();
        let notify_bug = !orchestrator_runtime::diagnostics::is_workspace_boundary(&diag);
        self.bug_logs.insert(0, BugReportEntry { id, kind: Some(kind), diag });
        if self.bug_logs.len() > 80 {
            self.bug_logs.truncate(80);
        }
        if notify_bug && self.active_modal != Some(ActiveModal::BugReport) {
            self.unseen_bug_count = self.unseen_bug_count.saturating_add(1);
        }
        self.bug_copied = false;
    }

    pub(in crate::app) fn record_bug_entry(
        &mut self,
        agent_id: AgentId,
        kind: AgentKind,
        model_label: String,
        exit_code: Option<i32>,
        message: String,
        raw_tail: Vec<String>,
    ) {
        let category = orchestrator_runtime::diagnostics::classify("", "", &message)
            .unwrap_or(orchestrator_runtime::diagnostics::Category::Agent);
        self.push_diagnostic(agent_id, kind, model_label, category, None, exit_code, message, raw_tail);
    }

    /// A tool call failed inside a turn (the main agent may still answer). Logged right away with
    /// the exact error so a blocked delegation is never lost.
    pub(in crate::app) fn record_tool_failure(&mut self, agent_id: AgentId, server: String, tool: String, arguments: String, message: String) {
        use orchestrator_runtime::diagnostics::{Category, classify};
        // Ordinary command failures (exit 1…) are normal agent work, not bugs.
        let Some(category) = classify(&server, &tool, &message) else { return; };
        let (kind, model_label) = match self.find_turn_mut(agent_id) {
            Some((thread, turn_ix)) => {
                let turn = &mut thread.turns[turn_ix];
                let detail = orchestrator_runtime::diagnostics::sanitize_error_snippet(&message, 160);
                turn.tools.push((format!("⚠ {server}/{tool}"), detail));
                (turn.kind, turn.model_label.clone())
            }
            None => (self.current_model().kind, self.current_model().label.clone()),
        };
        if category == Category::Delegation {
            self.delegation_logged.insert(agent_id);
        }
        self.push_diagnostic(agent_id, kind, model_label, category, Some((format!("{server}/{tool}"), arguments)), None, message, Vec::new());
    }

    // --- VPN handlers ---
    pub(in crate::app) fn handle_vpn_action(
        &mut self,
        action: VpnBadgeAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            VpnBadgeAction::Connect => self.orchestrator.vpn_connect(None),
            VpnBadgeAction::Disconnect => self.orchestrator.vpn_disconnect(),
            VpnBadgeAction::ScanDownloads => self.orchestrator.vpn_scan_downloads(),
            VpnBadgeAction::OpenDesktop => self.orchestrator.vpn_open_desktop(),
            VpnBadgeAction::ImportConf => {
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some("Selecciona tu archivo Proton VPN WireGuard (.conf)".into()),
                });
                cx.spawn(async move |weak_self, cx| {
                    if let Ok(Ok(Some(paths))) = rx.await
                        && let Some(path) = paths.into_iter().next()
                    {
                        let _ = weak_self.update(cx, |this, _| {
                            this.orchestrator.import_vpn_profile(path);
                        });
                    }
                })
                .detach();
            }
            VpnBadgeAction::OpenProtonDownloads => {
                cx.open_url("https://account.protonvpn.com/downloads#wireguard-configuration");
            }
            VpnBadgeAction::Refresh => self.orchestrator.vpn_refresh(),
            VpnBadgeAction::CyclePolicy => {
                self.vpn_policy = self.vpn_policy.next();
                self.orchestrator.set_vpn_guard_policy(self.vpn_policy);
                cx.notify();
            }
        }
    }

    pub(in crate::app) fn vpn_proxy(&self) -> Option<&str> {
        if self.vpn_info.state == orchestrator_core::VpnConnectionState::Connected {
            self.vpn_info.proxy_url.as_deref()
        } else {
            None
        }
    }

    pub(in crate::app) fn merge_account_telemetry(
        prev: Option<accounts::AccountTelemetry>,
        mut next: accounts::AccountTelemetry,
    ) -> accounts::AccountTelemetry {
        let now_utc = chrono::Utc::now().timestamp();
        accounts::normalize_expired_quota_windows(&mut next.windows, now_utc);
        let next_is_transient = next
            .auth_state
            .as_ref()
            .is_some_and(accounts::AuthState::is_transient);
        if let Some(mut prev) = prev {
            accounts::normalize_expired_quota_windows(&mut prev.windows, now_utc);
            if prev.logged_in && next_is_transient {
                let was_downgraded = !next.logged_in;
                next.logged_in = true;
                if next.email.is_none() {
                    next.email = prev.email;
                }
                if next.plan_label.is_none() {
                    next.plan_label = prev.plan_label;
                }
                if (was_downgraded || next.account_label.trim().is_empty())
                    && !prev.account_label.trim().is_empty()
                {
                    next.account_label = prev.account_label;
                }
                if next.providers.is_empty() && !prev.providers.is_empty() {
                    next.providers = prev.providers;
                }
                if next.windows.is_empty() && !prev.windows.is_empty() {
                    next.windows = prev.windows;
                }
                if next.models_usage.is_empty() && !prev.models_usage.is_empty() {
                    next.models_usage = prev.models_usage;
                }
                return next;
            }
            if next.windows.is_empty() && next.logged_in && !prev.windows.is_empty() {
                next.windows = prev.windows;
                if next
                    .note
                    .as_deref()
                    .is_some_and(|n| n.contains("no devolvió cuotas"))
                {
                    next.note = None;
                }
            }
        }
        next
    }

    // --- Accounts & Quota Telemetry ---
    pub(in crate::app) fn refresh_all_accounts_telemetry(&mut self, cx: &mut Context<Self>) {
        let force = self.quota_dirty;
        self.refresh_all_accounts_telemetry_inner(force, cx);
    }

    pub(in crate::app) fn refresh_all_accounts_telemetry_force(&mut self, cx: &mut Context<Self>) {
        self.refresh_all_accounts_telemetry_inner(true, cx);
        self.sync_discovered_models_async(cx);
    }

    fn refresh_all_accounts_telemetry_inner(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.accounts_refresh_in_flight {
            return;
        }
        let now = std::time::Instant::now();
        let all_fresh = self.last_accounts_refresh_at.iter().all(|ts| {
            ts.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(120))
        });
        if !force && all_fresh {
            return;
        }
        self.accounts_refresh_in_flight = true;
        self.quota_dirty = false;
        let busy_slot = self.account_busy.map(kind_slot);
        let refresh_at = std::array::from_fn::<_, 4, _>(|slot| {
            if busy_slot == Some(slot) {
                None
            } else {
                self.last_accounts_refresh_at[slot] = Some(now);
                Some(now)
            }
        });
        let choices = self.account_choice.clone();
        let proxy = self.vpn_proxy().map(str::to_string);
        let task = cx.background_spawn(async move {
            let inspect = |kind| {
                let slot = kind_slot(kind);
                refresh_at[slot]?;
                if force && kind == AgentKind::Antigravity {
                    accounts::invalidate_agy_quota_cache();
                }
                Some(accounts::inspect_account_and_plan(
                    kind,
                    choices[slot].as_deref(),
                    proxy.as_deref(),
                ))
            };
            std::thread::scope(|s| {
                let h0 = s.spawn(|| inspect(AgentKind::ClaudeCode));
                let h1 = s.spawn(|| inspect(AgentKind::CodexCli));
                let h2 = s.spawn(|| inspect(AgentKind::Antigravity));
                let h3 = s.spawn(|| inspect(AgentKind::OpenCode));
                let hgh = s.spawn(accounts::inspect_github_user);
                let hpeers = s.spawn(|| {
                    orchestrator_runtime::remote_client::load_peers()
                        .into_iter()
                        .filter_map(|p| orchestrator_runtime::remote_client::fetch_peer_stats(&p).ok())
                        .collect::<Vec<_>>()
                });
                (
                    [
                        h0.join().unwrap_or_default(),
                        h1.join().unwrap_or_default(),
                        h2.join().unwrap_or_default(),
                        h3.join().unwrap_or_default(),
                    ],
                    hgh.join().unwrap_or(None),
                    hpeers.join().unwrap_or_default(),
                )
            })
        });
        cx.spawn(async move |weak_self, cx| {
            let (telemetry, gh, pstats) = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.accounts_refresh_in_flight = false;
                let kinds = [
                    AgentKind::ClaudeCode,
                    AgentKind::CodexCli,
                    AgentKind::Antigravity,
                    AgentKind::OpenCode,
                ];
                for (slot, next) in telemetry.into_iter().enumerate() {
                    if let Some(next) = next
                        && this.last_accounts_refresh_at[slot] == refresh_at[slot]
                    {
                        let kind = kinds[slot];
                        let previous = this.account_telemetry[slot].take();
                        let prev_for_wake = this
                            .has_waiting_auto_resume_for(kind)
                            .then(|| previous.clone())
                            .flatten();
                        let merged = Self::merge_account_telemetry(previous, next);
                        let fresh_for_wake = prev_for_wake.is_some().then(|| merged.clone());
                        this.account_telemetry[slot] = Some(merged);
                        if let (Some(prev), Some(fresh)) = (prev_for_wake, fresh_for_wake) {
                            this.wake_auto_resume_on_quota_recovery(kind, Some(&prev), &fresh, cx);
                        }
                    }
                }
                this.github_user = gh;
                this.peer_stats = pstats;
                cx.notify();
            });
        })
        .detach();
    }

    /// Refresca las cuotas inmediatamente tras finalizar un turno (debounce breve de 10s
    /// en lugar del enfriamiento normal de 60–180s) para reflejar el consumo real sin demora.
    pub(in crate::app) fn refresh_account_telemetry_after_turn(
        &mut self,
        kind: AgentKind,
        cx: &mut Context<Self>,
    ) {
        if self.account_busy == Some(kind) {
            return;
        }
        let slot = kind_slot(kind);
        if self.last_accounts_refresh_at[slot]
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(10))
        {
            return;
        }
        self.refresh_account_telemetry_inner(kind, true, true, false, cx);
    }

    pub(in crate::app) fn refresh_account_telemetry_inner(
        &mut self,
        kind: AgentKind,
        force: bool,
        preserve_notice: bool,
        clear_prev: bool,
        cx: &mut Context<Self>,
    ) {
        let slot = kind_slot(kind);
        let min_cooldown = if kind == AgentKind::Antigravity {
            std::time::Duration::from_secs(180)
        } else {
            std::time::Duration::from_secs(60)
        };
        if !force
            && self.last_accounts_refresh_at[slot]
                .is_some_and(|t| t.elapsed() < min_cooldown)
        {
            return;
        }
        let refresh_at = std::time::Instant::now();
        self.last_accounts_refresh_at[slot] = Some(refresh_at);
        let completes_action = self.account_busy == Some(kind);
        let profile = self.account_choice[slot].clone();
        let proxy = self.vpn_proxy().map(str::to_string);
        let task = cx.background_spawn(async move {
            if force && kind == AgentKind::Antigravity {
                accounts::invalidate_agy_quota_cache();
            }
            accounts::inspect_account_and_plan(kind, profile.as_deref(), proxy.as_deref())
        });
        cx.spawn(async move |weak_self, cx| {
            let t = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                if this.last_accounts_refresh_at[slot] != Some(refresh_at) {
                    return;
                }
                let prev_for_wake = (!clear_prev && this.has_waiting_auto_resume_for(kind))
                    .then(|| this.account_telemetry[slot].clone())
                    .flatten();
                if clear_prev {
                    this.account_telemetry[slot] = None;
                }
                let merged = Self::merge_account_telemetry(this.account_telemetry[slot].take(), t);
                if !preserve_notice && this.account_tab == kind {
                    let status_line = if !merged.logged_in {
                        if let Some(accounts::AuthState::ProbeError {
                            transient: true,
                            proxy_error,
                        }) = merged.auth_state.as_ref()
                        {
                            if *proxy_error {
                                crate::i18n::t("Waiting for VPN…", "Esperando VPN…").into()
                            } else {
                                merged
                                    .note
                                    .clone()
                                    .unwrap_or_else(|| {
                                        crate::i18n::t(
                                            "Temporary check error; retrying soon.",
                                            "Error temporal al comprobar; se reintentará pronto.",
                                        )
                                        .into()
                                    })
                            }
                        } else {
                            crate::i18n::t("No active session", "Sin sesión activa").into()
                        }
                    } else {
                        match (&merged.email, &merged.plan_label) {
                            (Some(e), Some(p)) => format!("{e} ({p})"),
                            (Some(e), None) => e.clone(),
                            (None, Some(p)) if p != &merged.account_label => {
                                format!("{} · {p}", merged.account_label)
                            }
                            _ => merged.account_label.clone(),
                        }
                    };
                    this.account_notice = Some(status_line);
                }
                let fresh_for_wake = prev_for_wake.is_some().then(|| merged.clone());
                this.account_telemetry[slot] = Some(merged);
                if let (Some(prev), Some(fresh)) = (prev_for_wake, fresh_for_wake) {
                    this.wake_auto_resume_on_quota_recovery(kind, Some(&prev), &fresh, cx);
                }
                if completes_action {
                    this.account_busy = None;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn check_account_status(&mut self, cx: &mut Context<Self>) {
        let kind = self.account_tab;
        if !self.begin_account_action(kind) {
            return;
        }
        self.account_notice = Some(crate::i18n::t("Checking session and quota…", "Comprobando sesión y cuota…").into());
        cx.notify();
        self.refresh_account_telemetry_inner(kind, true, false, false, cx);
    }

    fn begin_account_action(&mut self, kind: AgentKind) -> bool {
        if self.account_busy.is_some() {
            return false;
        }
        self.account_busy = Some(kind);
        // Invalidate any telemetry request that started before this action.
        self.last_accounts_refresh_at[kind_slot(kind)] = Some(std::time::Instant::now());
        true
    }

    fn handle_login_launch_result(
        &mut self,
        kind: AgentKind,
        res: Result<String, String>,
        cx: &mut Context<Self>,
    ) {
        self.check_new_clis(cx);
        if self.account_tab == kind {
            self.account_notice = Some(match res {
                Ok(msg) | Err(msg) => msg,
            });
        }
        if kind == AgentKind::Antigravity {
            self.agy_login_status = accounts::agy_login_status();
            if self.agy_login_status.phase.is_active() {
                if self.account_busy == Some(AgentKind::Antigravity) {
                    self.account_busy = None;
                }
                cx.notify();
                return;
            }
            if self.agy_login_status.phase == accounts::AgyLoginPhase::Succeeded {
                self.agy_login_handled_gen = self.agy_login_status.generation;
                self.sync_discovered_models_async(cx);
            }
        } else {
            let status = accounts::engine_login_status(kind);
            if status.phase.is_active() {
                if self.account_busy == Some(kind) {
                    self.account_busy = None;
                }
                self.watch_engine_login_status(kind, status.generation, cx);
                cx.notify();
                return;
            }
            if status.phase == accounts::EngineLoginPhase::Succeeded {
                self.sync_discovered_models_async(cx);
            }
        }
        self.refresh_account_telemetry_inner(kind, true, true, false, cx);
        cx.notify();
    }

    fn watch_engine_login_status(
        &mut self,
        kind: AgentKind,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |weak_self, cx| {
            let mut last = accounts::engine_login_status(kind);
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(800))
                    .await;
                let current = accounts::engine_login_status(kind);
                if current.generation != generation {
                    break;
                }
                let changed = current != last;
                let active = current.phase.is_active();
                last = current.clone();
                let alive = weak_self
                    .update(cx, |this, cx| {
                        if !active {
                            if this.account_busy == Some(kind) {
                                this.account_busy = None;
                            }
                            match current.phase {
                                accounts::EngineLoginPhase::Succeeded => {
                                    let engine = kind.display_name();
                                    let msg = current.message.clone().unwrap_or_else(|| {
                                        crate::i18n::format_text!(
                                            "Signed in to {engine}!",
                                            "¡Sesión iniciada correctamente en {engine}!"
                                        )
                                    });
                                    if this.account_tab == kind {
                                        this.account_notice = Some(msg);
                                    }
                                    this.refresh_account_telemetry_inner(
                                        kind, true, true, false, cx,
                                    );
                                    this.sync_discovered_models_async(cx);
                                }
                                accounts::EngineLoginPhase::Failed => {
                                    if this.account_tab == kind
                                        && let Some(err) = current.error.clone()
                                    {
                                        this.account_notice = Some(err);
                                    }
                                }
                                accounts::EngineLoginPhase::Cancelled => {
                                    if this.account_tab == kind
                                        && let Some(msg) = current.message.clone()
                                    {
                                        this.account_notice = Some(msg);
                                    }
                                }
                                _ => {}
                            }
                            cx.notify();
                        } else if changed {
                            if this.account_tab == kind
                                && let Some(msg) = current.message.clone()
                            {
                                this.account_notice = Some(msg);
                            }
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive || !active {
                    break;
                }
            }
        })
        .detach();
    }

    pub(in crate::app) fn select_account(&mut self, profile: Option<String>, cx: &mut Context<Self>) {
        if self.account_busy.is_some() {
            return;
        }
        let slot = kind_slot(self.account_tab);
        if self.account_choice[slot] != profile {
            self.account_telemetry[slot] = None;
        }
        self.account_choice[slot] = profile;
        self.save_workspace_snapshot();
        self.check_account_status(cx);
        self.sync_discovered_models_async(cx);
    }

    pub(in crate::app) fn add_account(&mut self, cx: &mut Context<Self>) {
        let kind = self.account_tab;
        if !self.begin_account_action(kind) {
            return;
        }
        match accounts::create_profile(kind) {
            Ok(name) => {
                let slot = kind_slot(kind);
                self.account_list[slot] = accounts::list_profiles(kind);
                self.account_choice[slot] = Some(name.clone());
                self.account_telemetry[slot] = None;
                self.save_workspace_snapshot();
                let proxy = self.vpn_proxy().map(str::to_string);
                self.account_notice = Some(crate::i18n::format_text!(
                    "Created {name}. Opening sign-in in your browser…",
                    "{name} creada. Abriendo autenticación en el navegador…"
                ));
                let task = cx.background_spawn(async move {
                    accounts::open_login(kind, Some(&name), proxy.as_deref())
                });
                cx.spawn(async move |weak_self, cx| {
                    let res = task.await;
                    let _ = weak_self.update(cx, |this, cx| {
                        this.handle_login_launch_result(kind, res, cx);
                    });
                })
                .detach();
            }
            Err(e) => {
                if self.account_busy == Some(kind) {
                    self.account_busy = None;
                }
                self.account_notice = Some(e);
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn login_current_account(&mut self, cx: &mut Context<Self>) {
        let kind = self.account_tab;
        if !self.begin_account_action(kind) {
            return;
        }
        if kind == AgentKind::Antigravity {
            self.snapshot_agy_clipboard_baseline(cx);
        }
        let slot = kind_slot(kind);
        let profile = self.account_choice[slot].clone();
        let currently_logged_in = self.account_telemetry[slot]
            .as_ref()
            .is_some_and(|telemetry| telemetry.logged_in);
        if kind == AgentKind::Antigravity
            && currently_logged_in
            && let Some(telemetry) = self.account_telemetry[slot].as_mut()
        {
            telemetry.windows.clear();
        }
        let proxy = self.vpn_proxy().map(str::to_string);
        self.account_notice = Some(match kind {
            AgentKind::ClaudeCode => "Instalando si falta y abriendo navegador para Claude Pro (sin consola)…".into(),
            AgentKind::CodexCli => "Instalando si falta y abriendo navegador para ChatGPT/Codex (sin consola)…".into(),
            AgentKind::Antigravity => "Preparando Antigravity y abriendo Google para iniciar sesión (sin consola)…".into(),
            AgentKind::OpenCode => "Preparando OpenCode y abriendo GitHub Copilot Free (sin consola)…".into(),
        });
        cx.notify();
        let task = cx.background_spawn(async move {
            accounts::open_login_with_switch(
                kind,
                profile.as_deref(),
                proxy.as_deref(),
                currently_logged_in,
            )
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.handle_login_launch_result(kind, res, cx);
            });
        })
        .detach();
    }

    pub(in crate::app) fn login_current_account_device_auth(
        &mut self,
        kind: AgentKind,
        cx: &mut Context<Self>,
    ) {
        if !self.begin_account_action(kind) {
            return;
        }
        let slot = kind_slot(kind);
        let profile = self.account_choice[slot].clone();
        let currently_logged_in = self.account_telemetry[slot]
            .as_ref()
            .is_some_and(|telemetry| telemetry.logged_in);
        let proxy = self.vpn_proxy().map(str::to_string);
        let engine = kind.display_name();
        self.account_notice = Some(crate::i18n::format_text!(
            "Starting device-code sign-in for {engine}…",
            "Iniciando acceso por código de dispositivo para {engine}…"
        ));
        cx.notify();
        let task = cx.background_spawn(async move {
            accounts::open_login_device_auth(
                kind,
                profile.as_deref(),
                proxy.as_deref(),
                currently_logged_in,
            )
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.handle_login_launch_result(kind, res, cx);
            });
        })
        .detach();
    }

    pub(in crate::app) fn cancel_current_account_login(
        &mut self,
        kind: AgentKind,
        cx: &mut Context<Self>,
    ) {
        if kind == AgentKind::Antigravity {
            self.cancel_agy_auth_login(cx);
            return;
        }
        if self.account_busy == Some(kind) {
            self.account_busy = None;
        }
        let engine = kind.display_name();
        if self.account_tab == kind {
            self.account_notice = Some(crate::i18n::format_text!(
                "Cancelling {engine} sign-in…",
                "Cancelando inicio de sesión de {engine}…"
            ));
        }
        cx.notify();
        let task = cx.background_spawn(async move {
            accounts::cancel_engine_login(kind);
        });
        cx.spawn(async move |weak_self, cx| {
            task.await;
            let _ = weak_self.update(cx, |this, cx| {
                if this.account_busy == Some(kind) {
                    this.account_busy = None;
                }
                if this.account_tab == kind {
                    this.account_notice = Some(
                        accounts::engine_login_status(kind)
                            .message
                            .unwrap_or_else(|| {
                                crate::i18n::format_text!(
                                    "{engine} sign-in cancelled.",
                                    "Inicio de sesión de {engine} cancelado."
                                )
                            }),
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn snapshot_agy_clipboard_baseline(&mut self, cx: &mut Context<Self>) {
        use std::hash::{Hash, Hasher};
        self.agy_last_auto_code = None;
        self.agy_clipboard_baseline = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .map(|txt| {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                txt.trim().hash(&mut h);
                h.finish()
            });
    }

    pub(in crate::app) fn submit_agy_auth_code(
        &mut self,
        from_clipboard_if_empty: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut raw = self.agy_code_input.read(cx).value().trim().to_string();
        if raw.is_empty() && from_clipboard_if_empty {
            raw = cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default();
        }
        if raw.trim().is_empty() {
            let msg = "Copia el código de Google en el navegador y pulsa «Pegar y conectar» (o pégalo en el campo).".to_string();
            if self.active_modal == Some(ActiveModal::Onboarding) {
                self.onboarding_notice = Some(msg.clone());
            }
            self.account_notice = Some(msg);
            cx.notify();
            return;
        }
        match accounts::submit_agy_login_code(&raw) {
            Ok(msg) => {
                self.agy_code_input.update(cx, |i, cx| i.set_value("", window, cx));
                self.agy_login_status = accounts::agy_login_status();
                if self.active_modal == Some(ActiveModal::Onboarding) {
                    self.onboarding_notice = Some(msg.clone());
                }
                if self.account_tab == AgentKind::Antigravity {
                    self.account_notice = Some(msg);
                }
            }
            Err(err) => {
                if self.active_modal == Some(ActiveModal::Onboarding) {
                    self.onboarding_notice = Some(err.clone());
                }
                self.account_notice = Some(err);
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn cancel_agy_auth_login(&mut self, cx: &mut Context<Self>) {
        accounts::cancel_agy_login();
        self.agy_login_status = accounts::agy_login_status();
        self.agy_clipboard_baseline = None;
        self.agy_last_auto_code = None;
        if self.account_busy == Some(AgentKind::Antigravity) {
            self.account_busy = None;
        }
        if self.onboarding_connecting == Some(AgentKind::Antigravity) {
            self.onboarding_connecting = None;
        }
        let msg = "Inicio de sesión de Google cancelado.".to_string();
        if self.active_modal == Some(ActiveModal::Onboarding) {
            self.onboarding_notice = Some(msg.clone());
        }
        if self.account_tab == AgentKind::Antigravity {
            self.account_notice = Some(msg);
        }
        cx.notify();
    }

    pub(in crate::app) fn tick_agy_login(&mut self, cx: &mut Context<Self>) -> bool {
        use std::hash::{Hash, Hasher};
        let next = accounts::agy_login_status();
        let mut changed = next != self.agy_login_status;
        self.agy_login_status = next;

        if self.agy_login_status.phase == accounts::AgyLoginPhase::WaitingForCode
            && let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
        {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                trimmed.hash(&mut h);
                let hash = h.finish();
                if Some(hash) != self.agy_clipboard_baseline
                    && Some(hash) != self.agy_last_auto_code
                    && let Some(code) = accounts::detect_clipboard_agy_auth_code(trimmed)
                {
                    self.agy_last_auto_code = Some(hash);
                    if accounts::submit_agy_login_code(&code).is_ok() {
                        self.agy_login_status = accounts::agy_login_status();
                        let msg =
                            "Código de Google detectado automáticamente. Conectando…".to_string();
                        if self.active_modal == Some(ActiveModal::Onboarding) {
                            self.onboarding_notice = Some(msg.clone());
                        }
                        if self.account_tab == AgentKind::Antigravity {
                            self.account_notice = Some(msg);
                        }
                        changed = true;
                    }
                }
            }
        }

        match self.agy_login_status.phase {
            accounts::AgyLoginPhase::Succeeded
                if self.agy_login_handled_gen != self.agy_login_status.generation =>
            {
                self.agy_login_handled_gen = self.agy_login_status.generation;
                self.agy_clipboard_baseline = None;
                self.agy_last_auto_code = None;
                if self.account_busy == Some(AgentKind::Antigravity) {
                    self.account_busy = None;
                }
                if self.onboarding_connecting == Some(AgentKind::Antigravity) {
                    self.onboarding_connecting = None;
                }
                let msg = self
                    .agy_login_status
                    .message
                    .clone()
                    .unwrap_or_else(|| "¡Cuenta de Google / Antigravity conectada!".into());
                if self.active_modal == Some(ActiveModal::Onboarding) {
                    self.onboarding_notice = Some(msg.clone());
                }
                if self.account_tab == AgentKind::Antigravity {
                    self.account_notice = Some(msg);
                }
                let _ = bridges::regenerate_mcp_file(
                    &self.bridge_state,
                    &self.custom_bridges,
                    self.pc_control,
                );
                self.refresh_account_telemetry_inner(AgentKind::Antigravity, true, true, false, cx);
                self.sync_discovered_models_async(cx);
                changed = true;
            }
            accounts::AgyLoginPhase::Failed
                if self.agy_login_handled_gen != self.agy_login_status.generation =>
            {
                self.agy_login_handled_gen = self.agy_login_status.generation;
                self.agy_clipboard_baseline = None;
                self.agy_last_auto_code = None;
                if self.account_busy == Some(AgentKind::Antigravity) {
                    self.account_busy = None;
                }
                if let Some(err) = self.agy_login_status.error.clone() {
                    if self.active_modal == Some(ActiveModal::Onboarding) {
                        self.onboarding_notice = Some(err.clone());
                    }
                    if self.account_tab == AgentKind::Antigravity {
                        self.account_notice = Some(err);
                    }
                }
                changed = true;
            }
            _ => {}
        }
        changed
    }

    pub(in crate::app) fn logout_current_account(&mut self, cx: &mut Context<Self>) {
        let kind = self.account_tab;
        if !self.begin_account_action(kind) {
            return;
        }
        let profile = self.account_choice[kind_slot(kind)].clone();
        let proxy = self.vpn_proxy().map(str::to_string);
        self.account_notice = Some(crate::i18n::t("Signing out…", "Cerrando sesión…").into());
        cx.notify();
        let task = cx.background_spawn(async move {
            accounts::logout_account(kind, profile.as_deref(), proxy.as_deref())
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                if this.account_tab == kind {
                    this.account_notice = Some(match res {
                        Ok(msg) | Err(msg) => msg,
                    });
                }
                this.refresh_account_telemetry_inner(kind, true, true, true, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn disconnect_opencode_provider(&mut self, provider_slug: String, cx: &mut Context<Self>) {
        if self.account_busy == Some(AgentKind::OpenCode) {
            return;
        }
        let msg = match accounts::disconnect_opencode_provider(&provider_slug) {
            Ok(true) => format!("Proveedor `{provider_slug}` desconectado."),
            Ok(false) => format!("`{provider_slug}` viene de opencode.jsonc (bórralo ahí)."),
            Err(e) => e,
        };
        self.account_notice = Some(msg);
        self.refresh_account_telemetry_inner(AgentKind::OpenCode, true, false, false, cx);
        cx.notify();
    }

    pub(in crate::app) fn remove_current_account(&mut self, cx: &mut Context<Self>) {
        if self.account_busy.is_some() {
            return;
        }
        let kind = self.account_tab;
        let slot = kind_slot(kind);
        if let Some(name) = self.account_choice[slot].take() {
            self.account_telemetry[slot] = None;
            self.account_notice = Some(match accounts::delete_profile(kind, &name) {
                Ok(()) => format!("{name} eliminada (Default seleccionada)"),
                Err(e) => e,
            });
            self.account_list[slot] = accounts::list_profiles(kind);
            self.save_workspace_snapshot();
            self.refresh_account_telemetry_inner(kind, true, false, false, cx);
        }
        cx.notify();
    }

    // --- Skills ---
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestrator_runtime::accounts::{AccountTelemetry, AuthState, PlanQuotaWindow};

    fn sample_connected_telemetry() -> AccountTelemetry {
        AccountTelemetry {
            logged_in: true,
            account_label: "Claude (claude.ai)".into(),
            email: Some("dev@example.com".into()),
            plan_label: Some("Claude Pro".into()),
            providers: vec!["anthropic".into()],
            windows: vec![PlanQuotaWindow {
                label: "5h".into(),
                used_percent: 25.0,
                reset_label: Some("en 3h".into()),
                reset_at_epoch: Some(chrono::Utc::now().timestamp() + 3600),
                window_minutes: Some(300),
            }],
            models_usage: Vec::new(),
            note: None,
            auth_state: Some(AuthState::Connected),
        }
    }

    #[test]
    fn merge_account_telemetry_preserves_session_on_transient_probe_error() {
        let prev = sample_connected_telemetry();
        let next = AccountTelemetry {
            logged_in: false,
            account_label: "Claude CLI no responde".into(),
            email: None,
            plan_label: None,
            providers: Vec::new(),
            windows: Vec::new(),
            models_usage: Vec::new(),
            note: Some("Proxy VPN conectando".into()),
            auth_state: Some(AuthState::ProbeError {
                transient: true,
                proxy_error: true,
            }),
        };

        let merged = AgentCockpitApp::merge_account_telemetry(Some(prev), next);
        assert!(merged.logged_in, "transient probe error must never downgrade valid session");
        assert_eq!(merged.email.as_deref(), Some("dev@example.com"));
        assert_eq!(merged.plan_label.as_deref(), Some("Claude Pro"));
        assert_eq!(merged.account_label, "Claude (claude.ai)");
        assert_eq!(merged.windows.len(), 1);
        assert_eq!(merged.providers, vec!["anthropic"]);
        assert_eq!(
            merged.auth_state,
            Some(AuthState::ProbeError {
                transient: true,
                proxy_error: true,
            })
        );
        assert_eq!(merged.note.as_deref(), Some("Proxy VPN conectando"));
    }

    #[test]
    fn merge_account_telemetry_preserves_session_on_token_needs_refresh() {
        let prev = sample_connected_telemetry();
        let future_ts = chrono::Utc::now().timestamp() + 86_400 * 20;
        let next = AccountTelemetry {
            logged_in: false,
            account_label: String::new(),
            email: None,
            plan_label: None,
            providers: Vec::new(),
            windows: Vec::new(),
            models_usage: Vec::new(),
            note: Some("Token pendiente de renovación automática".into()),
            auth_state: Some(AuthState::TokenNeedsRefresh {
                refresh_valid_until: Some(future_ts),
            }),
        };

        let merged = AgentCockpitApp::merge_account_telemetry(Some(prev), next);
        assert!(merged.logged_in, "TokenNeedsRefresh must preserve logged_in=true");
        assert_eq!(merged.email.as_deref(), Some("dev@example.com"));
        assert_eq!(merged.plan_label.as_deref(), Some("Claude Pro"));
        assert_eq!(merged.account_label, "Claude (claude.ai)");
        assert_eq!(merged.windows.len(), 1);
        assert_eq!(
            merged.auth_state,
            Some(AuthState::TokenNeedsRefresh {
                refresh_valid_until: Some(future_ts),
            })
        );
        assert_eq!(
            merged.note.as_deref(),
            Some("Token pendiente de renovación automática")
        );
    }

    #[test]
    fn merge_account_telemetry_downgrades_on_real_signout_or_expired() {
        for terminal_state in [
            AuthState::SignedOut,
            AuthState::SessionExpired,
            AuthState::ProbeError {
                transient: false,
                proxy_error: false,
            },
        ] {
            let prev = sample_connected_telemetry();
            let next = AccountTelemetry {
                logged_in: false,
                account_label: "Sin sesión".into(),
                auth_state: Some(terminal_state.clone()),
                ..Default::default()
            };
            let merged = AgentCockpitApp::merge_account_telemetry(Some(prev), next);
            assert!(
                !merged.logged_in,
                "state {terminal_state:?} should downgrade logged_in to false"
            );
            assert_eq!(merged.auth_state, Some(terminal_state));
        }
    }
}
