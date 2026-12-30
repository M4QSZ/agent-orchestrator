use super::super::sidebar::{ACTION_PAD, sidebar_action};
use super::super::*;
use crate::i18n::tr;
use crate::readability::ui_px;

pub(super) fn badge(label: &'static str, color: gpui::Hsla, is_dark: bool) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px(ui_px(6.))
        .py(ui_px(1.))
        .rounded_full()
        .bg(color.opacity(if is_dark { 0.14 } else { 0.12 }))
        .text_size(ui_px(9.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(color)
        .child(label)
}

impl AgentCockpitApp {
    pub(super) fn attention_header(
        &self,
        total: usize,
        is_dark: bool,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let lang = self.ui_language;
        let muted = cx.theme().muted_foreground;
        let tip = tr(lang, "Attention actions", "Acciones de atención");
        let view = cx.entity();
        let menu = style_menu_popover(
            Popover::new("attention-menu").anchor(Anchor::TopRight),
            is_dark,
        )
        .trigger(
            sidebar_action("attention-menu-trigger")
                .ghost()
                .rounded_full()
                .text_color(muted)
                .accessibility_label(tip)
                .tooltip(tip)
                .label("⋯"),
        )
        .content(move |_, _, menu_cx| {
            let owner = view.clone();
            let inbox = view.clone();
            let fg = menu_cx.theme().foreground;
            let hover = floating_palette(menu_cx.theme().is_dark()).row_hover;
            let row = |id: &'static str, label: &'static str| {
                cockpit_button::keyboard_button(h_flex().id(id), label)
                    .w_full()
                    .h(ui_px(30.))
                    .px_2()
                    .items_center()
                    .rounded(crate::theme::radius::control())
                    .text_xs()
                    .text_color(fg)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .child(label)
            };
            v_flex()
                .w(ui_px(136.))
                .gap(ui_px(2.))
                .child(
                    row("sidebar-dismiss-all-attn", tr(lang, "Clear", "Limpiar")).on_click(
                        menu_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            owner.update(cx, |this, cx| this.dismiss_all_attention(cx));
                        }),
                    ),
                )
                .child(
                    row("sidebar-open-triage", tr(lang, "View", "Ver")).on_click(menu_cx.listener(
                        move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            inbox.update(cx, |this, cx| {
                                this.active_modal = Some(ActiveModal::TriageInbox);
                                cx.notify();
                            });
                        },
                    )),
                )
        });

        h_flex()
            .pl_3()
            .pr(ui_px(ACTION_PAD))
            .pb(ui_px(1.))
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(ui_px(10.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(muted)
                    .child(format!("{} ({total})", tr(lang, "Attention", "Atención"))),
            )
            .child(menu)
            .into_any_element()
    }
}
