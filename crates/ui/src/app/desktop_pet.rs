// cockpit-size: Desktop pet window lifecycle, sprite resolution, approval review, and companion state sync share tightly coupled GPUI entity state.
use super::*;
use gpui::{AnyElement, WeakEntity};
use orchestrator_runtime::approvals::{ApprovalDecision, PendingApproval};
use orchestrator_runtime::assistant_bot::PersonalBotConfig;

use crate::i18n::t;
mod art;
pub(super) mod chat_manager;
#[cfg(any(test, target_os = "linux"))]
pub(super) mod embedded;
pub(super) mod native;
pub(super) mod nest_view;
mod placement;
pub(super) mod portal;
pub(super) mod presets;
mod stage;
pub(super) mod status;
pub(super) use art::{Playback as PetPlayback, beta_raster, clip as pet_clip, has_art, icon, picker, simple, tracking_with_pose};
pub(super) use nest_view::{NestRenderConfig, render_pet_nest};
pub(super) use status::live_state;

pub(super) const MEMORY_ICON_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5a3 3 0 1 0-5.997.125 4 4 0 0 0-2.526 5.77 4 4 0 0 0 .556 6.588A4 4 0 1 0 12 18Z"/><path d="M12 5a3 3 0 1 1 5.997.125 4 4 0 0 1 2.526 5.77 4 4 0 0 1-.556 6.588A4 4 0 1 1 12 18Z"/><path d="M15 13a4.5 4.5 0 0 1-3-4 4.5 4.5 0 0 1-3 4"/><path d="M12 18v-5"/></svg>"#;

pub(super) fn controls_memory_svg() -> &'static [u8] {
    MEMORY_ICON_SVG
}

mod thumbnail;
pub(super) use thumbnail::mobile_icon;

/// Resolves any assistant profile (including legacy saved pixel IDs or icon-only profiles)
/// to a smooth vector identifier (`beta:` by default, or the optional `simple:` / `glass:` styles).
pub(super) fn effective_pet_id(bot: &PersonalBotConfig) -> String {
    let accent = bot.accent_rgb_u32();
    if let Some(raw) = bot.pet_id() {
        if let Some(beta) = beta_raster::BetaDesign::parse(raw) {
            return beta.id();
        }
        if let Some(classic) = simple::Simple::parse(raw) {
            return classic.id();
        }
        return beta_raster::BetaDesign::fallback_flat(raw, accent).id();
    }
    beta_raster::BetaDesign::fallback_flat("", accent).id()
}

pub(super) fn play_sound_for_pet(
    owner: &WeakEntity<AgentCockpitApp>,
    thread: ThreadId,
    pet_id: &str,
    cue: orchestrator_runtime::ui_sounds::SoundCue,
    cx: &gpui::App,
) {
    let profile_id = owner
        .upgrade()
        .and_then(|o| o.read(cx).bot_profile_id_for_thread(thread))
        .unwrap_or(0);
    let shape = simple::Simple::parse(pet_id).map(|p| p.shape);
    orchestrator_runtime::ui_sounds::play_pet_shaped(cue, profile_id, shape);
}

// Icon-only or legacy profiles resolve to a smooth vector pet on the desktop.
// Compare the effective sprite so streamed tokens do not invalidate a collapsed pet.
fn same_desktop_pet(bot: &PersonalBotConfig, current: &str) -> bool {
    effective_pet_id(bot) == current
}

#[test]
fn icon_only_desktop_pet_only_changes_with_its_appearance() {
    let mut bot = PersonalBotConfig {
        pet_id: None,
        accent_hex: "#5984ff".into(),
        ..Default::default()
    };
    let current = "beta:0:0:5984ff";
    assert!(same_desktop_pet(&bot, current));
    assert!(!same_desktop_pet(&bot, "beta:0:1:5984ff"));
    assert!(!same_desktop_pet(&bot, "beta:2:0:5984ff"));
    bot.accent_hex = "#ffaabb".into();
    assert!(!same_desktop_pet(&bot, current));
    // Legacy pixel IDs upgrade cleanly to Flat Glyphs vector pets.
    bot.pet_id = Some("rana".into());
    assert!(!same_desktop_pet(&bot, current));
    assert!(orchestrator_core::pet_beta::BetaPet::parse(&effective_pet_id(&bot)).is_some());
    // Explicit Classic and Dark Glass options remain preserved verbatim.
    bot.pet_id = Some("simple:4:1:f56ba8".into());
    assert_eq!(effective_pet_id(&bot), "simple:4:1:f56ba8");
    bot.pet_id = Some("glass:0:0:15bfa7".into());
    assert_eq!(effective_pet_id(&bot), "glass:0:0:15bfa7");
}

#[allow(dead_code)]
pub(super) fn state(thread: Option<&ChatThread>, approval: bool) -> &'static str {
    if approval {
        return "permission";
    }
    match thread.and_then(ChatThread::status) {
        Some(AgentStatus::Thinking) => "thinking",
        Some(AgentStatus::Waiting) => "permission",
        Some(AgentStatus::Error) => "error",
        Some(AgentStatus::Completed) => "done",
        _ => "idle",
    }
}

