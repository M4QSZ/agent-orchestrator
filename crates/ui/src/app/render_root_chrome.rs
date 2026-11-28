//! Botones de semáforo estilo macOS para ventanas CSD en Linux.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_custom_traffic_lights(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
            let wc = window.window_controls();
            let sym_color = rgba(0x00000099);
            let disabled_dot = if cx.theme().is_dark() {
                rgba(0xffffff22)
            } else {
                rgba(0x00000018)
            };
            h_flex()
                .id("macos-linux-traffic-lights")
                .group("traffic-lights")
                .absolute()
                .top(px(11.))
                .left(px(12.))
                .items_center()
                .gap(px(8.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("tl-close-btn")
                        .size(px(12.))
                        .rounded_full()
                        .bg(rgb(0xff5f57))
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
                        .bg(if wc.minimize { rgb(0xfebc2e).into() } else { disabled_dot })
                        .border_1()
                        .border_color(rgba(0x00000028))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(wc.minimize, |d| {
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
                        .bg(if wc.maximize { rgb(0x28c840).into() } else { disabled_dot })
                        .border_1()
                        .border_color(rgba(0x00000028))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(wc.maximize, |d| {
                            d.cursor_pointer()
                                .on_click(|_, window, cx| {
                                    cx.stop_propagation();
                                    window.zoom_window();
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
