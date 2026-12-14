//! Pet gestures, popover and keyboard actions.
use super::*;

// Activity belongs to the session, independently of walking, playing or pausing.
fn activity(action: &str, pending: bool) -> Option<(I, &'static str)> {
    if pending || action == "permission" {
        return Some((I::Shield, t("Review needed", "Revisión pendiente")));
    }
    match action {
        "thinking" => Some((I::Sparkles, t("Thinking", "Pensando"))),
        "error" => Some((I::TriangleAlert, t("Error", "Error"))),
        "done" => Some((I::Check, t("Completed", "Completado"))),
        _ => None,
    }
}

#[cfg(test)]
mod activity_tests {
    use super::{I, activity};

    #[test]
    fn activity_follows_the_session_even_when_the_bubble_is_closed() {
        assert!(activity("idle", false).is_none());
        assert!(matches!(activity("thinking", false), Some((I::Sparkles, _))));
        assert!(matches!(activity("thinking", true), Some((I::Shield, _))));
        assert!(matches!(activity("permission", false), Some((I::Shield, _))));
        assert!(matches!(activity("error", false), Some((I::TriangleAlert, _))));
        assert!(matches!(activity("done", false), Some((I::Check, _))));
    }
}

impl DesktopPet {
    fn layout(&mut self, open: bool, large: bool, w: &mut Window, cx: &mut Context<Self>) {
        let rect = self.stage.layout(w.bounds(), work_area(w, cx), open, large);
        native::place(w, rect, cx);
        if open {
            if !w.is_window_active() {
                w.activate();
            }
            self.input.update(cx, |i, cx| i.focus(w, cx));
        } else {
            w.blur(cx);
        }
        cx.notify();
    }
    fn play(&mut self, act: &str, w: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.stage;
        s.desktop.cancel();
        s.reaction = None;
        s.hello.clear();
        s.ledges.detach();
        s.travel = motion::Travel::default();
        s.play.rest();
        let large = s.large;
        match act {
            "pet" => s.react("pet"),
            "eat" => s.react("eat"),
            "pause" => s.paused = !s.paused,
            "size" => self.layout(true, !large, w, cx),
            "hide" => self.layout(false, large, w, cx),
            "windows" => {
                s.app_only = !s.app_only;
                s.ledges.frames.clear();
            }
            "pin" => {
                s.perched = !s.perched;
                s.paused = false;
                self.layout(false, large, w, cx);
            }
            "walk" | "climb" | "jump" => {
                s.energy = s.energy.saturating_sub(6);
                s.joy = (s.joy + 3).min(100);
                s.perched = false;
                let a = work_area(w, cx);
                let mut r = s.layout(w.bounds(), a, false, large);
                let left = r.center().x < a.center().x;
                s.paused = false;
                s.blocked = false;
                // If the chat was just opened, the last sample can be stale.
                // The app's live frame also works without window-list support.
                if act == "climb" && (s.app_only || s.ledges.frames.is_empty()) {
                    let display = w.display(cx).map(|d| d.id());
                    s.ledges.frames.clear();
                    if let Ok(Some(main)) = cx.update_window(self.main, |_, main, cx| {
                        (main.is_visible() && main.display(cx).map(|d| d.id()) == display).then(
                            || {
                                (
                                    windows::Screen::for_window(main, cx).map_or(0, |s| s.pet),
                                    main.bounds(),
                                )
                            },
                        )
                    }) {
                        s.ledges.frames.push(main);
                    }
                }
                match act {
                    "walk" => s.play.motion = Motion::Walk(if left { 126. } else { -126. }),
                    "climb" => {
                        if let Some(edge) = s.ledges.climb(&mut s.play, r, a) {
                            r = edge;
                        } else {
                            r.origin.x = if left {
                                a.left()
                            } else {
                                a.right() - r.size.width
                            };
                            s.play.climb(left, (r.top() - a.top()).as_f32());
                        }
                    }
                    _ => s.play.motion = Motion::Air { vx: 0., vy: -570. },
                }
                native::place(w, r, cx);
                w.blur(cx);
            }
            _ => {}
        }
        if matches!(act, "pin" | "walk" | "climb" | "jump")
            && let Err(error) = self.preference.remember(self.stage.perched)
        {
            self.notice = Some(error.to_string());
        }
        cx.notify();
    }
    pub(in super::super) fn render_stage(
        &mut self,
        action: &'static str,
        mono: bool,
        accent: Hsla,
        message: String,
        pending: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.stage.awaiting_permission = pending || action == "permission";
        if self.stage.awaiting_permission && self.stage.play.motion != Motion::Rest {
            self.stage.desktop.cancel();
            self.stage.ledges.detach();
            self.stage.play.rest();
        }
        let s = &mut self.stage;
        let pose = s.pose(action);
        let side = s.side();
        let sprite = div()
            .id("desk-sprite")
            .aria_label(self.name.clone())
            .size(side)
            .ml(s.offset)
            .flex_shrink_0()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, w, cx| this.play("pause", w, cx)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, w, cx| {
                    this.stage.desktop.cancel();
                    this.stage.drag_pos = native::drag_pointer(w)
                        .map(|(_, x, y)| point(px(x), px(y)))
                        .unwrap_or_else(|| native::global_bounds(w).origin + ev.position);
                    this.stage.hello.clear();
                    this.stage.position = None;
                    this.stage.travel = motion::Travel::default();
                    this.stage.pressed = Some(ev.position);
                    this.stage.ledges.detach();
                    this.stage.play.rest();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, w, cx| {
                let Some(p) = this.stage.pressed else { return };
                if ev.pressed_button == Some(MouseButton::Left)
                    && ((ev.position.x - p.x).abs() + (ev.position.y - p.y).abs()) > px(4.)
                {
                    this.stage.drag_from_desktop(p, &this.preference);
                    cx.notify();
                    if native::drag_pointer(w).is_none() {
                        w.start_window_move();
                    }
                }
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, w, cx| {
                    if let Some(p) = this.stage.pressed.take()
                        && (ev.position.x - p.x).abs() + (ev.position.y - p.y).abs() > px(4.)
                        && native::drag_pointer(w).is_some()
                    {
                        // A complete flick can fit between two clock ticks.
                        this.stage.drag_from_desktop(p, &this.preference);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    if this.stage.pressed.take().is_some() {
                        if !this.stage.paused {
                            this.stage.react("pet");
                        }
                        this.layout(!this.stage.open, this.stage.large, w, cx);
                    }
                }),
            )
            .when_some(art::desktop_clip(&self.pet, pose, mono), |el, pic| {
                let reduced = cx.reduce_motion();
                let frame = if !reduced && matches!(pose, "walk" | "walk-left") {
                    s.stride.frame(pic.frame_count())
                } else {
                    s.clock.show(&pic, reduced)
                };
                el.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                    // The root can still have the chat bubble's dimensions during a
                    // native resize. A sprite always paints into its own fixed square.
                    let square = super::sprite_bounds(bounds, side);
                    let _ = w.paint_image(bounds, square, Default::default(), 0., pic, frame, false);
                }).size(side))
            })
            .when_some(activity(action, pending), |el, (icon, label)| {
                // A separate, non-interactive layer keeps the badge readable even
                // with reduced motion, a monochrome theme, or a pale custom pet.
                el.child(div().id("pet-activity")
                    .role(accesskit::Role::Status)
                    .aria_live(accesskit::Live::Polite)
                    .aria_label(format!("{} · {label}", self.name))
                    .absolute().top(crate::readability::ui_px(2.)).right(crate::readability::ui_px(2.))
                    .flex().items_center().justify_center()
                    .size(crate::readability::ui_px(24.)).rounded_full()
                    .border_1().border_color(cx.theme().foreground)
                    .bg(cx.theme().background)
                    .child(gpui_kit::component::Icon::new(icon)
                        .size(crate::readability::ui_px(14.)).text_color(cx.theme().foreground)))
            });
        if !s.open {
            return div().size_full().overflow_hidden()
                .child(sprite.absolute().left_0().top_0()).into_any_element();
        }
        let controls = [
            ("pet", I::Heart, t("Pet", "Acariciar")),
            ("eat", I::Apple, t("Feed", "Alimentar")),
            ("jump", I::ArrowUp, t("Jump", "Saltar")),
            ("walk", I::Footprints, t("Walk", "Caminar")),
            ("climb", I::Mountain, t("Climb", "Trepar")),
            (
                "windows",
                I::Monitor,
                if s.app_only {
                    t("Allow other windows", "Permitir otras ventanas")
                } else {
                    t(
                        "Use only this app’s window",
                        "Usar solo la ventana de esta app",
                    )
                },
            ),
            (
                "pin",
                I::Pin,
                if s.perched {
                    t("Unpin", "Desanclar")
                } else {
                    t("Follow app window", "Seguir ventana de la app")
                },
            ),
            (
                "size",
                if s.large { I::ZoomOut } else { I::ZoomIn },
                t("Change size", "Cambiar tamaño"),
            ),
            (
                "pause",
                if s.paused { I::Play } else { I::Pause },
                if s.paused {
                    t("Resume", "Continuar")
                } else {
                    t("Pause", "Pausar")
                },
            ),
        ];
        let btn = |id: &'static str, icon: I, label: &'static str| {
            Button::new(id)
                .xsmall()
                .ghost()
                .size(crate::readability::ui_px(30.))
                .px_0()
                .rounded_full()
                .accessibility_label(label)
                .icon(icon)
                .tooltip(label)
        };
        let meter = |icon: I, value: u8, color: Hsla| {
            h_flex()
                .gap_1()
                .items_center()
                .child(
                    gpui_kit::component::Icon::new(icon)
                        .size(crate::readability::ui_px(12.))
                        .text_color(color),
                )
                .child(
                    div()
                        .w(crate::readability::ui_px(44.))
                        .h(crate::readability::ui_px(4.))
                        .rounded_full()
                        .bg(color.opacity(0.14))
                        .child(
                            div()
                                .w(crate::readability::ui_px(0.44 * value as f32))
                                .h_full()
                                .rounded_full()
                                .bg(color),
                        ),
                )
        };
        let phrase = match pose {
            "paused" => t("Paused", "En pausa"),
            "eat" => t("Yum!", "¡Ñam!"),
            "pet" => "♥",
            _ if s.perched => t("Pinned", "Anclado"),
            _ if s.app_only => t("This app only", "Solo esta app"),
            _ => "",
        };
        let bubble = v_flex()
            .w_full()
            .h(crate::readability::ui_px(HEIGHT))
            .flex_shrink_0()
            .p_2()
            .gap_1()
            .rounded(crate::readability::ui_px(18.))
            .bg(cx.theme().background)
            .border_1()
            .border_color(accent.opacity(0.55))
            .text_color(cx.theme().foreground)
            .text_xs()
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(crate::readability::ui_px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.name.clone()),
                    )
                    .when(action == "thinking", |el| {
                        el.child(t("Thinking…", "Pensando…"))
                    })
                    .child(
                        btn("chat", I::ExternalLink, t("Open chat", "Abrir chat"))
                            .when(pending, |b| b.w_auto().px_2().label(t("Review", "Revisar")))
                            .on_click(cx.listener(|this, _, _, cx| this.visit(cx))),
                    )
                    .child(
                        btn("hide", I::ChevronDown, t("Hide chat", "Ocultar chat"))
                            .on_click(cx.listener(|this, _, w, cx| this.play("hide", w, cx))),
                    )
                    .child(
                        btn("close", I::Close, t("Close companion", "Cerrar mascota"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                if let Err(error) = this.preference.forget() {
                                    this.notice = Some(error.to_string());
                                    cx.notify();
                                } else {
                                    w.remove_window();
                                }
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .px_1()
                    .h(crate::readability::ui_px(20.))
                    .items_center()
                    .child(meter(
                        I::Heart,
                        s.joy,
                        if mono {
                            accent
                        } else {
                            rgb_to_hsla(rgb(0xe77a98))
                        },
                    ))
                    .child(meter(I::Zap, s.energy, accent))
                    .child(
                        div()
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(phrase),
                    ),
            )
            .child(
                div()
                    .id("pet-response")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_1()
                    .child(self.notice.clone().unwrap_or(message)),
            )
            .child(
                h_flex()
                    .justify_center()
                    .items_center()
                    .gap(crate::readability::ui_px(4.))
                    .children(controls.into_iter().map(|(id, icon, label)| {
                        btn(id, icon, label)
                            .when(
                                (id == "pin" && s.perched)
                                    || (id == "pause" && s.paused)
                                    || (id == "windows" && s.app_only),
                                |b| b.bg(accent.opacity(0.23)),
                            )
                            .on_click(cx.listener(move |this, _, w, cx| this.play(id, w, cx)))
                    })),
            )
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.input).small()),
                    )
                    .child(
                        btn("send", I::ArrowUp, t("Send", "Enviar"))
                            .bg(accent.opacity(0.24))
                            .on_click(cx.listener(|this, _, w, cx| this.send(w, cx))),
                    ),
            );
        v_flex()
            .size_full()
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    this.play("hide", w, cx)
                }
            }))
            .children(if s.below {
                [sprite.into_any_element(), bubble.into_any_element()]
            } else {
                [bubble.into_any_element(), sprite.into_any_element()]
            })
            .into_any_element()
    }
}
