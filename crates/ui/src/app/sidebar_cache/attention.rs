use super::super::sidebar::{ACTION_PAD, ACTION_SIZE, sidebar_action};
use super::super::*;
use super::AttentionDotKind;
use crate::i18n::tr;
use crate::readability::ui_px;

pub(super) fn attention_status_icon(
    kind: AttentionDotKind,
    primary: gpui::Hsla,
    pal: crate::theme::ActivePalette,
) -> (LucideIconName, gpui::Hsla) {
    match kind {
        AttentionDotKind::Error => (LucideIconName::TriangleAlert, gpui::rgb_to_hsla(pal.err)),
        AttentionDotKind::Approve => (LucideIconName::ShieldAlert, gpui::rgb_to_hsla(pal.warn)),
        AttentionDotKind::Paused => (LucideIconName::Pause, gpui::rgb_to_hsla(pal.warn)),
        AttentionDotKind::Ready => (LucideIconName::Check, primary),
    }
}

impl AgentCockpitApp {
    pub(super) fn attention_status(
        &self,
        index: usize,
        tid: ThreadId,
        dismiss: String,
        tag: &'static str,
        kind: AttentionDotKind,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let pal = crate::theme::current_palette();
        let hover = pal.row_active;
        let tip = format!("{tag} · {}", tr(self.ui_language, "Dismiss alert", "Descartar aviso"));
        let (icon, color) = attention_status_icon(kind, cx.theme().primary, pal);

        let status = h_flex()
            .size(ui_px(ACTION_SIZE))
            .items_center()
            .justify_center()
            .child(Icon::new(icon).size(ui_px(12.)).text_color(color));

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
                    .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attention_status_maps_every_kind_to_semantic_icon_and_color() {
        let pal = crate::theme::current_palette();
        let primary = gpui::rgb_to_hsla(pal.primary);

        let (ready_icon, ready_col) = attention_status_icon(AttentionDotKind::Ready, primary, pal);
        assert!(matches!(ready_icon, LucideIconName::Check));
        assert_eq!(ready_col, primary);

        let (err_icon, err_col) = attention_status_icon(AttentionDotKind::Error, primary, pal);
        assert!(matches!(err_icon, LucideIconName::TriangleAlert));
        assert_eq!(err_col, gpui::rgb_to_hsla(pal.err));

        let (approve_icon, approve_col) =
            attention_status_icon(AttentionDotKind::Approve, primary, pal);
        assert!(matches!(approve_icon, LucideIconName::ShieldAlert));
        assert_eq!(approve_col, gpui::rgb_to_hsla(pal.warn));

        let (paused_icon, paused_col) =
            attention_status_icon(AttentionDotKind::Paused, primary, pal);
        assert!(matches!(paused_icon, LucideIconName::Pause));
        assert_eq!(paused_col, gpui::rgb_to_hsla(pal.warn));
    }
}
