//! Enrutamiento automático de modelos, benchmarks asíncronos y selección activa.
// cockpit-size: Auto-routing preview cache, benchmark execution, and engine fallback selection share one router state machine.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn routing_candidates(&self) -> Vec<CandidateModelInfo> {
        self.available_models_cached()
            .iter()
            .filter(|m| self.is_live_verified_opencode_route(m))
            .map(|m| CandidateModelInfo {
                kind: m.kind,
                id: m.id.clone(),
                label: m.label.clone(),
                efforts: m.efforts.clone(),
                is_free_hint: m.is_free_hint,
                context_window: m.context_window,
            })
            .collect()
    }

    pub(in crate::app) fn live_routing_preview(&self, draft: &str, has_images: bool) -> Option<RoutingDecision> {
        let cooldowns = self.current_engine_cooldowns();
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
        let simple_deep = self.simple_mode && self.simple_pace_index() == 2;
        let cache_key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            draft.hash(&mut h);
            has_images.hash(&mut h);
            simple_deep.hash(&mut h);
            self.auto_include_go.hash(&mut h);
            self.custom_models.len().hash(&mut h);
            self.discovered_models.len().hash(&mut h);
            self.benchmarks.updated_at_utc.hash(&mut h);
            self.benchmarks.entries.len().hash(&mut h);
            cooldowns.hash(&mut h);
            sticky.map(|s| (s.kind as u8, s.cached_tokens)).hash(&mut h);
            for slot in &self.account_telemetry {
                if let Some(t) = slot {
                    t.logged_in.hash(&mut h);
                    t.windows.len().hash(&mut h);
                    for w in &t.windows {
                        w.used_percent.to_bits().hash(&mut h);
                    }
                } else {
                    0u8.hash(&mut h);
                }
            }
            h.finish()
        };
        thread_local! {
            static ROUTING_PREVIEW_CACHE: std::cell::RefCell<
                Option<(u64, std::time::Instant, Option<RoutingDecision>)>,
            > = const { std::cell::RefCell::new(None) };
        }
        let now = std::time::Instant::now();
        if let Some(hit) = ROUTING_PREVIEW_CACHE.with(|cell| {
            cell.borrow().as_ref().and_then(|(k, at, dec)| {
                (*k == cache_key && now.saturating_duration_since(*at) < Duration::from_secs(2))
                    .then(|| dec.clone())
            })
        }) {
            return hit;
        }
        let candidates = self.routing_candidates();
        let budgets = router::compute_engine_budgets(&self.account_telemetry, cooldowns);
        let decision = if simple_deep {
            router::recommend_model_deep(
                has_images,
                &candidates,
                &budgets,
                &self.benchmarks,
                self.auto_include_go,
                sticky,
            )
        } else {
            router::recommend_model_with_stickiness(
                draft,
                has_images,
                &candidates,
                &budgets,
                &self.benchmarks,
                self.auto_include_go,
                sticky,
            )
        };
        ROUTING_PREVIEW_CACHE.with(|cell| {
            *cell.borrow_mut() = Some((cache_key, now, decision.clone()));
        });
        decision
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
        if self.automatic_model() {
            if let Some(dec) = self.live_routing_preview(prompt, has_images) {
                let avail = self.available_models();
                if let Some(found) = avail
                    .into_iter()
                    .find(|m| m.kind == dec.kind && m.id == dec.model_id)
                {
                    let eff = effort.or(Some(dec.effort));
                    return (found, eff, Some(dec));
                }
            }
        }
        let chosen = self.current_model();
        (chosen, effort, None)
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
                let pinned = this.new_chat_selection();
                let before = this.discovered_models.len();
                this.discovered_models = cache.models;
                this.models_syncing = false;
                this.new_chat_model = Some(pinned);
                let after = this.discovered_models.len();
                if this.active_modal == Some(ActiveModal::Models) {
                    this.model_notice = Some(crate::i18n::format_text!(
                        "Synced available models. Your CLIs now offer {after} models (AGY/Codex/Claude/OpenCode).",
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
        self.bench_notice = Some(crate::i18n::t("Running a comparison on your connected engines…", "Ejecutando comparativa real en tus motores conectados…").into());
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
                this.bench_notice = Some(crate::i18n::format_text!(
                    "Comparison complete · {ok_count}/{total} passed · Saved to benchmarks.json",
                    "Comparativa real completada: {ok_count}/{total} aprobados · Guardado en benchmarks.json"
                ));
                this.bench_outcomes = outcomes;
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn new_chat_selection(&self) -> SavedModelSelection {
        let model = self.new_chat_model.as_ref().map(|m| (m.kind, m.id.clone(), m.label.clone()))
            .or_else(|| self.available_models().get(self.selected_model_ix)
                .map(|m| (m.kind, m.id.clone(), m.label.clone())))
            .unwrap_or((AgentKind::OpenCode, String::new(), String::new()));
        let preserved_speed = self
            .new_chat_model
            .as_ref()
            .and_then(|m| saved_speed_tier(model.0, m.speed_tier.as_deref()))
            .map(str::to_owned);
        SavedModelSelection {
            kind: model.0, id: model.1, label: model.2,
            automatic: self.auto_mode && self.coordinator_mode, coordinator: self.coordinator_mode,
            effort: self.effort_choice.map(str::to_owned),
            speed_tier: preserved_speed,
        }
    }

    pub(in crate::app) fn thread_model(&self, id: ThreadId) -> ActiveModel {
        let list = self.available_models_cached();
        if let Some(thread) = self.threads.iter().find(|th| th.id == id) {
            if let Some(pin) = &thread.model_selection {
                return pinned_model(&list, pin);
            }
            if let Some(index) = thread.model_index(&list) {
                return list[index].clone();
            }
        }
        pinned_model(&list, &self.new_chat_selection())
    }

    pub(in crate::app) fn current_model(&self) -> ActiveModel {
        if let Some(tid) = self.active_thread {
            return self.thread_model(tid);
        }
        let list = self.available_models_cached();
        pinned_model(&list, &self.new_chat_selection())
    }

    pub(in crate::app) fn automatic_model(&self) -> bool {
        match self.active_thread_ref() {
            Some(thread) => thread.model_selection.as_ref().is_some_and(auto_enabled),
            None => self.coordinator_mode && self.auto_mode,
        }
    }

    pub(in crate::app) fn coordinating(&self) -> bool {
        match self.active_thread_ref() {
            Some(thread) => thread.model_selection.as_ref().is_some_and(|pin| pin.coordinator),
            None => self.coordinator_mode,
        }
    }

    pub(in crate::app) fn current_effort(&self) -> Option<&'static str> {
        match self.active_thread_ref() {
            Some(thread) => thread_effort(thread),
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
        self.default_access = profile;
        self.access = profile;
        if let Some(thread) = self.active_thread_mut() {
            thread.permission_profile = profile;
        }
        // Read is enforced before approval lookup. Switching tabs must never revoke saved decisions.
        self.save_workspace_snapshot();
    }

    pub(in crate::app) fn set_model_selection(&mut self, index: Option<usize>, automatic: bool, effort: Option<&'static str>) {
        self.set_composer_mode(index, automatic, self.coordinating(), effort);
    }

    pub(in crate::app) fn is_model_pinned(&self, model: &ActiveModel) -> bool {
        let key = orchestrator_runtime::pinned_ais::format_key(model.kind, &model.id);
        self.pinned_ai_keys
            .iter()
            .any(|k| k.eq_ignore_ascii_case(&key))
    }

    pub(in crate::app) fn toggle_pinned_model(
        &mut self,
        model: &ActiveModel,
        cx: &mut Context<Self>,
    ) -> Result<bool, String> {
        let key = orchestrator_runtime::pinned_ais::format_key(model.kind, &model.id);
        match orchestrator_runtime::pinned_ais::toggle(&key) {
            Ok((pins, now_pinned)) => {
                self.pinned_ai_keys = pins;
                self.model_notice = None;
                cx.notify();
                Ok(now_pinned)
            }
            Err(err) if err == "4/4" => {
                let msg = crate::i18n::t(
                    "Up to 4 favorite AIs can be pinned — unpin one first.",
                    "Puedes fijar hasta 4 IAs favoritas — quita una primero.",
                )
                .to_string();
                self.model_notice = Some(msg.clone());
                self.prompt_opt_notice = Some(msg);
                cx.notify();
                Err("4/4".into())
            }
            Err(err) => {
                self.model_notice = Some(err.clone());
                self.prompt_opt_notice = Some(err.clone());
                cx.notify();
                Err(err)
            }
        }
    }

    pub(in crate::app) fn pinned_models_resolved(&self) -> Vec<(usize, ActiveModel)> {
        let models = self.available_models();
        self.pinned_ai_keys
            .iter()
            .filter_map(|raw| {
                let (kind, id) = orchestrator_runtime::pinned_ais::parse_key(raw)?;
                let (ix, model) = models
                    .iter()
                    .enumerate()
                    .find(|(_, m)| m.kind == kind && m.id.eq_ignore_ascii_case(&id))?;
                Some((ix, model.clone()))
            })
            .collect()
    }

    pub(in crate::app) fn select_pinned_model(&mut self, ix: usize, cx: &mut Context<Self>) {
        let eff = self.available_models().get(ix).and_then(|model| {
            self.current_effort()
                .filter(|e| model.efforts.iter().any(|s| s.as_str() == *e))
                .or_else(|| {
                    self.simple_mode
                        .then(|| Self::map_simple_pace_effort(model, self.simple_pace_index()))
                        .flatten()
                })
        });
        self.model_picker_browse = false;
        self.set_model_selection(Some(ix), false, eff);
        cx.notify();
    }

    pub(in crate::app) fn set_composer_mode(&mut self, index: Option<usize>, automatic: bool, coordinator: bool, effort: Option<&'static str>) {
        let automatic = automatic && coordinator;
        let model = index.and_then(|ix| self.available_models().into_iter().nth(ix))
            .unwrap_or_else(|| self.current_model());
        let preserved_speed = saved_speed_tier(model.kind, self.current_speed_tier()).map(str::to_owned);
        let selection = SavedModelSelection {
            kind: model.kind, id: model.id, label: model.label,
            automatic, coordinator, effort: effort.map(str::to_owned),
            speed_tier: preserved_speed,
        };
        if let Some(thread) = self.active_thread_mut() {
            apply_thread_selection(thread, selection);
        } else {
            if let Some(ix) = index {
                self.selected_model_ix = ix;
            }
            self.new_chat_model = Some(selection);
            self.auto_mode = automatic;
            self.coordinator_mode = coordinator;
            self.effort_choice = effort;
        }
        self.save_workspace_snapshot();
    }

    pub(in crate::app) fn thread_speed_tier(&self, thread: &ChatThread) -> Option<&'static str> {
        let pin = thread.model_selection.as_ref()?;
        saved_speed_tier(pin.kind, pin.speed_tier.as_deref())
    }

    pub(in crate::app) fn current_speed_tier(&self) -> Option<&'static str> {
        let kind = self.current_model().kind;
        let raw = self
            .active_thread_ref()
            .and_then(|th| th.model_selection.as_ref())
            .or(self.new_chat_model.as_ref())
            .and_then(|pin| pin.speed_tier.as_deref());
        saved_speed_tier(kind, raw)
    }

    pub(in crate::app) fn set_speed_tier(&mut self, tier: Option<&'static str>) {
        let model = self.current_model();
        let clamped = saved_speed_tier(model.kind, tier).map(str::to_owned);
        let automatic = self.auto_mode && self.coordinator_mode;
        let coordinator = self.coordinator_mode;
        let effort = self.effort_choice.map(str::to_owned);
        if let Some(thread) = self.active_thread_mut() {
            if let Some(pin) = thread.model_selection.as_mut() {
                pin.speed_tier = clamped;
            } else {
                thread.model_selection = Some(SavedModelSelection {
                    kind: model.kind,
                    id: model.id,
                    label: model.label,
                    automatic,
                    coordinator,
                    effort,
                    speed_tier: clamped,
                });
            }
        } else {
            let mut sel = self.new_chat_selection();
            sel.speed_tier = clamped;
            self.new_chat_model = Some(sel);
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

// The picker and dispatch must use the same saved choice, including Auto.
// Pinned instructions are prompt text and cannot change the selection.
pub(in crate::app) fn supported_speed_tiers(
    kind: AgentKind,
) -> &'static [(&'static str, &'static str, &'static str)] {
    match kind {
        AgentKind::CodexCli => &[
            ("fast", "Fast", "Rápido"),
            ("ultrafast", "Ultra fast", "Ultra rápido"),
        ],
        AgentKind::ClaudeCode => &[("fast", "Fast", "Rápido")],
        AgentKind::Antigravity | AgentKind::OpenCode => &[],
    }
}

pub(in crate::app) fn saved_speed_tier(
    kind: AgentKind,
    raw: Option<&str>,
) -> Option<&'static str> {
    let wanted = raw?.trim();
    supported_speed_tiers(kind)
        .iter()
        .find(|(k, _, _)| k.eq_ignore_ascii_case(wanted))
        .map(|(k, _, _)| *k)
}

