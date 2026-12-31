//! Avisos de error y confirmación bajo la cabecera del explorador.

use super::super::*;
use crate::readability::ui_px;

impl AgentCockpitApp {
    /// Renderiza los avisos de error o confirmación de inserción bajo la cabecera.
    pub(super) fn render_roblox_explorer_banners(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;

        v_flex()
            .w_full()
            .when_some(self.roblox_explorer.error.clone(), |col, err| {
                col.child(
                    h_flex()
                        .w_full()
                        .px_3()
                        .py_1p5()
                        .gap_1p5()
                        .bg(rgba(0xef444418))
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(ui_px(10.5))
                                .text_color(if is_dark {
                                    rgb(0xfca5a5)
                                } else {
                                    rgb(0xb91c1c)
                                })
                                .whitespace_normal()
                                .child(err),
                        )
                        .child(
                            Button::new("rbx-exp-err-dismiss")
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::Close)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.roblox_explorer.error = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when_some(self.roblox_explorer.notice.clone(), |col, msg| {
                col.child(
                    h_flex()
                        .w_full()
                        .px_3()
                        .py_1()
                        .gap_1p5()
                        .bg(if is_dark {
                            rgba(0x38bdf818)
                        } else {
                            rgba(0x0284c714)
                        })
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(ui_px(10.))
                                .font_family(crate::theme::MONO_FONT)
                                .text_color(fg)
                                .truncate()
                                .child(msg),
                        )
                        .child(
                            div()
                                .id("rbx-exp-notice-x")
                                .cursor_pointer()
                                .text_size(ui_px(10.))
                                .text_color(muted)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.roblox_explorer.notice = None;
                                    cx.notify();
                                }))
                                .child("×"),
                        ),
                )
            })
    }
}
