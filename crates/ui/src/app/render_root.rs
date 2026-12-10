//! Implementación raíz `Render` de `AgentCockpitApp`: layout principal, redimensionado y atajos.

use super::*;

pub(in crate::app) const SIDEBAR_MIN_W: f32 = 260.0;
pub(in crate::app) const RIGHT_PANEL_MIN_W: f32 = 260.0;
pub(in crate::app) const SIDEBAR_MAX_W: f32 = 420.0;
pub(in crate::app) const SIDEBAR_COMPACT_BREAKPOINT: f32 = 860.0;
pub(in crate::app) const SIDEBAR_RESTORE_BREAKPOINT: f32 = 920.0;
const MIN_CHAT_W_DOCKED: f32 = 440.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::app) struct ResponsiveLayout {
    pub sidebar_w: f32,
    pub sidebar_overlay: bool,
    pub workspace_w: f32,
    pub min_right_panel_w: f32,
    pub max_right_panel_w: f32,
    pub right_panel_w: f32,
    pub chat_area_w: f32,
}

pub(in crate::app) fn compute_responsive_layout(
    vp_w: f32,
    sidebar_pref: f32,
    right_panel_pref: f32,
    sidebar_open: bool,
    right_panel_open: bool,
) -> ResponsiveLayout {
    let vp_w = vp_w.max(480.0);
    let proportional_sb_cap = if vp_w < 1060.0 {
        (vp_w * 0.28).clamp(SIDEBAR_MIN_W, 300.0)
    } else {
        (vp_w * 0.34).clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W)
    };
    let sidebar_w = if vp_w < SIDEBAR_COMPACT_BREAKPOINT {
        sidebar_pref.clamp(SIDEBAR_MIN_W, (vp_w - 48.0).clamp(SIDEBAR_MIN_W, 300.0))
    } else {
        sidebar_pref.clamp(SIDEBAR_MIN_W, proportional_sb_cap)
    };
    let reserved_right_min = right_panel_pref.clamp(280.0, 360.0);
    let sidebar_overlay = vp_w < SIDEBAR_COMPACT_BREAKPOINT
        || (right_panel_open && vp_w - sidebar_w - reserved_right_min < MIN_CHAT_W_DOCKED);
    let workspace_w = if sidebar_open && !sidebar_overlay {
        (vp_w - sidebar_w).max(320.0)
    } else {
        vp_w
    };
    let min_chat_for_right = if workspace_w <= 720.0 { 320.0 } else { 360.0 };
    let min_right_panel_w = RIGHT_PANEL_MIN_W;
    let max_right_panel_w = if workspace_w <= 720.0 {
        (workspace_w * 0.46).clamp(min_right_panel_w, 320.0)
    } else {
        (workspace_w - min_chat_for_right)
            .min(vp_w * 0.68)
            .max(min_right_panel_w)
    };
    let right_panel_w = right_panel_pref.clamp(min_right_panel_w, max_right_panel_w);
    let chat_area_w = (workspace_w - if right_panel_open { right_panel_w } else { 0.0 }).max(260.0);
    ResponsiveLayout {
        sidebar_w,
        sidebar_overlay,
        workspace_w,
        min_right_panel_w,
        max_right_panel_w,
        right_panel_w,
        chat_area_w,
    }
}

