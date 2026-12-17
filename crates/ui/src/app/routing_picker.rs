//! Modo simple, conexión inicial de motores, verificación de rutas y deslizador de ritmo.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn set_simple_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.simple_mode = enabled;
        if enabled {
            // Simple Mode shows everything from Developer Mode except terminal views/rundown.
            if self.right_panel_terminal_open {
                self.right_panel_terminal_open = false;
                if !self.right_panel_preview_open
                    && !self.right_panel_changes_open
                    && !self.right_panel_media_open
                    && !self.right_panel_roblox_open
                    && self.subagent_view.is_none()
                {
                    self.right_panel_open = false;
                }
            }
            if self.active_modal == Some(ActiveModal::Commands) {
                self.active_modal = None;
            }
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn set_enter_starts_new_line(
        &mut self,
        newline_on_enter: bool,
        cx: &mut Context<Self>,
    ) {
        self.enter_starts_new_line = newline_on_enter;
        self.prompt_input
            .update(cx, |s, cx| s.set_submit_on_enter(!newline_on_enter, cx));
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn check_new_clis(&mut self, cx: &mut Context<Self>) {
        if crate::showcase_mode() { return; }
        let scan = cx.background_spawn(async {
            let mut detected = [false; 4];
            for kind in [AgentKind::ClaudeCode, AgentKind::CodexCli, AgentKind::Antigravity, AgentKind::OpenCode] {
                detected[kind_slot(kind)] = orchestrator_runtime::updater::is_engine_cli_installed(kind);
            }
            let file = orchestrator_runtime::skills::app_data_dir().join("seen-clis.json");
            let seen = std::fs::read(&file).ok()
                .and_then(|data| serde_json::from_slice::<[bool; 4]>(&data).ok())
                .unwrap_or_default();
            (file, seen, detected)
        });
        cx.spawn(async move |weak, cx| {
            let (file, seen, detected) = scan.await;
            let _ = weak.update(cx, |this, cx| {
                this.detected_clis = Some(detected);
                let new = detected.iter().enumerate().any(|(i, installed)| {
                    *installed && !seen[i] && !this.account_telemetry[i].as_ref().is_some_and(|a| a.logged_in)
                });
                if new && matches!(this.active_modal, None | Some(ActiveModal::WhatsNew))
                    && this.onboarding_connecting.is_none() && this.account_busy.is_none() {
                    this.active_modal = Some(ActiveModal::Onboarding);
                }
                if !new || matches!(this.active_modal, Some(ActiveModal::Onboarding | ActiveModal::Accounts)) {
                    if let Ok(data) = serde_json::to_vec(&detected) {
                        let _ = std::fs::write(file, data);
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub(in crate::app) fn start_onboarding_engine_connect(&mut self, kind: AgentKind, free_zero_config: bool, cx: &mut Context<Self>) {
        if self.onboarding_connecting.is_some() {
            return;
        }
        if !free_zero_config && kind == AgentKind::Antigravity {
            self.snapshot_agy_clipboard_baseline(cx);
        }
        let currently_logged_in = self.account_telemetry[kind_slot(kind)]
            .as_ref()
            .is_some_and(|t| t.logged_in);
        let proxy = self.vpn_proxy().map(str::to_string);
        self.onboarding_connecting = Some(kind);
        self.onboarding_notice = Some(if free_zero_config {
            crate::i18n::t(
                "Preparing Free AI in the background (may take 15–40 s the first time)…",
                "Preparando IA Gratis en segundo plano (puede tardar 15–40 s la primera vez)…",
            )
            .into()
        } else {
            match kind {
                AgentKind::Antigravity => crate::i18n::t(
                    "Preparing Google Gemini and opening the browser…",
                    "Preparando Google Gemini y abriendo el navegador…",
                )
                .into(),
                AgentKind::ClaudeCode => crate::i18n::t(
                    "Preparing Claude and opening the browser…",
                    "Preparando Claude y abriendo el navegador…",
                )
                .into(),
                AgentKind::CodexCli => crate::i18n::t(
                    "Preparing ChatGPT / Codex and opening the browser…",
                    "Preparando ChatGPT / Codex y abriendo el navegador…",
                )
                .into(),
                AgentKind::OpenCode => crate::i18n::t(
                    "Preparing OpenCode…",
                    "Preparando OpenCode…",
                )
                .into(),
            }
        });
        cx.notify();
        let task = cx.background_spawn(async move {
            if free_zero_config {
                accounts::setup_free_opencode_zero_config()
            } else {
                accounts::open_login_with_switch(kind, None, proxy.as_deref(), currently_logged_in)
            }
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.onboarding_connecting = None;
                this.check_new_clis(cx);
                if res.is_ok() {
                    let _ = bridges::regenerate_mcp_file(
                        &this.bridge_state,
                        &this.custom_bridges,
                        this.pc_control,
                    );
                    if free_zero_config && this.simple_mode && this.coordinator_mode && this.active_thread.is_none() {
                        this.auto_mode = true;
                    }
                }
                this.onboarding_notice = Some(match res {
                    Ok(msg) | Err(msg) => msg,
                });
                if !free_zero_config && kind == AgentKind::Antigravity {
                    this.agy_login_status = accounts::agy_login_status();
                    if this.agy_login_status.phase.is_active() {
                        cx.notify();
                        return;
                    }
                    if this.agy_login_status.phase == accounts::AgyLoginPhase::Succeeded {
                        this.agy_login_handled_gen = this.agy_login_status.generation;
                    }
                }
                this.refresh_account_telemetry_inner(kind, true, true, false, cx);
                this.sync_discovered_models_async(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn available_models(&self) -> Vec<ActiveModel> {
        all_models_with_discovered(&self.custom_models, &self.discovered_models)
    }

    pub(in crate::app) fn current_engine_cooldowns(&self) -> [Option<i64>; 4] {
        let now = chrono::Utc::now().timestamp();
        let mut out = [None, None, None, None];
        for (slot, cd) in self.engine_fail_cooldowns.iter().enumerate() {
            if let Some(ts) = *cd
                && ts > now
            {
                out[slot] = Some(ts);
            }
        }
        for t in &self.threads {
            if let Some(ts) = t.auto_resume_at
                && ts > now
            {
                let slot = kind_slot(t.last_kind);
                out[slot] = Some(out[slot].map_or(ts, |prev: i64| prev.max(ts)));
            }
        }
        out
    }

    /// Returns true if a static catalog `github-copilot/*` model is confirmed live by discovery
    /// (or discovery hasn't returned OpenCode models yet). Prevents phantom `Model unavailable` picks.
    pub(in crate::app) fn is_live_verified_opencode_route(&self, m: &ActiveModel) -> bool {
        if m.kind != AgentKind::OpenCode {
            return true;
        }
        if m.id.starts_with("github-copilot/") {
            let has_oc_discovery = self
                .discovered_models
                .iter()
                .any(|d| d.kind == AgentKind::OpenCode);
            if has_oc_discovery
                && !m.is_discovered
                && !self
                    .discovered_models
                    .iter()
                    .any(|d| d.kind == AgentKind::OpenCode && d.id.eq_ignore_ascii_case(&m.id))
            {
                return false;
            }
        }
        true
    }

    /// True when the user actually has this model connected/usable on this machine.
    /// Used by Simple Mode's picker (so users only see accounts/models they own) and Auto routing.
    pub(in crate::app) fn is_model_connected_for_picker(&self, m: &ActiveModel, simple_only: bool) -> bool {
        if m.id.starts_with("opencode-go/") {
            return false;
        }
        if m.id.eq_ignore_ascii_case("groq/qwen/qwen3.8-27b") {
            return false;
        }
        if !self.is_live_verified_opencode_route(m) {
            return false;
        }
        let key = router::model_key(m.kind, &m.id);
        if self.benchmarks.entries.get(&key).is_some_and(|rec| {
            rec.pass_runs == 0
                && rec
                    .last_error
                    .as_deref()
                    .is_some_and(|e| e.to_ascii_lowercase().contains("model unavailable"))
        }) {
            return false;
        }

        let any_telemetry = self.account_telemetry.iter().any(Option::is_some);
        let tel = self.account_telemetry[kind_slot(m.kind)].as_ref();

        match m.kind {
            AgentKind::ClaudeCode | AgentKind::CodexCli | AgentKind::Antigravity => {
                if let Some(t) = tel {
                    if !t.logged_in {
                        return false;
                    }
                    let note_low = t.note.as_deref().unwrap_or("").to_ascii_lowercase();
                    if note_low.contains("no encontrado")
                        || note_low.contains("expired")
                        || note_low.contains("expirad")
                        || note_low.contains("unauthenticated")
                    {
                        return false;
                    }
                    true
                } else {
                    !any_telemetry
                        || self.discovered_models.iter().any(|d| d.kind == m.kind)
                }
            }
            AgentKind::OpenCode => {
                if let Some(t) = tel {
                    let note_low = t.note.as_deref().unwrap_or("").to_ascii_lowercase();
                    if note_low.contains("no encontrado") || note_low.contains("econnrefused") {
                        return false;
                    }
                }
                if m.id.starts_with("opencode/") {
                    return m.is_free_hint;
                }
                let Some((prov, _)) = m.id.split_once('/') else {
                    return false;
                };
                if simple_only && prov.eq_ignore_ascii_case("groq") {
                    return false;
                }
                if let Some(t) = tel {
                    t.providers
                        .iter()
                        .any(|p| p.eq_ignore_ascii_case(prov))
                } else {
                    false
                }
            }
        }
    }

    pub(in crate::app) fn simple_pace_index(&self) -> usize {
        if self.current_effort() == Some("low")
            || (self.active_thread.is_none() && self.current_effort().is_none() && self.simple_fast_mode)
        {
            0
        } else if matches!(
            self.current_effort(),
            Some("high" | "xhigh" | "max" | "ultra")
        ) {
            2
        } else {
            1
        }
    }

    pub(in crate::app) fn set_simple_pace(&mut self, pace: usize) {
        let auto = self.automatic_model();
        match pace {
            0 => {
                if self.active_thread.is_none() { self.simple_fast_mode = true; }
                self.set_model_selection(None, auto, Some("low"));
            }
            2 => {
                if self.active_thread.is_none() { self.simple_fast_mode = false; }
                let effort = if auto { Some("high") } else {
                    Self::map_simple_pace_effort(&self.current_model(), pace)
                };
                self.set_model_selection(None, auto, effort);
            }
            _ => {
                if self.active_thread.is_none() { self.simple_fast_mode = false; }
                self.set_model_selection(None, auto, None);
            }
        }
    }

    pub(in crate::app) fn map_simple_pace_effort(model: &ActiveModel, pace: usize) -> Option<&'static str> {
        if model.efforts.is_empty() {
            return None;
        }
        let has = |k: &str| model.efforts.iter().any(|e| e == k);
        match pace {
            0 => has("low").then_some("low"),
            2 => {
                if has("high") {
                    Some("high")
                } else if has("xhigh") {
                    Some("xhigh")
                } else if has("max") {
                    Some("max")
                } else {
                    None
                }
            }
            _ => has("medium").then_some("medium"),
        }
    }

}