#[cfg(test)]
#[test]
fn mobile_heads_keep_transparency() {
    for shape in 0..simple::SHAPES.len() {
        let id = format!("simple:{shape}:0:f56ba8");
        let png = mobile_icon(&id, "head", 0xf56ba8).unwrap();
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.decode(png).unwrap();
        let image = image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert_eq!(image.dimensions(), (128, 128));
        assert_eq!(image.get_pixel(0, 0)[3], 0);
    }
}

#[cfg(test)]
#[test]
fn mobile_gaze_matches_desktop_for_all_vector_shapes() {
    use base64::Engine;
    for id in [
        "simple:4:1:f56ba8",
        "simple:0:2:e7eaf7",
        "simple:12:0:5984ff",
        "simple:13:2:ffcb43",
        "simple:14:0:15b7f5",
        "simple:15:1:15bfa7",
    ] {
        let png = mobile_icon(id, "gaze", 0xf56ba8).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(&png).unwrap();
        let sheet = image::load_from_memory(&bytes).unwrap().into_rgba8();
        let side = sheet.width() / 5;
        assert_eq!(sheet.dimensions(), (side * 5, side * 2));
        let frame = |i: u32| {
            image::imageops::crop_imm(&sheet, i % 5 * side, i / 5 * side, side, side).to_image()
        };
        assert_ne!(frame(3), frame(5), "{id}");
        assert_ne!(frame(4), frame(9), "{id}");
        let idle = mobile_icon(id, "idle", 0xf56ba8).unwrap();
        let idle_bytes = base64::engine::general_purpose::STANDARD.decode(idle).unwrap();
        assert_eq!(
            frame(4),
            image::load_from_memory(&idle_bytes).unwrap().into_rgba8()
        );
        assert!(png.len() < 48000, "{id}: {} bytes", png.len());
    }
    assert!(mobile_icon("missing", "gaze", 0).is_none());
}

#[allow(dead_code)]
pub(super) fn avatar(
    id: Option<&str>,
    fallback: String,
    action: &'static str,
    mono: bool,
    side: f32,
) -> AnyElement {
    if let Some(image) = id.and_then(|id| art::clip(id, action, mono, side > 48.)) {
        gpui::img(image)
            .id((action, side as usize))
            .size(crate::readability::ui_px(side))
            .into_any_element()
    } else if fallback == "✦" {
        Icon::new(LucideIconName::Sparkles)
            .size(crate::readability::ui_px(side * 0.54))
            .into_any_element()
    } else {
        div().child(fallback).into_any_element()
    }
}

pub(super) struct Binding {
    pub(super) view: WeakEntity<DesktopPet>,
    handle: gpui::AnyWindowHandle,
    slot: usize,
}

pub(super) struct PetLiveVoiceSnap {
    pub active: bool,
    pub dive_in: bool,
    pub state: orchestrator_runtime::live_voice::LiveVoiceState,
    pub mic_active: bool,
    pub output_transcript: String,
    pub notice: Option<String>,
    pub error: Option<String>,
    pub pending_confirm: Option<String>,
    pub paused_by_user: bool,
}

pub(super) struct DesktopPet {
    owner: WeakEntity<AgentCockpitApp>,
    main: gpui::AnyWindowHandle,
    profile: u64,
    thread: ThreadId,
    pet: String,
    name: String,
    last_state: (&'static str, bool),
    last_live_voice: (bool, orchestrator_runtime::live_voice::LiveVoiceState, usize),
    input: Entity<InputState>,
    notice: Option<String>,
    reviewing: Option<PendingApproval>,
    voice_recorder: Option<orchestrator_runtime::voice::VoiceRecorder>,
    voice_base_draft: String,
    voice_busy: bool,
    _slot: Option<placement::Slot>,
    preference: placement::Preference,
    stage: stage::Stage,
}

impl AgentCockpitApp {
    #[cfg(target_os = "linux")]
    pub(super) fn hide_embedded_pet(&mut self, profile: u64, cx: &mut Context<Self>) {
        if !self.embedded_profiles.remove(&profile) { return; }
        if self.embedded_profiles.is_empty() {
            self.embedded_pet = None;
        }
        let data = orchestrator_runtime::skills::app_data_dir();
        if let Err(error) = placement::Preference::new(Some(&data), "cockpit", profile).forget() {
            self.bot_notice = Some(error.to_string());
        }
        if !cx.reduce_motion() {
            portal::mark_arrived(profile, cx);
        }
        cx.notify();
    }

    #[cfg(target_os = "linux")]
    pub(super) fn embedded_pet_view(&self) -> Option<AnyElement> {
        let player = self.embedded_pet.clone()?;
        if !self.pending_approvals.is_empty() {
            player.borrow_mut().suspend();
            return None;
        }
        let ids: Vec<_> = self.assistant_bots.iter()
            .filter(|bot| bot.enabled && self.embedded_profiles.contains(&bot.profile_id))
            .map(|bot| {
                let pet_id = effective_pet_id(bot);
                let thread_info = self
                    .threads
                    .iter()
                    .find(|th| {
                        th.is_assistant_bot
                            && !th.is_trashed()
                            && self
                                .bot_for_thread(th.id)
                                .is_some_and(|b| b.profile_id == bot.profile_id)
                    })
                    .map(|th| (th.id, th.status(), th.is_running()));
                (bot.profile_id, pet_id, thread_info)
            })
            .collect();
        if ids.is_empty() {
            player.borrow_mut().suspend();
            return None;
        }
        Some(embedded::overlay(player, ids, self.theme_monochrome_accent).into_any_element())
    }