pub(in crate::app) fn thread_effort(thread: &ChatThread) -> Option<&'static str> {
    let pin = thread.model_selection.as_ref()?;
    saved_effort(pin.effort.as_deref())
}

pub(in crate::app) fn apply_thread_selection(thread: &mut ChatThread, mut selection: SavedModelSelection) {
    selection.automatic &= selection.coordinator;
    if thread.model_selection.as_ref().is_some_and(|pin| pin.coordinator) != selection.coordinator {
        thread.cli_sessions = Default::default();
        thread.cli_synced_turns = [0; 4];
        thread.compact_pending = !thread.turns.is_empty();
    }
    thread.model_selection = Some(selection);
}

pub(in crate::app) fn single_model(model: &ActiveModel) -> bool {
    let id = model.id.trim().to_ascii_lowercase();
    !matches!(id.as_str(), "" | "auto" | "openrouter/auto" | "openrouter/openrouter/auto")
        && !(model.kind == AgentKind::Antigravity && id.contains("orchestrator"))
}

/// Saved workspaces may contain Auto=true together with Coordinator=false.
pub(in crate::app) fn auto_enabled(pin: &SavedModelSelection) -> bool {
    pin.coordinator && pin.automatic
}

/// A failed discovery must never redirect a manual selection to another model.
/// Send the original identifier to the provider so its error remains actionable.
fn pinned_model(catalog: &[ActiveModel], choice: &SavedModelSelection) -> ActiveModel {
    catalog.iter().find(|m| m.kind == choice.kind && m.id == choice.id)
        .cloned().unwrap_or_else(|| unavailable_model(choice.kind, &choice.id, &choice.label))
}

