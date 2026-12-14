//! Implementación raíz `Render` de `AgentCockpitApp`: layout principal, redimensionado y atajos.

use crate::readability::ui_px;
use super::*;
use gpui_kit::component::{FocusTrapElement as _, WindowExt as _};

fn workspace_layer(covered: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id("cockpit-workspace")
        .size_full()
        .when(covered, |layer| layer.aria_hidden())
}

fn cycle_modal_focus(
    start: &gpui::FocusHandle,
    end: &gpui::FocusHandle,
    reverse: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    let step = |window: &mut Window, cx: &mut gpui::App| {
        if reverse {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
    };
    step(window, cx);
    if !start.contains_focused(window, cx) {
        // Jump over the thread list in one step, regardless of how many rows it has.
        window.focus(if reverse { end } else { start }, cx);
        step(window, cx);
        if !start.contains_focused(window, cx) {
            window.focus(start, cx);
        }
    }
    window.prevent_default();
    cx.stop_propagation();
}

pub(in crate::app) const SIDEBAR_MIN_W: f32 = 270.0;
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
    let vp_w = vp_w.max(260.0);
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

impl AgentCockpitApp {
    /// Keep the close button pinned and allow the tool strip to scroll on narrow drawers.
    pub(in crate::app) fn drawer_actions(actions: gpui::Div) -> gpui::AnyElement {
        if cfg!(target_os = "windows") {
            div().id("drawer-actions").min_w_0().overflow_x_scroll()
                .child(actions.flex_shrink_0()).into_any_element()
        } else {
            actions.into_any_element()
        }
    }

    /// Right padding reserved inside top-right panel headers for native Windows/Linux-CSD
    /// `— □ ×` window controls when the floating right panel is aligned full-height (`top: 8px`).
    pub(in crate::app) fn right_panel_win_ctrl_pad(&self) -> f32 {
        let is_fullscreen = self.applied_glass_fullscreen.unwrap_or(false);
        let has_right_ctrls =
            !cfg!(target_os = "macos") && !prefers_left_window_controls() && !is_fullscreen;
        if has_right_ctrls { 108.0 } else { 0.0 }
    }
}

impl Render for AgentCockpitApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::readability::apply(window);
        let has_pet = self.desktop_pets.values().any(|b| b.view.upgrade().is_some());
        #[cfg(target_os = "linux")]
        let has_pet = has_pet || (!self.embedded_profiles.is_empty() && window.is_window_active());
        let track_surfaces = has_pet && self.active_modal.is_none() && !cx.reduce_motion();
        crate::pet_surfaces::begin(window, cx, track_surfaces);
        let render_start = std::time::Instant::now();
        self.sync_notices(cx);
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
        if let Some(owner) = self.composers.reload.take()
            && self.composers.owner == owner
        {
            let draft = self.composers.text(&self.threads).to_owned();
            self.draft_was_empty = draft.trim().is_empty();
            self.prompt_input.update(cx, |input, cx| input.set_value(draft, window, cx));
        }
        // Archive, split panes, imports and remote focus can change the active
        // thread without going through switch_to_thread.
        if self.composers.owner != self.rule_owner() {
            self.store_current_draft_before_switch(cx);
            self.restore_draft_into_input(window, cx);
        }
        let hide_timeline = self.simple_mode || !self.chat_timeline_open
            || self.project_hub_dir.is_some() || self.split_thread.is_some();
        if self.rendered_thread != self.active_thread || hide_timeline {
            if !self.timeline_selection.is_empty() {
                self.reset_timeline_selection();
            } else if self.timeline_hover_slot.is_some() {
                self.reset_timeline_hover();
            }
        }
        if self.rendered_thread != self.active_thread {
            self.switch_terminal_owner(window, cx);
            self.rendered_thread = self.active_thread;
            self.scroll_chat_to_bottom();
        } else {
            self.sync_chat_list_state();
        }
        if !self.right_panel_open || !self.right_panel_terminal_open {
            self.terminal_poll_task = None;
            self.process_log_task = None;
            self.process_log = None;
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
        let vp_w = crate::readability::logical(vp.width.as_f32()).max(1.);
        let vp_h = crate::readability::logical(vp.height.as_f32()).max(1.);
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
        if self.active_modal.is_none() && self.prev_active_modal.is_none() {
            self.modal_return_focus = window.focused(cx).map(|f| f.downgrade());
        } else if self.active_modal != self.prev_active_modal {
            let view = cx.weak_entity();
            let opening = self.active_modal.is_some();
            let handle = self.modal_focus.clone();
            let previous = self.modal_return_focus.clone();
            let restore = !opening
                && (handle.contains_focused(window, cx) || window.focused(cx).is_none());
            // Wait for the new focus tree. Search and the command palette may
            // have already moved focus directly into their own text fields.
            window.on_next_frame(move |window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                let _ = view.update(cx, |this, cx| {
                    if opening && this.active_modal.is_some() && !handle.contains_focused(window, cx) {
                        window.focus(&handle, cx);
                    } else if restore && this.active_modal.is_none() {
                        let target = previous.and_then(|f| f.upgrade())
                            .unwrap_or_else(|| this.prompt_input.read(cx).focus_handle(cx));
                        window.focus(&target, cx);
                    }
                });
            });
        }
        if self.active_modal != self.prev_active_modal || vp_w >= extras_overlay::HUB_INLINE_WIDTH {
            self.compact_modal_menu_open = false;
        }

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
            // Do not keep invisible closing panels mounted for a spring that
            // snaps to its resting frame with reduced motion.
            let start = (!cx.reduce_motion() && window.is_window_active())
                .then(std::time::Instant::now);
            if self.sidebar_open != self.prev_sidebar_open {
                self.prev_sidebar_open = self.sidebar_open;
                self.sidebar_anim_at = start;
            }
            if self.right_panel_open != self.prev_right_panel_open {
                self.prev_right_panel_open = self.right_panel_open;
                self.right_panel_anim_at = start;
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
                        self.sidebar_menu_collapsed_groups.remove(grp);
                        self.sidebar_menu_section = Some(grp);
                    }
                } else {
                    self.modal_standalone = false;
                }
            }
            if cur_view_key != self.prev_view_key {
                self.prev_view_key = cur_view_key;
                self.view_anim_seq = self.view_anim_seq.wrapping_add(1);
                self.view_anim_at = start;
            }
        }
        // Share a last frame with the glass cutouts and the timeline. A fast
        // reversal may settle the spring early, before the old panel is removed.
        let moving = |since: Option<std::time::Instant>| {
            !cx.reduce_motion() && window.is_window_active()
                && since.is_some_and(|t| t.elapsed() < Duration::from_millis(440))
        };
        let sidebar_sliding = moving(self.sidebar_anim_at);
        let right_panel_sliding = moving(self.right_panel_anim_at);
        if sidebar_sliding || right_panel_sliding {
            window.request_animation_frame();
        }
        if !sidebar_sliding {
            self.sidebar_anim_at = None;
        }
        if !right_panel_sliding {
            self.right_panel_anim_at = None;
        }
        let sidebar_closing = !self.sidebar_open && sidebar_sliding;
        let right_panel_closing = !self.right_panel_open && right_panel_sliding;
        let show_sidebar_inner = self.sidebar_open || sidebar_closing;
        let show_right_panel_inner = self.right_panel_open || right_panel_closing;
        let is_fullscreen = window.is_fullscreen();
        let (win_outer_radius, win_outer_ios_smooth) =
            crate::macos_glass::sync_window_rounded_region(vp.width.as_f32(), vp.height.as_f32(), is_fullscreen);
        if self.applied_glass_fullscreen != Some(is_fullscreen) {
            self.applied_glass_fullscreen = Some(is_fullscreen);
            crate::macos_glass::sync_window_glass_fullscreen(window, is_fullscreen);
        }
        let is_window_active = window.is_window_active();
        self.window_active = is_window_active;
        if self.applied_glass_active != Some(is_window_active) {
            self.applied_glass_active = Some(is_window_active);
            if eff_glass {
                crate::macos_glass::sync_window_glass_active(window, is_window_active);
            }
        }
        let decorations = window.window_decorations();
        let is_csd = matches!(decorations, gpui::Decorations::Client { .. });
        let round_content = win_outer_radius > 0.0
            && !window.is_maximized()
            && (cfg!(target_os = "windows")
                || matches!(decorations, gpui::Decorations::Client { tiling } if !tiling.is_tiled()));
        let outer_r = if round_content { win_outer_radius } else { 0.0 };
        let has_native_macos_lights = cfg!(target_os = "macos") && !is_fullscreen;
        // Server-decorated Linux windows already have controls supplied by the compositor.
        let draw_custom_traffic_lights = is_csd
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

        let native_glass = eff_glass && crate::macos_glass::has_native_glass_view();
        // Keep Liquid Glass translucent even when unfocused (only fullscreen on non-Windows goes solid).
        let chat_translucent = glass_panels_floating
            && (!is_fullscreen || cfg!(target_os = "windows"));
        let bg_solid = cx.theme().background;
        let bg_opaque = gpui::Hsla { alpha: 1.0, ..bg_solid };
        // Consistent 2-depth Liquid Glass hierarchy across Windows & Linux:
        // - Center chat + 8px outer gutters: airy translucent theme canvas across 20%..=95%.
        // - Floating left sidebar & right panel: punched cleanly out of `body` (matching macOS's
        //   `CAShapeLayer` mask) so live blurred Acrylic shines softly through their liquid glass cards.
        let full_glass_t = crate::theme::glass_opacity_t(eff_glass_pct);
        let full_glass_alpha = if cfg!(target_os = "windows") {
            let smooth_t = full_glass_t * full_glass_t * (3.0 - 2.0 * full_glass_t);
            (0.38 + 0.52 * smooth_t).clamp(0.38, 0.90)
        } else if is_dark {
            (0.36 + 0.54 * full_glass_t).clamp(0.36, 0.90)
        } else {
            (0.44 + 0.48 * full_glass_t).clamp(0.44, 0.92)
        };
        let bg_full_glass = gpui::Hsla { alpha: full_glass_alpha, ..bg_solid };
        // Keep left sidebar, center chat header, and right panel 100% flush at `top = 8px`
        // across macOS, Windows, and Linux. On Windows/Linux-CSD with right-side `— □ ×`
        // controls, our sleek rounded controls sit once at top-right (`top: 13px, right: 14px`).
        let has_right_win_controls = !left_traffic_inset
            && !is_fullscreen
            && (cfg!(target_os = "windows") || is_csd);
        let right_win_controls = has_right_win_controls
            .then(|| self.render_right_window_controls(window, cx));
        let right_panel_top_pad = 8.0_f32;
        let header_top_inset = ui_px(8.);
        let header_scrim_solid_h: f32 = 44.0;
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
        let (glass_top_c0, glass_top_c1, glass_top_c2) = (
            gpui::Hsla { alpha: 0.90, ..bg_opaque },
            gpui::Hsla { alpha: glass_top_a1, ..bg_opaque },
            gpui::Hsla { alpha: glass_top_a2, ..bg_opaque },
        );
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
        if (!self.timeline_selection.is_empty() || self.timeline_hover_slot.is_some())
            && (chat_area_w < chat_timeline::MIN_CHAT_WIDTH
                || self.active_thread_ref().is_none_or(|t| !t.turns.iter().any(|turn| turn.is_user)))
        {
            self.reset_timeline_selection();
        }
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

        let view_animating = !cx.reduce_motion() && window.is_window_active() && self.view_anim_seq > 0
            && self
                .view_anim_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(205));
        let main_chat_el = if view_animating {
            div()
                .size_full()
                .min_w_0()
                .min_h_0()
                .child(self.render_main_chat(chat_area_w, vp_h, cx))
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
            self.render_main_chat(chat_area_w, vp_h, cx).into_any_element()
        };

        let glass_panel_r = crate::theme::radius::PANEL;
        let sidebar_panel_hole: Vec<(f32, f32, f32, f32, f32)> =
            if docked_sidebar_open && !sidebar_sliding {
                let hw = (sidebar_w - 12.0).max(0.0);
                let hh = (vp_h - 16.0).max(0.0);
                if hw >= 2.0 && hh >= 2.0 {
                    vec![(8.0, 8.0, hw, hh, glass_panel_r)]
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
        let right_panel_hole: Vec<(f32, f32, f32, f32, f32)> =
            if self.right_panel_open && !right_panel_sliding {
                let hx = (vp_w - right_panel_w) + 4.0;
                let hw = (right_panel_w - 12.0).max(0.0);
                let hh = (vp_h - right_panel_top_pad - 8.0).max(0.0);
                if hw >= 2.0 && hh >= 2.0 {
                    vec![(hx, right_panel_top_pad, hw, hh, glass_panel_r)]
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
        let chat_header_reserve_right_controls =
            has_right_win_controls && !self.right_panel_open;
        let chat_pane = v_flex()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(main_chat_el)
            .when(!chat_translucent, |p| {
                // Opaque / Fullscreen: solid titlebar safe band + 2-stage eased fade so
                // scrolled chat prose dissolves seamlessly beneath the header.
                p.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(ui_px(header_scrim_solid_h))
                        .bg(bg_opaque),
                )
                .when(!split_active, |p| {
                    p.child(
                        div()
                            .absolute()
                            .top(ui_px(header_scrim_solid_h))
                            .left_0()
                            .right_0()
                            .h(ui_px(8.))
                            .bg(top_fade_upper),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(ui_px(header_scrim_solid_h + 8.))
                            .left_0()
                            .right_0()
                            .h(ui_px(12.))
                            .bg(top_fade_lower),
                    )
                })
            })
            .when(chat_translucent, |p| {
                // Translucent Glass/Blur: dark frosted progressive top fade strictly scoped to
                // the center chat column so scrolled text softens behind header controls without
                // ever slicing across the floating right panel.
                p.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(ui_px(glass_top_h1))
                        .bg(glass_top_fade_1),
                )
                .child(
                    div()
                        .absolute()
                        .top(ui_px(glass_top_h1))
                        .left_0()
                        .right_0()
                        .h(ui_px(glass_top_h2))
                        .bg(glass_top_fade_2),
                )
                .child(
                    div()
                        .absolute()
                        .top(ui_px(glass_top_h1 + glass_top_h2))
                        .left_0()
                        .right_0()
                        .h(ui_px(glass_top_h3))
                        .bg(glass_top_fade_3),
                )
            })
            // Floating transparent titlebar overlay strictly scoped to the chat column.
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
                        chat_header_reserve_right_controls,
                        docked_sidebar_open,
                        chat_area_w,
                        cx,
                    )),
            )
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
                        .w(ui_px(right_panel_w))
                        .flex_shrink_0()
                        .h_full()
                        .min_h_0()
                        .when(chat_translucent || (pal.glass && pal.high_contrast), |col| {
                            let rp_holes = if chat_translucent {
                                right_panel_hole.clone()
                            } else {
                                Vec::new()
                            };
                            col.child(self.with_panel_cutout_scrim(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .right_0()
                                    .h(ui_px(glass_top_h1)),
                                glass_top_fade_1,
                                rp_holes.clone(),
                            ))
                            .child(self.with_panel_cutout_scrim(
                                div()
                                    .absolute()
                                    .top(ui_px(glass_top_h1))
                                    .left_0()
                                    .right_0()
                                    .h(ui_px(glass_top_h2)),
                                glass_top_fade_2,
                                rp_holes.clone(),
                            ))
                            .child(self.with_panel_cutout_scrim(
                                div()
                                    .absolute()
                                    .top(ui_px(glass_top_h1 + glass_top_h2))
                                    .left_0()
                                    .right_0()
                                    .h(ui_px(glass_top_h3)),
                                glass_top_fade_3,
                                rp_holes,
                            ))
                        })
                        .when(
                            has_chat_bottom_fade
                                && (chat_translucent || (pal.glass && pal.high_contrast)),
                            |col| {
                                let rp_holes = if chat_translucent {
                                    right_panel_hole.clone()
                                } else {
                                    Vec::new()
                                };
                                col.child(self.with_panel_cutout_scrim(
                                    div()
                                        .absolute()
                                        .bottom_0()
                                        .left_0()
                                        .right_0()
                                        .h(ui_px(bottom_fade_h)),
                                    bottom_fade,
                                    rp_holes,
                                ))
                            },
                        )
                        .child(
                            div()
                                .relative()
                                .size_full()
                                .min_h_0()
                                .child(self.render_right_panel(right_panel_top_pad, is_fullscreen, cx)),
                        ),
                )
            });
        let right_panel_slot = right_panel_slot_base
            .with_spring(
                "right-panel-slide-spring",
                gpui::SpringAnimation::new(panel_slide_spring()).to(right_panel_target),
                move |slot, t| {
                    let k = t.clamp(0.0, 1.0);
                    slot.w(ui_px(right_panel_w * k))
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
                                .w(ui_px(6.))
                                .ml(ui_px(-3.))
                                .mr(ui_px(-3.))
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
                                        this.save_workspace_snapshot();
                                    } else {
                                        this.right_panel_drag_preview = Some(crate::readability::logical(ev.position.x.as_f32()));
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .w(ui_px(3.))
                                        .h(ui_px(40.))
                                        .rounded_full()
                                        .bg(splitter_hairline)
                                        .group_hover("rp-resize", move |s| s.bg(splitter_pill_hover)),
                                ),
                        )
                    })
                    .child(right_panel_slot),
            );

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
                        .w(ui_px(sidebar_w))
                        .flex_shrink_0()
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        .when(chat_translucent || (pal.glass && pal.high_contrast), |col| {
                            let sb_holes = if chat_translucent {
                                sidebar_panel_hole.clone()
                            } else {
                                Vec::new()
                            };
                            col.child(self.with_panel_cutout_scrim(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .right_0()
                                    .h(ui_px(glass_top_h1)),
                                glass_top_fade_1,
                                sb_holes.clone(),
                            ))
                            .child(self.with_panel_cutout_scrim(
                                div()
                                    .absolute()
                                    .top(ui_px(glass_top_h1))
                                    .left_0()
                                    .right_0()
                                    .h(ui_px(glass_top_h2)),
                                glass_top_fade_2,
                                sb_holes.clone(),
                            ))
                            .child(self.with_panel_cutout_scrim(
                                div()
                                    .absolute()
                                    .top(ui_px(glass_top_h1 + glass_top_h2))
                                    .left_0()
                                    .right_0()
                                    .h(ui_px(glass_top_h3)),
                                glass_top_fade_3,
                                sb_holes,
                            ))
                        })
                        .when(
                            has_chat_bottom_fade
                                && (chat_translucent || (pal.glass && pal.high_contrast)),
                            |col| {
                                let sb_holes = if chat_translucent {
                                    sidebar_panel_hole.clone()
                                } else {
                                    Vec::new()
                                };
                                col.child(self.with_panel_cutout_scrim(
                                    div()
                                        .absolute()
                                        .bottom_0()
                                        .left_0()
                                        .right_0()
                                        .h(ui_px(bottom_fade_h)),
                                    bottom_fade,
                                    sb_holes,
                                ))
                            },
                        )
                        .child(
                            div()
                                .relative()
                                .size_full()
                                .min_h_0()
                                .pt(ui_px(8.))
                                .pb(ui_px(8.))
                                .pl(ui_px(8.))
                                .pr(ui_px(4.))
                                .child(self.render_sidebar(left_traffic_inset, is_fullscreen, false, cx)),
                        ),
                )
            });
        let sidebar_slot = sidebar_slot_base
            .with_spring(
                "sidebar-slide-spring",
                gpui::SpringAnimation::new(panel_slide_spring()).to(sidebar_target),
                move |slot, t| {
                    let k = t.clamp(0.0, 1.0);
                    slot.w(ui_px(sidebar_w * k))
                        .opacity((k * 1.15).clamp(0.0, 1.0))
                },
            )
            .into_any_element();

        // Smooth physics-spring floating sidebar layout over unified window background:
        // glides open/closed from the left edge while seamlessly displacing the chat area.
        // In Frosted Glass mode, keep `body` transparent so the native vibrancy shines
        // cleanly into the 8px outer margin and sidebars without double-compositing.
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
            // Native child WebView2 (Windows) / WKWebView (macOS) owns clicks inside its own OS
            // rect; any mouse-down reaching GPUI's root is outside the browser, so return native
            // OS keyboard focus to Cockpit immediately so the chat composer never loses input.
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                if this.native_browser.has_visible_tab() {
                    this.native_browser.focus_parent();
                }
            }))
            .when(!native_glass, |d| {
                if chat_translucent {
                    // Punch GPU-antialiased rounded holes in the frosted center-chat backdrop
                    // strictly behind the floating left sidebar & right panel cards (1:1 parity
                    // with macOS's `CAShapeLayer` mask) so those cards reveal live blurred
                    // desktop colors without double-compositing the center chat's deeper tint.
                    let mut panel_holes: Vec<(f32, f32, f32, f32, f32)> = Vec::with_capacity(2);
                    panel_holes.extend_from_slice(&sidebar_panel_hole);
                    panel_holes.extend_from_slice(&right_panel_hole);
                    self.with_glass_cutout_backdrop(d, bg_full_glass.into(), outer_r, panel_holes)
                } else {
                    self.with_browser_backdrop(d, bg_opaque.into(), outer_r)
                }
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
                                .w(ui_px(6.))
                                .ml(ui_px(-3.))
                                .mr(ui_px(-3.))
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
                                        this.save_workspace_snapshot();
                                    } else {
                                        this.sidebar_drag_preview = Some(this.sidebar_width);
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .w(ui_px(3.))
                                        .h(ui_px(40.))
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
                        .w(ui_px(sidebar_w))
                        .pt(ui_px(8.))
                        .pb(ui_px(8.))
                        .pl(ui_px(8.))
                        .pr(ui_px(4.))
                        .child(self.render_sidebar(left_traffic_inset, is_fullscreen, true, cx))
                        .with_spring(
                            "sidebar-overlay-slide",
                            gpui::SpringAnimation::new(panel_slide_spring())
                                .to(overlay_target)
                                .from(0.0_f32),
                            move |el, t| {
                                let k = t.clamp(0.0, 1.0);
                                el.ml(ui_px(-sidebar_w * (1.0 - k)))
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
                            this.save_workspace_snapshot();
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.sidebar_drag_preview = None;
                        cx.notify();
                    }))
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                        let next = crate::readability::logical(ev.position.x.as_f32()).clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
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
                        let next = crate::readability::logical(ev.position.x.as_f32()).clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
                        this.sidebar_width = next;
                        this.sidebar_drag_preview = None;
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.sidebar_drag_preview.take() {
                            this.sidebar_width = p.clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
                            this.save_workspace_snapshot();
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .absolute()
                            .top(ui_px(8.))
                            .bottom(ui_px(8.))
                            .left(ui_px(preview_x))
                            .w(ui_px(2.))
                            .bg(guide_col),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(ui_px(42.))
                            .left(ui_px(preview_x + 10.))
                            .px_2()
                            .py(ui_px(2.))
                            .rounded_full()
                            .bg(pal.menu_bg)
                            .border_1()
                            .border_color(pal.border)
                            .shadow(floating_card_shadow(is_dark, false))
                            .text_size(ui_px(10.))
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
                            this.save_workspace_snapshot();
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.right_panel_drag_preview = None;
                        cx.notify();
                    }))
                    .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _, cx| {
                        let x = crate::readability::logical(ev.position.x.as_f32());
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
                        let w = (vp_w - crate::readability::logical(ev.position.x.as_f32())).clamp(min_right_panel_w, max_right_panel_w);
                        this.right_panel_width = w;
                        this.right_panel_drag_preview = None;
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        if let Some(x) = this.right_panel_drag_preview.take() {
                            this.right_panel_width = (vp_w - x).clamp(min_right_panel_w, max_right_panel_w);
                            this.save_workspace_snapshot();
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .absolute()
                            .top(ui_px(right_panel_top_pad))
                            .bottom(ui_px(8.))
                            .left(ui_px(clamped_x))
                            .w(ui_px(2.))
                            .bg(guide_col),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(ui_px(46.))
                            .left(ui_px((clamped_x - 54.).max(12.)))
                            .px_2()
                            .py(ui_px(2.))
                            .rounded_full()
                            .bg(pal.menu_bg)
                            .border_1()
                            .border_color(pal.border)
                            .shadow(floating_card_shadow(is_dark, false))
                            .text_size(ui_px(10.))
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
            .font_family(crate::theme::UI_FONT)
            .font_weight(gpui::FontWeight::LIGHT)
            .when(window.has_active_dialog(cx), |root| root.aria_hidden())
            .relative()
            .size_full()
            .when(round_content, |root| {
                root.rounded(ui_px(outer_r))
                    .when(win_outer_ios_smooth, |r| r.rounded_smoothing_ios())
                    .overflow_hidden()
            })
            .capture_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, window, cx| {
                if crate::readability::shortcut(ev, window, cx) { return; }
                let mods = ev.keystroke.modifiers;
                // An overlay gets first refusal before Escape can change a draft.
                if ev.keystroke.key.eq_ignore_ascii_case("escape") && this.active_modal.is_some() {
                    if this.compact_modal_menu_open {
                        this.compact_modal_menu_open = false;
                    } else {
                        this.active_modal = None;
                    }
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if this.active_modal.is_some() {
                    if ev.keystroke.key.eq_ignore_ascii_case("tab")
                        && !mods.control && !mods.platform && !mods.alt
                        && !window.has_active_dialog(cx)
                    {
                        cycle_modal_focus(&this.modal_focus, &this.modal_end, mods.shift, window, cx);
                        return;
                    }
                    if ev.keystroke.key.eq_ignore_ascii_case("n") && (mods.alt || mods.platform || mods.control) {
                        return;
                    }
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
                if ev.keystroke.key.eq_ignore_ascii_case("escape") && this.editing_queue_item().is_some()
                    && this.active_modal.is_none()
                {
                    this.finish_queue_edit(true, window, cx);
                    cx.stop_propagation();
                    return;
                }
                // Escape closes the current menu or drawer.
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
                if ev.keystroke.key.eq_ignore_ascii_case("escape")
                    && !this.timeline_selection.is_empty()
                    && !(this.timeline_hover_slot.is_some() && this.timeline_focus.contains_focused(window, cx))
                {
                    if this.timeline_focus.contains_focused(window, cx) {
                        window.focus(&this.timeline_focus, cx);
                    }
                    this.reset_timeline_selection();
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
            .child(workspace_layer(self.active_modal.is_some()).child(body))
            .map(|root| {
                #[cfg(target_os = "linux")]
                let root = root.children(self.embedded_pet_view());
                root
            })
            .when_some(custom_traffic_lights, |root, lights| root.child(lights))
            .when_some(self.render_worktree_diff_drawer(cx), |root, drawer| root.child(drawer))
            .when_some(self.render_vpn_banner(cx), |root, toast| root.child(toast))
            .when_some(self.active_modal, |root, modal| {
                root.child(
                    div()
                        .absolute()
                        .inset_0()
                        .id("cockpit-floating-modal")
                        .tab_group()
                        .focus_trap("cockpit-modal-trap", &self.modal_focus)
                        .child(self.render_floating_modal_overlay(modal, is_fullscreen, cx))
                        .child(div().absolute().size(px(0.)).track_focus(&self.modal_end)),
                )
            })
            .when_some(self.render_todo_undo(cx), |root, notice| root.child(notice))
            .when_some(right_win_controls, |root, ctrls| root.child(ctrls))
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
    fn an_open_modal_hides_the_workspace_from_screen_readers_until_dismissal() {
        use gpui::Element;
        for covered in [false, true, false] {
            assert_eq!(workspace_layer(covered).is_a11y_hidden(), covered);
        }
    }

    #[test]
    fn phone_layout_uses_the_actual_width_for_composer_controls() {
        for width in [320., 340., 390., 430.] {
            let lay = compute_responsive_layout(width, 300., 380., true, false);
            assert!(lay.sidebar_overlay);
            assert_eq!(lay.chat_area_w, width);
            assert!(lay.sidebar_w <= width - 48.);
        }
    }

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
        assert!(lay.sidebar_w >= 270.0, "sidebar_w={} < 270", lay.sidebar_w);
        assert!(lay.right_panel_w >= 260.0, "right_panel_w={} < 260", lay.right_panel_w);
        assert!(lay.min_right_panel_w >= 260.0);
    }
}