    pub(super) fn restore_companions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let data = orchestrator_runtime::skills::app_data_dir();
        let ids: Vec<_> = self.threads.iter()
            .filter(|th| th.is_assistant_bot && !th.archived && !th.is_trashed())
            .filter_map(|th| self.bot_for_thread(th.id).filter(|bot| bot.enabled)
                .map(|bot| (bot.profile_id, th.id)))
            .collect();
        for (profile, tid) in ids {
            if placement::Preference::new(Some(&data), "cockpit", profile).saved().is_some() {
                self.open_companion(profile, Some(tid), window, cx);
            }
        }
    }

    pub(super) fn show_saved_pet(&mut self, profile: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.open_companion(profile, None, window, cx);
    }

    pub(super) fn is_companion_visible(&self, profile: u64, thread_id: Option<ThreadId>) -> bool {
        if self.dive_in.is_hud_alive() && profile == self.assistant_bots.primary.profile_id {
            return true;
        }
        #[cfg(target_os = "linux")]
        if self.embedded_profiles.contains(&profile) {
            return true;
        }
        let _ = profile;
        if let Some(tid) = thread_id {
            return self
                .desktop_pets
                .get(&tid)
                .is_some_and(|b| b.view.upgrade().is_some());
        }
        self.desktop_pets.iter().any(|(tid, b)| {
            b.view.upgrade().is_some()
                && self
                    .bot_for_thread(*tid)
                    .is_some_and(|bot| bot.profile_id == profile)
        })
    }

