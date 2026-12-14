//! Botones de semáforo estilo macOS unificados para Windows y Linux (CSD).

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_custom_traffic_lights(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let wc = window.window_controls();
        let is_active = window.is_window_active();
        let is_dark = cx.theme().is_dark();
        let sym_color = rgba(0x00000099);
        let inactive_dot = if is_dark {
            rgba(0xffffff2c)
        } else {
            rgba(0x00000022)
        };
        let disabled_dot = if is_dark {
            rgba(0xffffff1c)
        } else {
            rgba(0x00000014)
        };
        let can_min = cfg!(target_os = "windows") || wc.minimize;
        let can_max = cfg!(target_os = "windows") || wc.maximize;

        let close_bg = if is_active { rgb(0xff5f57).into() } else { inactive_dot };
        let min_bg = if !can_min {
            disabled_dot
        } else if is_active {
            rgb(0xfebc2e).into()
        } else {
            inactive_dot
        };
        let max_bg = if !can_max {
            disabled_dot
        } else if is_active {
            rgb(0x28c840).into()
        } else {
            inactive_dot
        };

        // Positioned at exact macOS window control coordinates (x=20, y=21) inside the 8px-inset sidebar card.
        h_flex()
            .id("macos-unified-traffic-lights")
            .group("traffic-lights")
            .absolute()
            .top(ui_px(20.))
            .left(ui_px(20.))
            .items_center()
            .gap(ui_px(8.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("tl-close-btn")
                    .size(ui_px(12.))
                    .rounded_full()
                    .bg(close_bg)
                    .group_hover("traffic-lights", |s| s.bg(rgb(0xff5f57)))
                    .border_1()
                    .border_color(rgba(0x00000028))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(|_, window, cx| {
                        cx.stop_propagation();
                        window.remove_window();
                    })
                    .child(
                        div()
                            .text_size(ui_px(8.5))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgba(0x00000000))
                            .group_hover("traffic-lights", move |s| s.text_color(sym_color))
                            .child("×"),
                    ),
            )
            .child(
                div()
                    .id("tl-min-btn")
                    .size(ui_px(12.))
                    .rounded_full()
                    .bg(min_bg)
                    .when(can_min, |d| {
                        d.group_hover("traffic-lights", |s| s.bg(rgb(0xfebc2e)))
                    })
                    .border_1()
                    .border_color(rgba(0x00000028))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(can_min, |d| {
                        d.cursor_pointer()
                            .on_click(|_, window, cx| {
                                cx.stop_propagation();
                                window.minimize_window();
                            })
                            .child(
                                div()
                                    .text_size(ui_px(8.5))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgba(0x00000000))
                                    .group_hover("traffic-lights", move |s| s.text_color(sym_color))
                                    .child("−"),
                            )
                    }),
            )
            .child(
                div()
                    .id("tl-zoom-btn")
                    .size(ui_px(12.))
                    .rounded_full()
                    .bg(max_bg)
                    .when(can_max, |d| {
                        d.group_hover("traffic-lights", |s| s.bg(rgb(0x28c840)))
                    })
                    .border_1()
                    .border_color(rgba(0x00000028))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(can_max, |d| {
                        d.cursor_pointer()
                            .on_click(|ev: &gpui::ClickEvent, window, cx| {
                                cx.stop_propagation();
                                if ev.modifiers().alt || ev.modifiers().shift {
                                    window.toggle_fullscreen();
                                } else {
                                    window.zoom_window();
                                }
                            })
                            .child(
                                div()
                                    .text_size(ui_px(8.5))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgba(0x00000000))
                                    .group_hover("traffic-lights", move |s| s.text_color(sym_color))
                                    .child("+"),
                            )
                    }),
            )
            .into_any_element()
    }

    /// Sleek Cockpit-styled native right-side window controls (`— □ ×`) for Windows and Linux CSD.
    ///
    /// Replaces `gpui_kit::TitleBar`'s sharp-cornered 34×36 rectangles so controls:
    /// - Sit vertically centered (`top: 13px, right: 14px`) inside the 8px-inset 36px header row
    ///   and inside the 18px rounded top-right corner of the floating right panel with zero bleed.
    /// - Preserve 100% native Windows `WM_NCHITTEST` (`HTMINBUTTON` / `HTMAXBUTTON` / `HTCLOSE`)
    ///   behavior including Windows 11 Snap Layouts on maximize hover.
    pub(in crate::app) fn render_right_window_controls(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let is_windows = cfg!(target_os = "windows");
        let is_linux = cfg!(target_os = "linux");
        let is_active = window.is_window_active();
        let is_maximized = window.is_maximized();
        let wc = window.window_controls();
        let can_min = is_windows || wc.minimize;
        let can_max = is_windows || wc.maximize;
        let pal = crate::theme::current_palette();
        let fg = crate::duotone_icons::glass_icon(&pal, cx.theme().foreground);
        let icon_color = gpui::Hsla {
            alpha: if is_active { 0.86 } else { 0.48 },
            ..fg
        };
        let hover_bg = pal.row_hover;
        let active_bg = pal.row_active;
        let close_hover_bg = rgba(0xe81123d8);
        let close_active_bg = rgba(0xc50f1fee);
        let close_hover_fg = gpui::hsla(0.0, 0.0, 1.0, 1.0);

        let build_btn = |id: &'static str,
                         icon: gpui_kit::component::IconName,
                         area: gpui::WindowControlArea,
                         is_close: bool| {
            let h_bg = if is_close { close_hover_bg } else { hover_bg };
            let a_bg = if is_close { close_active_bg } else { active_bg };
            let h_fg = if is_close { close_hover_fg } else { fg };
            div()
                .id(id)
                .w(ui_px(crate::theme::controls::CAPTION_WIDTH))
                .h(ui_px(crate::theme::controls::HEADER_CTRL_SIZE))
                .rounded_full()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .text_color(icon_color)
                .hover(move |s| s.bg(h_bg).text_color(h_fg))
                .active(move |s| s.bg(a_bg).text_color(h_fg))
                // GPUI checks window control areas in registration order. Block the
                // earlier drag hitbox, but let the native press/release pair through.
                .when(is_windows, |d| d.occlude().window_control_area(area))
                .when(is_linux, move |d| {
                    d.cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            match area {
                                gpui::WindowControlArea::Min => window.minimize_window(),
                                gpui::WindowControlArea::Max => window.zoom_window(),
                                gpui::WindowControlArea::Close => window.remove_window(),
                                _ => {}
                            }
                        })
                })
                .child(Icon::new(icon).size(ui_px(11.5)))
        };

        h_flex()
            .id("cockpit-right-window-controls")
            .occlude()
            .absolute()
            .top(ui_px(crate::theme::controls::CAPTION_TOP))
            .right(ui_px(crate::theme::controls::HEADER_INSET))
            .items_center()
            .gap(ui_px(crate::theme::controls::CAPTION_GAP))
            .when(can_min, |row| {
                row.child(build_btn(
                    "win-ctrl-min",
                    gpui_kit::component::IconName::WindowMinimize,
                    gpui::WindowControlArea::Min,
                    false,
                ))
            })
            .when(can_max, |row| {
                let max_icon = if is_maximized {
                    gpui_kit::component::IconName::WindowRestore
                } else {
                    gpui_kit::component::IconName::WindowMaximize
                };
                row.child(build_btn(
                    "win-ctrl-max",
                    max_icon,
                    gpui::WindowControlArea::Max,
                    false,
                ))
            })
            .child(build_btn(
                "win-ctrl-close",
                gpui_kit::component::IconName::WindowClose,
                gpui::WindowControlArea::Close,
                true,
            ))
            .into_any_element()
    }
}
