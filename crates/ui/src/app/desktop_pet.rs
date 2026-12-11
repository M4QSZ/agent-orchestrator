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

pub(super) fn portrait(id: &str, mono: bool, width: f32) -> AnyElement {
    let Some(image) = clip(id, "portrait", mono) else {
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

type Clips = HashMap<(String, &'static str, bool), Arc<RenderImage>>;

#[cfg(test)]
#[test]
fn all_pets_have_status_clips() {
    for id in orchestrator_runtime::assistant_bot::BOT_PET_IDS {
        for (action, count) in [
            ("idle", 4),
            ("portrait", 4),
            ("thinking", 8),
            ("permission", 6),
            ("error", 8),
            ("done", 10),
        ] {
            for mono in [false, true] {
                assert_eq!(
                    clip(id, action, mono).unwrap().frame_count(),
                    count,
                    "{id}/{action}"
                );
            }
        }
    }
}

fn clip(id: &str, action: &'static str, mono: bool) -> Option<Arc<RenderImage>> {
    static CACHE: LazyLock<Mutex<Clips>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().ok()?;
    let key = (id.to_owned(), action, mono);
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
    let delay = image::Delay::from_numer_denom_ms((spec["ms"].as_f64()? * tempo).round() as u32, 1);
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
            image::imageops::overlay(&mut scene, &sprite, 24, 2);
            pixels = scene;
        }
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
    if let Some(image) = id.and_then(|id| clip(id, action, mono)) {
        gpui::img(image)
            .id(action)
            .size(px(side))
            .into_any_element()
    } else {
        div().child(fallback).into_any_element()
    }
}

pub(super) struct Binding {
    pub(super) view: WeakEntity<DesktopPet>,
    pub(super) persona: String,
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
}

impl AgentCockpitApp {
    pub(super) fn launch_pet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pet) = self.bot_draft.pet_id.clone() else {
            return;
        };
        let Some(thread) = self.active_thread else {
            self.bot_notice = Some("Abre un chat primero.".into());
            cx.notify();
            return;
        };
        self.desktop_pets
            .retain(|_, binding| binding.view.upgrade().is_some());
        if self.desktop_pets.contains_key(&thread) {
            self.bot_notice = Some("Cierra la mascota de este chat antes de cambiarla.".into());
            cx.notify();
            return;
        }
        let mut config = self.bot_draft.clone();
        config.name = self.bot_name_input.read(cx).value().trim().to_owned();
        config.role_tagline = self.bot_tagline_input.read(cx).value().trim().to_owned();
        config.persona_prompt = self.bot_persona_input.read(cx).value().trim().to_owned();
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
        let owner = cx.entity();
        let main = window.window_handle();
        let mut bounds = gpui::Bounds::centered(None, gpui::size(px(328.), px(244.)), cx);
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
                    }
                });
                view = Some(panel.downgrade());
                cx.new(|cx| gpui_kit::base::Root::new(panel, window, cx))
            });
            owner.update(cx, |app, cx| {
                match (result, view) {
                    (Ok(_), Some(view)) => {
                        app.desktop_pets.insert(thread, Binding { view, persona });
                        app.active_modal = None;
                    }
                    (Err(error), _) => app.bot_notice = Some(error.to_string()),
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
        let action = state(thread, global);
        let mono = app.theme_monochrome_accent;
        let title = thread
            .map(|item| clip_chars(&item.title, 27))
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
            .map(|turn| turn.error_text.as_deref().unwrap_or(&turn.markdown_text))
            .unwrap_or("");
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
                            .child(avatar(
                                Some(&self.pet),
                                self.name.clone(),
                                action,
                                mono,
                                56.,
                            ))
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