#[cfg(test)]
#[test]
fn coordinator_is_independent_of_auto_and_preserves_pinned_effort() {
    let mut pin = SavedModelSelection {
        kind: AgentKind::CodexCli, id: "gpt-6.3-astra".into(), label: "Astra".into(),
        automatic: true, coordinator: false, effort: Some("max".into()), speed_tier: None,
    };
    assert!(!auto_enabled(&pin));
    pin.coordinator = true;
    assert!(auto_enabled(&pin));
    pin.automatic = false;
    assert!(!auto_enabled(&pin));
    let restored: SavedModelSelection = serde_json::from_str(&serde_json::to_string(&pin).unwrap()).unwrap();
    assert!(restored.coordinator);
    assert_eq!(saved_effort(restored.effort.as_deref()), Some("max"));
    assert!(single_model(&pinned_model(&[], &restored)));
    assert!(!single_model(&unavailable_model(AgentKind::ClaudeCode, "", "Claude Auto")));
    assert!(!single_model(&unavailable_model(AgentKind::Antigravity, "gemini-pro-orchestrator", "AGY")));
}

#[cfg(test)]
#[test]
fn disabling_coordination_only_resets_the_target_sessions() {
    let mut target = ChatThread::blank(ThreadId::new(), "target".into(), Default::default(),
        AgentKind::CodexCli, "Astra".into());
    let mut pin = SavedModelSelection {
        kind: AgentKind::CodexCli, id: "gpt-6.3-astra".into(), label: "Astra".into(),
        automatic: true, coordinator: true, effort: Some("max".into()), speed_tier: None,
    };
    target.model_selection = Some(pin.clone());
    target.cli_sessions[0] = Some("resumed".into());
    target.cli_synced_turns[0] = 4;
    let defaults = pin.clone();
    pin.coordinator = false;
    apply_thread_selection(&mut target, pin);
    assert!(target.cli_sessions.iter().all(Option::is_none));
    assert_eq!(target.cli_synced_turns, [0; 4]);
    let selected = target.model_selection.unwrap();
    assert!(!selected.automatic && !selected.coordinator);
    assert_eq!(selected.id, defaults.id);
    assert_eq!(selected.effort, defaults.effort);
    assert!(auto_enabled(&defaults));
}