    pub(super) fn toggle_companion(
        &mut self,
        profile: u64,
        thread_id: Option<ThreadId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(target_os = "linux")]
        if self.embedded_profiles.contains(&profile) {
            self.play_pet_profile_sound(profile, orchestrator_runtime::ui_sounds::SoundCue::PetHide);
            self.hide_embedded_pet(profile, cx);
            return;
        }
        self.desktop_pets
            .retain(|_, binding| binding.view.upgrade().is_some());
        let existing_tid = thread_id.filter(|tid| self.desktop_pets.contains_key(tid)).or_else(|| {
            self.desktop_pets.keys().copied().find(|tid| {
                self.bot_for_thread(*tid)
                    .is_some_and(|bot| bot.profile_id == profile)
            })
        });
        if let Some(tid) = existing_tid
            && let Some(binding) = self.desktop_pets.get(&tid)
        {
            let handle = binding.handle;
            let view = binding.view.clone();
            let already_returning = view
                .upgrade()
                .is_some_and(|pet| pet.read(cx).stage.is_returning());
            if already_returning {
                // Rapid click while flying home: reverse smoothly and pop right back out.
                self.play_pet_profile_sound(profile, orchestrator_runtime::ui_sounds::SoundCue::PetAppear);
                let nest_spawn = portal::nest_rect_in_window(profile, window, cx);
                let data = orchestrator_runtime::skills::app_data_dir();
                let _ = placement::Preference::new(Some(&data), "cockpit", profile).remember(false);
                if !cx.reduce_motion() {
                    portal::begin_launch(profile, cx);
                }
                let reduced = cx.reduce_motion();
                window.defer(cx, move |main_w, cx| {
                    let area = main_w.display(cx).map(|d| d.visible_bounds()).unwrap_or_else(|| main_w.bounds());
                    let _ = cx.update_window(handle, |_, pet_w, cx| {
                        let _ = view.update(cx, |pet, cx| {
                            pet.cancel_return_and_relaunch(nest_spawn.map(|(_, r)| r), area, reduced, pet_w, cx);
                        });
                    });
                });
                cx.notify();
                return;
            }
            self.play_pet_profile_sound(profile, orchestrator_runtime::ui_sounds::SoundCue::PetHide);
            if cx.reduce_motion() {
                self.desktop_pets.remove(&tid);
                portal::clear_anim(profile, cx);
                let data = orchestrator_runtime::skills::app_data_dir();
                if let Err(error) = placement::Preference::new(Some(&data), "cockpit", profile).forget() {
                    self.bot_notice = Some(error.to_string());
                }
                window.defer(cx, move |_, cx| {
                    let _ = cx.update_window(handle, |_, window, _| window.remove_window());
                });
                cx.notify();
                return;
            }
            window.defer(cx, move |_, cx| {
                let updated = cx.update_window(handle, |_, pet_w, cx| {
                    let _ = view.update(cx, |pet, cx| pet.begin_return_to_nest(pet_w, cx));
                });
                if updated.is_err() {
                    portal::mark_arrived(profile, cx);
                }
            });
            cx.notify();
            return;
        }
        self.play_pet_profile_sound(profile, orchestrator_runtime::ui_sounds::SoundCue::PetAppear);
        self.open_companion(profile, thread_id, window, cx);
    }

    /// Syncs the 3 independent toggleable pet presets into `active_preset_instructions`
    /// so every assistant turn receives concise role guidance immediately.
    pub(super) fn sync_pet_preset_instructions(&mut self, target_thread: Option<ThreadId>, cx: &mut Context<Self>) {
        let state = presets::current_presets(cx);
        let next_id = state.active_id_tag();
        let next_instr = state.prompt_guidance();
        let changed = self.active_preset_instructions != next_instr;
        if next_id.is_some() {
            self.active_preset_id = next_id;
            self.active_preset_instructions = next_instr;
        } else if self
            .active_preset_id
            .as_deref()
            .is_some_and(|id| id.starts_with("pet:"))
        {
            self.active_preset_id = None;
            self.active_preset_instructions = None;
        }
        if changed {
            let tid = target_thread.or(self.active_thread);
            if let Some(tid) = tid
                && let Some(th) = self.threads.iter_mut().find(|t| t.id == tid && t.is_assistant_bot)
            {
                th.cli_sessions = [None, None, None, None];
                th.compact_pending = !th.turns.is_empty();
            }
        }
    }

    pub(super) fn play_pet_profile_sound(
        &self,
        profile: u64,
        cue: orchestrator_runtime::ui_sounds::SoundCue,
    ) {
        let shape = self
            .assistant_bots
            .iter()
            .find(|bot| bot.profile_id == profile)
            .and_then(|bot| simple::Simple::parse(&effective_pet_id(bot)).map(|p| p.shape));
        orchestrator_runtime::ui_sounds::play_pet_shaped(cue, profile, shape);
    }

    pub(super) fn toggle_pet_preset(
        &mut self,
        preset: presets::PetPreset,
        target_thread: Option<ThreadId>,
        cx: &mut Context<Self>,
    ) {
        presets::toggle_global_preset(preset, cx);
        self.sync_pet_preset_instructions(target_thread, cx);
        let profile = target_thread
            .or(self.active_thread)
            .and_then(|tid| self.bot_profile_id_for_thread(tid))
            .unwrap_or(0);
        self.play_pet_profile_sound(profile, orchestrator_runtime::ui_sounds::SoundCue::PetPreset);
        cx.notify();
    }

    fn open_companion(&mut self, profile: u64, restored: Option<ThreadId>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = self.assistant_bots.iter().find(|bot| bot.profile_id == profile && bot.enabled)
            else { return };
        let pet = effective_pet_id(config);
        let name = config.display_name().to_owned();
        #[cfg(target_os = "linux")]
        if matches!(
            raw_window_handle::HasWindowHandle::window_handle(window)
                .ok().map(|h| h.as_raw()),
            Some(raw_window_handle::RawWindowHandle::Wayland(_))
        ) {
            if self.embedded_profiles.insert(profile) && restored.is_none() {
                let data = orchestrator_runtime::skills::app_data_dir();
                let pref = placement::Preference::new(Some(&data), "cockpit", profile);
                if pref.saved().is_none() && let Err(error) = pref.remember(false) {
                    self.bot_notice = Some(error.to_string());
                }
                if !cx.reduce_motion() {
                    portal::begin_launch(profile, cx);
                }
            }
            self.embedded_pet.get_or_insert_with(Default::default);
            cx.notify();
            return;
        }
        // A restart must never unarchive a conversation or create a new one.
        let Some(thread) = restored.or_else(|| self.ensure_bot_thread(profile)) else { return };
        self.desktop_pets
            .retain(|_, binding| binding.view.upgrade().is_some());
        if let Some(binding) = self.desktop_pets.get(&thread) {
            let handle = binding.handle;
            window.defer(cx, move |_, cx| {
                let _ = cx.update_window(handle, |_, window, _| window.activate());
            });
            return;
        }
        let animate_launch = restored.is_none() && !cx.reduce_motion();
        let nest_spawn = animate_launch
            .then(|| portal::nest_rect_in_window(profile, window, cx))
            .flatten();
        if animate_launch {
            portal::begin_launch(profile, cx);
            orchestrator_runtime::ui_sounds::play_pet(
                orchestrator_runtime::ui_sounds::SoundCue::PetChirp,
                profile,
            );
        }
        let owner = cx.entity();
        let main = window.window_handle();
        window.defer(cx, move |window, cx| {
            let pets = &owner.read(cx).desktop_pets;
            if pets.get(&thread).is_some_and(|b| b.view.upgrade().is_some()) { return; }
            let app = owner.read(cx);
            if !app.bot_for_thread(thread).is_some_and(|bot| bot.profile_id == profile && bot.enabled)
                || !app.threads.iter().any(|item| item.id == thread && !item.is_trashed()) { return; }
            if restored.is_none() { app.save_workspace_snapshot(); }
            let fallback = (0..).find(|i| !pets.values().any(|binding| binding.slot == *i)).unwrap_or_default();
            let data = orchestrator_runtime::skills::app_data_dir();
            let (slot, lease) = placement::reserve(Some(&data), fallback);
            let preference = placement::Preference::new(Some(&data), "cockpit", profile);
            let pinned = preference.saved().unwrap_or(false);
            let area = window
                .display(cx)
                .or_else(|| cx.displays().into_iter().next())
                .map(|d| d.visible_bounds())
                .unwrap_or_else(|| window.bounds());
            let (spawn_override, launch_flight) = if let Some((_, nest_rect)) = nest_spawn {
                let side = px(96.);
                let from = stage::clamp_inside(
                    gpui::Bounds::centered_at(nest_rect.center(), gpui::size(side, side)),
                    area,
                );
                let to = portal::launch_target(nest_rect, area, side);
                (Some(from), Some(portal::StageFlight::launch(from, to, false, 1.0)))
            } else {
                (None, None)
            };
            let options = stage::options_at(window, cx, slot, spawn_override);
            let mut view = None;
            let result = cx.open_window(options, |window, cx| {
                native::setup(window);
                let input =
                    cx.new(|cx| InputState::new(window, cx).placeholder(t("Message…", "Mensaje…")));
                let panel = cx.new(|cx: &mut Context<DesktopPet>| {
                    DesktopPet::start(window, main, cx);
                    cx.observe(&owner, |this, owner, cx| {
                        let app = owner.read(cx);
                        let pending = !app.pending_approvals.is_empty();
                        let thread = app.threads.iter().find(|t| t.id == this.thread && !t.is_trashed());
                        let lv = (
                            app.live_voice.is_active(),
                            app.live_voice.state,
                            app.live_voice.output_transcript.len(),
                        );
                        // A collapsed pet does not render the streamed transcript.
                        if this.stage.open || this.reviewing.is_some() || thread.is_none()
                            || this.last_state != (live_state(cx, thread, pending), pending)
                            || this.last_live_voice != lv
                            || app.bot_for_thread(this.thread).is_none_or(|bot|
                                !bot.enabled || bot.display_name() != this.name || !same_desktop_pet(bot, &this.pet))
                        {
                            cx.notify();
                        }
                    }).detach();
                    cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::PressEnter { .. }) {
                            this.send(window, cx);
                        }
                    })
                    .detach();
                    DesktopPet {
                        owner: owner.downgrade(),
                        main,
                        profile,
                        thread,
                        pet,
                        name,
                        last_state: ("idle", false),
                        last_live_voice: (false, orchestrator_runtime::live_voice::LiveVoiceState::Disconnected, 0),
                        input,
                        notice: None,
                        reviewing: None,
                        voice_recorder: None,
                        voice_base_draft: String::new(),
                        voice_busy: false,
                        _slot: lease,
                        preference,
                        stage: stage::Stage::with_launch(pinned, launch_flight),
                    }
                });
                view = Some(panel.downgrade());
                cx.new(|cx| {
                    gpui_kit::base::Root::new(panel, window, cx).bg(gpui::transparent_black())
                })
            });
            owner.update(cx, |app, cx| {
                match (result, view) {
                    (Ok(handle), Some(view)) => {
                        app.desktop_pets.insert(
                            thread,
                            Binding {
                                view,
                                handle: handle.into(),
                                slot,
                            },
                        );
                        if restored.is_none() { app.active_modal = None; }
                        if let Err(error) = placement::Preference::new(Some(&data), "cockpit", profile).remember(pinned) {
                            app.bot_notice = Some(error.to_string());
                        }
                    }
                    (Err(error), _) => {
                        orchestrator_runtime::incident_inbox::pet_window_failed();
                        if restored.is_none() { app.open_bot_editor(Some(profile), window, cx); }
                        app.bot_notice = Some(error.to_string());
                    }
                    _ => {}
                }
                cx.notify();
            });
        });
    }

    fn pet_message(
        &mut self,
        id: ThreadId,
        text: String,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(profile_id) = self
            .bot_for_thread(id)
            .filter(|bot| bot.enabled)
            .map(|bot| bot.profile_id)
        else {
            return Err(t("Assistant unavailable", "Asistente no disponible").into());
        };
        chat_manager::clear_pet_notice(cx, id);
        // Apply any active independent pet presets before dispatching!
        self.sync_pet_preset_instructions(Some(id), cx);
        let models = self.available_models();
        let thread = self
            .threads
            .iter_mut()
            .find(|item| item.id == id && !item.is_trashed() && !item.archived)
            .ok_or_else(|| t("Chat unavailable", "Chat no disponible").to_owned())?;
        let model = thread
            .model_index(&models)
            .and_then(|index| models.get(index))
            .ok_or_else(|| {
                t(
                    "Select a model in the chat",
                    "Selecciona un modelo en el chat",
                )
                .to_owned()
            })?;
        let enqueue = thread.should_enqueue_message();
        thread.queued_prompts.push(QueuedPrompt {
            text,
            attachments: Vec::new(),
            model_kind: model.kind,
            model_id: model.id.clone(),
            model_label: model.label.to_string(),
            effort: None,
            routing_reason: None,
        });
        if !enqueue {
            self.play_pet_profile_sound(
                profile_id,
                orchestrator_runtime::ui_sounds::SoundCue::PetChirp,
            );
            self.pop_and_run_next_queued(id, cx);
        }
        self.save_workspace_snapshot();
        cx.notify();
        Ok(())
    }
}

