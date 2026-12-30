use super::super::sidebar::{ACTION_PAD, ACTION_SIZE, sidebar_action};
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
    pub(super) fn attention_status(
        &self,
        index: usize,
        tid: ThreadId,
        dismiss: String,
        tag: &'static str,
        alert_color: Option<gpui::Hsla>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let hover = crate::theme::current_palette().row_active;
        let tip = tr(self.ui_language, "Dismiss alert", "Descartar aviso");

        let status = match alert_color {
            Some(color) => div()
                .pr(ui_px(4.))
                .text_size(ui_px(11.))
                .text_color(color)
                .child(tag)
                .into_any_element(),
            None => h_flex()
                .size(ui_px(ACTION_SIZE))
                .items_center()
                .justify_center()
                .child(Icon::new(LucideIconName::Check).size(ui_px(12.)).text_color(cx.theme().primary))
                .into_any_element(),
        };

        // Hide the status without removing its footprint when the close button appears.
        h_flex()
            .relative()
            .flex_shrink_0()
            .min_w(ui_px(ACTION_SIZE))
            .h(ui_px(ACTION_SIZE))
            .items_center()
            .justify_end()
            .child(
                div()
                    .group_hover("attention-row", |s| s.invisible())
                    .child(status),
            )
            .child(
                cockpit_button::keyboard_button(div().id(("attn-dismiss-btn", index)), dismiss)
                    .absolute()
                    .right_0()
                    .top_0()
                    .size(ui_px(ACTION_SIZE))
                    .invisible()
                    .group_hover("attention-row", |s| s.visible())
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(muted)
                    .hover(move |s| s.bg(hover).text_color(fg))
                    .cursor_pointer()
                    .tooltip(move |w, cx| make_wrapped_tooltip(tip.into(), w, cx))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.dismiss_attention_thread(tid, cx);
                    }))
                    .child(Icon::new(LucideIconName::Close).size(ui_px(11.5))),
            )
    }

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
                .icon(LucideIconName::ChevronDown),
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
