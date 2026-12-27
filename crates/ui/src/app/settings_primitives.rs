//! Shared minimal primitives for all Settings hub views.

use crate::readability::ui_px;
use super::*;

/// Tactile pill toggle switch replacing text-only ON/OFF/Activado/NO pills.
pub(in crate::app) fn settings_switch(
    id: impl Into<ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    is_dark: bool,
) -> gpui::Stateful<gpui::Div> {
    let pal = floating_palette(is_dark);
    let theme = crate::theme::current_palette();
    let track_bg = if checked { theme.primary } else { pal.pill_bg };
    let knob_bg = if checked {
        theme.primary_fg
    } else if is_dark {
        rgba(0xE2E8F0EE)
    } else {
        rgba(0xFFFFFFFF)
    };
    cockpit_button::keyboard_button(div().id(id), label)
        .aria_toggled(checked.into())
        .w(ui_px(36.))
        .h(ui_px(20.))
        .p(px(2.))
        .rounded_full()
        .flex()
        .flex_shrink_0()
        .items_center()
        .when(checked, |d| d.justify_end())
        .when(!checked, |d| d.justify_start())
        .bg(track_bg)
        .when(!checked || theme.high_contrast, |d| {
            d.border_1()
                .border_color(if theme.high_contrast { theme.border } else { pal.hairline })
        })
        .cursor_pointer()
        .child(div().size(ui_px(16.)).rounded_full().bg(knob_bg))
}

/// Secondary action pill with subtle fill (replaces stripped ovals / floating text).
pub(in crate::app) fn settings_soft_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_dark: bool,
    fg: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    let pal = floating_palette(is_dark);
    let theme = crate::theme::current_palette();
    let text: SharedString = label.into();
    cockpit_button::keyboard_button(div().id(id), text.clone())
        .h(ui_px(28.))
        .px(ui_px(12.))
        .rounded_full()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap_1p5()
        .bg(pal.pill_bg)
        .when(theme.high_contrast, |d| d.border_1().border_color(theme.border))
        .text_size(ui_px(12.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(pal.pill_active_bg))
        .child(text)
}

/// Destructive secondary action pill (Sign out, Delete) with soft red tint.
pub(in crate::app) fn settings_danger_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_dark: bool,
) -> gpui::Stateful<gpui::Div> {
    let theme = crate::theme::current_palette();
    let text: SharedString = label.into();
    let bg = crate::theme::rgba_with_alpha(theme.err_hex, if is_dark { 0.14 } else { 0.10 });
    let hover_bg = crate::theme::rgba_with_alpha(theme.err_hex, if is_dark { 0.24 } else { 0.18 });
    cockpit_button::keyboard_button(div().id(id), text.clone())
        .h(ui_px(28.))
        .px(ui_px(12.))
        .rounded_full()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap_1p5()
        .bg(bg)
        .when(theme.high_contrast, |d| d.border_1().border_color(theme.err))
        .text_size(ui_px(12.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.err)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(text)
}

/// Clean key-value settings row: title (+ optional 1-line subtitle) on left, control on right.
pub(in crate::app) fn settings_row(
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    control: gpui::AnyElement,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
) -> gpui::Div {
    h_flex()
        .w_full()
        .py(ui_px(8.))
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(ui_px(13.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(title.into()),
                )
                .when_some(subtitle, |col, sub| {
                    col.child(
                        div()
                            .text_size(ui_px(11.5))
                            .text_color(muted)
                            .truncate()
                            .child(sub),
                    )
                }),
        )
        .child(div().flex_shrink_0().child(control))
}

/// Single pill-bar container for segmented controls (tabs, style, volume, scope).
pub(in crate::app) fn settings_segmented_shell(is_dark: bool) -> gpui::Div {
    let pal = floating_palette(is_dark);
    let theme = crate::theme::current_palette();
    h_flex()
        .p(px(3.))
        .gap(px(2.))
        .rounded_full()
        .bg(pal.pill_bg)
        .when(theme.high_contrast, |d| d.border_1().border_color(theme.border))
        .items_center()
}

/// One segment inside `settings_segmented_shell`.
pub(in crate::app) fn settings_segment(
    id: impl Into<ElementId>,
    active: bool,
    label: impl Into<SharedString>,
    is_dark: bool,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    let pal = floating_palette(is_dark);
    let theme = crate::theme::current_palette();
    let active_bg = if is_dark { pal.pill_active_bg } else { pal.card_bg };
    cockpit_button::keyboard_button(div().id(id), label)
        .h(ui_px(26.))
        .px(ui_px(12.))
        .rounded_full()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap_1p5()
        .cursor_pointer()
        .text_size(ui_px(12.))
        .when(active, |d| {
            d.bg(active_bg)
                .border_1()
                .border_color(if theme.high_contrast { theme.primary } else { pal.hairline })
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(fg)
        })
        .when(!active, |d| {
            d.text_color(muted).hover(move |s| s.bg(pal.row_hover))
        })
}

/// Selectable card with explicit 1px border (MCP cards, theme cards, project list items).
pub(in crate::app) fn settings_select_card(
    id: impl Into<ElementId>,
    selected: bool,
    is_dark: bool,
) -> gpui::Stateful<gpui::Div> {
    let pal = floating_palette(is_dark);
    let theme = crate::theme::current_palette();
    let sel_bg = crate::theme::rgba_with_alpha(theme.primary_hex, if is_dark { 0.11 } else { 0.08 });
    let hover_border = pal.row_active_border;
    div()
        .id(id)
        .rounded(crate::theme::radius::surface())
        .border_1()
        .when(selected, |d| d.bg(sel_bg).border_color(theme.primary))
        .when(!selected, |d| {
            d.bg(modal_surface_bg(is_dark))
                .border_color(pal.border)
                .hover(move |s| s.border_color(hover_border))
        })
}

/// Quiet inline status indicator (dot + muted label, no pill clutter).
pub(in crate::app) fn settings_status_text(
    text: impl Into<SharedString>,
    dot_color: gpui::Rgba,
    muted: gpui::Hsla,
) -> gpui::Div {
    h_flex()
        .flex_shrink_0()
        .items_center()
        .gap_1p5()
        .child(status_dot(dot_color))
        .child(div().text_size(ui_px(11.5)).text_color(muted).child(text.into()))
}
