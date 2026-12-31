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
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(format!("{} ({count})", t("Changes", "Cambios"))),
            )
            .child(
                Button::new("changes-publish-pr-btn")
                    .xsmall()
                    .rounded_full()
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
                    .rounded_full()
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
        .trigger(panel_menu_trigger("changes-more", more))
        .content(move |_, window, pop_cx| {
            let (auditing, panel_w) = {
                let app = view.read(pop_cx);
                (app.diff_review_running, app.right_panel_width)
            };
            let is_dark = pop_cx.theme().is_dark();
            let fg = pop_cx.theme().foreground;
            let muted = pop_cx.theme().muted_foreground;
            let audit = view.clone();
            let refresh = view.clone();
            let audit_label = if auditing {
                t("Auditing…", "Auditando…")
            } else {
                t("Audit diff", "Auditar cambios")
            };
            let audit_tip = t(
                "Audit diff with an independent 2nd agent (Read-Only + RADAR)",
                "Auditar el diff con un 2º agente independiente (Read-Only + RADAR)",
            );

            v_flex()
                .w(right_panel_popover_w(panel_w, 196., window))
                .gap(ui_px(2.))
                .child(
                    panel_menu_row(
                        "changes-audit-2nd-btn",
                        LucideIconName::Sparkles,
                        audit_label,
                        auditing,
                        is_dark,
                        fg,
                        muted,
                    )
                    .tooltip(move |w, cx| make_wrapped_tooltip(audit_tip.into(), w, cx))
                    .when(!auditing, |row| {
                        row.on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            audit.update(cx, |this, cx| {
                                if !this.diff_review_running {
                                    this.run_second_agent_diff_review(cx);
                                }
                            });
                        }))
                    }),
                )
                .child(
                    panel_menu_row(
                        "changes-refresh-panel",
                        LucideIconName::RefreshCw,
                        t("Refresh", "Actualizar"),
                        false,
                        is_dark,
                        fg,
                        muted,
                    )
                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                        pop.dismiss(window, cx);
                        refresh.update(cx, |this, cx| this.refresh_changes_diff(cx));
                    })),
                )
        })
    }
}