impl DesktopPet {
    pub(super) fn step_portal_flight(
        &mut self,
        now: std::time::Instant,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let flight = self.stage.flight?;
        let sample = flight.sample_at(now);
        self.stage.flight_visuals = Some((sample.scale, sample.opacity));
        portal::place_flight(w, &sample, flight.global, cx);
        if !sample.done {
            self.stage.on_flight_tick();
            cx.notify();
            return Some(16);
        }
        self.stage.flight = None;
        self.stage.flight_visuals = None;
        match flight.kind {
            portal::FlightKind::Launch => {
                self.stage.finish_launch_hop(flight.going_right(), w, cx, now);
                cx.notify();
                Some(16)
            }
            portal::FlightKind::Return { profile, thread } => {
                let _ = self.owner.update(cx, |app, cx| {
                    app.desktop_pets.remove(&thread);
                    cx.notify();
                });
                portal::mark_arrived(profile, cx);
                orchestrator_runtime::ui_sounds::play_pet(
                    orchestrator_runtime::ui_sounds::SoundCue::PetReact,
                    profile,
                );
                w.remove_window();
                Some(60)
            }
        }
    }

    pub(super) fn begin_return_to_nest(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.stage.is_returning() {
            return;
        }
        self.voice_recorder = None;
        if let Err(error) = self.preference.forget() {
            self.notice = Some(error.to_string());
            cx.notify();
            return;
        }
        if cx.reduce_motion() {
            let thread = self.thread;
            let _ = self.owner.update(cx, |app, cx| {
                app.desktop_pets.remove(&thread);
                cx.notify();
            });
            portal::clear_anim(self.profile, cx);
            w.remove_window();
            return;
        }
        portal::begin_return(self.profile, cx);
        self.stage.begin_return_flight(self.profile, self.thread, w, self.main, cx);
        w.blur(cx);
        cx.notify();
    }

