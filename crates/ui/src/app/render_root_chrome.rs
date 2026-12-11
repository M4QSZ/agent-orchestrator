//! Botones de semáforo estilo macOS unificados para Windows y Linux (CSD).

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
            .top(px(20.))
            .left(px(20.))
            .items_center()
            .gap(px(8.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("tl-close-btn")
                    .size(px(12.))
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
                            .text_size(px(8.5))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgba(0x00000000))
                            .group_hover("traffic-lights", move |s| s.text_color(sym_color))
                            .child("×"),
                    ),
            )
            .child(
                div()
                    .id("tl-min-btn")
                    .size(px(12.))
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
                                    .text_size(px(8.5))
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
                    .size(px(12.))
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
                                    .text_size(px(8.5))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgba(0x00000000))
                                    .group_hover("traffic-lights", move |s| s.text_color(sym_color))
                                    .child("+"),
                            )
                    }),
            )
            .into_any_element()
    }
}
