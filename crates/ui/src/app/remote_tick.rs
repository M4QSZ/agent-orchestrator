//! Bucle de sincronización con clientes remotos y compactación de contexto.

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
        for req in requests {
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
            let is_busy = self
                .threads
                .iter()
                .find(|t| t.id == req.thread_id)
                .is_some_and(|t| t.should_enqueue_message());
            if is_busy {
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
            } else {
                let kind = model.kind;
                self.remote_profile = req.profile.or(Some(PermissionProfile::AcceptEdits));
                self.dispatch_turn_in_thread(
                    Some(req.thread_id),
                    req.prompt,
                    model,
                    kind,
                    kind_slot(kind),
                    Vec::new(),
                    effort,
                    Some("Chat local (agente)".into()),
                    cx,
                );
                self.remote_profile = None;
            }
        }
        cx.notify();
    }

    /// Drena cambios de configuración escritos por la herramienta MCP `cockpit_settings`
    /// y los aplica en vivo sobre la UI de Cockpit sin reiniciar.
    pub(in crate::app) fn tick_settings_ipc(&mut self, cx: &mut Context<Self>) {
        let patches = orchestrator_runtime::app_settings::drain_patches(12);
        self.apply_settings_patches(patches, cx);
    }

    pub(in crate::app) fn apply_settings_patches(
        &mut self,
        patches: Vec<orchestrator_runtime::app_settings::AppSettingsPatch>,
        cx: &mut Context<Self>,
    ) {
        if patches.is_empty() {
            return;
        }
        let mut theme_dirty = false;
        let mut bridges_dirty = false;
        let mut pc_dirty = false;
        let mut rules_dirty = false;
        for mut patch in patches {
            if let Some(raw) = patch.model_thread_id.take() {
                let requested = patch.model.take();
                let coordinator = patch.coordinator_mode.take();
                let auto = patch.auto_mode.take();
                let effort = patch.effort.take();
                if let Some(tid) = AgentId::from_uuid_str(&raw)
                    && let Some(ix) = self.threads.iter().position(|t| t.id == tid)
                {
                    let old = self.threads[ix].model_selection.as_ref();
                    let new_model = requested.as_deref().and_then(|id| self.available_models().into_iter()
                        .find(|m| m.id.eq_ignore_ascii_case(id) || m.label.eq_ignore_ascii_case(id)));
                    let automatic = if new_model.is_some() {
                        false
                    } else if requested.as_deref().is_some_and(|id| id.eq_ignore_ascii_case("auto")) {
                        true
                    } else {
                        auto.unwrap_or_else(|| old.is_some_and(routing::auto_enabled))
                    };
                    let model = new_model.unwrap_or_else(|| self.thread_model(tid));
                    let pin = SavedModelSelection {
                        kind: model.kind, id: model.id, label: model.label, automatic,
                        coordinator: coordinator.unwrap_or_else(|| old.is_some_and(|p| p.coordinator)),
                        effort: effort.or_else(|| old.and_then(|p| p.effort.clone()))
                            .filter(|e| !e.eq_ignore_ascii_case("auto")),
                        speed_tier: old.and_then(|p| p.speed_tier.clone()),
                    };
                    routing::apply_thread_selection(&mut self.threads[ix], pin);
                }
            }
            if let Some(v) = patch.simple_mode {
                self.simple_mode = v;
            }
            if let Some(v) = patch.simple_fast_mode {
                self.simple_fast_mode = v;
            }
            if patch.coordinator_mode.is_some() || patch.auto_mode.is_some() {
                self.set_composer_mode(None, patch.auto_mode.unwrap_or_else(|| self.automatic_model()),
                    patch.coordinator_mode.unwrap_or_else(|| self.coordinating()), self.current_effort());
            }
            if let Some(v) = patch.auto_include_go {
                self.auto_include_go = v;
            }
            if let Some(v) = patch.game_mode {
                self.game_mode = v;
                let _ = orchestrator_runtime::offload::set_game_mode(v);
            }
            if let Some(v) = patch.caveman_mode {
                self.caveman_mode = v;
            }
            if let Some(v) = patch.lean_mcp {
                self.lean_mcp = v;
            }
            if let Some(v) = patch.browser {
                self.browser = v;
            }
            if let Some(v) = patch.pc_control {
                self.pc_control = v;
                pc_dirty = true;
            }
            if let Some(v) = patch.sidebar_open {
                self.sidebar_open = v;
            }
            if let Some(v) = patch.right_panel_open {
                self.right_panel_open = v;
            }
            if let Some(v) = patch.isolate_next_chat_worktree {
                self.isolate_next_chat_worktree = v;
            }
            if let Some(ref theme_id) = patch.theme_preset {
                self.theme_preset = crate::theme::ThemePreset::from_id(theme_id);
                theme_dirty = true;
            }
            if let Some(v) = patch.theme_monochrome_accent {
                self.theme_monochrome_accent = v;
                theme_dirty = true;
            }
            if let Some(v) = patch.theme_high_contrast {
                self.theme_high_contrast = v;
                theme_dirty = true;
            }
            if let Some(v) = patch.theme_glass {
                self.theme_glass = v;
                theme_dirty = true;
            }
            if let Some(v) = patch.theme_glass_opacity_pct {
                self.theme_glass_opacity_pct = crate::theme::clamp_glass_opacity_pct(v);
                theme_dirty = true;
            }
            let mut sound_dirty = false;
            if let Some(v) = patch.sound_enabled {
                self.sound_enabled = v;
                sound_dirty = true;
            }
            if let Some(ref v) = patch.sound_pack {
                self.sound_pack = orchestrator_runtime::ui_sounds::SoundPack::from_id(v);
                sound_dirty = true;
            }
            if let Some(v) = patch.sound_volume_pct {
                self.sound_volume_pct = orchestrator_runtime::ui_sounds::clamp_volume_pct(v);
                sound_dirty = true;
            }
            if let Some(v) = patch.sound_only_unfocused {
                self.sound_only_unfocused = v;
                sound_dirty = true;
            }
            if let Some(v) = patch.sound_micro_ui {
                self.sound_micro_ui = v;
                sound_dirty = true;
            }
            if sound_dirty {
                self.sync_ui_sound_config();
            }
            if let Some(ref lang_code) = patch.ui_language {
                self.ui_language = crate::i18n::UiLanguage::from_code(lang_code);
            }
            if let Some(ref prof) = patch.permission_profile {
                let target = match prof.as_str() {
                    "read_only" => Some(PermissionProfile::SafeReadOnly),
                    "accept_edits" => Some(PermissionProfile::AcceptEdits),
                    "full_access" => Some(PermissionProfile::FullAutoBypass),
                    _ => None,
                };
                if let Some(p) = target {
                    self.set_access(p);
                }
            }
            if let Some(ref eff) = patch.effort {
                let target = match eff.as_str() {
                    "low" => Some("low"),
                    "medium" => Some("medium"),
                    "high" => Some("high"),
                    "xhigh" => Some("xhigh"),
                    "max" => Some("max"),
                    "ultra" => Some("ultra"),
                    _ => None,
                };
                self.set_model_selection(None, self.automatic_model(), target);
            }
            if let Some(ref wanted_model) = patch.model {
                if wanted_model.eq_ignore_ascii_case("auto") {
                    self.set_model_selection(None, true, self.current_effort());
                } else if let Some(ix) = self.available_models().iter().position(|m| {
                    m.id.eq_ignore_ascii_case(wanted_model)
                        || m.label.eq_ignore_ascii_case(wanted_model)
                }) {
                    self.set_model_selection(Some(ix), false, self.current_effort());
                }
            }
            if let Some(ref wanted_preset) = patch.preset {
                let clean = wanted_preset.trim();
                if clean.is_empty()
                    || clean.eq_ignore_ascii_case("none")
                    || clean.eq_ignore_ascii_case("off")
                {
                    self.active_preset_id = None;
                    self.active_preset_instructions = None;
                } else {
                    let proj = self
                        .active_thread_ref()
                        .map(|t| t.working_dir.clone())
                        .unwrap_or_else(|| self.working_dir.clone());
                    if let Some(found) = orchestrator_runtime::presets::list_presets(Some(&proj), None)
                        .into_iter()
                        .find(|p| {
                            p.id.eq_ignore_ascii_case(clean)
                                || p.name.eq_ignore_ascii_case(clean)
                        })
                    {
                        self.apply_preset_profile(&found, cx);
                    }
                }
            }
            if patch.reload_bridges.unwrap_or(false) {
                bridges_dirty = true;
            }
            if patch.reload_rules.unwrap_or(false) {
                rules_dirty = true;
            }
            if let Some(ref prof) = patch.mcp_profile {
                let clean = prof.trim();
                self.mcp_profile = if clean.is_empty() {
                    None
                } else {
                    Some(clean.to_string())
                };
            }
        }
        if theme_dirty {
            let eff_glass = self.effective_glass_active();
            let eff_pct = crate::theme::clamp_glass_opacity_pct(self.theme_glass_opacity_pct);
            self.applied_window_glass = None;
            crate::theme::apply_theme_preset_full(
                self.theme_preset,
                self.theme_monochrome_accent,
                self.theme_high_contrast,
                eff_glass,
                eff_pct,
                None,
                cx,
            );
        }
        if pc_dirty {
            let st = self.bridge_state.clone();
            let pc = self.pc_control;
            self.sync_live_voice_context();
            std::thread::spawn(move || {
                let _ = bridges::save_state_with_pc(&st, pc);
            });
        }
        if bridges_dirty {
            self.bridge_state = bridges::load_state();
            self.custom_bridges = bridges::load_custom_bridges();
        }
        if rules_dirty {
            for th in &mut self.threads {
                th.pinned_rules =
                    orchestrator_runtime::pinned_rules::load_thread_rules(&th.id.to_string());
            }
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Enforces bounded in-memory caps on session-long caches so RAM stays flat over multi-day runs.
    pub(in crate::app) fn enforce_memory_caps(&mut self) {
        if self.telemetry_events.len() > super::runtime_events_usage::MAX_TELEMETRY_EVENTS_IN_RAM {
            let excess =
                self.telemetry_events.len() - super::runtime_events_usage::MAX_TELEMETRY_EVENTS_IN_RAM;
            self.telemetry_events.drain(..excess);
        }
        if self.usage_events.len() > super::runtime_events_usage::MAX_USAGE_EVENTS_IN_RAM {
            let excess =
                self.usage_events.len() - super::runtime_events_usage::MAX_USAGE_EVENTS_IN_RAM;
            self.usage_events.drain(..excess);
        }
        while self.cached_git_diff_stat.len() > 32 {
            let Some(oldest) = self
                .cached_git_diff_stat
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.cached_git_diff_stat.remove(&oldest);
        }
        {
            let mut copy_cache = self.copy_parts_cache.borrow_mut();
            if copy_cache.len() > 64 {
                copy_cache.clear();
            }
        }
    }

    pub(in crate::app) fn tick_remote(&mut self, cx: &mut Context<Self>) {
        self.enforce_memory_caps();
        self.tick_local_dispatch(cx);
        self.tick_settings_ipc(cx);
        self.tick_pending_approvals(cx);
        self.tick_remote_server(cx);
    }

    fn remote_snapshot_fingerprint(&self, pending: &HashMap<ThreadId, usize>) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.active_thread.hash(&mut h);
        self.simple_mode.hash(&mut h);
        self.spaces.active.hash(&mut h);
        self.spaces.items.len().hash(&mut h);
        self.theme_preset.id().hash(&mut h);
        self.theme_monochrome_accent.hash(&mut h);
        self.theme_high_contrast.hash(&mut h);
        self.theme_glass.hash(&mut h);
        self.theme_glass_opacity_pct.hash(&mut h);
        self.theme_wallpaper_revision.hash(&mut h);
        self.theme_wallpaper_path.is_some().hash(&mut h);
        self.ui_language.code().hash(&mut h);
        self.open_projects.len().hash(&mut h);
        self.working_dir.hash(&mut h);
        self.pending_approvals.len().hash(&mut h);
        self.subagent_cache.len().hash(&mut h);
        self.avatar_revision.hash(&mut h);
        self.custom_models.len().hash(&mut h);
        self.discovered_models.len().hash(&mut h);
        self.usage_events.len().hash(&mut h);
        let mut pending_total = 0usize;
        let mut pending_xor = 0u64;
        for (tid, cnt) in pending {
            pending_total = pending_total.saturating_add(*cnt);
            let mut th = std::collections::hash_map::DefaultHasher::new();
            tid.hash(&mut th);
            cnt.hash(&mut th);
            pending_xor ^= th.finish();
        }
        pending_total.hash(&mut h);
        pending_xor.hash(&mut h);
        for (k, probe_id) in [
            (AgentKind::ClaudeCode, "claude-sonnet-5-5"),
            (AgentKind::CodexCli, "gpt-6.2-sol"),
            (AgentKind::Antigravity, "gemini-4-neon"),
        ] {
            let logged_in = self.account_telemetry[kind_slot(k)]
                .as_ref()
                .is_some_and(|t| t.logged_in);
            let rem = Self::model_remaining_pct(&self.account_telemetry, k, probe_id)
                .map(|r| r.round() as i32);
            (logged_in, rem).hash(&mut h);
        }
        let active = self.active_thread;
        let mut running_count = 0usize;
        for (i, t) in self
            .threads
            .iter()
            .filter(|t| !t.archived && !t.is_trashed())
            .enumerate()
        {
            if i >= 50 && !t.is_assistant_bot && Some(t.id) != active {
                continue;
            }
            let running = t.is_running();
            if running {
                running_count += 1;
            }
            t.id.hash(&mut h);
            t.title.len().hash(&mut h);
            t.pinned.hash(&mut h);
            running.hash(&mut h);
            t.last_model_label.hash(&mut h);
            if let Some(sel) = t.model_selection.as_ref() {
                sel.id.hash(&mut h);
                sel.automatic.hash(&mut h);
                sel.coordinator.hash(&mut h);
                sel.effort.as_deref().hash(&mut h);
            }
            (t.permission_profile as u8).hash(&mut h);
            t.needs_attention.as_deref().hash(&mut h);
            t.queued_prompts.len().hash(&mut h);
            t.turns.len().hash(&mut h);
            if let Some(last) = t.turns.last() {
                last.id.hash(&mut h);
                last.is_user.hash(&mut h);
                last.user_text.len().hash(&mut h);
                last.markdown_text.len().hash(&mut h);
                last.thinking_text.len().hash(&mut h);
                last.status_reason.as_deref().hash(&mut h);
                last.error_text.as_deref().hash(&mut h);
                last.tools.len().hash(&mut h);
                last.attachments.len().hash(&mut h);
                last.cached_image_paths.len().hash(&mut h);
                last.analyzed_files.len().hash(&mut h);
                last.modified_files.len().hash(&mut h);
                if let Some(plan) = last.task_plan.as_ref() {
                    plan.leaf_counts().hash(&mut h);
                }
                last.usage.total().hash(&mut h);
            }
        }
        running_count.hash(&mut h);
        h.finish()
    }

    /// Arranca una sola tarea event-driven que despierta la UI al instante (<2 ms) cuando llega
    /// cualquier acción remota (`/v1/prompt`, `/v1/steer`, `/v1/stop`, `/v1/thread/config`, `/v1/assistant`),
    /// con 0% CPU en reposo (sin timers ni polling).
    pub(in crate::app) fn ensure_remote_action_wakeup(&mut self, cx: &mut Context<Self>) {
        if self._remote_action_task.is_some() {
            return;
        }
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        let rx = remote.action_wakeup_rx();
        self._remote_action_task = Some(cx.spawn(async move |weak_self, cx| {
            while rx.recv_async().await.is_ok() {
                while rx.try_recv().is_ok() {}
                let ok = weak_self
                    .update(cx, |this, cx| {
                        this.tick_remote_server(cx);
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        }));
    }

    /// Publica el snapshot remoto en hilo de fondo (sin bloquear el hilo UI) con cadencia adaptativa:
    /// inmediata cuando se invalida (`remote_snapshot_fp = None`), ~450 ms en streaming y 4 s en reposo.
    pub(in crate::app) fn publish_remote_snapshot_if_due(&mut self, cx: &mut Context<Self>) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static PUBLISH_INFLIGHT: AtomicBool = AtomicBool::new(false);
        let Some(remote) = self.remote.clone() else { return; };
        if !remote.should_publish_snapshot() {
            return;
        }
        let now = std::time::Instant::now();
        let has_running = self.threads.iter().any(|t| t.is_running());
        let min_gap = if has_running {
            std::time::Duration::from_millis(450)
        } else {
            std::time::Duration::from_secs(4)
        };
        let recently_published = self.remote_snapshot_fp.is_some_and(|(_, ts)| {
            now.saturating_duration_since(ts) < min_gap
        });
        if recently_published {
            return;
        }
        let pending = remote.pending_counts();
        let fp = self.remote_snapshot_fingerprint(&pending);
        let unchanged = self.remote_snapshot_fp.is_some_and(|(prev_fp, ts)| {
            prev_fp == fp && now.saturating_duration_since(ts) < std::time::Duration::from_secs(60)
        });
        if unchanged {
            return;
        }
        if PUBLISH_INFLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            if self.remote_snapshot_fp.is_none() {
                cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(180))
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        this.publish_remote_snapshot_if_due(cx);
                    });
                })
                .detach();
            }
            return;
        }
        {
            {
                {
                    struct PublishGuard;
                    impl Drop for PublishGuard {
                        fn drop(&mut self) {
                            PUBLISH_INFLIGHT.store(false, Ordering::Release);
                        }
                    }
                    struct AttachmentFileSnap {
                        name: String,
                        path: String,
                        is_image: bool,
                        size_bytes: u64,
                    }
                    struct TaskStepSnap {
                        title: String,
                        status: &'static str,
                    }
                    struct TaskPlanSnap {
                        title: Option<String>,
                        done: usize,
                        total: usize,
                        steps: Vec<TaskStepSnap>,
                    }
                    struct ModFileSnap {
                        name: String,
                        path: String,
                        dir: String,
                        summary: Option<String>,
                        added: usize,
                        removed: usize,
                        diff_lines: Vec<String>,
                    }
                    struct TurnSnap {
                        id: usize,
                        user: bool,
                        text: String,
                        thinking: Option<String>,
                        model: String,
                        provider: &'static str,
                        status: Option<String>,
                        error: Option<String>,
                        steps: usize,
                        activity: Vec<String>,
                        tokens: u64,
                        usage_input: u64,
                        usage_output: u64,
                        usage_cache: u64,
                        attachments: Vec<String>,
                        attachment_files: Vec<AttachmentFileSnap>,
                        analyzed_files: Vec<(String, String)>,
                        modified_files: Vec<ModFileSnap>,
                        task_plan: Option<TaskPlanSnap>,
                        subagents: Vec<(String, String, String)>,
                    }
                    struct AssistantSnap {
                        display_name: String,
                        order: Option<usize>,
                        pet_id: Option<String>,
                        accent_rgb: u32,
                        pet_state: &'static str,
                    }
                    struct ThreadSnap {
                        id: ThreadId,
                        title: String,
                        assistant: Option<AssistantSnap>,
                        pinned: bool,
                        working_dir: PathBuf,
                        model: String,
                        provider: &'static str,
                        model_id: Option<String>,
                        model_label: String,
                        model_auto: bool,
                        effort: String,
                        profile: &'static str,
                        running: bool,
                        needs_attention: Option<String>,
                        queued: usize,
                        turns: Vec<TurnSnap>,
                    }
                    struct ModelSnap {
                        id: String,
                        label: String,
                        kind_display: &'static str,
                        provider: &'static str,
                        is_free: bool,
                        remaining_pct: Option<i32>,
                        efforts: Vec<String>,
                    }

                    fn flatten_task_steps(
                        nodes: &[orchestrator_core::TaskNode],
                        out: &mut Vec<TaskStepSnap>,
                    ) {
                        for n in nodes {
                            if out.len() >= 12 {
                                return;
                            }
                            if n.children.is_empty() {
                                let status = match n.status {
                                    orchestrator_core::TaskStatus::Completed => "completed",
                                    orchestrator_core::TaskStatus::InProgress => "in_progress",
                                    orchestrator_core::TaskStatus::Blocked => "blocked",
                                    orchestrator_core::TaskStatus::Reopened => "reopened",
                                    orchestrator_core::TaskStatus::Pending => "pending",
                                };
                                out.push(TaskStepSnap {
                                    title: clip_chars(&n.title, 100),
                                    status,
                                });
                            } else {
                                flatten_task_steps(&n.children, out);
                            }
                        }
                    }

                    self.remote_snapshot_fp = Some((fp, now));
                    let active = self.active_thread;
                    // Capture lightweight raw snapshots on UI thread; perform all PNG encoding
                    // (zlib level 9), avatar data-URL formatting, and JSON serialization off-thread.
                    let thread_snaps: Vec<ThreadSnap> = self
                        .threads
                        .iter()
                        .filter(|t| !t.archived && !t.is_trashed())
                        .enumerate()
                        .filter(|(i, t)| {
                            *i < 30
                                || t.is_assistant_bot
                                || Some(t.id) == active
                                || t.is_running()
                                || pending.get(&t.id).copied().unwrap_or(0) > 0
                                || t.needs_attention.is_some()
                        })
                        .map(|(_, thread)| {
                            let is_active_thread = Some(thread.id) == active;
                            let text_limit = if is_active_thread { 8_000 } else { 4_500 };
                            let turns = thread
                                .turns
                                .iter()
                                .rev()
                                .take(if is_active_thread { 16 } else { 3 })
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev()
                                .map(|turn| {
                                    let modified_files = turn
                                        .modified_files
                                        .iter()
                                        .take(16)
                                        .map(|mf| {
                                            let mut added = 0usize;
                                            let mut removed = 0usize;
                                            let mut diff_lines: Vec<String> = Vec::new();
                                            let summary = mf
                                                .snippet
                                                .as_deref()
                                                .map(str::trim)
                                                .filter(|s| !s.is_empty())
                                                .map(|s| {
                                                    for l in s.lines() {
                                                        let is_add = l.starts_with('+') && !l.starts_with("+++");
                                                        let is_del = l.starts_with('-') && !l.starts_with("---");
                                                        if is_add {
                                                            added += 1;
                                                            if diff_lines.len() < 6 {
                                                                diff_lines.push(clip_chars(l, 110));
                                                            }
                                                        } else if is_del {
                                                            removed += 1;
                                                            if diff_lines.len() < 6 {
                                                                diff_lines.push(clip_chars(l, 110));
                                                            }
                                                        }
                                                    }
                                                    let first = s
                                                        .lines()
                                                        .map(str::trim)
                                                        .find(|l| !l.is_empty() && !l.starts_with("@@") && !l.starts_with("+++") && !l.starts_with("---"))
                                                        .unwrap_or(s);
                                                    clip_chars(first, 150)
                                                });
                                            let parent_dir = std::path::Path::new(&mf.path)
                                                .parent()
                                                .map(|p| compact_display_dir(&p.to_string_lossy()))
                                                .unwrap_or_default();
                                            ModFileSnap {
                                                name: short_file_label(&mf.path),
                                                path: mf.path.clone(),
                                                dir: parent_dir,
                                                summary,
                                                added,
                                                removed,
                                                diff_lines,
                                            }
                                        })
                                        .collect();
                                    let analyzed_files = turn
                                        .analyzed_files
                                        .iter()
                                        .take(16)
                                        .map(|p| (short_file_label(p), p.clone()))
                                        .collect();
                                    let mut att_paths: Vec<String> = Vec::new();
                                    let mut attachment_files: Vec<AttachmentFileSnap> = Vec::new();
                                    for att in turn.attachments.iter().take(8) {
                                        let p = att.path.to_string_lossy().to_string();
                                        if !p.is_empty() {
                                            if !att_paths.contains(&p) {
                                                att_paths.push(p.clone());
                                            }
                                            attachment_files.push(AttachmentFileSnap {
                                                name: if att.name.trim().is_empty() {
                                                    short_file_label(&p)
                                                } else {
                                                    att.name.clone()
                                                },
                                                path: p,
                                                is_image: att.is_image,
                                                size_bytes: att.size_bytes,
                                            });
                                        }
                                    }
                                    for img in turn.cached_image_paths.iter().take(6) {
                                        let p = img.to_string_lossy().to_string();
                                        if !p.is_empty() && !att_paths.contains(&p) && att_paths.len() < 10 {
                                            att_paths.push(p);
                                        }
                                    }
                                    let task_plan = turn
                                        .task_plan
                                        .as_ref()
                                        .filter(|p| !p.is_empty())
                                        .map(|p| {
                                            let (done, total) = p.leaf_counts();
                                            let mut steps = Vec::new();
                                            flatten_task_steps(&p.tasks, &mut steps);
                                            TaskPlanSnap {
                                                title: p.title.as_deref().map(|t| clip_chars(t, 90)),
                                                done,
                                                total,
                                                steps,
                                            }
                                        });
                                    let subagents = self
                                        .turn_run_ids
                                        .get(&turn.id)
                                        .map(|rid| {
                                            let mut sessions = self
                                                .subagent_cache
                                                .values()
                                                .filter(|s| {
                                                    s.parent_run.as_deref() == Some(rid.as_str())
                                                })
                                                .collect::<Vec<_>>();
                                            sessions.sort_unstable_by(|a, b| {
                                                a.started_at
                                                    .cmp(&b.started_at)
                                                    .then_with(|| a.run_id.cmp(&b.run_id))
                                            });
                                            sessions
                                                .into_iter()
                                                .take(8)
                                                .map(|s| {
                                                    (
                                                        s.model
                                                            .rsplit('/')
                                                            .next()
                                                            .unwrap_or(&s.model)
                                                            .to_string(),
                                                        s.title.clone(),
                                                        s.status.clone(),
                                                    )
                                                })
                                                .collect::<Vec<_>>()
                                        })
                                        .unwrap_or_default();
                                    let thinking_clean = turn.thinking_text.trim();
                                    let thinking = (!thinking_clean.is_empty())
                                        .then(|| clip_chars(thinking_clean, 2_400));
                                    TurnSnap {
                                        id: turn.id,
                                        user: turn.is_user,
                                        text: clip_chars(
                                            if turn.is_user {
                                                strip_remote_source_prefix(&turn.user_text).1
                                            } else {
                                                &turn.markdown_text
                                            },
                                            text_limit,
                                        ),
                                        thinking,
                                        model: turn.model_label.clone(),
                                        provider: crate::usage_ring::provider_brand_key(
                                            turn.kind,
                                            &turn.model_label,
                                        ),
                                        status: turn.status_reason.clone(),
                                        error: turn.error_text.clone(),
                                        steps: turn
                                            .tools
                                            .iter()
                                            .filter(|(name, _)| name != STEER_TOOL_KEY)
                                            .count(),
                                        activity: turn
                                            .tools
                                            .iter()
                                            .rev()
                                            .filter(|(name, _)| name != STEER_TOOL_KEY)
                                            .take(12)
                                            .map(|(name, detail)| {
                                                let d = detail.trim();
                                                if d.is_empty() {
                                                    clip_chars(name, 70)
                                                } else {
                                                    let first = d.lines().next().unwrap_or(d).trim();
                                                    format!(
                                                        "{} · {}",
                                                        clip_chars(name, 36),
                                                        clip_chars(first, 64)
                                                    )
                                                }
                                            })
                                            .collect::<Vec<_>>()
                                            .into_iter()
                                            .rev()
                                            .collect(),
                                        tokens: turn.usage.total(),
                                        usage_input: turn.usage.input,
                                        usage_output: turn.usage.output,
                                        usage_cache: turn.usage.cache,
                                        attachments: att_paths,
                                        attachment_files,
                                        analyzed_files,
                                        modified_files,
                                        task_plan,
                                        subagents,
                                    }
                                })
                                .collect();
                            let assistant = thread
                                .is_assistant_bot
                                .then(|| self.bot_for_thread(thread.id))
                                .flatten()
                                .map(|bot| AssistantSnap {
                                    display_name: bot.display_name().to_string(),
                                    order: self
                                        .assistant_bots
                                        .iter()
                                        .position(|b| b.profile_id == bot.profile_id),
                                    pet_id: bot.pet_id().map(str::to_string),
                                    accent_rgb: bot.accent_rgb_u32(),
                                    pet_state: desktop_pet::state(Some(thread), false),
                                });
                            let queued = thread.queued_prompts.len()
                                + pending.get(&thread.id).copied().unwrap_or_default();
                            let sel = thread.model_selection.as_ref();
                            let model_auto = sel
                                .map(routing::auto_enabled)
                                .unwrap_or_else(|| self.auto_mode && self.coordinator_mode);
                            let resolved_m = self.thread_model(thread.id);
                            let model_id = if model_auto || resolved_m.id.trim().is_empty() {
                                None
                            } else {
                                Some(resolved_m.id.clone())
                            };
                            let model_label = if model_auto {
                                thread.last_model_label.clone()
                            } else if !resolved_m.label.trim().is_empty() {
                                resolved_m.label.clone()
                            } else {
                                thread.last_model_label.clone()
                            };
                            let effort = routing::thread_effort(thread)
                                .or_else(|| is_active_thread.then(|| self.effort_choice).flatten())
                                .unwrap_or("auto")
                                .to_string();
                            let profile = match thread.permission_profile {
                                PermissionProfile::AcceptEdits => "AcceptEdits",
                                PermissionProfile::FullAutoBypass => "FullAutoBypass",
                                PermissionProfile::SafeReadOnly => "SafeReadOnly",
                            };
                            let resolved_provider = crate::usage_ring::provider_brand_key(
                                resolved_m.kind,
                                &model_label,
                            );
                            ThreadSnap {
                                id: thread.id,
                                title: clean_remote_thread_title(&thread.title, &thread.turns),
                                assistant,
                                pinned: thread.pinned,
                                working_dir: thread.working_dir.clone(),
                                model: if !model_label.is_empty() {
                                    model_label.clone()
                                } else {
                                    thread.last_model_label.clone()
                                },
                                provider: resolved_provider,
                                model_id,
                                model_label,
                                model_auto,
                                effort,
                                profile,
                                running: thread.is_running(),
                                needs_attention: thread.needs_attention.clone(),
                                queued,
                                turns,
                            }
                        })
                        .collect();
                    let project_dirs = self.remote_project_dirs();
                    let all_avail = self.available_models();
                    let connected_only: Vec<_> = all_avail
                        .iter()
                        .filter(|m| self.is_model_connected_for_picker(m, true))
                        .collect();
                    let picked_models: Vec<&ActiveModel> = if connected_only.is_empty() {
                        all_avail
                            .iter()
                            .filter(|m| {
                                !m.id.starts_with("opencode-go/")
                                    && !m.id.eq_ignore_ascii_case("groq/qwen/qwen3.8-27b")
                            })
                            .take(24)
                            .collect()
                    } else {
                        connected_only.into_iter().take(40).collect()
                    };
                    let model_snaps: Vec<ModelSnap> = picked_models
                        .into_iter()
                        .map(|m| {
                            let provider = match m.kind {
                                AgentKind::ClaudeCode => "Claude",
                                AgentKind::CodexCli => "ChatGPT",
                                AgentKind::Antigravity => "Gemini",
                                AgentKind::OpenCode if m.id.starts_with("github-copilot/") => {
                                    "Copilot"
                                }
                                AgentKind::OpenCode if m.id.starts_with("openrouter/") => {
                                    "OpenRouter"
                                }
                                AgentKind::OpenCode => "Gratis",
                            };
                            let rem =
                                Self::model_remaining_pct(&self.account_telemetry, m.kind, &m.id);
                            let is_free =
                                router::classify_cost_tier(m.kind, &m.id, m.is_free_hint)
                                    == router::CostTier::Free;
                            ModelSnap {
                                id: m.id.clone(),
                                label: m.label.clone(),
                                kind_display: m.kind.display_name(),
                                provider,
                                is_free,
                                remaining_pct: rem.map(|r| r.round() as i32),
                                efforts: m.efforts.clone(),
                            }
                        })
                        .collect();
                    let quota_snaps: Vec<(&'static str, Option<i32>)> = [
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
                        Some((name, rem))
                    })
                    .collect();
                    let (prof_name, prof_email, _, _) = self.resolved_user_identity();
                    let simple_mode = self.simple_mode;
                    let active_space_id = self.spaces.active;
                    let space_snaps: Vec<(u64, String, String, &'static str)> = self
                        .spaces
                        .items
                        .iter()
                        .map(|sp| {
                            let mode_key = match sp.mode {
                                workspace_state::spaces::SpaceMode::SimpleChat => "chat",
                                workspace_state::spaces::SpaceMode::Work => "work",
                                workspace_state::spaces::SpaceMode::Creative => "creative",
                                workspace_state::spaces::SpaceMode::Programming => "code",
                            };
                            (
                                sp.id,
                                spaces::space_display_name(sp, self.ui_language),
                                sp.icon.clone(),
                                mode_key,
                            )
                        })
                        .collect();
                    let theme_id = self.theme_preset.id().to_string();
                    let theme_monochrome_accent = self.theme_monochrome_accent;
                    let theme_high_contrast = self.theme_high_contrast;
                    let theme_glass = self.theme_glass;
                    let theme_glass_opacity_pct = self.theme_glass_opacity_pct;
                    let theme_wallpaper_path = self.theme_wallpaper_path.clone().filter(|p| p.is_file());
                    let theme_wallpaper_rev = if theme_wallpaper_path.is_some() {
                        self.theme_wallpaper_revision.max(1)
                    } else {
                        0
                    };
                    let user_profile = self.user_profile.clone();
                    let supabase_url = self.cloud_config.url.clone();
                    let supabase_key = self.cloud_config.publishable_key.clone();
                    let usage_tips = self.collect_usage_tips();
                    let pending_approvals = self.pending_approvals.clone();
                    let remote_bg = remote.clone();
                    cx.background_executor()
                        .spawn(async move {
                            let _guard = PublishGuard;
                            let threads: Vec<_> = thread_snaps
                                .into_iter()
                                .map(|thread| {
                                    let turns: Vec<_> = thread
                                        .turns
                                        .into_iter()
                                        .map(|turn| {
                                            let mods: Vec<_> = turn
                                                .modified_files
                                                .into_iter()
                                                .map(|mf| {
                                                    let mut obj = serde_json::json!({
                                                        "name": mf.name,
                                                        "path": mf.path,
                                                    });
                                                    if !mf.dir.is_empty() {
                                                        obj["dir"] = serde_json::json!(mf.dir);
                                                    }
                                                    if let Some(s) = mf.summary {
                                                        obj["summary"] = serde_json::json!(s);
                                                    }
                                                    if mf.added > 0 || mf.removed > 0 {
                                                        obj["added"] = serde_json::json!(mf.added);
                                                        obj["removed"] = serde_json::json!(mf.removed);
                                                        let stat = match (mf.added > 0, mf.removed > 0) {
                                                            (true, true) => format!("+{} -{}", mf.added, mf.removed),
                                                            (true, false) => format!("+{}", mf.added),
                                                            (false, true) => format!("-{}", mf.removed),
                                                            (false, false) => String::new(),
                                                        };
                                                        if !stat.is_empty() {
                                                            obj["stat"] = serde_json::json!(stat);
                                                        }
                                                    }
                                                    if !mf.diff_lines.is_empty() {
                                                        obj["diff_lines"] = serde_json::json!(mf.diff_lines);
                                                    }
                                                    obj
                                                })
                                                .collect();
                                            let analyzed: Vec<_> = turn
                                                .analyzed_files
                                                .into_iter()
                                                .map(|(name, path)| {
                                                    serde_json::json!({
                                                        "name": name,
                                                        "path": path,
                                                    })
                                                })
                                                .collect();
                                            let att_files: Vec<_> = turn
                                                .attachment_files
                                                .into_iter()
                                                .map(|af| {
                                                    serde_json::json!({
                                                        "name": af.name,
                                                        "path": af.path,
                                                        "is_image": af.is_image,
                                                        "size_bytes": af.size_bytes,
                                                    })
                                                })
                                                .collect();
                                            let plan_json = turn.task_plan.map(|tp| {
                                                let steps: Vec<_> = tp
                                                    .steps
                                                    .into_iter()
                                                    .map(|s| {
                                                        serde_json::json!({
                                                            "title": s.title,
                                                            "status": s.status,
                                                        })
                                                    })
                                                    .collect();
                                                serde_json::json!({
                                                    "title": tp.title,
                                                    "done": tp.done,
                                                    "total": tp.total,
                                                    "steps": steps,
                                                })
                                            });
                                            let turn_subs: Vec<_> = turn
                                                .subagents
                                                .into_iter()
                                                .map(|(model, title, status)| {
                                                    serde_json::json!({
                                                        "model": model,
                                                        "title": orchestrator_runtime::coordination::clean_subagent_title(&title),
                                                        "status": status,
                                                    })
                                                })
                                                .collect();
                                            serde_json::json!({
                                                "id": turn.id,
                                                "user": turn.user,
                                                "text": turn.text,
                                                "thinking": turn.thinking,
                                                "model": turn.model,
                                                "provider": turn.provider,
                                                "status": turn.status,
                                                "error": turn.error,
                                                "steps": turn.steps,
                                                // Expose compact tool summaries only. Raw CLI output stays on host.
                                                "activity": turn.activity,
                                                "tokens": turn.tokens,
                                                "usage": {
                                                    "input": turn.usage_input,
                                                    "output": turn.usage_output,
                                                    "cache": turn.usage_cache,
                                                    "total": turn.tokens,
                                                },
                                                "attachments": turn.attachments,
                                                "attachment_files": att_files,
                                                "analyzed_files": analyzed,
                                                "modified_files": mods,
                                                "task_plan": plan_json,
                                                "subagents": turn_subs,
                                            })
                                        })
                                        .collect();
                                    let assistant = thread.assistant;
                                    // Extra keys are additive so older mobile builds keep working seamlessly.
                                    serde_json::json!({
                                        "id": thread.id,
                                        "title": thread.title,
                                        "assistant": assistant.as_ref().map(|b| b.display_name.as_str()),
                                        "assistant_order": assistant.as_ref().and_then(|b| b.order),
                                        "assistant_accent": assistant.as_ref().map(|b| format!("#{:06x}", b.accent_rgb)),
                                        "assistant_stride": assistant.as_ref().and_then(|b| b.pet_id.as_deref())
                                            .and_then(|id| desktop_pet::mobile_icon(id, "stride", 0)),
                                        "assistant_head": assistant.as_ref().and_then(|b| desktop_pet::mobile_icon(
                                            b.pet_id.as_deref().unwrap_or_default(), "head", b.accent_rgb,
                                        )),
                                        "assistant_gaze": assistant.as_ref().and_then(|b| b.pet_id.as_deref())
                                            .and_then(|id| desktop_pet::mobile_icon(id, "gaze", 0)),
                                        "assistant_icon": assistant.as_ref().and_then(|b| b.pet_id.as_deref().and_then(|id|
                                            desktop_pet::mobile_icon(id, b.pet_state, b.accent_rgb))),
                                        "pinned": thread.pinned,
                                        "project": thread.working_dir.file_name().and_then(|s| s.to_str()),
                                        "project_path": thread.working_dir.display().to_string(),
                                        "model": thread.model,
                                        "provider": thread.provider,
                                        "model_id": thread.model_id,
                                        "model_label": thread.model_label,
                                        "model_auto": thread.model_auto,
                                        "effort": thread.effort,
                                        "profile": thread.profile,
                                        "running": thread.running,
                                        "needs_attention": thread.needs_attention,
                                        "queued": thread.queued,
                                        "turns": turns,
                                    })
                                })
                                .collect();
                            let projects: Vec<_> = project_dirs
                                .into_iter()
                                .map(|dir| {
                                    serde_json::json!({
                                        "name": dir.file_name().map(|n| n.to_string_lossy().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| dir.display().to_string()),
                                        "path": dir.display().to_string(),
                                    })
                                })
                                .collect();
                            let host = orchestrator_runtime::remote_client::this_device_label();
                            let models: Vec<_> = model_snaps
                                .into_iter()
                                .map(|m| {
                                    serde_json::json!({
                                        "id": m.id,
                                        "label": m.label,
                                        "kind": m.kind_display,
                                        "provider": m.provider,
                                        "free": m.is_free,
                                        "connected": true,
                                        "remaining_pct": m.remaining_pct,
                                        "efforts": m.efforts,
                                    })
                                })
                                .collect();
                            let quotas: Vec<_> = quota_snaps
                                .into_iter()
                                .map(|(name, rem)| {
                                    serde_json::json!({ "name": name, "remaining_pct": rem })
                                })
                                .collect();
                            let spaces_json: Vec<_> = space_snaps
                                .into_iter()
                                .map(|(id, name, icon, mode)| {
                                    serde_json::json!({
                                        "id": id,
                                        "name": name,
                                        "icon": icon,
                                        "mode": mode,
                                    })
                                })
                                .collect();
                            let payload = serde_json::json!({
                                "active": active,
                                "host": host,
                                "simple_mode": simple_mode,
                                "active_space_id": active_space_id,
                                "spaces": spaces_json,
                                "assistant_editor": true,
                                "theme": {
                                    "id": theme_id,
                                    "monochrome_accent": theme_monochrome_accent,
                                    "high_contrast": theme_high_contrast,
                                    "glass": theme_glass,
                                    "glass_opacity_pct": theme_glass_opacity_pct,
                                    "wallpaper_rev": theme_wallpaper_rev,
                                },
                                "user_profile": {
                                    "display_name": prof_name,
                                    "account_email": prof_email,
                                    "avatar_data_url": user_profile.avatar_data_url(),
                                },
                                "cloud_auth": {
                                    "supabase_url": supabase_url,
                                    "supabase_key": supabase_key,
                                },
                                "threads": threads,
                                "projects": projects,
                                "models": models,
                                "quotas": quotas,
                                "resources": orchestrator_runtime::resource_guard::snapshot().label(),
                                "usage": usage_tips,
                                "pending_approvals": pending_approvals,
                            });
                            remote_bg.set_wallpaper_path(theme_wallpaper_path);
                            remote_bg.publish(payload);
                        })
                        .detach();
                }
            }
        }
    }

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
        if !self.coordinating() {
            self.command_result(crate::i18n::t("Enable Coordinator for AI compaction, or use /compact.",
                "Activa Coordinador para compactar con IA o usa /compact.").into(), cx);
            return;
        }
        let Some(thread) = self.active_thread_ref() else { return; };
        if thread.is_running() { self.command_result("Espera a que termine la respuesta para compactar.".into(), cx); return; }
        let cwd = thread.working_dir.clone();
        let context = thread.history_capsule(0, "").text;
        let prompt = format!("Genera un resumen de transición de hasta 600 tokens: objetivo, restricciones, archivos, decisiones, pruebas observadas y siguiente acción pendiente. No ejecutes herramientas ni cambies archivos. Conserva rutas y errores exactos.\n{context}");
        let (model, effort, _) = self.resolve_model_for_send("resume en pocas palabras", false);
        let mut spec = AgentLaunchSpec::new(model.kind, prompt, cwd.clone());
        (spec.model, spec.effort) = resolve_active_model(&model, effort);
        spec.lean_mcp = true;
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
