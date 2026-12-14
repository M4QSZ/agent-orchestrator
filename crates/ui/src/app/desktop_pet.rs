use super::*;
use gpui::{AnyElement, WeakEntity};
use orchestrator_runtime::approvals::{ApprovalDecision, PendingApproval};
use orchestrator_runtime::assistant_bot::PersonalBotConfig;

use crate::i18n::t;
mod art;
#[cfg(any(test, target_os = "linux"))]
pub(super) mod embedded;
mod native;
mod placement;
mod stage;
pub(super) use art::{has_art, icon, picker, simple, tracking};
use art::{ART, META, clip, decode};

mod thumbnail;
pub(super) use thumbnail::mobile_icon;

// Icon-only profiles use Pit on the desktop. Compare the effective sprite
// so streamed tokens do not invalidate a collapsed pet with no saved ID.
fn same_desktop_pet(bot: &PersonalBotConfig, current: &str) -> bool {
    match bot.pet_id() {
        Some(id) => id == current,
        None => simple::Simple::parse(current).is_some_and(|pet| {
            pet.shape == 0 && pet.eyes == 0 && pet.color == bot.accent_rgb_u32()
        }),
    }
}

#[test]
fn icon_only_desktop_pet_only_changes_with_its_appearance() {
    let mut bot = PersonalBotConfig {
        pet_id: None,
        accent_hex: "#5984ff".into(),
        ..Default::default()
    };
    let current = "simple:0:0:5984ff";
    assert!(same_desktop_pet(&bot, current));
    assert!(!same_desktop_pet(&bot, "simple:0:1:5984ff"));
    assert!(!same_desktop_pet(&bot, "simple:2:0:5984ff"));
    assert!(!same_desktop_pet(&bot, "rana"));
    bot.accent_hex = "#ffaabb".into();
    assert!(!same_desktop_pet(&bot, current));
    bot.pet_id = Some("rana".into());
    assert!(!same_desktop_pet(&bot, current));
    assert!(same_desktop_pet(&bot, "rana"));
}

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
    for id in ART["pets"].as_object().unwrap().keys() {
        let png = mobile_icon(id, "head", 0xf56ba8).unwrap();
        let image = decode(&serde_json::Value::String(png)).unwrap();
        assert_eq!(image.dimensions(), (128, 128));
        assert_eq!(image.get_pixel(0, 0)[3], 0);
    }
}

#[cfg(test)]
#[test]
fn mobile_gaze_matches_desktop_and_keeps_legacy_images_available() {
    for id in ["simple:4:1:f56ba8", "rana", "robot", "simple:0:2:e7eaf7"] {
        let png = mobile_icon(id, "gaze", 0xf56ba8).unwrap();
        let sheet = decode(&serde_json::Value::String(png.clone())).unwrap();
        let side = sheet.width() / 5;
        assert_eq!(sheet.dimensions(), (side * 5, side * 2));
        let frame = |i: u32| image::imageops::crop_imm(
            &sheet, i % 5 * side, i / 5 * side, side, side
        ).to_image();
        assert_ne!(frame(3), frame(5), "{id}");
        assert_ne!(frame(4), frame(9), "{id}");
        let idle = mobile_icon(id, "idle", 0xf56ba8).unwrap();
        assert_eq!(frame(4), decode(&serde_json::Value::String(idle)).unwrap());
        assert!(png.len() < 32768, "{id}: {} bytes", png.len());
    }
    assert!(mobile_icon("missing", "gaze", 0).is_none());
}

