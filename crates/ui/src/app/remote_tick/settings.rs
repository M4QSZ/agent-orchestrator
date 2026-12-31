use super::*;

impl AgentCockpitApp {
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
            if let Some(v) = patch.theme_warm_filter {
                self.theme_warm_filter = v;
            }
            if let Some(v) = patch.theme_warm_filter_pct {
                self.theme_warm_filter_pct = orchestrator_runtime::app_settings::clamp_warm_filter_pct(v);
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
            if let Some(v) = patch.sound_nav_ui {
                self.sound_nav_ui = v;
                sound_dirty = true;
            }
            if let Some(v) = patch.sound_pet_sfx {
                self.sound_pet_sfx = v;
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
            self.sync_live_voice_context(cx);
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
}
