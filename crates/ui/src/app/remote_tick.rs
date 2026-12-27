//! Bucle de sincronización con clientes remotos y compactación de contexto.

use super::*;

mod local;
mod maintenance;
mod settings;
mod snapshot;

impl AgentCockpitApp {
    pub(in crate::app) fn tick_remote(&mut self, cx: &mut Context<Self>) {
        self.enforce_memory_caps();
        self.tick_local_dispatch(cx);
        self.tick_settings_ipc(cx);
        self.tick_pending_approvals(cx);
        self.tick_remote_server(cx);
    }
}

impl AgentCockpitApp {
    /// Procesa primero las acciones entrantes del teléfono/remoto y luego publica el snapshot actualizado
    /// para despertar de inmediato a los clientes en long-poll (`GET /v1/state?wait=...`).
    pub(in crate::app) fn tick_remote_server(&mut self, cx: &mut Context<Self>) {
        use orchestrator_runtime::remote_server::Action;
        let Some(remote) = self.remote.clone() else { return; };
        self.ensure_remote_action_wakeup(cx);
        let mut handled_any = false;
        let mut deferred: HashSet<_> = self.threads.iter().filter(|thread| thread.should_enqueue_message()).map(|thread| thread.id).collect();
        for _ in 0..8 {
            let Some(action) = remote.next(&deferred) else { break; };
            match action {
                Action::Assistant { request, respond, .. } => {
                    handled_any = true;
                    if !respond.is_closed() {
                        let _ = respond.send(self.mobile_assistant(request, cx));
                    }
                }
                Action::Steer { thread, text } => {
                    handled_any = true;
                    self.push_steer_chat_bubble(thread, text.clone(), Vec::new(), true, cx);
                    if self.active_thread == Some(thread) {
                        self.prompt_opt_notice = Some(crate::i18n::format_text!(
                            "Remote guidance added to the chat. {}",
                            "Guiar remoto puesto en el chat: {}",
                            clip_chars(&text, 90)
                        ));
                        cx.notify();
                    }
                }
                Action::Stop(id) => {
                    handled_any = true;
                    if let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == id) {
                        thread.queue_paused = true;
                        if let Some(run) = thread.active_run_id { self.orchestrator.stop_agent(run); }
                        self.save_workspace_snapshot();
                    }
                }
                Action::ThreadConfig { thread: tid, model, effort, profile } => {
                    handled_any = true;
                    if let Some(ix) = self.threads.iter().position(|t| t.id == tid && !t.is_trashed()) {
                        let old = self.threads[ix].model_selection.clone();
                        let requested = model
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let is_auto_req = requested.is_some_and(|s| s.eq_ignore_ascii_case("auto"));
                        let matched_model = requested
                            .filter(|_| !is_auto_req)
                            .and_then(|wanted| {
                                self.available_models().into_iter().find(|m| {
                                    m.id.eq_ignore_ascii_case(wanted)
                                        || m.label.eq_ignore_ascii_case(wanted)
                                })
                            });
                        let fallback_model = self.thread_model(tid);
                        let chosen = matched_model.clone().unwrap_or(fallback_model);
                        let automatic = if is_auto_req {
                            true
                        } else if matched_model.is_some() {
                            false
                        } else {
                            old.as_ref().is_some_and(routing::auto_enabled)
                        };
                        let coordinator = if automatic {
                            true
                        } else {
                            old.as_ref().map(|p| p.coordinator).unwrap_or(self.coordinator_mode)
                        };
                        let next_effort = match effort.as_deref() {
                            Some(raw) if raw.eq_ignore_ascii_case("auto") => None,
                            Some(raw) => saved_effort(Some(raw)).map(str::to_owned),
                            None => old.as_ref().and_then(|p| p.effort.clone()),
                        };
                        let pin = SavedModelSelection {
                            kind: chosen.kind,
                            id: chosen.id.clone(),
                            label: chosen.label.clone(),
                            automatic,
                            coordinator,
                            effort: next_effort,
                            speed_tier: old.as_ref().and_then(|p| p.speed_tier.clone()),
                        };
                        routing::apply_thread_selection(&mut self.threads[ix], pin.clone());
                        if !pin.automatic && !pin.label.is_empty() {
                            self.threads[ix].last_kind = pin.kind;
                            self.threads[ix].last_model_label = pin.label.clone();
                        }
                        if let Some(prof) = profile {
                            self.threads[ix].permission_profile = prof;
                        }
                        self.save_workspace_snapshot();
                        self.remote_snapshot_fp = None;
                        cx.notify();
                    }
                }
                Action::SwitchSpace { space_id, mode } => {
                    handled_any = true;
                    let target_id = space_id
                        .filter(|id| self.spaces.get(*id).is_some())
                        .or_else(|| {
                            let m = mode.as_deref()?.trim().to_ascii_lowercase();
                            if m == "study" || m == "estudio" {
                                if let Some(sp) = self.spaces.items.iter().find(|s| {
                                    let low = s.name.to_ascii_lowercase();
                                    low.contains("study") || low.contains("estudi")
                                }) {
                                    return Some(sp.id);
                                }
                                return Some(self.spaces.create_with_mode(
                                    crate::i18n::tr(self.ui_language, "Study", "Estudio").into(),
                                    ":study".into(),
                                    workspace_state::spaces::SpaceMode::Work,
                                    None,
                                ));
                            }
                            let wanted_mode = match m.as_str() {
                                "chat" | "simple" | "simple_chat" => workspace_state::spaces::SpaceMode::SimpleChat,
                                "work" | "trabajo" => workspace_state::spaces::SpaceMode::Work,
                                "creative" | "creativo" => workspace_state::spaces::SpaceMode::Creative,
                                "code" | "codigo" | "código" | "programming" | "dev" => workspace_state::spaces::SpaceMode::Programming,
                                _ => return None,
                            };
                            if let Some(sp) = self.spaces.items.iter().find(|s| s.mode == wanted_mode) {
                                Some(sp.id)
                            } else {
                                let (name, icon) = match wanted_mode {
                                    workspace_state::spaces::SpaceMode::SimpleChat => ("Chat", ":personal"),
                                    workspace_state::spaces::SpaceMode::Work => ("Work", ":work"),
                                    workspace_state::spaces::SpaceMode::Creative => ("Creative", ":creative"),
                                    workspace_state::spaces::SpaceMode::Programming => ("Code", ":code"),
                                };
                                Some(self.spaces.create_with_mode(name.into(), icon.into(), wanted_mode, None))
                            }
                        });
                    if let Some(id) = target_id
                        && let Some(dest) = self.spaces.get(id).cloned()
                    {
                        self.spaces.active = id;
                        self.simple_mode = dest.mode.is_simple();
                        if let Some(perm) = dest.default_permission {
                            self.default_access = perm;
                        }
                        self.save_workspace_snapshot();
                        self.remote_snapshot_fp = None;
                        cx.notify();
                    }
                }
                Action::Prompt(prompt) => {
                    let desktop = prompt.from_desktop();
                    if self.processed_remote_prompt_ids.contains(&prompt.id) {
                        let _ = remote.acknowledge(prompt.id);
                        continue;
                    }
                    let legacy_marker = if desktop {
                        format!("[Cockpit remoto · {}]", prompt.id)
                    } else {
                        format!("[Android · {}]", prompt.id)
                    };
                    if !self.threads.iter().any(|thread| thread.id == prompt.thread) {
                        // Allow mobile or a desktop peer to start a fresh chat in an open project (or default working dir).
                        let folder = prompt
                            .project
                            .as_deref()
                            .and_then(|wanted| self.remote_project_dir(wanted))
                            .or_else(|| (!desktop).then(|| self.working_dir.clone()));
                        let Some(folder) = folder else {
                            let _ = remote.acknowledge(prompt.id); continue;
                        };
                        let pin = self.new_chat_selection();
                        self.ensure_project_open(&folder);
                        let mut thread = ChatThread::blank(prompt.thread, make_chat_title(&prompt.text), folder, pin.kind, pin.label.clone());
                        thread.model_selection = Some(pin);
                        self.threads.insert(0, thread);
                        self.save_workspace_snapshot();
                    }
                    let Some(thread) = self.threads.iter().find(|thread| thread.id == prompt.thread && !thread.is_trashed()) else {
                        let _ = remote.acknowledge(prompt.id); continue;
                    };
                    if thread.turns.iter().any(|turn| turn.is_user && turn.user_text.starts_with(&legacy_marker)) {
                        let _ = remote.acknowledge(prompt.id); continue;
                    }
                    let req_effort = saved_effort(prompt.effort.as_deref());
                    let wanted_model = prompt
                        .model
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"));
                    let (model, auto_eff) = if let Some(wanted) = wanted_model {
                        let Some(m) = self.available_models().into_iter()
                            .find(|m| m.id.eq_ignore_ascii_case(wanted) || m.label.eq_ignore_ascii_case(wanted))
                        else {
                            // Keep the request pending. Never silently send to the foreground chat's provider.
                            if let Some(th) = self.threads.iter_mut().find(|t| t.id == prompt.thread) {
                                let message = format!("Modelo no disponible: {wanted}");
                                if th.needs_attention.as_ref() != Some(&message) {
                                    th.needs_attention = Some(message);
                                    cx.notify();
                                }
                            }
                            deferred.insert(prompt.thread);
                            continue;
                        };
                        (m, None)
                    } else if !desktop && thread.model_selection.as_ref().is_some_and(|pin| {
                        pin.coordinator && (pin.automatic || prompt.model.as_deref().is_some_and(|m| m.eq_ignore_ascii_case("auto")))
                    }) {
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
                            (self.thread_model(prompt.thread), None)
                        }
                    } else {
                        (self.thread_model(prompt.thread), None)
                    };
                    let kind = model.kind;
                    let hint = if desktop {
                        self.remote_profile = Some(prompt.profile.unwrap_or(PermissionProfile::SafeReadOnly));
                        "Desde Cockpit remoto"
                    } else {
                        if let Some(prof) = prompt.profile {
                            self.remote_profile = Some(prof);
                        }
                        "Desde móvil"
                    };
                    let effort = req_effort
                        .or_else(|| thread.model_selection.as_ref().and_then(|model| saved_effort(model.effort.as_deref())))
                        .or(auto_eff);
                    // Keep an explicit mobile selection on this chat only. Auto
                    // may route each turn, so never pin its transient choice.
                    if !desktop && let Some(choice) = prompt.model.as_deref().map(str::trim).filter(|m| !m.is_empty())
                        && let Some(target) = self.threads.iter_mut().find(|th| th.id == prompt.thread)
                    {
                        let coordinator = target.model_selection.as_ref().is_some_and(|m| m.coordinator);
                        let automatic = coordinator && choice.eq_ignore_ascii_case("auto");
                        target.model_selection = Some(SavedModelSelection {
                            kind, id: model.id.clone(), label: model.label.clone(), automatic, coordinator,
                            effort: if automatic { req_effort } else { effort }.map(str::to_owned),
                            speed_tier: target.model_selection.as_ref().and_then(|m| m.speed_tier.clone()),
                        });
                        if let Some(prof) = prompt.profile {
                            target.permission_profile = prof;
                        }
                    }
                    if self.processed_remote_prompt_ids.len() >= 512 {
                        self.processed_remote_prompt_ids.pop_front();
                    }
                    self.processed_remote_prompt_ids.push_back(prompt.id);
                    let clean_prompt = strip_remote_source_prefix(&prompt.text).1.to_owned();
                    let remote_attachments: Vec<AttachmentItem> = prompt
                        .attachments
                        .into_iter()
                        .map(|raw| {
                            let path = std::path::PathBuf::from(&raw);
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "archivo".to_string());
                            let ext = path
                                .extension()
                                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                                .unwrap_or_default();
                            let is_image = matches!(
                                ext.as_str(),
                                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "heic" | "heif"
                            );
                            let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                            AttachmentItem {
                                path,
                                name,
                                is_image,
                                size_bytes,
                                compressed: false,
                            }
                        })
                        .collect();
                    self.dispatch_turn_in_thread(Some(prompt.thread), clean_prompt, model, kind, kind_slot(kind), remote_attachments, effort, Some(hint.into()), cx);
                    deferred.insert(prompt.thread);
                    self.remote_profile = None;
                    handled_any = true;
                    let _ = remote.acknowledge(prompt.id);
                }
            }
        }
        if handled_any {
            self.remote_snapshot_fp = None;
            cx.notify();
        }
        self.publish_remote_snapshot_if_due(cx);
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
}
