//! Implementación raíz `Render` de `AgentCockpitApp`: layout principal, redimensionado y atajos.

use super::*;

impl Render for AgentCockpitApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let render_start = std::time::Instant::now();
        let eff_glass = self.effective_glass_active();
        let eff_glass_pct = crate::theme::clamp_glass_opacity_pct(self.theme_glass_opacity_pct);
        if self.applied_window_glass != Some((eff_glass, eff_glass_pct)) {
            self.applied_window_glass = Some((eff_glass, eff_glass_pct));
            crate::theme::apply_theme_preset_full(
                self.theme_preset,
                self.theme_monochrome_accent,
                self.theme_high_contrast,
                eff_glass,
                eff_glass_pct,
                Some(window),
                cx,
            );
        }
        if self.rendered_thread != self.active_thread {
            self.rendered_thread = self.active_thread;
            self.scroll_chat_to_bottom();
        } else {
            self.sync_chat_list_state();
        }
        self.sync_native_browser(window, cx);
        let is_fullscreen = window.is_fullscreen();
        let is_csd = matches!(window.window_decorations(), gpui::Decorations::Client { .. });
        let has_native_macos_lights = cfg!(target_os = "macos") && !is_fullscreen;
        let draw_custom_traffic_lights = cfg!(target_os = "linux")
            && is_csd
            && !is_fullscreen
            && prefers_left_window_controls();
        let left_traffic_inset = has_native_macos_lights || draw_custom_traffic_lights;
        let custom_traffic_lights = draw_custom_traffic_lights
            .then(|| self.render_custom_traffic_lights(window, cx));
        let vp_w = window.viewport_size().width.as_f32().max(480.0);
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let splitter_hairline = if is_dark { rgba(0xffffff10) } else { rgba(0x00000010) };
        let splitter_pill_hover = if is_dark { rgba(0xffffff38) } else { rgba(0x0000002c) };
        const SIDEBAR_MIN_W: f32 = 300.0;
        const SIDEBAR_MAX_W: f32 = 440.0;
        let sidebar_w = self
            .sidebar_width
            .clamp(SIDEBAR_MIN_W, (vp_w * 0.36).clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W));
        let workspace_w = vp_w - if self.sidebar_open { sidebar_w } else { 0. };
        let min_right_panel_w = (workspace_w - 280.).clamp(200., 260.);
        let max_right_panel_w = (workspace_w - 280.)
            .min(vp_w * 0.78)
            .max(min_right_panel_w);
        let right_panel_w = self.right_panel_width.clamp(min_right_panel_w, max_right_panel_w);

        let bg_solid = cx.theme().background;
        let top_fade_max = if pal.glass && !pal.high_contrast {
            0.55 * bg_solid.alpha
        } else {
            0.90 * bg_solid.alpha
        };
        let top_fade = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(gpui::Hsla { alpha: top_fade_max, ..bg_solid }, 0.0),
            gpui::linear_color_stop(gpui::Hsla { alpha: 0.0, ..bg_solid }, 1.0),
        );
        let has_chat_bottom_fade = self.project_hub_dir.is_none()
            && self
                .active_thread_ref()
                .is_some_and(|t| !t.turns.is_empty());
        let bottom_fade_h = (self.bottom_dock_clearance_px(cx) * 0.72).clamp(96., 190.);
        let bottom_fade_max = if pal.glass && !pal.high_contrast {
            0.55 * bg_solid.alpha
        } else {
            0.94 * bg_solid.alpha
        };
        let bottom_fade = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(gpui::Hsla { alpha: 0.0, ..bg_solid }, 0.0),
            gpui::linear_color_stop(gpui::Hsla { alpha: bottom_fade_max, ..bg_solid }, 1.0),
        );
        let header_top_inset = if left_traffic_inset { px(9.) } else { px(0.) };
        let chat_area_w = workspace_w - if self.right_panel_open { right_panel_w } else { 0. };
        // On macOS / left-traffic-lights / fullscreen there are no right-edge window buttons,
        // so scope the floating header strictly to the chat pane and let the right floating card
        // rise to the same 8px top margin as the left sidebar card.
        let right_panel_full_height = left_traffic_inset || is_fullscreen;
        let right_panel_top_pad = if right_panel_full_height { 8.0 } else { 38.0 };

        let chat_pane = v_flex()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(self.render_main_chat(chat_area_w, cx))
            .when(right_panel_full_height, |pane| {
                pane
                    // Soft top vertical fade so full-bleed chat prose glides cleanly under the floating titlebar.
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(52.))
                            .bg(top_fade),
                    )
                    // Floating transparent titlebar overlay scoped to the chat column.
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .pt(header_top_inset)
                            .window_control_area(gpui::WindowControlArea::Drag)
                            .child(self.render_header(
                                is_fullscreen,
                                left_traffic_inset,
                                draw_custom_traffic_lights,
                                chat_area_w,
                                cx,
                            )),
                    )
            });

        let right_workspace = v_flex()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(if self.right_panel_open {
                // Zero-lag right panel split with NO idle vertical line beside the floating card.
                h_flex()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(chat_pane),
                    )
                    .child(
                        div()
                            .id("right-panel-resize-handle")
                            .w(px(6.))
                            .ml(px(-3.))
                            .mr(px(-3.))
                            .h_full()
                            .flex_shrink_0()
                            .cursor_col_resize()
                            .flex()
                            .items_center()
                            .justify_center()
                            .group("rp-resize")
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                if ev.click_count >= 2 {
                                    this.right_panel_width = 380.0;
                                    this.right_panel_drag_preview = None;
                                } else {
                                    this.right_panel_drag_preview = Some(ev.position.x.as_f32());
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(3.))
                                    .h(px(40.))
                                    .rounded_full()
                                    .bg(splitter_hairline)
                                    .group_hover("rp-resize", move |s| s.bg(splitter_pill_hover)),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .w(px(right_panel_w))
                            .flex_shrink_0()
                            .h_full()
                            .min_h_0()
                            // Match top & bottom background scrim behind the floating right panel card
                            // so there is zero vertical color seam between the chat and the side panel.
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .right_0()
                                    .h(px(52.))
                                    .bg(top_fade),
                            )
                            .when(has_chat_bottom_fade, |col| {
                                col.child(
                                    div()
                                        .absolute()
                                        .bottom_0()
                                        .left_0()
                                        .right_0()
                                        .h(px(bottom_fade_h))
                                        .bg(bottom_fade),
                                )
                            })
                            .child(
                                div()
                                    .relative()
                                    .size_full()
                                    .min_h_0()
                                    .child(self.render_right_panel(right_panel_top_pad, cx)),
                            ),
                    )
                    .into_any_element()
            } else {
                chat_pane.into_any_element()
            })
            .when(!right_panel_full_height, |ws| {
                ws.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(52.))
                        .bg(top_fade),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .pt(header_top_inset)
                        .window_control_area(gpui::WindowControlArea::Drag)
                        .child(self.render_header(
                            is_fullscreen,
                            left_traffic_inset,
                            draw_custom_traffic_lights,
                            chat_area_w,
                            cx,
                        )),
                )
            });

        let body = if !self.sidebar_open {
            div().size_full().bg(bg_solid).child(right_workspace).into_any_element()
        } else {
            // Zero-lag floating sidebar layout over unified window background:
            // displaces the chat area with an 8px floating card margin and soft pill resize handle.
            h_flex()
                .size_full()
                .min_w_0()
                .min_h_0()
                .bg(bg_solid)
                .child(
                    div()
                        .relative()
                        .w(px(sidebar_w))
                        .flex_shrink_0()
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        // Match top & bottom background scrim behind the floating left sidebar card
                        // so the backdrop flows seamlessly edge-to-edge with zero vertical seam.
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(52.))
                                .bg(top_fade),
                        )
                        .when(has_chat_bottom_fade, |col| {
                            col.child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .right_0()
                                    .h(px(bottom_fade_h))
                                    .bg(bottom_fade),
                            )
                        })
                        .child(
                            div()
                                .relative()
                                .size_full()
                                .min_h_0()
                                .pt(px(8.))
                                .pb(px(8.))
                                .pl(px(8.))
                                .pr(px(2.))
                                .child(self.render_sidebar(left_traffic_inset, is_fullscreen, cx)),
                        ),
                )
                .child(
                    div()
                        .id("sidebar-resize-handle")
                        .relative()
                        .w(px(6.))
                        .ml(px(-3.))
                        .mr(px(-3.))
                        .h_full()
                        .flex_shrink_0()
                        .cursor_col_resize()
                        .flex()
                        .items_center()
                        .justify_center()
                        .group("sb-resize")
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if ev.click_count >= 2 {
                                this.sidebar_width = SIDEBAR_MIN_W;
                                this.sidebar_drag_preview = None;
                            } else {
                                this.sidebar_drag_preview = Some(this.sidebar_width);
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w(px(3.))
                                .h(px(40.))
                                .rounded_full()
                                .bg(splitter_hairline)
                                .group_hover("sb-resize", move |s| s.bg(splitter_pill_hover)),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .min_h_0()
                        .child(right_workspace)
                        .when(self.sidebar_menu_open, |ws| {
                            ws.child(
                                div()
                                    .id("sidebar-menu-dismiss-backdrop")
                                    .absolute()
                                    .inset_0()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.sidebar_menu_open = false;
                                            cx.notify();
                                        }),
                                    ),
                            )
                        }),
                )
                .into_any_element()
        };

        let drag_overlay = if let Some(preview_x) = self.sidebar_drag_preview {
            let guide_col = if is_dark { rgba(0xffffff42) } else { rgba(0x00000038) };
            let pal = floating_palette(is_dark);
            let fg = cx.theme().foreground;
            Some(
                div()
                    .id("sidebar-resize-overlay")
                    .occlude()
                    .absolute()
                    .inset_0()
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.sidebar_drag_preview.take() {
                            this.sidebar_width = p.clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.sidebar_drag_preview = None;
                        cx.notify();
                    }))
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                        let next = ev.position.x.as_f32().clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
                        if ev.pressed_button != Some(MouseButton::Left) {
                            this.sidebar_width = this
                                .sidebar_drag_preview
                                .take()
                                .unwrap_or(next)
                                .clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
                            cx.notify();
                            return;
                        }
                        if this.sidebar_drag_preview.map(|p| (p - next).abs() >= 1.0).unwrap_or(true) {
                            this.sidebar_drag_preview = Some(next);
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, ev: &gpui::MouseUpEvent, _, cx| {
                        let next = ev.position.x.as_f32().clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
                        this.sidebar_width = next;
                        this.sidebar_drag_preview = None;
                        cx.notify();
                    }))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.sidebar_drag_preview.take() {
                            this.sidebar_width = p.clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .bottom(px(8.))
                            .left(px(preview_x))
                            .w(px(2.))
                            .bg(guide_col),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(42.))
                            .left(px(preview_x + 10.))
                            .px_2()
                            .py(px(2.))
                            .rounded_full()
                            .bg(pal.menu_bg)
                            .border_1()
                            .border_color(pal.border)
                            .shadow(floating_card_shadow(is_dark, false))
                            .text_size(px(10.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(fg)
                            .child(format!("{preview_x:.0}px")),
                    )
                    .into_any_element(),
            )
        } else if let Some(preview_x) = self.right_panel_drag_preview {
            let guide_col = if is_dark { rgba(0xffffff42) } else { rgba(0x00000038) };
            let min_x = vp_w - max_right_panel_w;
            let max_x = vp_w - min_right_panel_w;
            let clamped_x = preview_x.clamp(min_x, max_x);
            let next_w = vp_w - clamped_x;
            let pal = floating_palette(is_dark);
            let fg = cx.theme().foreground;
            Some(
                div()
                    .id("right-panel-resize-overlay")
                    .occlude()
                    .absolute()
                    .inset_0()
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        if let Some(x) = this.right_panel_drag_preview.take() {
                            this.right_panel_width = (vp_w - x).clamp(min_right_panel_w, max_right_panel_w);
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.right_panel_drag_preview = None;
                        cx.notify();
                    }))
                    .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _, cx| {
                        let x = ev.position.x.as_f32();
                        if ev.pressed_button != Some(MouseButton::Left) {
                            if let Some(prev) = this.right_panel_drag_preview.take() {
                                this.right_panel_width = (vp_w - prev).clamp(min_right_panel_w, max_right_panel_w);
                            }
                            cx.notify();
                            return;
                        }
                        if this.right_panel_drag_preview.map(|p| (p - x).abs() >= 1.0).unwrap_or(true) {
                            this.right_panel_drag_preview = Some(x);
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(move |this, ev: &gpui::MouseUpEvent, _, cx| {
                        let w = (vp_w - ev.position.x.as_f32()).clamp(min_right_panel_w, max_right_panel_w);
                        this.right_panel_width = w;
                        this.right_panel_drag_preview = None;
                        cx.notify();
                    }))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        if let Some(x) = this.right_panel_drag_preview.take() {
                            this.right_panel_width = (vp_w - x).clamp(min_right_panel_w, max_right_panel_w);
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .absolute()
                            .top(px(right_panel_top_pad))
                            .bottom(px(8.))
                            .left(px(clamped_x))
                            .w(px(2.))
                            .bg(guide_col),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(46.))
                            .left(px((clamped_x - 54.).max(12.)))
                            .px_2()
                            .py(px(2.))
                            .rounded_full()
                            .bg(pal.menu_bg)
                            .border_1()
                            .border_color(pal.border)
                            .shadow(floating_card_shadow(is_dark, false))
                            .text_size(px(10.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(fg)
                            .child(format!("{next_w:.0}px")),
                    )
                    .into_any_element(),
            )
        } else {
            None
        };

        let root_el = div()
            .id("cockpit-root-drop")
            .relative()
            .size_full()
            .capture_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, window, cx| {
                let mods = ev.keystroke.modifiers;
                if ev.keystroke.key.eq_ignore_ascii_case("f11")
                    && !mods.control
                    && !mods.alt
                    && !mods.platform
                    && !mods.shift
                {
                    window.toggle_fullscreen();
                    cx.stop_propagation();
                    return;
                }
                // Alt+N -> jump to next thread requiring attention.
                if mods.alt && !mods.control && !mods.platform && ev.keystroke.key.eq_ignore_ascii_case("n") {
                    this.jump_next_attention_thread(window, cx);
                    cx.stop_propagation();
                    return;
                }
                // Ctrl+Shift+E -> toggle Technical Errors modal.
                if (mods.control || mods.platform)
                    && mods.shift
                    && !mods.alt
                    && ev.keystroke.key.eq_ignore_ascii_case("e")
                {
                    if this.active_modal == Some(ActiveModal::BugReport) {
                        this.active_modal = None;
                        cx.notify();
                    } else {
                        this.open_bug_detector(cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                // Ctrl+N / Cmd+N -> New Chat.
                if (mods.control || mods.platform)
                    && !mods.alt
                    && !mods.shift
                    && ev.keystroke.key.eq_ignore_ascii_case("n")
                {
                    this.new_chat(window, cx);
                    cx.stop_propagation();
                    return;
                }
                // Ctrl+K -> Command Palette.
                if (mods.control || mods.platform) && !mods.alt && !mods.shift && ev.keystroke.key.eq_ignore_ascii_case("k") {
                    if this.active_modal == Some(ActiveModal::CommandPalette) {
                        this.active_modal = None;
                    } else {
                        this.active_modal = Some(ActiveModal::CommandPalette);
                        this.palette_input.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.focus(window, cx);
                        });
                    }
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                // Ctrl+F -> Global Chat Search.
                if (mods.control || mods.platform) && !mods.alt && !mods.shift && ev.keystroke.key.eq_ignore_ascii_case("f") {
                    if this.active_modal == Some(ActiveModal::QuickSearch) {
                        this.active_modal = None;
                    } else {
                        this.active_modal = Some(ActiveModal::QuickSearch);
                        this.quick_search_input.update(cx, |s, cx| {
                            s.focus(window, cx);
                        });
                    }
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                // Escape -> cancel any stuck panel/titlebar drag first.
                if ev.keystroke.key.eq_ignore_ascii_case("escape")
                    && (this.sidebar_drag_preview.is_some()
                        || this.right_panel_drag_preview.is_some()
                        || this.titlebar_drag_armed)
                {
                    this.sidebar_drag_preview = None;
                    this.right_panel_drag_preview = None;
                    this.titlebar_drag_armed = false;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                // Escape -> cancel inline thread rename first.
                if ev.keystroke.key.eq_ignore_ascii_case("escape") && this.renaming_thread.is_some() {
                    this.cancel_rename_thread(cx);
                    cx.stop_propagation();
                    return;
                }
                // Escape -> close any open floating modal, sidebar menu, or worktree drawer.
                if ev.keystroke.key.eq_ignore_ascii_case("escape") && this.active_modal.is_some() {
                    this.active_modal = None;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if ev.keystroke.key.eq_ignore_ascii_case("escape") && this.sidebar_menu_open {
                    this.sidebar_menu_open = false;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if ev.keystroke.key.eq_ignore_ascii_case("escape") && this.worktree_diff_open {
                    this.worktree_diff_open = false;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                // Ctrl/Cmd+1..9 -> quick jump to thread 1..9 (disabled while a modal or inline rename is open).
                if this.active_modal.is_none()
                    && this.renaming_thread.is_none()
                    && (mods.control || mods.platform)
                    && !mods.alt
                    && !mods.shift
                    && let Some(digit) = ev.keystroke.key.chars().next().filter(|c| ev.keystroke.key.len() == 1 && ('1'..='9').contains(c))
                {
                    let slot = (digit as u8 - b'0') as usize;
                    this.jump_thread_by_shortcut(slot, window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.drop_external_paths(paths, cx);
            }))
            .child(div().size_full().child(body))
            .when_some(custom_traffic_lights, |root, lights| root.child(lights))
            .when_some(self.render_worktree_diff_drawer(cx), |root, drawer| root.child(drawer))
            .when_some(self.render_vpn_banner(cx), |root, toast| root.child(toast))
            .when_some(self.active_modal, |root, modal| {
                root.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(self.render_floating_modal_overlay(modal, cx)),
                )
            })
            .when_some(drag_overlay, |root, ov| root.child(ov));

        let elapsed_ms = render_start.elapsed().as_millis() as u64;
        let mut flush_jank: Option<(u32, u64, u32)> = None;
        if let Ok(mut st) = self.ui_jank_state.try_borrow_mut() {
            st.1 = st.1.saturating_add(1);
            if elapsed_ms > 16 {
                st.2 = st.2.saturating_add(1);
                if elapsed_ms > st.3 {
                    st.3 = elapsed_ms;
                }
            }
            if st.0.elapsed() >= std::time::Duration::from_secs(10) {
                if st.2 > 0 || st.1 >= 400 {
                    flush_jank = Some((st.2, st.3, st.1));
                }
                st.0 = std::time::Instant::now();
                st.1 = 0;
                st.2 = 0;
                st.3 = 0;
            }
        }
        if let Some((slow_frames, max_ms, redraws)) = flush_jank {
            std::thread::spawn(move || {
                orchestrator_runtime::telemetry::record_ui_jank(slow_frames, max_ms, redraws);
            });
        }
        root_el
    }
}

