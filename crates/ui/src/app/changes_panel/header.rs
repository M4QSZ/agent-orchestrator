use super::*;
use crate::i18n::t;

impl AgentCockpitApp {
    pub(super) fn changes_header(&self, count: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let pad = self.right_panel_win_ctrl_pad();
        h_flex()
            .w_full()
            .h(ui_px(36.))
            .flex_shrink_0()
            .px_3()
            .when(pad > 0., |row| row.pr(ui_px(pad)))
            .items_center()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(format!("{} ({count})", t("Changes", "Cambios"))),
            )
            .child(
                Button::new("changes-publish-pr-btn")
                    .xsmall()
                    .ghost()
                    .label(t("Publish", "Publicar"))
                    .tooltip(crate::i18n::t(
                        "Git Publish: Staged/Unstaged, Commit, Push & Draft PR",
                        "Publicar en Git: Staged/Unstaged, Commit, Push y Draft PR",
                    ))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_git_publish_modal(window, cx);
                    })),
            )
            .child(self.changes_menu(cx))
            .child(
                Button::new("changes-close-panel")
                    .xsmall()
                    .ghost()
                    .icon(LucideIconName::Close)
                    .tooltip(crate::i18n::t(
                        "Back to panels menu",
                        "Volver a paneles y herramientas",
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.right_panel_changes_open = false;
                        this.right_panel_menu_open = true;
                        cx.notify();
                    })),
            )
    }

    fn changes_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().clone();
        let more = t("More options", "Más opciones");
        style_menu_popover(
            Popover::new("changes-menu").anchor(Anchor::TopRight),
            cx.theme().is_dark(),
        )
        .trigger(
            Button::new("changes-more")
                .xsmall()
                .ghost()
                .tab_stop(true)
                .accessibility_label(more)
                .tooltip(more)
                .label("⋯"),
        )
        .content(move |_, window, pop_cx| {
            let auditing = view.read(pop_cx).diff_review_running;
            let audit = view.clone();
            let refresh = view.clone();
            v_flex()
                .w(clamped_popover_w(176., window))
                .gap_1()
                .child(
                    Button::new("changes-audit-2nd-btn")
                        .small()
                        .ghost()
                        .icon(LucideIconName::Sparkles)
                        .label(t("Audit diff", "Auditar cambios"))
                        .loading(auditing)
                        .disabled(auditing)
                        .tooltip(crate::i18n::t(
                            "Audit diff with an independent 2nd agent (Read-Only + RADAR)",
                            "Auditar el diff con un 2º agente independiente (Read-Only + RADAR)",
                        ))
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            audit.update(cx, |this, cx| {
                                if !this.diff_review_running {
                                    this.run_second_agent_diff_review(cx);
                                }
                            });
                        })),
                )
                .child(
                    Button::new("changes-refresh-panel")
                        .small()
                        .ghost()
                        .icon(LucideIconName::RefreshCw)
                        .label(t("Refresh", "Actualizar"))
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            refresh.update(cx, |this, cx| this.refresh_changes_diff(cx));
                        })),
                )
        })
    }
}
