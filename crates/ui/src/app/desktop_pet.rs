use super::*;
use gpui::{AnyElement, RenderImage, WeakEntity, WindowBounds, WindowKind, WindowOptions};
use orchestrator_runtime::approvals::{ApprovalDecision, PendingApproval};
use std::sync::{Arc, LazyLock, Mutex};

static META: LazyLock<serde_json::Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../assets/pets/pets.json")).unwrap());

static ART: LazyLock<serde_json::Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../assets/pets/v4.json")).unwrap());

fn decode(value: &serde_json::Value) -> Option<image::RgbaImage> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(value.as_str()?)
        .ok()?;
    Some(image::load_from_memory(&bytes).ok()?.into_rgba8())
}

static SCENES: LazyLock<Vec<image::RgbaImage>> = LazyLock::new(|| {
    ART["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| decode(value).unwrap())
        .collect()
});

// Send just one transparent 48px frame to paired clients, never the private persona or memory.
pub(super) fn mobile_icon(id: &str, action: &'static str) -> Option<String> {
    use base64::Engine;
    static ICONS: LazyLock<Mutex<HashMap<(String, &'static str), String>>> =
        LazyLock::new(Default::default);
    let mut cache = ICONS.lock().ok()?;
    let key = (id.to_owned(), action);
    if let Some(icon) = cache.get(&key) {
        return Some(icon.clone());
    }
    let row = META["states"].as_array()?.iter().position(|s| s["id"] == action)?;
    let side = META["frame"].as_u64()? as u32;
    let sheet = decode(&ART["pets"][id]["atlas"])?;
    let sprite = image::imageops::crop_imm(&sheet, 0, row as u32 * side, side, side).to_image();
    let mut bytes = std::io::Cursor::new(Vec::new());
    sprite.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    let icon = base64::engine::general_purpose::STANDARD.encode(bytes.into_inner());
    cache.insert(key, icon.clone());
    Some(icon)
}

pub(super) fn portrait(id: &str, mono: bool, width: f32) -> AnyElement {
    let Some(image) = clip(id, "portrait", mono, false) else {
        return div().into_any_element();
    };
    gpui::img(image)
        .id("portrait")
        .w(px(width))
        .h(px(width * 5. / 6.))
        .into_any_element()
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

type Clips = HashMap<(String, &'static str, bool, bool), Arc<RenderImage>>;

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
                let row = META["states"].as_array().unwrap().iter()
                    .position(|s| s["id"] == action).unwrap() as u32;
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
                assert!(left < 48 && left.abs_diff(right) <= 1 && top.abs_diff(bottom) <= 1,
                    "{id}/{action}: {margins:?}");
                let icon = mobile_icon(id, action).unwrap();
                assert_eq!(decode(&serde_json::Value::String(icon)).unwrap().dimensions(), (48, 48));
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

fn clip(id: &str, action: &'static str, mono: bool, large: bool) -> Option<Arc<RenderImage>> {
    static CACHE: LazyLock<Mutex<Clips>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().ok()?;
    let key = (id.to_owned(), action, mono, large);
    if let Some(image) = cache.get(&key) {
        return Some(image.clone());
    }
    let art = &ART["pets"][id];
    let sheet = decode(&art["atlas"])?;
    let portrait = action == "portrait";
    let action = if portrait { "idle" } else { action };
    let (row, spec) = META["states"]
        .as_array()?
        .iter()
        .enumerate()
        .find(|(_, item)| item["id"] == action)?;
    let pet = META["pets"]
        .as_array()?
        .iter()
        .find(|item| item["id"] == id)?;
    let tempo = pet["motion"]["tempo"].as_f64()?;
    let frame_ms = spec["ms"].as_f64()? * tempo;
    let side = META["frame"].as_u64()? as u32;
    let mut frames = Vec::new();
    for col in 0..spec["frames"].as_u64()? as u32 {
        let mut pixels =
            image::imageops::crop_imm(&sheet, col * side, row as u32 * side, side, side).to_image();
        for pixel in pixels.pixels_mut() {
            if mono {
                let gray = ((54 * pixel[0] as u32 + 183 * pixel[1] as u32 + 19 * pixel[2] as u32)
                    >> 8) as u8;
                pixel.0[..3].fill(gray);
            } else {
                pixel.0.swap(0, 2);
            }
        }
        if portrait {
            // GPUI expects BGRA. Keep the scenery in color like the web preview.
            let mut scene = SCENES.get(art["scene"].as_u64()? as usize)?.clone();
            for pixel in scene.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            let sprite =
                image::imageops::resize(&pixels, 96, 96, image::imageops::FilterType::Nearest);
            image::imageops::overlay(&mut scene, &sprite, 24, 12);
            pixels = scene;
        } else if large {
            // Pre-scale oversized sprites on the pixel grid before GPUI's linear sampling.
            pixels = image::imageops::resize(&pixels, side * 4, side * 4, image::imageops::FilterType::Nearest);
        }
        // A short blink after a long open-eyed hold, including the tiny sidebar avatar.
        let ms = match (action, col) {
            ("idle", 0) => 1850.,
            ("idle", 3) => 100.,
            ("done", 9) => 2000.,
            _ => frame_ms,
        };
        let delay = image::Delay::from_numer_denom_ms(ms.round() as u32, 1);
        frames.push(image::Frame::from_parts(pixels, 0, 0, delay));
    }
    let image = Arc::new(RenderImage::new(frames));
    cache.insert(key, image.clone());
    Some(image)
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
        Icon::new(LucideIconName::Sparkles).size(px(side * 0.54)).into_any_element()
    } else {
        div().child(fallback).into_any_element()
    }
}

pub(super) struct Binding {
    pub(super) view: WeakEntity<DesktopPet>,
    pub(super) persona: String,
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
    compact: bool,
    petted: bool,
}

impl AgentCockpitApp {
    pub(super) fn sync_saved_pet(&mut self, thread: ThreadId, cx: &mut Context<Self>) {
        let Some(binding) = self.desktop_pets.get_mut(&thread) else { return };
        let config = &self.assistant_bot;
        if let (Some(pet), Some(persona)) = (&config.pet_id, config.build_system_block()) {
            binding.persona = persona;
            let _ = binding.view.update(cx, |view, cx| {
                view.pet = pet.clone();
                view.name = config.display_name().to_owned();
                cx.notify();
            });
        } else {
            let handle = binding.handle;
            self.desktop_pets.remove(&thread);
            cx.defer(move |cx| {
                let _ = cx.update_window(handle, |_, window, _| window.remove_window());
            });
        }
    }

    pub(super) fn launch_pet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut config = self.bot_draft.clone();
        config.name = self.bot_name_input.read(cx).value().trim().to_owned();
        config.role_tagline = self.bot_tagline_input.read(cx).value().trim().to_owned();
        config.persona_prompt = self.bot_persona_input.read(cx).value().trim().to_owned();
        self.show_pet(config, window, cx);
    }

    pub(super) fn show_saved_pet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_pet(self.assistant_bot.clone(), window, cx);
    }

    fn show_pet(
        &mut self,
        mut config: orchestrator_runtime::assistant_bot::PersonalBotConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pet) = config.pet_id.clone() else {
            return;
        };
        let Some(thread) = self.active_thread else {
            self.bot_notice = Some("Abre un chat primero.".into());
            cx.notify();
            return;
        };
        self.desktop_pets
            .retain(|_, binding| binding.view.upgrade().is_some());
        if !self
            .active_thread_ref()
            .is_some_and(|item| item.is_assistant_bot)
        {
            config.memory_notes.clear();
        }
        let Some(persona) = config.build_system_block() else {
            self.bot_notice = Some("Activa el personaje para vincularlo.".into());
            cx.notify();
            return;
        };
        let name = config.display_name().to_string();
        if let Some(binding) = self.desktop_pets.get_mut(&thread) {
            binding.persona = persona;
            let _ = binding.view.update(cx, |view, cx| {
                view.name = name;
                view.pet = pet;
                cx.notify();
            });
            let handle = binding.handle;
            window.defer(cx, move |_, cx| {
                let _ = cx.update_window(handle, |_, window, _| window.activate());
            });
            self.active_modal = None;
            cx.notify();
            return;
        }
        let owner = cx.entity();
        let main = window.window_handle();
        let mut bounds = gpui::Bounds::centered(None, gpui::size(px(348.), px(300.)), cx);
        let offset = px((self.desktop_pets.len() % 6) as f32 * 26.);
        bounds.origin.x += offset;
        bounds.origin.y += offset;
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::Floating,
            titlebar: None,
            is_resizable: false,
            ..Default::default()
        };
        window.defer(cx, move |_, cx| {
            let mut view = None;
            let result = cx.open_window(options, |window, cx| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Mensaje…"));
                let panel = cx.new(|cx: &mut Context<DesktopPet>| {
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
                        compact: false,
                        petted: false,
                    }
                });
                view = Some(panel.downgrade());
                cx.new(|cx| gpui_kit::base::Root::new(panel, window, cx))
            });
            owner.update(cx, |app, cx| {
                match (result, view) {
                    (Ok(handle), Some(view)) => {
                        app.desktop_pets.insert(thread, Binding { view, persona, handle: handle.into() });
                        app.active_modal = None;
                    }
                    (Err(error), _) => {
                        app.bot_notice = Some(error.to_string());
                        app.active_modal = Some(ActiveModal::AssistantBot);
                        app.modal_standalone = true;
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
    fn toggle_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compact = !self.compact;
        window.resize(if self.compact {
            gpui::size(px(152.), px(152.))
        } else {
            gpui::size(px(348.), px(300.))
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
        if let Some(request) = &self.reviewing {
            if app.pending_approvals.contains(request) {
                return self.review(request, cx);
            }
            self.reviewing = None;
        }
        let pending = app.pending_approvals.first().cloned();
        let global = pending.is_some();
        let action = if self.petted && !global && !thread.is_some_and(ChatThread::is_running) {
            "pet"
        } else {
            state(thread, global)
        };
        let mono = app.theme_monochrome_accent;
        if self.compact {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .bg(cx.theme().background)
                .text_color(cx.theme().foreground)
                .child(div().on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .child(avatar(Some(&self.pet), self.name.clone(), action, mono, 96.)))
                .child(Button::new("expand-pet").small().outline()
                    .label(if global { "Revisar".into() } else { clip_chars(&self.name, 13) })
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_size(window, cx))))
                .into_any_element();
        }
        let title = thread
            .map(|item| if item.is_assistant_bot {
                crate::i18n::t("Personal assistant", "Asistente personal").to_owned()
            } else {
                clip_chars(&item.title, 27)
            })
            .unwrap_or_else(|| "Chat no disponible".into());
        let phrase = META["pets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == self.pet)
            .and_then(|item| item["phrases"][action].as_str())
            .unwrap_or(action);
        let message = thread
            .and_then(|item| item.turns.iter().rev().find(|turn| !turn.is_user))
            .map(|turn| if turn.error_text.is_some() {
                crate::i18n::t("Open chat to review the error and retry.", "Abre el chat para revisar el error y reintentar.")
            } else {
                turn.markdown_text.as_str()
            })
            .unwrap_or_else(|| crate::i18n::t(
                "Ask me to organize your day, draft a message or work on a file.",
                "Pídeme que organice tu día, redacte un mensaje o trabaje con un archivo.",
            ));
        let status = if global {
            "Permiso global pendiente · no vinculado al chat"
        } else {
            phrase
        };
        v_flex()
            .size_full()
            .p_3()
            .gap_2()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.start_window_move()
                            })
                            .child(div().id("pet-touch").cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.petted { return; }
                                    this.petted = true;
                                    cx.notify();
                                    cx.spawn(async move |weak, cx| {
                                        cx.background_executor().timer(Duration::from_millis(1450)).await;
                                        let _ = weak.update(cx, |this, cx| {
                                            this.petted = false;
                                            cx.notify();
                                        });
                                    }).detach();
                                }))
                                .child(avatar(Some(&self.pet), self.name.clone(), action, mono, 80.)))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .child(self.name.clone()),
                                    )
                                    .child(div().truncate().text_xs().child(title)),
                            ),
                    )
                    .child(
                        Button::new("minimize-pet")
                            .small()
                            .icon(LucideIconName::Minimize2)
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_size(window, cx))),
                    )
                    .child(
                        Button::new("close-pet")
                            .small()
                            .label("×")
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(status),
            )
            .child(
                div()
                    .id("pet-response")
                    .flex_1()
                    .overflow_y_scroll()
                    .text_xs()
                    .child(
                        self.notice
                            .clone()
                            .unwrap_or_else(|| clip_chars(message, 1800)),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.input).small()),
                    )
                    .child(
                        Button::new("send-pet")
                            .small()
                            .label("Enviar")
                            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
                    )
                    .child(
                        Button::new("open-pet")
                            .small()
                            .label(if global { "Revisar" } else { "Chat" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(request) = &pending {
                                    this.reviewing = Some(request.clone());
                                    cx.notify();
                                } else {
                                    this.open_chat(cx);
                                }
                            })),
                    ),
            )
            .into_any_element()
    }
}
