//! Enrutamiento automático de modelos, benchmarks asíncronos y selección activa.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn routing_candidates(&self) -> Vec<CandidateModelInfo> {
        self.available_models()
            .into_iter()
            .filter(|m| self.is_live_verified_opencode_route(m))
            .map(|m| CandidateModelInfo {
                kind: m.kind,
                id: m.id,
                label: m.label,
                efforts: m.efforts,
                is_free_hint: m.is_free_hint,
                context_window: m.context_window,
            })
            .collect()
    }

    pub(in crate::app) fn live_routing_preview(&self, draft: &str, has_images: bool) -> Option<RoutingDecision> {
        let candidates = self.routing_candidates();
        let cooldowns = self.current_engine_cooldowns();
        let budgets = router::compute_engine_budgets(&self.account_telemetry, cooldowns);
        let sticky = self
            .active_thread
            .and_then(|id| self.threads.iter().find(|t| t.id == id))
            .and_then(|th| {
            let idx = kind_slot(th.last_kind);
            let has_session = th.cli_sessions.get(idx).and_then(|s| s.as_ref()).is_some();
            let hot_cache = th
                .turns
                .iter()
                .rev()
                .take(2)
                .map(|t| t.usage.cache)
                .max()
                .unwrap_or(0)
                .max(th.usage.cache);
            (has_session && hot_cache >= 8_000).then_some(router::StickyCacheHint {
                kind: th.last_kind,
                cached_tokens: hot_cache,
            })
        });
        if self.simple_mode && self.simple_pace_index() == 2 {
            return router::recommend_model_deep(
                has_images,
                &candidates,
                &budgets,
                &self.benchmarks,
                self.auto_include_go,
                sticky,
            );
        }
        router::recommend_model_with_stickiness(
            draft,
            has_images,
            &candidates,
            &budgets,
            &self.benchmarks,
            self.auto_include_go,
            sticky,
        )
    }

    pub(in crate::app) fn pick_fast_healthy_model(&self) -> Option<(ActiveModel, Option<&'static str>)> {
        let avail = self.available_models();
        let cooldowns = self.current_engine_cooldowns();
        let budgets = router::compute_engine_budgets(&self.account_telemetry, cooldowns);
        let fast_preferred = [
            (AgentKind::Antigravity, "gemini-3.8-flash-medium"),
            (AgentKind::OpenCode, "opencode/deepseek-v4.1-flash-free"),
            (AgentKind::ClaudeCode, "claude-haiku-5-5"),
            (AgentKind::CodexCli, "gpt-6-luna"),
        ];
        for (k, id) in fast_preferred {
            let slot = kind_slot(k);
            if budgets[slot].exhausted_or_cooldown {
                continue;
            }
            if !accounts::preflight_engine_health(k, self.account_telemetry[slot].as_ref()).healthy {
                continue;
            }
            if let Some(found) = avail.iter().find(|m| m.kind == k && m.id == id).cloned()
                && self.is_model_connected_for_picker(&found, true)
            {
                let fast_eff = found
                    .efforts
                    .iter()
                    .any(|e| e == "low")
                    .then_some("low");
                return Some((found, fast_eff));
            }
        }
        None
    }

    pub(in crate::app) fn resolve_model_for_send(
        &self,
        prompt: &str,
        has_images: bool,
    ) -> (ActiveModel, Option<&'static str>, Option<RoutingDecision>) {
        let effort = self.current_effort();
        let pace = self.simple_pace_index();
        if self.automatic_model() {
            if self.simple_mode && pace == 0
                && let Some((found, fast_eff)) = self.pick_fast_healthy_model()
            {
                return (found, fast_eff, None);
            }
            if let Some(dec) = self.live_routing_preview(prompt, has_images) {
                let avail = self.available_models();
                if let Some(found) = avail
                    .into_iter()
                    .find(|m| m.kind == dec.kind && m.id == dec.model_id)
                {
                    let eff = if self.simple_mode {
                        Self::map_simple_pace_effort(&found, pace).or(Some(dec.effort))
                    } else {
                        effort.or(Some(dec.effort))
                    };
                    return (found, eff, Some(dec));
                }
            }
        }
        let chosen = self.current_model();
        let eff = if self.simple_mode {
            Self::map_simple_pace_effort(&chosen, pace)
        } else {
            effort
        };
        (chosen, eff, None)
    }

    pub(in crate::app) fn sync_discovered_models_async(&mut self, cx: &mut Context<Self>) {
        if self.models_syncing {
            return;
        }
        self.models_syncing = true;
        cx.spawn(async move |weak_self, cx| {
            let cache = cx
                .background_executor()
                .spawn(async move { models::refresh_discovered_models() })
                .await;
            let _ = weak_self.update(cx, |this, cx| {
                let before = this.discovered_models.len();
                this.discovered_models = cache.models;
                this.models_syncing = false;
                let after = this.discovered_models.len();
                if this.active_modal == Some(ActiveModal::Models) {
                    this.model_notice = Some(format!(
                        "Modelos live sincronizados: {after} detectados desde tus CLIs (Carbon/Codex/OpenCode/Claude).",
                    ));
                } else if after != before {
                    tracing::info!(before, after, "Auto-discovered live CLI models updated");
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn run_benchmark_async(&mut self, cx: &mut Context<Self>) {
        if self.bench_running {
            return;
        }
        self.bench_running = true;
        self.bench_notice = Some("Ejecutando comparativa real en tus motores conectados…".into());
        cx.notify();

        let cwd = self.working_dir.clone();
        let proxy = self.vpn_proxy().map(str::to_string);
        let avail = self.available_models();
        let mut targets: Vec<(AgentKind, String, String)> = vec![
            (AgentKind::OpenCode, "openrouter/nvidia/nemotron-3-ultra-550b-a55b:free".into(), "Nemotron 3 Ultra 550B Free".into()),
            (AgentKind::ClaudeCode, "claude-haiku-5-5".into(), "Haiku 5.5".into()),
            (AgentKind::CodexCli, "gpt-6-luna".into(), "GPT-6 Luna".into()),
            (AgentKind::CodexCli, "gpt-6.1-sol".into(), "GPT-6.1 Sol".into()),
            (AgentKind::Antigravity, "gemini-3.8-flash-medium".into(), "Gemini 3.8 Flash".into()),
            (AgentKind::Antigravity, "gemini-4-hydrogen-medium".into(), "Gemini 4 Hydrogen".into()),
            (AgentKind::Antigravity, "gemini-4-argon-medium".into(), "Gemini 4 Argon".into()),
        ];
        // Also benchmark newly discovered Carbon or Copilot models automatically if available!
        for m in avail {
            if m.kind == AgentKind::Antigravity && m.id.contains("carbon") {
                let (res_id, _) = resolve_active_model(&m, Some("medium"));
                if let Some(rid) = res_id {
                    targets.push((m.kind, rid, m.label));
                }
            }
        }

        cx.spawn(async move |weak_self, cx| {
            let outcomes = cx
                .background_executor()
                .spawn(async move { router::run_live_benchmark_suite(targets, cwd, 30, proxy) })
                .await;
            let _ = weak_self.update(cx, |this, cx| {
                this.benchmarks = router::load_benchmarks();
                this.bench_running = false;
                let ok_count = outcomes.iter().filter(|o| o.passed).count();
                let total = outcomes.len();
                this.bench_notice = Some(format!(
                    "Comparativa real completada: {ok_count}/{total} aprobados · Guardado en benchmarks.json"
                ));
                this.bench_outcomes = outcomes;
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn current_model(&self) -> ActiveModel {
        let list = self.available_models();
        if let Some(thread) = self.active_thread_ref() {
            if let Some(ix) = thread.model_index(&list) {
                return list[ix].clone();
            }
            if let Some(selection) = &thread.model_selection {
                return unavailable_model(selection.kind, &selection.id, &selection.label);
            }
        }
        list.get(self.selected_model_ix)
            .or_else(|| list.last())
            .cloned()
            .unwrap_or_else(|| unavailable_model(AgentKind::OpenCode, "", ""))
    }

    pub(in crate::app) fn automatic_model(&self) -> bool {
        match self.active_thread_ref() {
            Some(thread) => thread.model_selection.as_ref().is_some_and(|model| model.automatic),
            None => self.auto_mode,
        }
    }

    pub(in crate::app) fn coordinating(&self) -> bool {
        true
    }

    pub(in crate::app) fn current_effort(&self) -> Option<&'static str> {
        match self.active_thread_ref() {
            Some(thread) => thread.model_selection.as_ref().and_then(|model| saved_effort(model.effort.as_deref())),
            None => self.effort_choice,
        }
    }

    pub(in crate::app) fn current_access(&self) -> PermissionProfile {
        match self.active_thread_ref() {
            Some(thread) => thread.permission_profile,
            None => self.access,
        }
    }

    pub(in crate::app) fn thread_access(&self, tid: ThreadId) -> PermissionProfile {
        self.threads
            .iter()
            .find(|t| t.id == tid)
            .map(|t| t.permission_profile)
            .unwrap_or(self.access)
    }

    pub(in crate::app) fn set_access(&mut self, profile: PermissionProfile) {
        if let Some(thread) = self.active_thread_mut() {
            thread.permission_profile = profile;
        } else {
            self.access = profile;
        }
        self.save_workspace_snapshot();
    }

    pub(in crate::app) fn set_model_selection(&mut self, index: Option<usize>, automatic: bool, effort: Option<&'static str>) {
        self.set_composer_mode(index, automatic, true, effort);
    }

    pub(in crate::app) fn set_composer_mode(&mut self, index: Option<usize>, automatic: bool, _coordinator: bool, effort: Option<&'static str>) {
        let model = index.and_then(|ix| self.available_models().into_iter().nth(ix))
            .unwrap_or_else(|| self.current_model());
        if let Some(thread) = self.active_thread_mut() {
            thread.model_selection = Some(SavedModelSelection {
                kind: model.kind,
                id: model.id,
                label: model.label,
                automatic,
                coordinator: true,
                effort: effort.map(str::to_owned),
            });
        } else {
            if let Some(ix) = index {
                self.selected_model_ix = ix;
            }
            self.auto_mode = automatic;
            self.coordinator_mode = true;
            self.effort_choice = effort;
        }
        self.save_workspace_snapshot();
    }

    pub(in crate::app) fn active_thread_ref(&self) -> Option<&ChatThread> {
        let id = self.active_thread?;
        self.threads.iter().find(|t| t.id == id)
    }

    pub(in crate::app) fn active_thread_mut(&mut self) -> Option<&mut ChatThread> {
        let id = self.active_thread?;
        self.threads.iter_mut().find(|t| t.id == id)
    }

}