    pub(super) fn cancel_return_and_relaunch(
        &mut self,
        nest_rect: Option<gpui::Bounds<gpui::Pixels>>,
        area: gpui::Bounds<gpui::Pixels>,
        reduced: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stage.flight = None;
        self.stage.flight_visuals = None;
        if !reduced && let Some(nest) = nest_rect {
            let from = w.bounds();
            let to = portal::launch_target(nest, area, px(96.));
            self.stage.flight = Some(portal::StageFlight::launch(from, to, false, 1.0));
        }
        cx.notify();
    }

    pub(super) fn toggle_voice_recording(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.voice_busy {
            return;
        }
        if let Some(rec) = self.voice_recorder.take() {
            self.voice_busy = true;
            self.notice = None;
            let base_draft = std::mem::take(&mut self.voice_base_draft);
            cx.notify();
            let (proxy, fast_reflexes, pc_control) = self
                .owner
                .upgrade()
                .map(|o| {
                    let app = o.read(cx);
                    (
                        app.vpn_proxy().map(str::to_string),
                        app.live_voice.config.voice_fast_reflexes,
                        app.pc_control,
                    )
                })
                .unwrap_or((None, false, false));
            let task = cx.background_spawn(async move {
                orchestrator_runtime::voice::stop_and_transcribe(rec, proxy.as_deref())
            });
            let input = self.input.clone();
            cx.spawn_in(w, async move |weak, cx| {
                let res = task.await;
                let _ = weak.update_in(cx, |this, window, cx| {
                    this.voice_busy = false;
                    match res {
                        Ok(text) => {
                            if base_draft.trim().is_empty()
                                && fast_reflexes
                                && let Some(reflex) = orchestrator_runtime::voice::execute_quick_voice_command(&text, pc_control)
                            {
                                input.update(cx, |inp, cx| {
                                    inp.set_value(String::new(), window, cx);
                                });
                                this.notice = Some(match reflex {
                                    Ok(msg) => format!("🎙 {text} → {msg}"),
                                    Err(err) => err,
                                });
                                cx.notify();
                                return;
                            }
                            let merged = orchestrator_runtime::voice::merge_voice_draft(&base_draft, &text);
                            input.update(cx, |inp, cx| {
                                inp.set_value(merged, window, cx);
                                inp.focus(window, cx);
                            });
                        }
                        Err(err) => {
                            if input.read(cx).value().trim().is_empty() && !base_draft.is_empty() {
                                input.update(cx, |inp, cx| {
                                    inp.set_value(base_draft, window, cx);
                                });
                            }
                            this.notice = Some(err);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        let base_draft = self.input.read(cx).value().to_string();
        let prefer_es = self
            .owner
            .upgrade()
            .is_none_or(|o| o.read(cx).ui_language == crate::i18n::UiLanguage::Es);
        match orchestrator_runtime::voice::VoiceRecorder::start_with_language(prefer_es) {
            Ok(rec) => {
                self.voice_recorder = Some(rec);
                self.voice_base_draft = base_draft.clone();
                self.notice = None;
                let input = self.input.clone();
                input.update(cx, |inp, cx| inp.focus(w, cx));
                cx.spawn_in(w, async move |weak, cx| {
                    let mut last_rev = 0u64;
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(50))
                            .await;
                        let mut keep_going = false;
                        let _ = weak.update_in(cx, |this, window, cx| {
                            let Some(rec) = this.voice_recorder.as_ref() else {
                                return;
                            };
                            keep_going = true;
                            let (rev, spoken) = rec.live_snapshot();
                            if rev != last_rev && !spoken.is_empty() {
                                last_rev = rev;
                                let merged = orchestrator_runtime::voice::merge_voice_draft(&base_draft, &spoken);
                                input.update(cx, |inp, cx| {
                                    inp.set_value(merged, window, cx);
                                });
                                cx.notify();
                            }
                        });
                        if !keep_going {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                self.notice = Some(err);
            }
        }
        cx.notify();
    }

    pub(super) fn toggle_live_voice(&mut self, cx: &mut Context<Self>) {
        let thread = self.thread;
        let opened_modal = self
            .owner
            .update(cx, |app, cx| app.toggle_live_voice_for_thread(Some(thread), cx))
            .unwrap_or(false);
        if opened_modal {
            let _ = cx.update_window(self.main, |_, window, _| window.activate());
        }
        cx.notify();
    }

    pub(super) fn toggle_dive_in(&mut self, cx: &mut Context<Self>) {
        let thread = self.thread;
        let opened_modal = self
            .owner
            .update(cx, |app, cx| app.toggle_dive_in_for_thread(Some(thread), cx))
            .unwrap_or(false);
        if opened_modal {
            let _ = cx.update_window(self.main, |_, window, _| window.activate());
        }
        cx.notify();
    }

    pub(super) fn resume_dive_in(&mut self, cx: &mut Context<Self>) {
        let _ = self
            .owner
            .update(cx, |app, cx| app.resume_dive_in_after_pause(cx));
        cx.notify();
    }

    pub(super) fn toggle_live_voice_mic(&mut self, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |app, cx| {
            if app.dive_in.is_active() {
                app.toggle_dive_in_mic(cx);
            } else {
                app.toggle_live_voice_mic(cx);
            }
        });
        cx.notify();
    }

    pub(super) fn play_sound(
        &self,
        cue: orchestrator_runtime::ui_sounds::SoundCue,
        cx: &gpui::App,
    ) {
        play_sound_for_pet(&self.owner, self.thread, &self.pet, cue, cx);
    }

    fn visit(&mut self, cx: &mut Context<Self>) {
        self.reviewing = self
            .owner
            .upgrade()
            .and_then(|o| o.read(cx).pending_approvals.first().cloned());
        if self.reviewing.is_none() {
            self.open_chat(cx);
        }
        cx.notify();
    }

    fn open_memory(&self, cx: &mut Context<Self>) {
        let _ = cx.update_window(self.main, |_, window, cx| {
            let _ = self.owner.update(cx, |app, cx| {
                if let Some(profile) = app.bot_for_thread(self.thread).map(|b| b.profile_id) {
                    app.open_bot_memory_modal(profile, window, cx);
                    window.activate();
                }
            });
        });
    }

    fn toggle_preset(&mut self, preset: presets::PetPreset, cx: &mut Context<Self>) {
        let thread = self.thread;
        let _ = self.owner.update(cx, |app, cx| {
            app.toggle_pet_preset(preset, Some(thread), cx);
        });
        cx.notify();
    }

    fn decide(
        &mut self,
        request: &PendingApproval,
        decision: ApprovalDecision,
        cx: &mut Context<Self>,
    ) {
        let _ = self.owner.update(cx, |app, cx| {
            if app.pending_approvals.contains(request) {
                app.resolve_pending_approval(request.id.clone(), decision, cx);
            }
        });
        self.reviewing = None;
        cx.notify();
    }

    fn review(&self, request: &PendingApproval, cx: &mut Context<Self>) -> AnyElement {
        let allow = request.clone();
        let deny = request.clone();
        v_flex()
            .size_full()
            .p_3()
            .gap_2()
            .text_xs()
            .rounded(crate::theme::radius::panel())
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(format!(
                "{} · {} · {}",
                t("Global permission", "Permiso global"),
                request.engine,
                request.risk.label()
            ))
            .child(
                div()
                    .id("request-detail")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(format!(
                        "{}\n{}\n\n{}",
                        request.working_dir, request.reason, request.command
                    )),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("back")
                            .small()
                            .rounded_full()
                            .label(crate::i18n::t("Back", "Volver"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reviewing = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("deny")
                            .small()
                            .rounded_full()
                            .label(crate::i18n::t("Reject", "Rechazar"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.decide(&deny, ApprovalDecision::Deny, cx);
                            })),
                    )
                    .child(
                        Button::new("allow")
                            .small()
                            .primary()
                            .rounded_full()
                            .label(crate::i18n::t("Allow once", "Permitir una vez"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.decide(&allow, ApprovalDecision::AllowOnce, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reviewing.is_some() {
            return;
        }
        let text = self.input.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let result = self
            .owner
            .update(cx, |app, cx| app.pet_message(self.thread, text, cx));
        self.notice = match result {
            Ok(Ok(())) => {
                self.input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                None
            }
            Ok(Err(error)) => Some(error),
            Err(_) => Some(t("Cockpit closed", "Cockpit cerrado").into()),
        };
        cx.notify();
    }

    fn open_chat(&self, cx: &mut Context<Self>) {
        let _ = cx.update_window(self.main, |_, window, cx| {
            let _ = self.owner.update(cx, |app, cx| {
                if app
                    .threads
                    .iter()
                    .any(|item| item.id == self.thread && !item.is_trashed())
                {
                    app.switch_to_thread(self.thread, window, cx);
                }
                window.activate();
            });
        });
    }
}

impl Render for DesktopPet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::readability::apply(window);
        let Some(owner) = self.owner.upgrade() else {
            window.remove_window();
            return div().into_any_element();
        };
        let app = owner.read(cx);
        let thread = app
            .threads
            .iter()
            .find(|item| item.id == self.thread && !item.is_trashed());
        let Some(bot) = app
            .bot_for_thread(self.thread)
            .filter(|bot| thread.is_some() && bot.enabled)
        else {
            window.remove_window();
            return div().into_any_element();
        };
        let memory_count = bot.memory_notes.len();
        let english = app.ui_language.code() == "en";
        if self.name != bot.display_name() {
            self.name = bot.display_name().to_owned();
        }
        if !same_desktop_pet(bot, &self.pet) {
            self.pet = effective_pet_id(bot);
        }
        if let Some(request) = &self.reviewing {
            if app.pending_approvals.contains(request) {
                return self.review(request, cx);
            }
            self.reviewing = None;
        }
        let global = !app.pending_approvals.is_empty();
        let dive_in_on = app.dive_in.is_active();
        let (pending_confirm, paused_by_user) = if dive_in_on {
            // Avoid synchronous `pc_control_state.json` disk reads on every 60 FPS frame.
            thread_local! {
                static PC_OVERLAY_SNAP: std::cell::RefCell<
                    Option<(std::time::Instant, Option<String>, bool)>,
                > = const { std::cell::RefCell::new(None) };
            }
            let now = std::time::Instant::now();
            PC_OVERLAY_SNAP.with(|cell| {
                if let Some((at, ref confirm, paused)) = *cell.borrow()
                    && now.saturating_duration_since(at) < Duration::from_millis(150)
                {
                    return (confirm.clone(), paused);
                }
                let confirm = orchestrator_runtime::pc_overlay::pending_confirmation()
                    .map(|g| g.summary);
                let ov = orchestrator_runtime::pc_overlay::load_state();
                let paused = ov.paused_by_user || ov.aborted;
                *cell.borrow_mut() = Some((now, confirm.clone(), paused));
                (confirm, paused)
            })
        } else {
            (None, false)
        };
        let dive_active = app.dive_in.is_active();
        let live_voice = if dive_active {
            PetLiveVoiceSnap {
                active: true,
                dive_in: true,
                state: app.dive_in.state,
                mic_active: app.dive_in.mic_active,
                output_transcript: String::new(),
                notice: app.dive_in.notice.clone(),
                error: app.dive_in.error.clone(),
                pending_confirm,
                paused_by_user,
            }
        } else {
            PetLiveVoiceSnap {
                active: app.live_voice.is_active(),
                dive_in: false,
                state: app.live_voice.state,
                mic_active: app.live_voice.mic_active,
                output_transcript: app.live_voice.output_transcript.clone(),
                notice: app.live_voice.notice.clone(),
                error: app.live_voice.error.clone(),
                pending_confirm,
                paused_by_user,
            }
        };
        self.last_live_voice = (
            live_voice.active,
            live_voice.state,
            live_voice.output_transcript.len(),
        );
        let raw_action = live_state(cx, thread, global);
        let action = if !global && live_voice.active {
            match live_voice.state {
                orchestrator_runtime::live_voice::LiveVoiceState::Speaking => "greet",
                orchestrator_runtime::live_voice::LiveVoiceState::Connecting
                | orchestrator_runtime::live_voice::LiveVoiceState::ExecutingTool => "thinking",
                _ => raw_action,
            }
        } else {
            raw_action
        };
        self.last_state = (raw_action, global);
        let mono = app.theme_monochrome_accent;
        let accent = if mono {
            cx.theme().muted_foreground
        } else {
            gpui::rgb_to_hsla(rgb(bot.accent_rgb_u32()))
        };
        // A closed pet only needs the pose, even when the last response is very long.
        if !self.stage.open {
            return self.render_stage(
                action,
                mono,
                accent,
                String::new(),
                global,
                memory_count,
                english,
                &live_voice,
                window,
                cx,
            );
        }
        // CRITICAL: The floating pet card shows ONLY the single latest assistant response —
        // never the full chat history (full history belongs exclusively in the main chat).
        let latest_reply = thread
            .and_then(|item| item.turns.iter().rev().find(|turn| !turn.is_user))
            .map(|turn| {
                if turn.error_text.is_some() {
                    crate::i18n::t(
                        "Open chat to review the error and retry.",
                        "Abre el chat para revisar el error y reintentar.",
                    )
                } else if turn.markdown_text.trim().is_empty() && action == "thinking" {
                    crate::i18n::t("Thinking…", "Pensando…")
                } else {
                    turn.markdown_text.as_str()
                }
            })
            .unwrap_or_else(|| {
                if action == "thinking" {
                    crate::i18n::t("Thinking…", "Pensando…")
                } else {
                    crate::i18n::t(
                        "Ask me to organize your day, draft a message or help with code.",
                        "Pídeme que organice tu día, redacte un mensaje o te ayude con código.",
                    )
                }
            });
        let managed_status = chat_manager::notice_for_pet(cx, self.thread);
        let message = if global {
            t(
                "Global permission request, unrelated to this chat.",
                "Permiso global pendiente, independiente del chat.",
            )
            .into()
        } else if live_voice.active && !live_voice.output_transcript.trim().is_empty() {
            clip_chars(live_voice.output_transcript.trim(), 2400)
        } else if live_voice.active
            && let Some(note) = live_voice.notice.as_deref().filter(|s| !s.trim().is_empty())
        {
            clip_chars(note, 2400)
        } else if let Some(err) = live_voice.error.as_deref().filter(|s| !s.trim().is_empty()) {
            clip_chars(err, 2400)
        } else if let Some(status) = managed_status {
            if action == "thinking" {
                status
            } else {
                clip_chars(&format!("{status}\n\n{latest_reply}"), 2400)
            }
        } else {
            clip_chars(latest_reply, 2400)
        };
        self.render_stage(
            action,
            mono,
            accent,
            message,
            global,
            memory_count,
            english,
            &live_voice,
            window,
            cx,
        )
    }
}
