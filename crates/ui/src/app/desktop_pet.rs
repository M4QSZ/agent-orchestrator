use super::*;
use gpui::{AnyElement, WeakEntity};
use orchestrator_runtime::approvals::{ApprovalDecision, PendingApproval};
use std::sync::{LazyLock, Mutex};

use crate::i18n::t;
mod art;
#[cfg(target_os = "linux")]
pub(super) mod embedded;
mod native;
mod stage;
pub(super) use art::{icon, picker, simple, tracking};
use art::{ART, META, clip, decode};

// Five columns by two rows. The first nine frames look around a 3x3 grid,
// the tenth is a blink. Paired clients animate locally without pointer traffic.
fn mobile_gaze(id: &str) -> Option<image::RgbaImage> {
    use image::GenericImage;
    let pet = simple::Simple::parse(id);
    let sheet = if pet.is_none() { Some(decode(&ART["pets"][id]["atlas"])?) } else { None };
    let side = if pet.is_some() { 128 } else { META["frame"].as_u64()? as u32 };
    let mut strip = image::RgbaImage::new(side * 5, side * 2);
    let states = META["states"].as_array()?;
    let idle = states.iter().position(|s| s["id"] == "idle")? as u32;
    for frame in 0..10 {
        let sprite = if let Some(pet) = pet {
            pet.render(if frame == 9 { 4 } else { frame as usize }, frame == 9, 0, false)
        } else {
            let (row, col) = match frame {
                4 => (idle, 0),
                9 => (idle, 3),
                _ => (states.len() as u32 + frame, 0),
            };
            image::imageops::crop_imm(sheet.as_ref()?, col * side, row * side, side, side).to_image()
        };
        strip.copy_from(&sprite, frame % 5 * side, frame / 5 * side).ok()?;
    }
    Some(strip)
}

// Four walk frames are cached once per design. Mobile playback uses a local
// clock, so motion never depends on the network snapshot refresh rate.
fn mobile_stride(id: &str) -> Option<image::RgbaImage> {
    use image::GenericImage;
    let pet = simple::Simple::parse(id);
    let side = if pet.is_some() { 128 } else { META["frame"].as_u64()? as u32 };
    let sheet = if pet.is_none() { Some(decode(&ART["pets"][id]["atlas"])?) } else { None };
    let states = META["states"].as_array()?;
    let row = states.iter().position(|s| s["id"] == "walk")?;
    let count = states[row]["frames"].as_u64()? as u32;
    let mut strip = image::RgbaImage::new(side * 4, side);
    for i in 0..4 {
        let sprite = if let Some(design) = pet {
            design.render(4, false, [0, 2, 4, 2][i as usize], true)
        } else {
            image::imageops::crop_imm(sheet.as_ref()?, i * count / 4 * side,
                row as u32 * side, side, side).to_image()
        };
        strip.copy_from(&sprite, i * side, 0).ok()?;
    }
    Some(strip)
}

#[test]
fn mobile_walk_is_a_moving_four_frame_strip() {
    for id in ["rana", "simple:4:1:f56ba8"] {
        let strip = mobile_stride(id).unwrap();
        let side = strip.height();
        assert_eq!(strip.width(), side * 4);
        let tile = |i: u32| image::imageops::crop_imm(&strip, i * side, 0, side, side).to_image();
        assert!((1..4).any(|i| tile(i) != tile(0)));
    }
}

// Send transparent thumbnails to paired clients, never the private persona or memory.
pub(super) fn mobile_icon(id: &str, action: &'static str, accent: u32) -> Option<String> {
    use base64::Engine;
    static ICONS: LazyLock<Mutex<HashMap<(String, &'static str, u32), String>>> =
        LazyLock::new(Default::default);
    let mut cache = ICONS.lock().ok()?;
    let key = (id.to_owned(), action, if action == "head" { accent } else { 0 });
    if let Some(icon) = cache.get(&key) {
        return Some(icon.clone());
    }
    if cache.len() >= 96 {
        cache.clear();
    }
    let sprite = if action == "stride" {
        mobile_stride(id)?
    } else if action == "gaze" {
        mobile_gaze(id)?
    } else if action == "head" {
        simple::glyph(Some(id), accent)
    } else if let Some(pet) = simple::Simple::parse(id) {
        pet.render(4, false, 0, false)
    } else {
        let sheet = decode(&ART["pets"][id]["atlas"])?;
        let row = META["states"].as_array()?.iter().position(|s| s["id"] == action)?;
        let side = META["frame"].as_u64()? as u32;
        image::imageops::crop_imm(&sheet, 0, row as u32 * side, side, side).to_image()
    };
    // Filter repeated scanlines across neighboring poses to keep paired snapshots small.
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut bytes = Vec::new();
    let encoder = PngEncoder::new_with_quality(&mut bytes, CompressionType::Default, FilterType::Sub);
    sprite.write_with_encoder(encoder).ok()?;
    let icon = base64::engine::general_purpose::STANDARD.encode(bytes);
    cache.insert(key, icon.clone());
    Some(icon)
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
            .size(px(side))
            .into_any_element()
    } else if fallback == "✦" {
        Icon::new(LucideIconName::Sparkles)
            .size(px(side * 0.54))
            .into_any_element()
    } else {
        div().child(fallback).into_any_element()
    }
}

