//! Timeline hover dwell, drag-scrub pill, and pointer lifecycle helpers.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::readability::ui_px;

use super::bars::{self, TimelineBarsBridge};
use super::*;

pub(super) const MENU_OPEN_DELAY_MS: u64 = 100;

#[derive(Default)]
pub(in crate::app) struct TimelineUxState {
    pub(super) menu_open: bool,
    pub(super) scrubbing: bool,
    pub(super) open_task: Option<Task<()>>,
    pub(in crate::app) in_island: Cell<bool>,
    pub(super) bars_bridge: Rc<RefCell<TimelineBarsBridge>>,
}

pub(super) struct ScrubPreview {
    pub pos: usize,
    pub total: usize,
    pub anchor: f32,
    pub left: f32,
    pub max_height: f32,
    pub snippet: String,
    pub status: String,
    pub is_starred: bool,
}

/// Maps window-space pointer Y over the bars stack into a continuous fractional slot index.
pub(super) fn compute_cursor_slot(
    y_px: f32,
    origin_y: f32,
    stack_h: f32,
    slot_count: usize,
) -> Option<f32> {
    if slot_count == 0 || stack_h <= 1.0 {
        return None;
    }
    if slot_count == 1 {
        return Some(0.0);
    }
    let pitch = stack_h / slot_count as f32;
    let raw = (y_px - origin_y) / pitch - 0.5;
    Some(raw.clamp(0.0, (slot_count - 1) as f32))
}

#[cfg(test)]
#[test]
fn continuous_cursor_slot_maps_top_mid_and_bottom_precisely() {
    assert_eq!(compute_cursor_slot(100.0, 100.0, 100.0, 0), None);
    assert_eq!(compute_cursor_slot(105.0, 100.0, 10.0, 1), Some(0.0));
    let top = compute_cursor_slot(105.0, 100.0, 100.0, 10).unwrap();
    let mid = compute_cursor_slot(150.0, 100.0, 100.0, 10).unwrap();
    let bot = compute_cursor_slot(195.0, 100.0, 100.0, 10).unwrap();
    assert!((top - 0.0).abs() < 0.01);
    assert!((mid - 4.5).abs() < 0.01);
    assert!((bot - 9.0).abs() < 0.01);
}

impl AgentCockpitApp {
    pub(in crate::app) fn reset_timeline_selection(&mut self) {
        self.timeline_selection.reset();
        self.reset_timeline_hover();
    }

    pub(super) fn notify_timeline_view(&self, cx: &mut Context<Self>) {
        if self.timeline_ux.in_island.get() {
            self.view_islands.notify_chat_timeline(cx);
        } else {
            cx.notify();
        }
    }

    pub(in crate::app) fn reset_timeline_hover(&mut self) {
        self.timeline_close_task = None;
        self.timeline_ux.open_task = None;
        self.timeline_ux.menu_open = false;
        self.timeline_ux.scrubbing = false;
        {
            let mut b = self.timeline_ux.bars_bridge.borrow_mut();
            b.cursor_slot = None;
            b.live_hover = Some((false, None));
        }
        self.timeline_menu_hovered = false;
        self.timeline_hovered = false;
        self.timeline_hover_slot = None;
        self.timeline_keyboard_turn = None;
    }

