//! Bucle de sincronización con clientes remotos y compactación de contexto.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn tick_remote(&mut self, cx: &mut Context<Self>) {
        use orchestrator_runtime::remote_server::Action;
        let Some(remote) = self.remote.clone() else { return; };
        if remote.should_publish_snapshot() {
            let active = self.active_thread;
            let pending = remote.pending_counts();
            let threads = self.threads.iter().take(50).map(|thread| {
                let turns = thread.turns.iter().rev().take(if Some(thread.id) == active { 18 } else { 6 }).collect::<Vec<_>>()
                    .into_iter().rev().map(|turn| {
                        let mods: Vec<_> = turn.modified_files.iter().take(12).map(|mf| serde_json::json!({
                            "name": short_file_label(&mf.path),
                            "path": mf.path,
                        })).collect();
                        let turn_subs: Vec<_> = self.turn_run_ids.get(&turn.id).map(|rid| {
                            self.subagent_cache.values()
                                .filter(|s| s.parent_run.as_deref() == Some(rid.as_str()))
                                .take(8)
                                .map(|s| serde_json::json!({
                                    "model": s.model.rsplit('/').next().unwrap_or(&s.model),
                                    "title": orchestrator_runtime::coordination::clean_subagent_title(&s.title),
                                    "status": s.status,
                                }))
                                .collect::<Vec<_>>()
                        }).unwrap_or_default();
                        serde_json::json!({
                            "id": turn.id,
                            "user": turn.is_user,
                            "text": clip_chars(if turn.is_user { &turn.user_text } else { &turn.markdown_text }, 4500),
                            "model": turn.model_label,
                            "status": turn.status_reason,
                            "error": turn.error_text,
                            "steps": turn.tools.len(),
                            "tokens": turn.usage.total(),
                            "modified_files": mods,
                            "subagents": turn_subs,
                        })
                    }).collect::<Vec<_>>();
                // Extra keys are additive so older Android builds keep working seamlessly.
                let queued = thread.queued_prompts.len() + pending.get(&thread.id).copied().unwrap_or_default();
                serde_json::json!({
                    "id": thread.id,
                    "title": thread.title,
                    "pinned": thread.pinned,
                    "project": thread.working_dir.file_name().and_then(|s| s.to_str()),
                    "project_path": thread.working_dir.display().to_string(),
                    "model": thread.last_model_label,
                    "running": thread.is_running(),
                    "needs_attention": thread.needs_attention,
                    "queued": queued,
                    "turns": turns,
                })
            }).collect::<Vec<_>>();
            let projects = self.remote_project_dirs().into_iter().map(|dir| serde_json::json!({
                "name": dir.file_name().map(|n| n.to_string_lossy().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| dir.display().to_string()),
                "path": dir.display().to_string(),
            })).collect::<Vec<_>>();
            let host = orchestrator_runtime::remote_client::this_device_label();
            let all_avail = self.available_models();
            let connected_only: Vec<_> = all_avail
                .iter()
                .filter(|m| self.is_model_connected_for_picker(m, true))
                .collect();
            let picked_models: Vec<&ActiveModel> = if connected_only.is_empty() {
                all_avail
                    .iter()
                    .filter(|m| !m.id.starts_with("opencode-go/") && !m.id.eq_ignore_ascii_case("groq/qwen/qwen3.8-27b"))
                    .take(24)
                    .collect()
            } else {
                connected_only.into_iter().take(40).collect()
            };
            let models: Vec<_> = picked_models
                .into_iter()
                .map(|m| {
                    let provider = match m.kind {
                        AgentKind::ClaudeCode => "Claude",
                        AgentKind::CodexCli => "ChatGPT",
                        AgentKind::Antigravity => "Gemini",
                        AgentKind::OpenCode if m.id.starts_with("github-copilot/") => "Copilot",
                        AgentKind::OpenCode if m.id.starts_with("openrouter/") => "OpenRouter",
                        AgentKind::OpenCode => "Gratis",
                    };
                    let rem = Self::model_remaining_pct(&self.account_telemetry, m.kind, &m.id);
                    let is_free = router::classify_cost_tier(m.kind, &m.id, m.is_free_hint) == router::CostTier::Free;
                    serde_json::json!({
                        "id": m.id,
                        "label": m.label,
                        "kind": m.kind.display_name(),
                        "provider": provider,
                        "free": is_free,
                        "connected": true,
                        "remaining_pct": rem.map(|r| r.round() as i32),
                    })
                })
                .collect();
            let quotas: Vec<_> = [
                ("Claude", AgentKind::ClaudeCode, "claude-sonnet-5-5"),
                ("Codex", AgentKind::CodexCli, "gpt-6.2-sol"),
                ("Gemini", AgentKind::Antigravity, "gemini-4-neon"),
            ]
            .into_iter()
            .filter_map(|(name, k, probe_id)| {
                let tel = self.account_telemetry[kind_slot(k)].as_ref()?;
                if !tel.logged_in {
                    return None;
                }
                let rem = Self::model_remaining_pct(&self.account_telemetry, k, probe_id)
                    .map(|r| r.round().clamp(0.0, 100.0) as i32);
                Some(serde_json::json!({ "name": name, "remaining_pct": rem }))
            })
            .collect();
            let (prof_name, prof_email, _, _) = self.resolved_user_identity();
            remote.publish(serde_json::json!({
                "active": active,
                "host": host,
                "simple_mode": self.simple_mode,
                "theme": {
                    "id": self.theme_preset.id(),
                    "monochrome_accent": self.theme_monochrome_accent,
                },
                "user_profile": {
                    "display_name": prof_name,
                    "account_email": prof_email,
                    "avatar_data_url": self.user_profile.avatar_data_url(),
                },
                "cloud_auth": {
                    "supabase_url": self.cloud_config.url,
                    "supabase_key": self.cloud_config.publishable_key,
                },
                "threads": threads,
                "projects": projects,
                "models": models,
                "quotas": quotas,
                "resources": orchestrator_runtime::resource_guard::snapshot().label(),
                "usage": self.collect_usage_tips(),
            }));
        }
        let mut deferred: HashSet<_> = self.threads.iter().filter(|thread| thread.should_enqueue_message()).map(|thread| thread.id).collect();
        for _ in 0..8 {
            let Some(action) = remote.next(&deferred) else { break; };
            match action {
                Action::Steer { thread, text } => {
                    self.push_steer_chat_bubble(thread, text.clone(), Vec::new(), true, cx);
                    if self.active_thread == Some(thread) {
                        self.prompt_opt_notice = Some(format!(
                            "Guiar remoto puesto en el chat: {}",
                            clip_chars(&text, 90)
                        ));
                        cx.notify();
                    }
                }
                Action::Stop(id) => {
                    if let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == id) {
                        thread.queue_paused = true;
                        if let Some(run) = thread.active_run_id { self.orchestrator.stop_agent(run); }
                        self.save_workspace_snapshot();
                    }
                }
                Action::Prompt(prompt) => {
                    let desktop = prompt.from_desktop();
                    let marker = if desktop { format!("[Cockpit remoto · {}]", prompt.id) } else { format!("[Android · {}]", prompt.id) };
                    if !self.threads.iter().any(|thread| thread.id == prompt.thread) {
                        // Allow Android or a desktop peer to start a fresh chat in an open project (or default working dir).
                        let folder = prompt
                            .project
                            .as_deref()
                            .and_then(|wanted| self.remote_project_dir(wanted))
                            .or_else(|| (!desktop).then(|| self.working_dir.clone()));
                        let Some(folder) = folder else {
                            let _ = remote.acknowledge(prompt.id); continue;
                        };
                        let model = self.current_model();
                        self.ensure_project_open(&folder);
                        self.threads.insert(0, ChatThread::blank(prompt.thread, make_chat_title(&prompt.text), folder, model.kind, model.label.to_string()));
                        self.save_workspace_snapshot();
                    }
                    let Some(thread) = self.threads.iter().find(|thread| thread.id == prompt.thread) else {
                        let _ = remote.acknowledge(prompt.id); continue;
                    };
                    if thread.turns.iter().any(|turn| turn.is_user && turn.user_text.starts_with(&marker)) {
                        let _ = remote.acknowledge(prompt.id); continue;
                    }
                    let req_effort = saved_effort(prompt.effort.as_deref());
                    let wanted_model = prompt
                        .model
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"));
                    let (model, auto_eff) = if let Some(wanted) = wanted_model {
                        let m = self
                            .available_models()
                            .into_iter()
                            .find(|m| m.id.eq_ignore_ascii_case(wanted) || m.label.eq_ignore_ascii_case(wanted))
                            .unwrap_or_else(|| self.current_model());
                        (m, None)
                    } else if !desktop {
                        // Android "Automático": route smartly honoring the 3-stop pace / effort.
                        if req_effort == Some("low")
                            && let Some((fast_m, fast_eff)) = self.pick_fast_healthy_model()
                        {
                            (fast_m, fast_eff)
                        } else if matches!(req_effort, Some("high" | "xhigh" | "max"))
                            && let Some(dec) = router::recommend_model_deep(
                                false,
                                &self.routing_candidates(),
                                &router::compute_engine_budgets(&self.account_telemetry, self.current_engine_cooldowns()),
                                &self.benchmarks,
                                self.auto_include_go,
                                None,
                            )
                            && let Some(found) = self.available_models().into_iter().find(|m| m.kind == dec.kind && m.id == dec.model_id)
                        {
                            (found, Some(dec.effort))
                        } else if let Some(dec) = self.live_routing_preview(&prompt.text, false)
                            && let Some(found) = self.available_models().into_iter().find(|m| m.kind == dec.kind && m.id == dec.model_id)
                        {
                            (found, Some(dec.effort))
                        } else {
                            let m = self
                                .available_models()
                                .into_iter()
                                .find(|m| m.kind == thread.last_kind && m.label == thread.last_model_label)
                                .unwrap_or_else(|| self.current_model());
                            (m, None)
                        }
                    } else {
                        let m = self
                            .available_models()
                            .into_iter()
                            .find(|m| m.kind == thread.last_kind && m.label == thread.last_model_label)
                            .unwrap_or_else(|| self.current_model());
                        (m, None)
                    };
                    let kind = model.kind;
                    let hint = if desktop {
                        self.remote_profile = Some(prompt.profile.unwrap_or(PermissionProfile::SafeReadOnly));
                        "Desde Cockpit remoto"
                    } else {
                        if let Some(prof) = prompt.profile {
                            self.remote_profile = Some(prof);
                        }
                        "Desde Android"
                    };
                    let effort = req_effort
                        .or(auto_eff)
                        .or_else(|| thread.model_selection.as_ref().and_then(|model| saved_effort(model.effort.as_deref())));
                    self.dispatch_turn_in_thread(Some(prompt.thread), format!("{marker}\n{}", prompt.text), model, kind, kind_slot(kind), Vec::new(), effort, Some(hint.into()), cx);
                    deferred.insert(prompt.thread);
                    self.remote_profile = None;
                    let _ = remote.acknowledge(prompt.id);
                }
            }
        }
    }

    /// Folders a remote peer may target: open projects plus folders that have chats.
    pub(in crate::app) fn remote_project_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = self.open_projects.clone();
        if !dirs.contains(&self.working_dir) {
            dirs.push(self.working_dir.clone());
        }
        for thread in &self.threads {
            if !dirs.contains(&thread.working_dir) {
                dirs.push(thread.working_dir.clone());
            }
        }
        dirs
    }

    pub(in crate::app) fn remote_project_dir(&self, wanted: &str) -> Option<PathBuf> {
        let dirs = self.remote_project_dirs();
        dirs.iter()
            .find(|dir| dir.display().to_string() == wanted)
            .or_else(|| dirs.iter().find(|dir| dir.file_name().is_some_and(|n| n.to_string_lossy() == wanted)))
            .cloned()
    }

    pub(in crate::app) fn request_compaction(&mut self, cx: &mut Context<Self>) {
        if let Some(thread) = self.active_thread_mut().filter(|thread| !thread.turns.is_empty()) {
            thread.compact_pending = true;
            self.save_workspace_snapshot();
            cx.notify();
        } else {
            self.command_result("No hay historial que compactar.".into(), cx);
        }
    }

    /// Instant handoff: summary built locally from the chat (0 tokens, no wait).
    /// `/compact ia` keeps the slower model-written summary.
    pub(in crate::app) fn compact_to_new_chat(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.active_thread_ref() else { return; };
        if thread.is_running() { self.command_result("Espera a que termine la respuesta para compactar.".into(), cx); return; }
        let cwd = thread.working_dir.clone();
        let summary = thread.history_capsule(0, "").text;
        self.start_from_summary(cwd, summary, cx);
    }

    pub(in crate::app) fn start_from_summary(&mut self, cwd: PathBuf, body: String, cx: &mut Context<Self>) {
        self.active_thread = None;
        self.working_dir = cwd;
        let summary = format!("Contexto de transición del chat anterior:\n{body}\nContinúa desde la siguiente acción pendiente; verifica primero el estado de los archivos.");
        let (model, effort, _) = self.resolve_model_for_send(&summary, false);
        let kind = model.kind;
        self.active_modal = None;
        self.dispatch_turn_with(summary, model, kind, kind_slot(kind), Vec::new(), effort, Some("Continuando con resumen compacto".into()), cx);
    }

    pub(in crate::app) fn compact_with_model(&mut self, cx: &mut Context<Self>) {
        if self.compact_busy { return; }
        let Some(thread) = self.active_thread_ref() else { return; };
        if thread.is_running() { self.command_result("Espera a que termine la respuesta para compactar.".into(), cx); return; }
        let cwd = thread.working_dir.clone();
        let context = thread.history_capsule(0, "").text;
        let prompt = format!("Genera un resumen de transición de hasta 600 tokens: objetivo, restricciones, archivos, decisiones, pruebas observadas y siguiente acción pendiente. No ejecutes herramientas ni cambies archivos. Conserva rutas y errores exactos.\n{context}");
        let budgets = router::compute_engine_budgets(&self.account_telemetry, self.current_engine_cooldowns());
        let candidates = self.routing_candidates();
        let free: Vec<CandidateModelInfo> = candidates.into_iter().filter(|candidate| {
            router::classify_cost_tier(candidate.kind, &candidate.id, candidate.is_free_hint) == router::CostTier::Free
        }).collect();
        let decision = router::recommend_model("resume en pocas palabras", false, &free, &budgets, &self.benchmarks, false);
        let Some(decision) = decision else {
            self.command_result("No hay un modelo gratuito disponible para resumir. Usa /compact para hacerlo localmente.".into(), cx); return;
        };
        let mut spec = AgentLaunchSpec::new(decision.kind, prompt, cwd.clone()); spec.model = Some(decision.model_id);
        spec.permission_profile = PermissionProfile::SafeReadOnly;
        spec.proxy_url = self.vpn_proxy().map(str::to_string);
        self.compact_busy = true; self.command_result("Generando resumen compacto; el chat original se conserva…".into(), cx);
        cx.spawn(async move |weak, cx| {
            let result = cx.background_executor().spawn(async move { orchestrator_runtime::agent_runner::run_delegated_subagent(spec, 180) }).await;
            let _ = weak.update(cx, |this, cx| {
                this.compact_busy = false;
                match result {
                    Ok(result) if result.exit_code == Some(0) && !result.output.trim().is_empty() => {
                        this.start_from_summary(cwd, result.output, cx);
                    }
                    Ok(result) => this.command_result(format!("No se creó un chat nuevo: resumen incompleto ({:?}).", result.exit_code), cx),
                    Err(e) => this.command_result(format!("No se pudo resumir: {e}"), cx),
                }
            });
        }).detach();
    }

}
