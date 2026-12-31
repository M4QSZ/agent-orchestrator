//! Unified minimalist dropdown menus for right-side tool panels.

use crate::readability::ui_px;
use super::*;

/// Computes a logical popover width clamped to fit cleanly inside the active right panel.
pub(in crate::app) fn right_panel_popover_logical_w(panel_width: f32, preferred: f32) -> f32 {
    let fit = (panel_width - 28.0).max(148.0);
    preferred.min(fit)
}

/// Computes a scaled popover width clamped to both the right panel and the live window viewport.
pub(in crate::app) fn right_panel_popover_w(
    panel_width: f32,
    preferred: f32,
    window: &Window,
) -> gpui::Pixels {
    clamped_popover_w(right_panel_popover_logical_w(panel_width, preferred), window)
}

/// Shared header menu trigger button (`ChevronDown`) for all right-side panels.
pub(in crate::app) fn panel_menu_trigger(id: &'static str, tooltip: &'static str) -> Button {
    Button::new(id)
        .xsmall()
        .rounded_full()
        .ghost()
        .tab_stop(true)
        .accessibility_label(tooltip)
        .tooltip(tooltip)
        .icon(LucideIconName::ChevronDown)
}

/// Shared pill menu row matching `header_panel_menu` typography and spacing.
pub(in crate::app) fn panel_menu_row(
    id: &'static str,
    icon: LucideIconName,
    label: &'static str,
    disabled: bool,
    is_dark: bool,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    let hover = floating_palette(is_dark).row_hover;
    let base = h_flex().id(id);
    let row = if disabled {
        base.role(gpui::Role::Button)
            .aria_label(label)
            .aria_disabled(true)
    } else {
        cockpit_button::keyboard_button(base, label)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
    };
    let icon_col = if disabled {
        gpui::Hsla { alpha: 0.45, ..muted }
    } else {
        muted
    };
    let text_col = if disabled {
        muted
    } else {
        gpui::Hsla { alpha: 0.9, ..fg }
    };

    row.w_full()
        .h(ui_px(28.))
        .px_2p5()
        .gap_2()
        .items_center()
        .rounded_full()
        .font_family(crate::theme::UI_FONT)
        .child(Icon::new(icon).size(ui_px(12.5)).text_color(icon_col))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .font_weight(gpui::FontWeight::NORMAL)
                .text_color(text_col)
                .child(label),
        )
}

/// Quiet metadata caption (e.g. working directory) inside a right-panel popover menu.
pub(in crate::app) fn panel_menu_caption(text: String, muted: gpui::Hsla) -> gpui::Div {
    div()
        .w_full()
        .px_2p5()
        .py(ui_px(3.))
        .truncate()
        .font_family(crate::theme::UI_FONT)
        .text_size(ui_px(10.5))
        .font_weight(gpui::FontWeight::NORMAL)
        .text_color(muted)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::right_panel_popover_logical_w;

    #[test]
    fn popover_width_adapts_to_narrow_and_wide_right_panels() {
        assert_eq!(right_panel_popover_logical_w(380.0, 196.0), 196.0);
        assert_eq!(right_panel_popover_logical_w(220.0, 208.0), 192.0);
        assert_eq!(right_panel_popover_logical_w(160.0, 208.0), 148.0);
    }
}