#[cfg(test)]
#[test]
fn manual_selection_survives_provider_outage_and_reordering() {
    let choice = SavedModelSelection {
        kind: AgentKind::CodexCli, id: "gpt-6.3-astra".into(), label: "Astra".into(),
        automatic: false, coordinator: true, effort: Some("max".into()), speed_tier: None,
    };
    let mut list = vec![unavailable_model(choice.kind, "different", "Astra")];
    let missing = pinned_model(&list, &choice);
    assert_eq!(resolve_active_model(&missing, saved_effort(choice.effort.as_deref())),
        (Some(choice.id.clone()), Some("max".to_string())));
    list.push(unavailable_model(choice.kind, &choice.id, "New label"));
    assert_eq!(pinned_model(&list, &choice).label, "New label");
    list.reverse();
    assert_eq!(pinned_model(&list, &choice).id, choice.id);
}

#[cfg(test)]
#[test]
fn manual_effort_is_local_to_each_chat_and_ignores_rule_text() {
    let make_chat = || ChatThread::blank(ThreadId::new(), "demo".into(), Default::default(),
        AgentKind::CodexCli, "Demo".into());
    let mut first = make_chat();
    let mut second = make_chat();
    let selection = |effort: Option<&str>| SavedModelSelection {
        kind: AgentKind::CodexCli, id: "gpt-demo".into(), label: "GPT Demo".into(),
        automatic: false, coordinator: false, effort: effort.map(str::to_owned), speed_tier: None,
    };
    apply_thread_selection(&mut first, selection(Some("max")));
    apply_thread_selection(&mut second, selection(Some("high")));
    assert_eq!(thread_effort(&first), Some("max"));
    assert_eq!(thread_effort(&second), Some("high"));
    second.pinned_rules.push("Usa únicamente GPT Demo con esfuerzo máximo (max) en este chat.".into());
    for level in [Some("high"), Some("low"), None, Some("max"), Some("high")] {
        apply_thread_selection(&mut second, selection(level));
        let saved = serde_json::to_string(&second.model_selection).unwrap();
        second.model_selection = serde_json::from_str(&saved).unwrap();
        assert_eq!(thread_effort(&second), level);
        assert_eq!(thread_effort(&first), Some("max"));
        let model = pinned_model(&[], second.model_selection.as_ref().unwrap());
        assert_eq!(resolve_active_model(&model, thread_effort(&second)).1.as_deref(), level);
    }
    second.pinned_rules.clear();
    assert_eq!(thread_effort(&second), Some("high"));
}
