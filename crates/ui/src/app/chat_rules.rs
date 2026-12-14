//! Chat pins have a dedicated editor. Project settings never write to a conversation.
use crate::readability::ui_px;
use super::*;
use crate::i18n::t;

impl AgentCockpitApp {
    pub(super) fn render_chat_rules_button(
        &self,
        tight: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = self.active_chat_pinned_rules().len();
        let label = t("Chat rules", "Reglas del chat");
        let tip = format!("{label} ({count}) · /pin");
        let color = if count > 0 {
            cx.theme().primary
        } else {
            cx.theme().muted_foreground
        };
        Button::new("composer-pinned-rules-trigger")
            .xsmall()
            .ghost()
            .rounded_full()
            .flex_shrink_0()
            .accessibility_label(tip.clone())
            .tooltip(tip)
            .when(tight || count == 0, |b| b.size(ui_px(26.)).px_0())
            .child(
                h_flex()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .child(
                        Icon::new(LucideIconName::SlidersHorizontal)
                            .size(ui_px(13.5))
                            .text_color(color),
                    )
                    .when(!tight && count > 0, |r| {
                        r.child(div().text_xs().text_color(color).child(count.to_string()))
                    }),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.pin_editor_owner = Some(this.rule_owner());
                this.pin_rule_notice = None;
                this.active_modal = Some(ActiveModal::ChatRules);
                this.pin_rule_input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                    input.focus(window, cx);
                });
                cx.notify();
            }))
    }

    pub(super) fn render_chat_rules(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rules = self.active_chat_pinned_rules();
        let dir = self.rule_project_dir();
        let target = if let drafts::Owner::Chat(_) = self.rule_owner() {
            self.active_thread_ref()
                .map(|th| th.title.clone())
                .unwrap_or_default()
        } else {
            t("New chat", "Chat nuevo").to_owned()
        };
        v_flex().w_full().gap_3()
            .child(div().text_sm().font_weight(gpui::FontWeight::MEDIUM).truncate().child(target))
            .child(div().text_xs().text_color(muted).whitespace_normal().child(t(
                "These rules stay with this conversation, even after you close Cockpit.",
                "Estas reglas se guardan solo en esta conversación, incluso al cerrar Cockpit.",
            )))
            .child(self.render_rule_editor(rules, false, cx))
            .when(!is_general_chat_dir(&dir), |col| {
                col.child(Button::new("open-project-rules").small().ghost().rounded_full()
                    .icon(LucideIconName::FolderOpen)
                    .label(t("View project rules", "Ver reglas del proyecto"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_project_settings_modal(dir.clone(), window, cx);
                    })))
            })
    }

    pub(super) fn render_rule_editor(
        &self,
        rules: &[String],
        project: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let danger = cx.theme().danger;
        let dir = project.then(|| self.current_modal_project_dir());
        v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.pin_rule_input).small()),
                    )
                    .child(
                        Button::new("rule-add-btn")
                            .small()
                            .primary()
                            .rounded_full()
                            .label(t("Add", "Añadir"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit_pin_rule_input(window, cx)
                            })),
                    ),
            )
            .when_some(self.pin_rule_notice.clone(), |col, notice| {
                col.child(
                    div()
                        .text_xs()
                        .text_color(danger)
                        .whitespace_normal()
                        .child(notice),
                )
            })
            .children(rules.iter().enumerate().map(|(ix, rule)| {
                let dir = dir.clone();
                let expected = rule.clone();
                let remove = t("Remove rule", "Quitar regla");
                h_flex()
                    .id(("rule-row", ix))
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .rounded(crate::theme::radius::control())
                    .bg(pal.pill_bg)
                    .px_2()
                    .py_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .whitespace_normal()
                            .child(rule.clone()),
                    )
                    .child(
                        Button::new(("rule-remove", ix))
                            .xsmall()
                            .ghost()
                            .rounded_full()
                            .size(ui_px(26.))
                            .px_0()
                            .icon(LucideIconName::Close)
                            .accessibility_label(remove)
                            .tooltip(remove)
                            .on_click(cx.listener(move |_, _, window, cx| {
                                let view = cx.entity().downgrade();
                                let dir_del = dir.clone();
                                let expected_del = expected.clone();
                                let desc = format!(
                                    "{}\n\n{}",
                                    clip_chars(&expected_del, 140),
                                    t(
                                        "This rule will be removed.",
                                        "Esta regla se eliminará.",
                                    )
                                );
                                super::confirm_removal::ask(
                                    desc,
                                    true,
                                    false,
                                    window,
                                    cx,
                                    move |_, _, cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            use orchestrator_runtime::pinned_rules as pins;
                                            let stale = t(
                                                "Rules changed. Reopen the list.",
                                                "Las reglas cambiaron. Vuelve a abrir la lista.",
                                            );
                                            let result = if let Some(dir) = &dir_del {
                                                if this.current_modal_project_dir() != *dir
                                                    || pins::load_project_learned_rules(dir).get(ix)
                                                        != Some(&expected_del)
                                                {
                                                    Err(stale.to_owned())
                                                } else {
                                                    pins::remove_project_learned_rule(
                                                        dir,
                                                        &(ix + 1).to_string(),
                                                    )
                                                    .map(|_| ())
                                                }
                                            } else if this.active_chat_pinned_rules().get(ix)
                                                == Some(&expected_del)
                                            {
                                                this.remove_pinned_rule_at(ix, cx).map(|_| ())
                                            } else {
                                                Err(stale.to_owned())
                                            };
                                            this.pin_rule_notice = result.err();
                                            cx.notify();
                                        });
                                    },
                                );
                            })),
                    )
            }))
    }
}
