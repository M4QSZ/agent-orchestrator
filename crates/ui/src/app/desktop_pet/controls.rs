//! Pet gestures, redesigned smoothly-expanding floating card, presets, and keyboard actions.
// cockpit-size: Floating pet card combines pointer drag gestures, stage physics controls, and inline composer rendering in one view.
use super::*;
use super::super::MEMORY_ICON_SVG;
use crate::readability::ui_px;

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
        self.layout_with_sound(open, large, true, w, cx);
    }

    fn layout_with_sound(
        &mut self,
        open: bool,
        large: bool,
        emit_sound: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_open = self.stage.open;
        let rect = self.stage.layout(w.bounds(), work_area(w, cx), open, large);
        native::place(w, rect, cx);
        if emit_sound && open != was_open {
            self.play_sound(
                if open {
                    orchestrator_runtime::ui_sounds::SoundCue::PetBubbleOpen
                } else {
                    orchestrator_runtime::ui_sounds::SoundCue::PetBubbleClose
                },
                cx,
            );
        }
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
        super::super::status::acknowledge(cx, self.thread);
        let s = &mut self.stage;
        s.desktop.cancel();
        s.reaction = None;
        s.hello.clear();
        s.ledges.detach();
        s.travel = motion::Travel::default();
        s.play.rest();
        let large = s.large;
        match act {
            "pet" => {
                s.react("pet");
                self.play_sound(orchestrator_runtime::ui_sounds::SoundCue::PetPurr, cx);
            }
            "eat" => {
                s.react("eat");
                self.play_sound(orchestrator_runtime::ui_sounds::SoundCue::PetEat, cx);
            }
            "pause" => {
                s.paused = !s.paused;
                self.play_sound(orchestrator_runtime::ui_sounds::SoundCue::PetPin, cx);
            }
            "size" => self.layout(true, !large, w, cx),
            "hide" => self.layout(false, large, w, cx),
            "windows" => {
                s.app_only = !s.app_only;
                s.ledges.frames.clear();
            }
            "pin" => {
                s.perched = !s.perched;
                s.paused = false;
                self.play_sound(orchestrator_runtime::ui_sounds::SoundCue::PetPin, cx);
                self.layout_with_sound(false, large, false, w, cx);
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
                if matches!(act, "climb" | "jump") {
                    self.play_sound(orchestrator_runtime::ui_sounds::SoundCue::PetJump, cx);
                }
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

    #[allow(clippy::too_many_arguments)]
    pub(in super::super) fn render_stage(
        &mut self,
        action: &'static str,
        mono: bool,
        accent: Hsla,
        message: String,
        pending: bool,
        memory_count: usize,
        english: bool,
        live_voice: &super::super::PetLiveVoiceSnap,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.stage.awaiting_permission = pending || action == "permission";
        if self.stage.awaiting_permission && self.stage.play.motion != Motion::Rest {
            self.stage.desktop.cancel();
            self.stage.ledges.detach();
            self.stage.play.rest();
        }
        let preset_state = super::super::presets::current_presets(cx);
        let s = &mut self.stage;
        let returning = s.is_returning();
        let (flight_scale, flight_opacity) = s.flight_visuals.unwrap_or((1.0, 1.0));
        let pose = s.pose_with_preset(action, preset_state.visual_pose());
        let side = s.side();
        let sprite = div()
            .id("desk-sprite")
            .aria_label(self.name.clone())
            .size(side)
            .ml(s.offset)
            .flex_shrink_0()
            .opacity(flight_opacity)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, w, cx| {
                    if !this.stage.is_returning() {
                        this.play("pause", w, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, w, cx| {
                    if this.stage.is_returning() {
                        return;
                    }
                    this.stage.flight = None;
                    this.stage.flight_visuals = None;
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
                    this.play_sound(orchestrator_runtime::ui_sounds::SoundCue::PetGrab, cx);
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
                        this.play_sound(orchestrator_runtime::ui_sounds::SoundCue::PetGrab, cx);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    if this.stage.pressed.take().is_some() && !this.stage.is_returning() {
                        super::super::status::acknowledge(cx, this.thread);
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
                el.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, w, _| {
                            // The root can still have the chat bubble's dimensions during a
                            // native resize. A sprite always paints into its own fixed square.
                            let base_sq = super::sprite_bounds(bounds, side);
                            let scaled_side = side * flight_scale;
                            let paint_sq = Bounds::centered_at(
                                base_sq.center(),
                                size(scaled_side, scaled_side),
                            );
                            let _ = w.paint_image(
                                bounds,
                                paint_sq,
                                Default::default(),
                                0.,
                                pic,
                                frame,
                                false,
                            );
                        },
                    )
                    .size(side),
                )
            })
            .when_some(if returning { None } else { activity(action, pending) }, |el, (icon, label)| {
                // A separate, non-interactive layer keeps the badge readable even
                // with reduced motion, a monochrome theme, or a pale custom pet.
                el.child(
                    div()
                        .id("pet-activity")
                        .role(accesskit::Role::Status)
                        .aria_live(accesskit::Live::Polite)
                        .aria_label(format!("{} · {label}", self.name))
                        .absolute()
                        .top(ui_px(2.))
                        .right(ui_px(2.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(ui_px(24.))
                        .rounded_full()
                        .border_1()
                        .border_color(cx.theme().foreground)
                        .bg(cx.theme().background)
                        .child(
                            gpui_kit::component::Icon::new(icon)
                                .size(ui_px(14.))
                                .text_color(cx.theme().foreground),
                        ),
                )
            });
        if !s.open {
            return div()
                .size_full()
                .overflow_hidden()
                .child(sprite.absolute().left_0().top_0())
                .into_any_element();
        }

        // Smoothly compute target height based on ONLY the single latest response!
        let displayed_text = self.notice.clone().unwrap_or(message);
        let has_voice_strip = live_voice.active || self.voice_recorder.is_some() || self.voice_busy;
        let has_dive_gate = live_voice.pending_confirm.is_some() || live_voice.paused_by_user;
        let desired = desired_bubble_height(
            &displayed_text,
            action == "thinking",
            self.notice.is_some() || has_voice_strip,
        ) + if has_voice_strip { 28.0 } else { 0.0 }
            + if has_dive_gate { 32.0 } else { 0.0 };
        let area_h = work_area(window, cx).size.height.as_f32();
        s.set_target_bubble_height(desired, area_h);
        let card_height = s.current_bubble_height();

        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let is_glass = pal.glass && !pal.high_contrast;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let bg = cx.theme().background;
        let bubble_bg: gpui::Background = if is_glass {
            pal.glass_surface(pal.card, 0.88).into()
        } else {
            bg.into()
        };
        let bubble_border: Hsla = if is_glass {
            gpui::rgb_to_hsla(pal.glass_border())
        } else {
            accent.opacity(if is_dark { 0.42 } else { 0.34 })
        };
        let glass_rim_highlight = linear_gradient(
            90.,
            linear_color_stop(hsla(0., 0., 1., if is_dark { 0.06 } else { 0.30 }), 0.0),
            linear_color_stop(hsla(0., 0., 1., if is_dark { 0.36 } else { 0.78 }), 0.5),
        );
        let surface_bg = if is_dark {
            hsla(0., 0., 1., 0.055)
        } else {
            hsla(0., 0., 0., 0.038)
        };
        let pill_border = if is_dark {
            hsla(0., 0., 1., 0.10)
        } else {
            hsla(0., 0., 0., 0.09)
        };
        let top_glow = linear_gradient(
            180.,
            linear_color_stop(accent.opacity(if is_dark { 0.14 } else { 0.11 }), 0.0),
            linear_color_stop(accent.opacity(0.0), 0.34),
        );

        let status_dot_color = if pending || action == "permission" {
            rgb_to_hsla(rgb(0xf59e0b))
        } else if action == "error" {
            rgb_to_hsla(rgb(0xef4444))
        } else if action == "thinking" {
            accent
        } else if s.paused {
            muted
        } else {
            rgb_to_hsla(rgb(0x22c55e))
        };

        let status_tag = if pending || action == "permission" {
            Some(t("Review", "Revisar"))
        } else if action == "thinking" {
            Some(t("Thinking…", "Pensando…"))
        } else if s.paused {
            Some(t("Paused", "En pausa"))
        } else if pose == "eat" {
            Some(t("Yum!", "¡Ñam!"))
        } else if pose == "pet" {
            Some("♥")
        } else if s.perched {
            Some(t("Pinned", "Anclado"))
        } else {
            None
        };

        let header_btn = |id: &'static str, icon: I, label: &'static str| {
            Button::new(id)
                .xsmall()
                .ghost()
                .size(ui_px(26.))
                .px_0()
                .rounded_full()
                .bg(surface_bg)
                .accessibility_label(label)
                .icon(icon)
                .tooltip(label)
        };
        let tool_btn = |id: &'static str, icon: I, label: &'static str| {
            Button::new(id)
                .xsmall()
                .ghost()
                .size(ui_px(26.))
                .px_0()
                .rounded_full()
                .accessibility_label(label)
                .icon(icon)
                .tooltip(label)
        };
        let meter_pill = |icon: I, value: u8, color: Hsla| {
            h_flex()
                .gap_1()
                .px_1p5()
                .py_0p5()
                .rounded_full()
                .bg(surface_bg)
                .items_center()
                .child(
                    gpui_kit::component::Icon::new(icon)
                        .size(ui_px(10.5))
                        .text_color(color),
                )
                .child(
                    div()
                        .w(ui_px(28.))
                        .h(ui_px(3.5))
                        .rounded_full()
                        .bg(color.opacity(0.18))
                        .child(
                            div()
                                .w(ui_px(0.28 * value as f32))
                                .h_full()
                                .rounded_full()
                                .bg(color),
                        ),
                )
        };

        let care_controls = [
            ("pet", I::Heart, t("Pet", "Acariciar")),
            ("eat", I::Apple, t("Feed", "Alimentar")),
            ("jump", I::ArrowUp, t("Jump", "Saltar")),
            ("walk", I::Footprints, t("Walk", "Caminar")),
            ("climb", I::Mountain, t("Climb", "Trepar")),
        ];
        let window_controls = [
            (
                "windows",
                I::Monitor,
                if s.app_only {
                    t("Allow other windows", "Permitir otras ventanas")
                } else {
                    t("This app only", "Solo esta app")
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

        let memory_tip = if english {
            format!("Memory ({memory_count})")
        } else {
            format!("Memoria ({memory_count})")
        };

        // Contrasting icon color for the pet-accent send button.
        let send_fg = if accent.lightness > 0.64 {
            rgb_to_hsla(rgb(0x18181b))
        } else {
            hsla(0., 0., 1., 1.)
        };

        let below = s.below;
        let bubble = v_flex()
            .relative()
            .w_full()
            .h(ui_px(card_height))
            .flex_shrink_0()
            .overflow_hidden()
            .p_3()
            .gap_2()
            .rounded(crate::theme::radius::panel())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(bubble_bg)
            .border_1()
            .border_color(bubble_border)
            .text_color(fg)
            .text_xs()
            .child(
                // Soft top ambient pet-accent glow wash.
                div()
                    .absolute()
                    .inset_0()
                    .rounded(crate::theme::radius::panel_inner())
                    .bg(top_glow),
            )
            .when(is_glass, |el| {
                // Top specular rim highlight for Liquid Glass depth.
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(ui_px(1.5))
                        .rounded_t(crate::theme::radius::panel_inner())
                        .bg(glass_rim_highlight),
                )
            })
            // Airy Header: Pet name + live status dot + compact mood/energy pills + circular controls.
            .child(
                h_flex()
                    .relative()
                    .items_center()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .size(ui_px(8.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(status_dot_color),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.name.clone()),
                            )
                            .when_some(status_tag, |row, tag| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_full()
                                        .bg(accent.opacity(0.14))
                                        .text_size(ui_px(10.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(tag),
                                )
                            }),
                    )
                    .child(
                        Button::new("pet-memory")
                            .xsmall()
                            .ghost()
                            .size(ui_px(26.))
                            .px_0()
                            .rounded_full()
                            .bg(surface_bg)
                            .accessibility_label(memory_tip.clone())
                            .tooltip(memory_tip)
                            .child(
                                gpui_kit::component::Icon::empty()
                                    .data(MEMORY_ICON_SVG)
                                    .size(ui_px(13.))
                                    .text_color(muted),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.open_memory(cx))),
                    )
                    .child(
                        header_btn("chat", I::ExternalLink, t("Open full chat", "Abrir chat completo"))
                            .when(pending, |b| b.w_auto().px_2().label(t("Review", "Revisar")))
                            .on_click(cx.listener(|this, _, _, cx| this.visit(cx))),
                    )
                    .child(
                        header_btn("hide", I::ChevronDown, t("Collapse card", "Ocultar tarjeta"))
                            .on_click(cx.listener(|this, _, w, cx| this.play("hide", w, cx))),
                    )
                    .child(
                        header_btn("close", I::Close, t("Tuck back into chat", "Guardar en el chat"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.begin_return_to_nest(w, cx);
                            })),
                    ),
            )
            // Compact mood/energy pills + 3 independent toggleable presets row!
            .child(
                h_flex()
                    .relative()
                    .w_full()
                    .items_start()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .flex_wrap()
                            .gap_1()
                            .items_center()
                            .children(
                                super::super::presets::PetPreset::ALL
                                    .into_iter()
                                    .enumerate()
                                    .map(|(ix, preset)| {
                                        let on = preset_state.is_active(preset);
                                        let lbl = preset.short_label(english);
                                        let tip = preset.label(english);
                                        Button::new(("pet-card-preset", ix))
                                        .xsmall()
                                        .ghost()
                                        .h(ui_px(22.))
                                        .px_2()
                                        .rounded_full()
                                        .border_1()
                                        .border_color(if on {
                                            accent.opacity(0.65)
                                        } else {
                                            pill_border
                                        })
                                        .bg(if on {
                                            accent.opacity(if is_dark { 0.24 } else { 0.16 })
                                        } else {
                                            surface_bg
                                        })
                                        .accessibility_label(tip)
                                        .tooltip(tip)
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    gpui_kit::component::Icon::new(preset.icon())
                                                        .size(ui_px(10.5))
                                                        .flex_shrink_0()
                                                        .text_color(if on { fg } else { muted }),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.5))
                                                        .font_weight(if on {
                                                            FontWeight::SEMIBOLD
                                                        } else {
                                                            FontWeight::MEDIUM
                                                        })
                                                        .text_color(if on { fg } else { muted })
                                                        .child(lbl),
                                                ),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_preset(preset, cx);
                                        }))
                                },
                            )),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .flex_shrink_0()
                            .child(meter_pill(
                                I::Heart,
                                s.joy,
                                if mono {
                                    accent
                                } else {
                                    rgb_to_hsla(rgb(0xe77a98))
                                },
                            ))
                            .child(meter_pill(I::Zap, s.energy, accent)),
                    ),
            )
            // Latest Response ONLY (smoothly expanding container with internal scroll for long replies).
            .child(
                div()
                    .id("pet-response")
                    .relative()
                    .flex_1()
                    .min_h(ui_px(44.))
                    .overflow_y_scroll()
                    .px_2p5()
                    .py_2()
                    .rounded(crate::theme::radius::control())
                    .bg(surface_bg)
                    .border_1()
                    .border_color(pill_border)
                    .text_size(ui_px(12.5))
                    .line_height(ui_px(17.5))
                    .whitespace_normal()
                    .child(if crate::flat_emoji::contains_emoji(&displayed_text) {
                        crate::flat_emoji::render_text_with_flat_emojis_auto(
                            &displayed_text,
                            crate::readability::text(12.5),
                            fg,
                        )
                    } else {
                        displayed_text.into_any_element()
                    }),
            )
            // Cleanly grouped Action Toolbar (Play & Care on left, Window & Behavior on right).
            .child(
                h_flex()
                    .relative()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_0p5()
                            .px_1()
                            .py_0p5()
                            .rounded_full()
                            .bg(surface_bg)
                            .border_1()
                            .border_color(pill_border)
                            .children(care_controls.into_iter().map(|(id, icon, label)| {
                                tool_btn(id, icon, label).on_click(
                                    cx.listener(move |this, _, w, cx| this.play(id, w, cx)),
                                )
                            })),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_0p5()
                            .px_1()
                            .py_0p5()
                            .rounded_full()
                            .bg(surface_bg)
                            .border_1()
                            .border_color(pill_border)
                            .children(window_controls.into_iter().map(|(id, icon, label)| {
                                tool_btn(id, icon, label)
                                    .when(
                                        (id == "pin" && s.perched)
                                            || (id == "pause" && s.paused)
                                            || (id == "windows" && s.app_only),
                                        |b| b.bg(accent.opacity(0.24)),
                                    )
                                    .on_click(
                                        cx.listener(move |this, _, w, cx| this.play(id, w, cx)),
                                    )
                            })),
                    ),
            )
            // Sleek Rounded Pill Composer with audio dictation (Mic), Live Voice, and send button.
            .child(super::card_composer::render_card_composer(
                self,
                live_voice,
                accent,
                send_fg,
                surface_bg,
                pill_border,
                fg,
                muted,
                cx,
            ));

        v_flex()
            .size_full()
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    this.play("hide", w, cx)
                }
            }))
            .children(if below {
                [sprite.into_any_element(), bubble.into_any_element()]
            } else {
                [bubble.into_any_element(), sprite.into_any_element()]
            })
            .into_any_element()
    }
}