    pub(super) fn schedule_timeline_menu_open(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.timeline_ux.menu_open || self.timeline_ux.scrubbing {
            return;
        }
        if self.timeline_keyboard_turn.is_some() {
            self.timeline_ux.menu_open = true;
            self.timeline_ux.open_task = None;
            return;
        }
        if self.timeline_ux.open_task.is_some() {
            return;
        }
        self.timeline_ux.open_task = Some(cx.spawn_in(window, async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(MENU_OPEN_DELAY_MS))
                .await;
            let _ = weak.update_in(cx, |this, _, cx| {
                this.timeline_ux.open_task = None;
                if this.timeline_hovered
                    && !this.timeline_ux.scrubbing
                    && this.timeline_hover_slot.is_some()
                {
                    this.timeline_ux.menu_open = true;
                    this.notify_timeline_view(cx);
                }
            });
        }));
    }

    pub(super) fn timeline_pointer(
        &mut self,
        menu: bool,
        inside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = if menu {
            let prev = self.timeline_menu_hovered;
            self.timeline_menu_hovered = inside;
            prev != inside
        } else {
            let prev = self.timeline_hovered;
            self.timeline_hovered = inside;
            prev != inside
        };
        self.timeline_close_task = None;
        if !menu && inside {
            self.schedule_timeline_menu_open(window, cx);
        } else if !menu && !inside {
            self.timeline_ux.open_task = None;
        }
        if inside && changed {
            bars::sync_live_hover(&self.timeline_ux.bars_bridge, true, self.timeline_hover_slot, cx);
            if self.timeline_ux.menu_open {
                self.notify_timeline_view(cx);
            }
        }
        if !self.timeline_hovered && !self.timeline_menu_hovered {
            // If no floating menu is open, collapse immediately (0ms delay, zero full-app redraw).
            if !self.timeline_ux.menu_open
                && !self.timeline_ux.scrubbing
                && self.timeline_keyboard_turn.is_none()
            {
                self.timeline_ux.open_task = None;
                self.timeline_hover_slot = None;
                bars::sync_live_hover(&self.timeline_ux.bars_bridge, false, None, cx);
                return;
            }
            // Let a pointer cross the seam between the rail and the open floating menu.
            self.timeline_close_task = Some(cx.spawn_in(window, async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(140))
                    .await;
                let _ = weak.update_in(cx, |this, window, cx| {
                    let menu_child_focused = this.timeline_focus.contains_focused(window, cx)
                        && !this.timeline_focus.is_focused(window);
                    if this.timeline_hovered
                        || this.timeline_menu_hovered
                        || this.timeline_keyboard_turn.is_some()
                        || menu_child_focused
                    {
                        return;
                    }
                    this.timeline_ux.open_task = None;
                    this.timeline_ux.menu_open = false;
                    this.timeline_ux.scrubbing = false;
                    this.timeline_keyboard_turn = None;
                    this.timeline_hover_slot = None;
                    bars::sync_live_hover(&this.timeline_ux.bars_bridge, false, None, cx);
                    this.notify_timeline_view(cx);
                });
            }));
        }
    }

    /// Compact floating scrub capsule shown during left-button drag across the rail.
    pub(super) fn render_scrub_pill(
        &self,
        preview: ScrubPreview,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let dark = cx.theme().is_dark();
        let pal = floating_palette(dark);
        let colors = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pill_h = 32.;
        let top = (preview.anchor - pill_h * 0.5).clamp(0., (preview.max_height - pill_h).max(0.));

        h_flex()
            .id("timeline-scrub-pill")
            .absolute()
            .left(ui_px(preview.left))
            .top(ui_px(top))
            .max_w(ui_px(268.))
            .h(ui_px(pill_h))
            .px_2p5()
            .gap_2()
            .items_center()
            .rounded_full()
            .bg(colors.popover)
            .border_1()
            .border_color(pal.border)
            .shadow(floating_card_shadow(dark, false))
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb_to_hsla(colors.primary))
                    .child(format!("#{}/{}", preview.pos + 1, preview.total)),
            )
            .when(preview.is_starred, |row| {
                row.child(
                    Icon::empty()
                        .data(sidebar_rows::STAR_FILLED_ICON_SVG)
                        .size(ui_px(12.))
                        .text_color(turn_cards::starred_output_color(dark)),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_xs()
                    .text_color(fg)
                    .child(preview.snippet),
            )
            .when(!preview.status.is_empty(), |row| {
                row.child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(muted)
                        .child(preview.status),
                )
            })
            .into_any_element()
    }
}
