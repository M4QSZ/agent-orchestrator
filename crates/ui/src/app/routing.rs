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
        let fast_rules: &[(AgentKind, &[&str])] = &[
            (AgentKind::OpenCode, &["opencode/deepseek", "opencode/big-pickle", "opencode/"]),
            (AgentKind::Antigravity, &["flash", "hydrogen", "neon", "carbon"]),
            (AgentKind::ClaudeCode, &["haiku", "sonnet"]),
            (AgentKind::CodexCli, &["luna", "mini", "nano", "sol"]),
        ];
        for &(k, needles) in fast_rules {
            let slot = kind_slot(k);
            if budgets[slot].exhausted_or_cooldown {
                continue;
            }
            if !accounts::preflight_engine_health(k, self.account_telemetry[slot].as_ref()).healthy {
                continue;
            }
            let pick = needles
                .iter()
                .find_map(|needle| {
                    avail.iter().find(|m| {
                        m.kind == k
                            && !m.id.is_empty()
                            && m.id.to_ascii_lowercase().contains(needle)
                            && self.is_model_connected_for_picker(m, true)
                    })
                })
                .or_else(|| {
                    avail.iter().find(|m| {
                        m.kind == k
                            && !m.id.is_empty()
                            && self.is_model_connected_for_picker(m, true)
                    })
                });
            if let Some(found) = pick.cloned() {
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
        let profiles = self.account_choice.clone();
        let proxy = self.vpn_proxy().map(str::to_string);
        cx.spawn(async move |weak_self, cx| {
            let cache = cx
                .background_executor()
                .spawn(async move {
                    models::refresh_discovered_models_with_options(&profiles, proxy.as_deref())
                })
                .await;
            let _ = weak_self.update(cx, |this, cx| {
                let prev_selected = this
                    .available_models()
                    .get(this.selected_model_ix)
                    .map(|m| (m.kind, m.id.clone()));
                let before = this.discovered_models.len();
                this.discovered_models = cache.models;
                this.models_syncing = false;
                if let Some((prev_kind, prev_id)) = prev_selected {
                    let next_list = this.available_models();
                    if let Some(ix) = next_list
                        .iter()
                        .position(|m| m.kind == prev_kind && m.id.eq_ignore_ascii_case(&prev_id))
                        .or_else(|| next_list.iter().position(|m| m.kind == prev_kind && !m.id.is_empty()))
                        .or_else(|| next_list.iter().position(|m| m.kind == prev_kind))
                    {
                        this.selected_model_ix = ix;
                    }
                }
                let after = this.discovered_models.len();
                if this.active_modal == Some(ActiveModal::Models) {
                    this.model_notice = Some(format!(
                        "Modelos live sincronizados: {after} disponibles en tus CLIs (AGY/Codex/Claude/OpenCode).",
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
        let mut targets: Vec<(AgentKind, String, String)> = Vec::new();
        let push_target = |targets: &mut Vec<(AgentKind, String, String)>, m: &ActiveModel| {
            let (res_id, _) = resolve_active_model(m, Some("medium"));
            let Some(rid) = res_id else {
                return;
            };
            if !targets
                .iter()
                .any(|(k, existing, _)| *k == m.kind && existing.eq_ignore_ascii_case(&rid))
            {
                targets.push((m.kind, rid, m.label.clone()));
            }
        };
        let pick_matching = |kind: AgentKind, needles: &[&str]| -> Option<&ActiveModel> {
            needles.iter().find_map(|needle| {
                avail.iter().find(|m| {
                    m.kind == kind
                        && !m.id.is_empty()
                        && !m.id.starts_with("opencode-go/")
                        && m.id.to_ascii_lowercase().contains(needle)
                        && self.is_live_verified_opencode_route(m)
                })
            })
        };
        for (kind, needles) in [
            (AgentKind::OpenCode, &["opencode/deepseek", "opencode/big-pickle", "opencode/"][..]),
            (AgentKind::ClaudeCode, &["haiku", "sonnet", "opus"][..]),
            (AgentKind::CodexCli, &["luna", "sol"][..]),
            (AgentKind::CodexCli, &["gpt-6.2-sol", "sol", "astra"][..]),
            (AgentKind::Antigravity, &["hydrogen", "flash", "neon"][..]),
            (AgentKind::Antigravity, &["neon", "carbon"][..]),
            (AgentKind::Antigravity, &["carbon"][..]),
        ] {
            if let Some(m) = pick_matching(kind, needles) {
                push_target(&mut targets, m);
            }
        }
        if targets.is_empty() {
            for kind in [
                AgentKind::OpenCode,
                AgentKind::ClaudeCode,
                AgentKind::CodexCli,
                AgentKind::Antigravity,
            ] {
                if let Some(m) = avail.iter().find(|m| {
                    m.kind == kind && !m.id.is_empty() && !m.id.starts_with("opencode-go/")
                }) {
                    push_target(&mut targets, m);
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
                if models::has_authoritative_discovery(selection.kind, &self.discovered_models)
                    && let Some(replacement) = list
                        .iter()
                        .find(|m| m.kind == selection.kind && !m.id.is_empty())
                        .or_else(|| list.iter().find(|m| m.kind == selection.kind))
                {
                    return replacement.clone();
                }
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
        self.access = profile;
        if let Some(thread) = self.active_thread_mut() {
            thread.permission_profile = profile;
        }
        // Selecting Read or Edit should actually enforce approvals instead of being silently
        // bypassed by a prior global `allow_all_forever` flag.
        if profile != PermissionProfile::FullAutoBypass {
            let (allow_all, _) = orchestrator_runtime::approvals::permanent_approvals_summary();
            if allow_all {
                let _ = orchestrator_runtime::approvals::set_allow_all_forever(false);
            }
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
