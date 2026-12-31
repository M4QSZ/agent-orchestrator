use super::*;

impl AgentCockpitApp {
    /// Drena solicitudes IPC locales (`cockpit_offload(action:'dispatch_local')`) escritas en disco
    /// por agentes MCP para abrir o continuar chats reales en esta misma PC incluso sin servidor LAN activo.
    pub(in crate::app) fn tick_local_dispatch(&mut self, cx: &mut Context<Self>) {
        let requests = orchestrator_runtime::offload::drain_local_dispatches(6);
        self.apply_local_dispatches(requests, cx);
    }

    pub(in crate::app) fn apply_local_dispatches(
        &mut self,
        requests: Vec<orchestrator_runtime::offload::LocalDispatchRequest>,
        cx: &mut Context<Self>,
    ) {
        if requests.is_empty() {
            return;
        }
        let mut seen_dive_in: std::collections::HashSet<(ThreadId, String)> =
            std::collections::HashSet::new();
        for req in requests {
            if req.dive_in {
                let norm = req.prompt.trim().to_ascii_lowercase();
                if !seen_dive_in.insert((req.thread_id, norm)) {
                    continue;
                }
            }
            if self.prehandle_local_chat_request(&req, cx) {
                continue;
            }
            let inherited_model = self.new_chat_selection();
            let inherited_access = self.current_access();
            let existing = self.threads.iter().find(|t| t.id == req.thread_id);
            if existing.is_some_and(|t| t.is_trashed()) {
                continue;
            }
            let existing = existing.is_some();
            if !existing {
                let folder = req
                    .project
                    .as_deref()
                    .and_then(|wanted| {
                        self.remote_project_dir(wanted).or_else(|| {
                            let p = PathBuf::from(wanted);
                            p.is_dir().then_some(p)
                        })
                    })
                    .unwrap_or_else(|| self.working_dir.clone());
                let title = req
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| make_chat_title(&req.prompt));
                self.ensure_project_open(&folder);
                let mut thread = ChatThread::blank(
                    req.thread_id,
                    title,
                    folder,
                    inherited_model.kind,
                    inherited_model.label.clone(),
                );
                thread.permission_profile = req.profile.unwrap_or(inherited_access);
                thread.model_selection = Some(SavedModelSelection {
                    kind: inherited_model.kind,
                    id: inherited_model.id.clone(),
                    label: inherited_model.label.clone(),
                    automatic: false,
                    coordinator: false,
                    effort: inherited_model.effort,
                    speed_tier: inherited_model.speed_tier,
                });
                self.threads.insert(0, thread);
                if req.focus {
                    self.active_thread = Some(req.thread_id);
                }
                self.save_workspace_snapshot();
            } else if req.focus {
                self.active_thread = Some(req.thread_id);
            }

            let req_effort = saved_effort(req.effort.as_deref());
            let raw_model = req.model.as_deref().map(str::trim).filter(|s| !s.is_empty());
            let explicit_auto = raw_model.is_some_and(|s| s.eq_ignore_ascii_case("auto"));
            let wanted_model = raw_model.filter(|s| {
                !s.eq_ignore_ascii_case("auto")
                    && !s.eq_ignore_ascii_case("default")
                    && !s.eq_ignore_ascii_case("current")
            });
            let (model, auto_eff) = if let Some(wanted) = wanted_model {
                let avail = self.available_models();
                let Some(m) = avail.into_iter()
                    .find(|m| m.id.eq_ignore_ascii_case(wanted) || m.label.eq_ignore_ascii_case(wanted))
                else {
                    if let Some(th) = self.threads.iter_mut().find(|t| t.id == req.thread_id) {
                        th.needs_attention = Some(format!("Modelo no disponible: {wanted}"));
                        th.draft_text = [th.draft_text.as_str(), req.prompt.as_str()].join("\n").trim().to_owned();
                    }
                    if self.composers.owner == drafts::Owner::Chat(req.thread_id) {
                        self.composers.reload = Some(drafts::Owner::Chat(req.thread_id));
                    }
                    self.schedule_draft_write(true, cx);
                    self.save_workspace_snapshot();
                    continue;
                };
                (m, None)
            } else if self.threads.iter().find(|t| t.id == req.thread_id)
                .and_then(|th| th.model_selection.as_ref()).is_some_and(|s| s.coordinator && (explicit_auto || s.automatic)) {
                if let Some(dec) = self.live_routing_preview(&req.prompt, false)
                    && let Some(found) = self
                        .available_models()
                        .into_iter()
                        .find(|m| m.kind == dec.kind && m.id == dec.model_id)
                {
                    (found, Some(dec.effort))
                } else {
                    (self.thread_model(req.thread_id), None)
                }
            } else {
                (self.thread_model(req.thread_id), None)
            };
            let effort = req_effort.or_else(|| self.threads.iter().find(|th| th.id == req.thread_id)
                .and_then(|th| th.model_selection.as_ref())
                .and_then(|pin| saved_effort(pin.effort.as_deref()))).or(auto_eff);

            if !existing && let Some(th) = self.threads.iter_mut().find(|t| t.id == req.thread_id) {
                th.model_selection = Some(SavedModelSelection {
                    kind: model.kind, id: model.id.clone(), label: model.label.clone(),
                    automatic: false, coordinator: false, effort: effort.map(str::to_owned),
                    speed_tier: None,
                });
            }
            self.record_pet_managed_dispatch(&req, cx);
            if self.bot_for_thread(req.thread_id).is_some() {
                self.sync_pet_preset_instructions(Some(req.thread_id), cx);
            }
            let is_busy = self
                .threads
                .iter()
                .find(|t| t.id == req.thread_id)
                .is_some_and(|t| t.should_enqueue_message());
            if is_busy {
                if req.dive_in {
                    // Dive In voice commands steer the active turn live ("Guiar") instead of
                    // sitting idle in "En fila" so the AI acts immediately.
                    self.steer_dive_in_thread(req.thread_id, req.prompt, cx);
                } else {
                    if let Some(th) = self.threads.iter_mut().find(|t| t.id == req.thread_id) {
                        th.queued_prompts.push(QueuedPrompt {
                            text: req.prompt,
                            attachments: Vec::new(),
                            model_kind: model.kind,
                            model_id: model.id.to_string(),
                            model_label: model.label.to_string(),
                            effort,
                            routing_reason: Some("Chat local (agente)".into()),
                        });
                    }
                    self.save_workspace_snapshot();
                }
            } else {
                let kind = model.kind;
                let hint = if req.dive_in {
                    self.remote_profile = None;
                    Some("Dive In · Voz".into())
                } else {
                    self.remote_profile = req.profile.or(Some(PermissionProfile::AcceptEdits));
                    Some("Chat local (agente)".into())
                };
                self.dispatch_turn_in_thread(
                    Some(req.thread_id),
                    req.prompt,
                    model,
                    kind,
                    kind_slot(kind),
                    Vec::new(),
                    effort,
                    hint,
                    cx,
                );
                self.remote_profile = None;
            }
        }
        self.sync_live_voice_context(cx);
        cx.notify();
    }

    fn steer_dive_in_thread(
        &mut self,
        tid: ThreadId,
        prompt: String,
        cx: &mut Context<Self>,
    ) {
        let clean = prompt.trim();
        if clean.is_empty() {
            return;
        }
        let payload = clean.to_string();
        self.push_steer_chat_bubble(tid, payload.clone(), Vec::new(), false, cx);
        let tid_str = tid.to_string();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::coordination::send_peer_message(
                        "user",
                        &tid_str,
                        "steer",
                        &payload,
                    )
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if res.is_err() {
                    return;
                }
                let finished_pending_turn_id = this
                    .threads
                    .iter()
                    .find(|t| t.id == tid && !t.is_trashed() && t.active_run_id.is_none())
                    .and_then(|t| {
                        t.turns
                            .iter()
                            .find(|tu| turn_steer_fork::pending_steer(tu))
                            .map(|tu| tu.id)
                    });
                if let Some(turn_id) = finished_pending_turn_id {
                    this.send_pending_steer_now(tid, turn_id, cx);
                }
            });
        })
        .detach();
    }
}