pub(super) struct Binding {
    pub(super) view: WeakEntity<DesktopPet>,
    handle: gpui::AnyWindowHandle,
}

pub(super) struct DesktopPet {
    owner: WeakEntity<AgentCockpitApp>,
    main: gpui::AnyWindowHandle,
    thread: ThreadId,
    pet: String,
    name: String,
    input: Entity<InputState>,
    notice: Option<String>,
    reviewing: Option<PendingApproval>,
    stage: stage::Stage,
}

impl AgentCockpitApp {
    #[cfg(target_os = "linux")]
    pub(super) fn embedded_pet_view(&self) -> Option<AnyElement> {
        let player = self.embedded_pet.clone()?;
        if !self.pending_approvals.is_empty() {
            return None;
        }
        let ids: Vec<_> = self.assistant_bots.iter()
            .filter(|bot| bot.enabled && self.embedded_profiles.contains(&bot.profile_id))
            .filter_map(|bot| bot.pet_id.clone()).collect();
        if ids.is_empty() { return None; }
        Some(embedded::overlay(player, ids, self.theme_monochrome_accent).into_any_element())
    }

    pub(super) fn show_saved_pet(&mut self, profile: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = self.assistant_bots.iter().find(|bot| bot.profile_id == profile && bot.enabled)
            else { return };
        let Some(pet) = config.pet_id.clone() else { return };
        let name = config.display_name().to_owned();
        #[cfg(target_os = "linux")]
        if matches!(
            raw_window_handle::HasWindowHandle::window_handle(window)
                .ok().map(|h| h.as_raw()),
            Some(raw_window_handle::RawWindowHandle::Wayland(_))
        ) {
            if !self.embedded_profiles.remove(&profile) && !cx.reduce_motion() {
                self.embedded_profiles.insert(profile);
                self.embedded_pet.get_or_insert_with(Default::default);
            }
            cx.notify();
            return;
        }
        let Some(thread) = self.ensure_bot_thread(profile) else { return };
        self.save_workspace_snapshot();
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
            if pets.contains_key(&thread) { return; }
            let options = stage::options(window, cx, pets.len());
            let mut view = None;
            let result = cx.open_window(options, |window, cx| {
                native::setup(window);
                let input =
                    cx.new(|cx| InputState::new(window, cx).placeholder(t("Message…", "Mensaje…")));
                let panel = cx.new(|cx: &mut Context<DesktopPet>| {
                    DesktopPet::start(window, cx);
                    cx.observe(&owner, |_, _, cx| cx.notify()).detach();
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
                        input,
                        notice: None,
                        reviewing: None,
                        stage: stage::Stage::new(),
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
                            },
                        );
                        app.active_modal = None;
                    }
                    (Err(error), _) => {
                        app.open_bot_editor(Some(profile), window, cx);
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
        if !self.bot_for_thread(id).is_some_and(|bot| bot.enabled && bot.pet_id.is_some()) {
            return Err(t("Assistant unavailable", "Asistente no disponible").into());
        }
        let models = self.available_models();
        let thread = self
            .threads
            .iter_mut()
            .find(|item| item.id == id && !item.is_trashed() && !item.archived)
            .ok_or("Chat no disponible")?;
        let model = thread
            .model_index(&models)
            .and_then(|index| models.get(index))
            .ok_or("Selecciona un modelo en el chat")?;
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
                "Permiso global · {} · {}",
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
                            .label("Volver")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reviewing = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("deny")
                            .small()
                            .label("Rechazar")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.decide(&deny, ApprovalDecision::Deny, cx);
                            })),
                    )
                    .child(
                        Button::new("allow")
                            .small()
                            .label("Permitir una vez")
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
            Err(_) => Some("Cockpit cerrado".into()),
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
            .filter(|bot| thread.is_some() && bot.enabled && bot.pet_id.is_some()) else {
            window.remove_window();
            return div().into_any_element();
        };
        self.name = bot.display_name().to_owned();
        self.pet.clone_from(bot.pet_id.as_ref().unwrap());
        if let Some(request) = &self.reviewing {
            if app.pending_approvals.contains(request) {
                return self.review(request, cx);
            }
            self.reviewing = None;
        }
        let pending = app.pending_approvals.first().cloned();
        let global = pending.is_some();
        let action = state(thread, global);
        let mono = app.theme_monochrome_accent;
        let accent = if mono {
            cx.theme().muted_foreground
        } else {
            gpui::rgb_to_hsla(rgb(bot.accent_rgb_u32()))
        };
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