#[cfg(test)]
#[test]
fn all_pets_have_status_clips() {
    for id in orchestrator_runtime::assistant_bot::BOT_PET_IDS {
        let sheet = decode(&ART["pets"][*id]["atlas"]).unwrap();
        for (action, count) in [
            ("idle", 4),
            ("pet", 4),
            ("portrait", 4),
            ("thinking", 8),
            ("permission", 6),
            ("error", 8),
            ("done", 10),
        ] {
            if action != "portrait" {
                // Check the union, not individual frames: the animation must still move.
                let row = META["states"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .position(|s| s["id"] == action)
                    .unwrap() as u32;
                let mut margins = [48; 4];
                for y in 0..48 {
                    for x in 0..48 * count as u32 {
                        if sheet.get_pixel(x, row * 48 + y)[3] != 0 {
                            let x = x % 48;
                            for (min, value) in margins.iter_mut().zip([x, 47 - x, y, 47 - y]) {
                                *min = (*min).min(value);
                            }
                        }
                    }
                }
                let [left, right, top, bottom] = margins;
                assert!(
                    left < 48 && left.abs_diff(right) <= 1 && top.abs_diff(bottom) <= 1,
                    "{id}/{action}: {margins:?}"
                );
                let icon = mobile_icon(id, action, 0xf56ba8).unwrap();
                assert_eq!(
                    decode(&serde_json::Value::String(icon))
                        .unwrap()
                        .dimensions(),
                    (48, 48)
                );
            }
            for mono in [false, true] {
                assert_eq!(
                    clip(id, action, mono, false).unwrap().frame_count(),
                    count,
                    "{id}/{action}"
                );
            }
        }
    }
}

pub(super) fn avatar(
    id: Option<&str>,
    fallback: String,
    action: &'static str,
    mono: bool,
    side: f32,
) -> AnyElement {
    if let Some(image) = id.and_then(|id| clip(id, action, mono, side > 48.)) {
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

pub(super) struct DesktopPet {
    owner: WeakEntity<AgentCockpitApp>,
    main: gpui::AnyWindowHandle,
    thread: ThreadId,
    pet: String,
    name: String,
    last_state: (&'static str, bool),
    input: Entity<InputState>,
    notice: Option<String>,
    reviewing: Option<PendingApproval>,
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
                let pet_id = bot.pet_id.clone().unwrap_or_else(|| format!("simple:0:0:{:06x}", bot.accent_rgb_u32()));
                let status = self
                    .threads
                    .iter()
                    .find(|th| {
                        th.is_assistant_bot
                            && !th.is_trashed()
                            && self
                                .bot_for_thread(th.id)
                                .is_some_and(|b| b.profile_id == bot.profile_id)
                    })
                    .and_then(ChatThread::status);
                (bot.profile_id, pet_id, status)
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

    fn open_companion(&mut self, profile: u64, restored: Option<ThreadId>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = self.assistant_bots.iter().find(|bot| bot.profile_id == profile && bot.enabled)
            else { return };
        let pet = config.pet_id.clone().unwrap_or_else(|| format!("simple:0:0:{:06x}", config.accent_rgb_u32()));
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
            let options = stage::options(window, cx, slot);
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
                        // A collapsed pet does not render the streamed transcript.
                        if this.stage.open || this.reviewing.is_some() || thread.is_none()
                            || this.last_state != (state(thread, pending), pending)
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
                        thread,
                        pet,
                        name,
                        last_state: ("idle", false),
                        input,
                        notice: None,
                        reviewing: None,
                        _slot: lease,
                        preference,
                        stage: stage::Stage::restored(pinned),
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
        if !self.bot_for_thread(id).is_some_and(|bot| bot.enabled) {
            return Err(t("Assistant unavailable", "Asistente no disponible").into());
        }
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
            self.pop_and_run_next_queued(id, cx);
        }
        self.save_workspace_snapshot();
        cx.notify();
        Ok(())
    }
}

impl DesktopPet {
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
                            .label(crate::i18n::t("Back", "Volver"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reviewing = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("deny")
                            .small()
                            .label(crate::i18n::t("Reject", "Rechazar"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.decide(&deny, ApprovalDecision::Deny, cx);
                            })),
                    )
                    .child(
                        Button::new("allow")
                            .small()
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
        let Some(bot) = app.bot_for_thread(self.thread)
            .filter(|bot| thread.is_some() && bot.enabled) else {
            window.remove_window();
            return div().into_any_element();
        };
        if self.name != bot.display_name() {
            self.name = bot.display_name().to_owned();
        }
        if !same_desktop_pet(bot, &self.pet) {
            self.pet = bot.pet_id.clone().unwrap_or_else(|| format!("simple:0:0:{:06x}", bot.accent_rgb_u32()));
        }
        if let Some(request) = &self.reviewing {
            if app.pending_approvals.contains(request) {
                return self.review(request, cx);
            }
            self.reviewing = None;
        }
        let global = !app.pending_approvals.is_empty();
        let action = state(thread, global);
        self.last_state = (action, global);
        let mono = app.theme_monochrome_accent;
        let accent = if mono {
            cx.theme().muted_foreground
        } else {
            gpui::rgb_to_hsla(rgb(bot.accent_rgb_u32()))
        };
        // A closed pet only needs the pose, even when the last response is very long.
        if !self.stage.open {
            return self.render_stage(action, mono, accent, String::new(), global, cx);
        }
        let message = thread
            .and_then(|item| item.turns.iter().rev().find(|turn| !turn.is_user))
            .map(|turn| {
                if turn.error_text.is_some() {
                    crate::i18n::t(
                        "Open chat to review the error and retry.",
                        "Abre el chat para revisar el error y reintentar.",
                    )
                } else {
                    turn.markdown_text.as_str()
                }
            })
            .unwrap_or_else(|| {
                crate::i18n::t(
                    "Ask me to organize your day, draft a message or work on a file.",
                    "Pídeme que organice tu día, redacte un mensaje o trabaje con un archivo.",
                )
            });
        let message = if global {
            t(
                "Global permission request, unrelated to this chat.",
                "Permiso global pendiente, independiente del chat.",
            )
            .into()
        } else {
            clip_chars(message, 1800)
        };
        self.render_stage(action, mono, accent, message, global, cx)
    }
}