impl Render for AgentCockpitApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let render_start = std::time::Instant::now();
        crate::thumb_cache::drain_gpu_drops(window);
        let eff_glass = self.effective_glass_active();
        let eff_glass_pct = crate::theme::clamp_glass_opacity_pct(self.theme_glass_opacity_pct);
        if self.applied_window_glass != Some((eff_glass, eff_glass_pct)) {
            self.applied_window_glass = Some((eff_glass, eff_glass_pct));
            self.applied_glass_fullscreen = None;
            self.applied_glass_active = None;
            self.applied_glass_layout = None;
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
        let right_panel_mode: u8 = if self.subagent_view.is_some() {
            1
        } else if self.right_panel_terminal_open {
            2
        } else if self.right_panel_preview_open {
            3
        } else if self.right_panel_roblox_open {
            4
        } else if self.right_panel_changes_open {
            5
        } else if self.right_panel_media_open {
            6
        } else {
            7
        };
        let vp = window.viewport_size();
        let vp_w = vp.width.as_f32().max(480.0);
        let vp_h = vp.height.as_f32().max(320.0);
        // Auto-adapt sidebar visibility on window resize with hysteresis so dragging near the
        // breakpoint never flickers, while explicit user clicks always override auto-collapse.
        let needs_compact_sidebar = vp_w < SIDEBAR_COMPACT_BREAKPOINT
            || (self.right_panel_open && vp_w < 1020.0);
        if self.last_viewport_w <= 0.0 {
            if vp_w < SIDEBAR_COMPACT_BREAKPOINT && self.sidebar_open {
                self.sidebar_open = false;
                self.sidebar_auto_collapsed = true;
            }
        } else if needs_compact_sidebar
            && self.sidebar_open
            && !self.sidebar_auto_collapsed
            && vp_w < self.last_viewport_w
        {
            self.sidebar_open = false;
            self.sidebar_auto_collapsed = true;
        } else if !needs_compact_sidebar
            && vp_w >= SIDEBAR_RESTORE_BREAKPOINT
            && self.sidebar_auto_collapsed
            && !self.sidebar_open
        {
            self.sidebar_open = true;
            self.sidebar_auto_collapsed = false;
        }
        self.last_viewport_w = vp_w;

        let cur_view_key = (self.active_thread, self.project_hub_dir.clone());
        if !self.transitions_seeded {
            self.transitions_seeded = true;
            self.prev_sidebar_open = self.sidebar_open;
            self.prev_right_panel_open = self.right_panel_open;
            self.prev_right_panel_mode = right_panel_mode;
            self.prev_sidebar_menu_open = self.sidebar_menu_open;
            self.prev_active_modal = self.active_modal;
            self.prev_view_key = cur_view_key;
        } else {
            let now = std::time::Instant::now();
            if self.sidebar_open != self.prev_sidebar_open {
                self.prev_sidebar_open = self.sidebar_open;
                self.sidebar_anim_at = Some(now);
            }
            if self.right_panel_open != self.prev_right_panel_open {
                self.prev_right_panel_open = self.right_panel_open;
                self.right_panel_anim_at = Some(now);
            }
            if right_panel_mode != self.prev_right_panel_mode {
                self.prev_right_panel_mode = right_panel_mode;
                if self.right_panel_open {
                    self.right_panel_tab_seq = self.right_panel_tab_seq.wrapping_add(1);
                }
            }
            if self.sidebar_menu_open != self.prev_sidebar_menu_open {
                self.prev_sidebar_menu_open = self.sidebar_menu_open;
                self.sidebar_menu_anim_seq = self.sidebar_menu_anim_seq.wrapping_add(1);
            }
            if self.active_modal != self.prev_active_modal {
                let prev = self.prev_active_modal;
                self.prev_active_modal = self.active_modal;
                if let Some(next) = self.active_modal {
                    let staying_in_hub = !self.modal_standalone
                        && prev.is_some_and(extras_overlay::is_menu_hub_modal)
                        && extras_overlay::is_menu_hub_modal(next);
                    if !staying_in_hub {
                        self.modal_anim_seq = self.modal_anim_seq.wrapping_add(1);
                    }
                    if let Some(grp) = extras_overlay::menu_group_for_modal(next) {
                        self.sidebar_menu_section = Some(grp);
                    }
                } else {
                    self.modal_standalone = false;
                }
            }
            if cur_view_key != self.prev_view_key {
                self.prev_view_key = cur_view_key;
                self.view_anim_seq = self.view_anim_seq.wrapping_add(1);
                self.view_anim_at = Some(now);
            }
        }
        let sidebar_closing = !self.sidebar_open
            && self
                .sidebar_anim_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(640));
        let show_sidebar_inner = self.sidebar_open || sidebar_closing;
        let right_panel_closing = !self.right_panel_open
            && self
                .right_panel_anim_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(640));
        let show_right_panel_inner = self.right_panel_open || right_panel_closing;
        let is_fullscreen = window.is_fullscreen();
        if self.applied_glass_fullscreen != Some(is_fullscreen) {
            self.applied_glass_fullscreen = Some(is_fullscreen);
            if eff_glass {
                crate::macos_glass::sync_window_glass_fullscreen(window, is_fullscreen);
            }
        }
        let is_window_active = window.is_window_active();
        self.window_active = is_window_active;
        if self.applied_glass_active != Some(is_window_active) {
            self.applied_glass_active = Some(is_window_active);
            if eff_glass {
                crate::macos_glass::sync_window_glass_active(window, is_window_active);
            }
        }
        let is_csd = matches!(window.window_decorations(), gpui::Decorations::Client { .. });
        let has_native_macos_lights = cfg!(target_os = "macos") && !is_fullscreen;
        // Unified macOS-style traffic lights on Windows & Linux so visual chrome matches macOS 1:1.
        let draw_custom_traffic_lights = !cfg!(target_os = "macos")
            && !is_fullscreen
            && prefers_left_window_controls();
        let left_traffic_inset = has_native_macos_lights || draw_custom_traffic_lights;
        let custom_traffic_lights = draw_custom_traffic_lights
            .then(|| self.render_custom_traffic_lights(window, cx));
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let glass_panels_floating = pal.glass && !pal.high_contrast;
        let splitter_hairline = pal.hairline;
        let splitter_pill_hover = pal.row_active_border;
        let layout = compute_responsive_layout(
            vp_w,
            self.sidebar_width,
            self.right_panel_width,
            self.sidebar_open,
            self.right_panel_open,
        );
        let sidebar_w = layout.sidebar_w;
        let sidebar_overlay = layout.sidebar_overlay;
        let docked_sidebar_open = self.sidebar_open && !sidebar_overlay;
        let min_right_panel_w = layout.min_right_panel_w;
        let max_right_panel_w = layout.max_right_panel_w;
        let right_panel_w = layout.right_panel_w;

        let native_glass = eff_glass && crate::macos_glass::has_native_liquid_glass();
        let chat_translucent = glass_panels_floating && !is_fullscreen && is_window_active;
        // On Windows & Linux in Liquid Glass mode, keep `body` transparent and paint solid `bg_opaque`
        // across the chat column + outer 8px panel margins (matching macOS Tahoe's cutout mask):
        // zero transparent outer rim, and live Acrylic/Blur shines exclusively through left & right panels.
        let fallback_glass_cutout = chat_translucent && !native_glass;
        let bg_solid = cx.theme().background;
        let bg_opaque = gpui::Hsla { alpha: 1.0, ..bg_solid };
        // On macOS / left-traffic-lights / fullscreen there are no right-edge window buttons,
        // so scope the floating header strictly to the chat pane and keep the header aligned
        // with the floating 8px-inset sidebar & right panel in BOTH windowed and fullscreen.
        let right_panel_full_height = left_traffic_inset || is_fullscreen;
        let right_panel_top_pad = if right_panel_full_height { 8.0 } else { 38.0 };
        let header_top_inset = if right_panel_full_height { px(8.) } else { px(0.) };
        let header_scrim_solid_h: f32 = if right_panel_full_height { 44.0 } else { 36.0 };
        // Two-stage eased top scrim (shoulder + feathered tail) so scrolled chat text
        // dissolves softly beneath the floating project/chat breadcrumb without a hard seam.
        let top_fade_mid = gpui::Hsla { alpha: 0.36, ..bg_opaque };
        let top_fade_upper = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(bg_opaque, 0.0),
            gpui::linear_color_stop(top_fade_mid, 1.0),
        );
        let top_fade_lower = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(top_fade_mid, 0.0),
            gpui::linear_color_stop(gpui::Hsla { alpha: 0.0, ..bg_opaque }, 1.0),
        );
        // Dark frosted progressive top scrim (3-stage eased curve) so scrolled chat text
        // dissolves cleanly beneath the borderless header breadcrumb & bare icons — no pills needed.
        let split_active = self
            .split_thread
            .is_some_and(|sid| Some(sid) != self.active_thread);
        let glass_top_total_h: f32 = if split_active { 45.0 } else { 72.0 };
        let (glass_top_h1, glass_top_h2, glass_top_h3, glass_top_a1, glass_top_a2) = if split_active {
            (25.0_f32, 11.0_f32, 9.0_f32, 0.80_f32, 0.36_f32)
        } else {
            (36.0_f32, 18.0_f32, 18.0_f32, 0.78_f32, 0.28_f32)
        };
        let glass_top_c0 = gpui::Hsla { alpha: 0.92, ..bg_opaque };
        let glass_top_c1 = gpui::Hsla { alpha: glass_top_a1, ..bg_opaque };
        let glass_top_c2 = gpui::Hsla { alpha: glass_top_a2, ..bg_opaque };
        let glass_top_c3 = gpui::Hsla { alpha: 0.0, ..bg_opaque };
        let glass_top_fade_1 = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(glass_top_c0, 0.0),
            gpui::linear_color_stop(glass_top_c1, 1.0),
        );
        let glass_top_fade_2 = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(glass_top_c1, 0.0),
            gpui::linear_color_stop(glass_top_c2, 1.0),
        );
        let glass_top_fade_3 = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(glass_top_c2, 0.0),
            gpui::linear_color_stop(glass_top_c3, 1.0),
        );
        let has_chat_bottom_fade = self.project_hub_dir.is_none()
            && self
                .active_thread_ref()
                .is_some_and(|t| !t.turns.is_empty());
        let chat_scrolled_up = has_chat_bottom_fade && self.chat_is_scrolled_up();
        let (bottom_fade_h, bottom_fade_max) =
            self.chat_bottom_fade_params(chat_translucent, chat_scrolled_up, cx);
        let bottom_fade = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(gpui::Hsla { alpha: 0.0, ..bg_opaque }, 0.0),
            gpui::linear_color_stop(gpui::Hsla { alpha: bottom_fade_max, ..bg_opaque }, 1.0),
        );
        let chat_area_w = layout.chat_area_w;
        if eff_glass {
            let next_layout = crate::macos_glass::GlassPanelLayout {
                viewport_w: f64::from(vp_w),
                viewport_h: f64::from(vp_h),
                sidebar: (self.sidebar_open && !sidebar_overlay).then(|| crate::macos_glass::GlassPanelRect {
                    x: 8.0,
                    y_top: 8.0,
                    w: (f64::from(sidebar_w) - 12.0).max(0.0),
                    h: (f64::from(vp_h) - 16.0).max(0.0),
                }),
                // Keep the main chat frameless (no floating box/rim around chat);
                // only the floating sidebar and right panel get native per-panel glass frames.
                chat: None,
                right_panel: self.right_panel_open.then(|| crate::macos_glass::GlassPanelRect {
                    x: f64::from(vp_w - right_panel_w) + 4.0,
                    y_top: f64::from(right_panel_top_pad),
                    w: (f64::from(right_panel_w) - 12.0).max(0.0),
                    h: (f64::from(vp_h) - f64::from(right_panel_top_pad) - 8.0).max(0.0),
                }),
                left_gutter_w: if docked_sidebar_open { f64::from(sidebar_w) } else { 0.0 },
                right_gutter_w: if self.right_panel_open { f64::from(right_panel_w) } else { 0.0 },
                top_scrim_h: if chat_translucent { f64::from(glass_top_total_h) } else { 0.0 },
                bottom_scrim_h: if has_chat_bottom_fade && chat_translucent {
                    f64::from(bottom_fade_h)
                } else {
                    0.0
                },
                bottom_scrim_alpha: if has_chat_bottom_fade && chat_translucent {
                    f64::from(bottom_fade_max)
                } else {
                    0.0
                },
            };
            if self.applied_glass_layout != Some(next_layout) {
                self.applied_glass_layout = Some(next_layout);
                crate::macos_glass::sync_window_glass_panels(window, next_layout);
            }
        }

        let view_animating = self.view_anim_seq > 0
            && self
                .view_anim_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(620));
        let main_chat_el = if view_animating {
            div()
                .size_full()
                .min_w_0()
                .min_h_0()
                .child(self.render_main_chat(chat_area_w, cx))
                .with_spring(
                    ("chat-view-swap", self.view_anim_seq),
                    gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                    |el, t| {
                        let k = t.clamp(0.0, 1.0);
                        el.opacity(0.45 + 0.55 * k)
                    },
                )
                .into_any_element()
        } else {
            self.render_main_chat(chat_area_w, cx).into_any_element()
        };

        let chat_pane = v_flex()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            // On Windows/Linux Liquid Glass, paint solid `bg_opaque` over the chat pane so it
            // matches macOS Tahoe's opaque cutout center while side panels stay translucent glass.
            .when(fallback_glass_cutout, |p| p.bg(bg_opaque))
            .child(main_chat_el)
            .when(right_panel_full_height, |pane| {
                pane
                    .when(!chat_translucent, |p| {
                        // Opaque / Fullscreen: solid titlebar safe band + 2-stage eased fade so
                        // scrolled chat prose dissolves seamlessly beneath the header.
                        p.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(header_scrim_solid_h))
                                .bg(bg_opaque),
                        )
                        .when(!split_active, |p| {
                            p.child(
                                div()
                                    .absolute()
                                    .top(px(header_scrim_solid_h))
                                    .left_0()
                                    .right_0()
                                    .h(px(8.))
                                    .bg(top_fade_upper),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(header_scrim_solid_h + 8.))
                                    .left_0()
                                    .right_0()
                                    .h(px(12.))
                                    .bg(top_fade_lower),
                            )
                        })
                    })
                    .when(chat_translucent, |p| {
                        // Translucent Glass/Blur (windowed): dark frosted progressive top fade
                        // so scrolled text softens behind borderless header controls with zero seam.
                        p.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(glass_top_h1))
                                .bg(glass_top_fade_1),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(glass_top_h1))
                                .left_0()
                                .right_0()
                                .h(px(glass_top_h2))
                                .bg(glass_top_fade_2),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(glass_top_h1 + glass_top_h2))
                                .left_0()
                                .right_0()
                                .h(px(glass_top_h3))
                                .bg(glass_top_fade_3),
                        )
                    })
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
                                docked_sidebar_open,
                                chat_area_w,
                                cx,
                            )),
                    )
            })
            .into_any_element();

        let right_panel_target = if self.right_panel_open { 1.0_f32 } else { 0.0_f32 };
        let right_panel_slot_base = div()
            .relative()
            .flex()
            .justify_start()
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .when(show_right_panel_inner, |slot| {
                slot.child(
                    div()
                        .relative()
                        .w(px(right_panel_w))
                        .flex_shrink_0()
                        .h_full()
                        .min_h_0()
                        .when(pal.glass && pal.high_contrast, |col| {
                            col.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .right_0()
                                    .h(px(glass_top_h1))
                                    .bg(glass_top_fade_1),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(glass_top_h1))
                                    .left_0()
                                    .right_0()
                                    .h(px(glass_top_h2))
                                    .bg(glass_top_fade_2),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(glass_top_h1 + glass_top_h2))
                                    .left_0()
                                    .right_0()
                                    .h(px(glass_top_h3))
                                    .bg(glass_top_fade_3),
                            )
                        })
                        .when(
                            has_chat_bottom_fade && pal.glass && pal.high_contrast,
                            |col| {
                                col.child(
                                    div()
                                        .absolute()
                                        .bottom_0()
                                        .left_0()
                                        .right_0()
                                        .h(px(bottom_fade_h))
                                        .bg(bottom_fade),
                                )
                            },
                        )
                        .child(
                            div()
                                .relative()
                                .size_full()
                                .min_h_0()
                                .child(self.render_right_panel(right_panel_top_pad, is_fullscreen, cx))
                                // Solid outer margin frame around floating right panel in Win/Linux glass
                                // so no transparent outer rim appears around the window edges.
                                .when(fallback_glass_cutout, |wrap| {
                                    wrap.child(div().absolute().top_0().left_0().right_0().h(px(right_panel_top_pad)).bg(bg_opaque))
                                        .child(div().absolute().bottom_0().left_0().right_0().h(px(8.)).bg(bg_opaque))
                                        .child(div().absolute().top_0().bottom_0().right_0().w(px(8.)).bg(bg_opaque))
                                        .child(div().absolute().top_0().bottom_0().left_0().w(px(4.)).bg(bg_opaque))
                                }),
                        ),
                )
            });
        let right_panel_slot = right_panel_slot_base
            .with_spring(
                "right-panel-slide-spring",
                gpui::SpringAnimation::new(panel_slide_spring()).to(right_panel_target),
                move |slot, t| {
                    let k = t.clamp(0.0, 1.0);
                    slot.w(px(right_panel_w * k))
                        .opacity((k * 1.15).clamp(0.0, 1.0))
                },
            )
            .into_any_element();

        let right_workspace = v_flex()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                // Smooth physics-spring right panel split with NO idle vertical line beside the floating card.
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
                    .when(self.right_panel_open, |row| {
                        row.child(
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
                    })
                    .child(right_panel_slot),
            )
            .when(!right_panel_full_height, |ws| {
                ws.when(!chat_translucent, |w| {
                    w.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(header_scrim_solid_h))
                            .bg(bg_opaque),
                    )
                    .when(!split_active, |w| {
                        w.child(
                            div()
                                .absolute()
                                .top(px(header_scrim_solid_h))
                                .left_0()
                                .right_0()
                                .h(px(8.))
                                .bg(top_fade_upper),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(header_scrim_solid_h + 8.))
                                .left_0()
                                .right_0()
                                .h(px(12.))
                                .bg(top_fade_lower),
                        )
                    })
                })
                .when(chat_translucent, |w| {
                    w.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(glass_top_h1))
                            .bg(glass_top_fade_1),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(glass_top_h1))
                            .left_0()
                            .right_0()
                            .h(px(glass_top_h2))
                            .bg(glass_top_fade_2),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(glass_top_h1 + glass_top_h2))
                            .left_0()
                            .right_0()
                            .h(px(glass_top_h3))
                            .bg(glass_top_fade_3),
                    )
                })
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
                            docked_sidebar_open,
                            chat_area_w,
                            cx,
                        )),
                )
            });

        let sidebar_target = if self.sidebar_open { 1.0_f32 } else { 0.0_f32 };
        let sidebar_slot_base = div()
            .relative()
            .flex()
            .justify_end()
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .when(show_sidebar_inner, |slot| {
                slot.child(
                    div()
                        .relative()
                        .w(px(sidebar_w))
                        .flex_shrink_0()
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        .when(pal.glass && pal.high_contrast, |col| {
                            col.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .right_0()
                                    .h(px(glass_top_h1))
                                    .bg(glass_top_fade_1),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(glass_top_h1))
                                    .left_0()
                                    .right_0()
                                    .h(px(glass_top_h2))
                                    .bg(glass_top_fade_2),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(glass_top_h1 + glass_top_h2))
                                    .left_0()
                                    .right_0()
                                    .h(px(glass_top_h3))
                                    .bg(glass_top_fade_3),
                            )
                        })
                        .when(
                            has_chat_bottom_fade && pal.glass && pal.high_contrast,
                            |col| {
                                col.child(
                                    div()
                                        .absolute()
                                        .bottom_0()
                                        .left_0()
                                        .right_0()
                                        .h(px(bottom_fade_h))
                                        .bg(bottom_fade),
                                )
                            },
                        )
                        .child(
                            div()
                                .relative()
                                .size_full()
                                .min_h_0()
                                .pt(px(8.))
                                .pb(px(8.))
                                .pl(px(8.))
                                .pr(px(4.))
                                .child(self.render_sidebar(left_traffic_inset, is_fullscreen, false, cx))
                                // Solid outer margin frame around floating sidebar in Win/Linux glass
                                // so no transparent outer rim appears around the window edges.
                                .when(fallback_glass_cutout, |wrap| {
                                    wrap.child(div().absolute().top_0().left_0().right_0().h(px(8.)).bg(bg_opaque))
                                        .child(div().absolute().bottom_0().left_0().right_0().h(px(8.)).bg(bg_opaque))
                                        .child(div().absolute().top_0().bottom_0().left_0().w(px(8.)).bg(bg_opaque))
                                        .child(div().absolute().top_0().bottom_0().right_0().w(px(4.)).bg(bg_opaque))
                                }),
                        ),
                )
            });
        let sidebar_slot = sidebar_slot_base
            .with_spring(
                "sidebar-slide-spring",
                gpui::SpringAnimation::new(panel_slide_spring()).to(sidebar_target),
                move |slot, t| {
                    let k = t.clamp(0.0, 1.0);
                    slot.w(px(sidebar_w * k))
                        .opacity((k * 1.15).clamp(0.0, 1.0))
                },
            )
            .into_any_element();

        // Smooth physics-spring floating sidebar layout over unified window background:
        // glides open/closed from the left edge while seamlessly displacing the chat area.
        // In Liquid Glass mode, keep `body` transparent so the native macOS vibrancy shines
        // cleanly into the 8px Tahoe outer margin and sidebars without double-compositing.
        let overlay_scrim = if is_dark {
            rgba(0x00000048)
        } else {
            rgba(0x00000022)
        };
        let body = div()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .when(!native_glass && !fallback_glass_cutout, |d| {
                d.bg(bg_opaque)
            })
            .child(
                h_flex()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .when(!sidebar_overlay, |row| row.child(sidebar_slot))
                    .when(docked_sidebar_open, |row| {
                        row.child(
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
                                        this.sidebar_width = 280.0;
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
                    })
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
                    ),
            )
            // Compact window overlay drawer: keeps the chat full-width instead of crushing it.
            .when(sidebar_overlay && (self.sidebar_open || sidebar_closing), |root| {
                let overlay_target = if self.sidebar_open { 1.0_f32 } else { 0.0_f32 };
                root.child(
                    div()
                        .id("sidebar-overlay-backdrop")
                        .absolute()
                        .inset_0()
                        .bg(overlay_scrim)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.sidebar_menu_open = false;
                                this.sidebar_open = false;
                                this.sidebar_auto_collapsed = false;
                                cx.notify();
                            }),
                        )
                        .with_spring(
                            "sidebar-overlay-scrim-spring",
                            gpui::SpringAnimation::new(panel_slide_spring())
                                .to(overlay_target)
                                .from(0.0_f32),
                            |el, t| el.opacity(t.clamp(0.0, 1.0)),
                        ),
                )
                .child(
                    div()
                        .id("sidebar-overlay-drawer")
                        .occlude()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(px(sidebar_w))
                        .pt(px(8.))
                        .pb(px(8.))
                        .pl(px(8.))
                        .pr(px(4.))
                        .child(self.render_sidebar(left_traffic_inset, is_fullscreen, true, cx))
                        .with_spring(
                            "sidebar-overlay-slide",
                            gpui::SpringAnimation::new(panel_slide_spring())
                                .to(overlay_target)
                                .from(0.0_f32),
                            move |el, t| {
                                let k = t.clamp(0.0, 1.0);
                                el.ml(px(-sidebar_w * (1.0 - k)))
                                    .opacity((0.25 + 0.75 * k).clamp(0.0, 1.0))
                            },
                        ),
                )
            })
            .into_any_element();

        let drag_overlay = if let Some(preview_x) = self.sidebar_drag_preview {
            let guide_col = pal.row_active_border;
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
            let guide_col = pal.row_active_border;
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
            .when(is_csd && !is_fullscreen, |root| {
                root.rounded(crate::theme::radius::window())
                    .rounded_smoothing_ios()
                    .overflow_hidden()
                    .border_1()
                    .border_color(pal.hairline)
            })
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
                // Escape -> cancel inline thread rename or queued-message edit first.
                if ev.keystroke.key.eq_ignore_ascii_case("escape") && this.renaming_thread.is_some() {
                    this.cancel_rename_thread(cx);
                    cx.stop_propagation();
                    return;
                }
                if ev.keystroke.key.eq_ignore_ascii_case("escape") && this.editing_queue_item.is_some() {
                    if let Some((tid, _)) = this.editing_queue_item.take()
                        && let Some(t) = this.threads.iter_mut().find(|x| x.id == tid)
                        && !t.is_running()
                        && !t.queued_prompts.is_empty()
                    {
                        t.queue_paused = true;
                    }
                    this.draft_was_empty = true;
                    this.prompt_input.update(cx, |i, cx| i.set_value("", window, cx));
                    this.attachments.clear();
                    this.attach_notice = None;
                    cx.notify();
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
                        .child(self.render_floating_modal_overlay(modal, is_fullscreen, cx)),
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

#[cfg(test)]
mod responsive_layout_tests {
    use super::*;

    #[test]
    fn narrow_window_uses_overlay_sidebar_and_keeps_full_chat_width() {
        let lay = compute_responsive_layout(700.0, 300.0, 380.0, true, false);
        assert!(lay.sidebar_overlay, "sidebar should overlay below 860px");
        assert!((lay.workspace_w - 700.0).abs() < 0.01);
        assert!((lay.chat_area_w - 700.0).abs() < 0.01);
        assert!(lay.sidebar_w >= SIDEBAR_MIN_W && lay.sidebar_w <= 300.0);
    }

    #[test]
    fn narrow_window_with_right_panel_preserves_readable_chat() {
        let lay = compute_responsive_layout(680.0, 300.0, 420.0, true, true);
        assert!(lay.sidebar_overlay);
        assert!(lay.chat_area_w >= 340.0, "chat_area_w={} should stay readable", lay.chat_area_w);
        assert!(lay.right_panel_w <= 320.0);
    }

    #[test]
    fn medium_window_scales_sidebar_proportionally() {
        let lay = compute_responsive_layout(960.0, 340.0, 380.0, true, false);
        assert!(!lay.sidebar_overlay);
        assert!(lay.sidebar_w <= 300.0 && lay.sidebar_w >= SIDEBAR_MIN_W);
        assert!(lay.chat_area_w >= 660.0);
    }

    #[test]
    fn medium_window_with_both_panels_switches_sidebar_to_overlay() {
        let lay = compute_responsive_layout(880.0, 300.0, 380.0, true, true);
        assert!(lay.sidebar_overlay, "both panels at 880px should overlay sidebar");
        assert!(lay.chat_area_w >= 380.0);
    }

    #[test]
    fn desktop_wide_window_docks_both_panels_comfortably() {
        let lay = compute_responsive_layout(1440.0, 300.0, 380.0, true, true);
        assert!(!lay.sidebar_overlay);
        assert!((lay.sidebar_w - 300.0).abs() < 0.01);
        assert!((lay.right_panel_w - 380.0).abs() < 0.01);
        assert!((lay.chat_area_w - 760.0).abs() < 0.01);
    }

    #[test]
    fn side_panels_enforce_260px_minimum() {
        let lay = compute_responsive_layout(1280.0, 180.0, 180.0, true, true);
        assert!(lay.sidebar_w >= 260.0, "sidebar_w={} < 260", lay.sidebar_w);
        assert!(lay.right_panel_w >= 260.0, "right_panel_w={} < 260", lay.right_panel_w);
        assert!(lay.min_right_panel_w >= 260.0);
    }
}

