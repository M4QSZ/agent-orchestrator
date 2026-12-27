//! Tarjeta de instrucciones del proyecto y reglas aprendidas en el Project Hub.

use super::*;

impl AgentCockpitApp {
    pub(super) fn render_hub_instructions_card(
        &self,
        dir: &Path,
        cfg: &ProjectConfig,
        hp: HubPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let learned_rules = cached_project_learned_rules(dir);
        let rules_count = learned_rules.len();
        let instr_text = cfg.custom_instructions.clone().unwrap_or_default();

        v_flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .p_3p5()
            .gap_2()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(hp.card_bg)
            .border_1()
            .border_color(hp.card_border)
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(13.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(hp.fg)
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Project instructions",
                                        "Instrucciones del proyecto",
                                    )),
                            )
                            .when(rules_count > 0, |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_2()
                                        .py(ui_px(1.))
                                        .rounded_full()
                                        .border_1()
                                        .border_color(hp.card_border)
                                        .text_size(ui_px(10.))
                                        .text_color(hp.muted)
                                        .child(rule_counts(lang, rules_count)),
                                )
                            }),
                    )
                    .child(
                        Button::new("hub-edit-instr-btn")
                            .xsmall()
                            .rounded_full()
                            .ghost()
                            .icon(if instr_text.is_empty() {
                                LucideIconName::Plus
                            } else {
                                LucideIconName::Pencil
                            })
                            .tooltip(crate::i18n::tr(
                                lang,
                                "Edit project instructions",
                                "Editar instrucciones del proyecto",
                            ))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.project_hub_editing_instr = !this.project_hub_editing_instr;
                                if this.project_hub_editing_instr {
                                    this.project_hub_instr_input
                                        .update(cx, |i, cx| i.focus(window, cx));
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(if self.project_hub_editing_instr {
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .h(ui_px(104.))
                            .overflow_hidden()
                            .rounded(crate::theme::radius::control())
                            .child(
                                Textarea::new(&self.project_hub_instr_input)
                                    .w_full()
                                    .h_full(),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_end()
                            .gap_1p5()
                            .child(
                                Button::new("hub-instr-cancel")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .label(crate::i18n::tr(lang, "Cancel", "Cancelar"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.project_hub_editing_instr = false;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("hub-instr-save")
                                    .xsmall()
                                    .rounded_full()
                                    .primary()
                                    .label(crate::i18n::tr(lang, "Save", "Guardar"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_project_hub_instructions(cx);
                                    })),
                            ),
                    )
                    .into_any_element()
            } else if !instr_text.is_empty() {
                div()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(ui_px(12.))
                    .line_height(ui_px(17.5))
                    .text_color(gpui::Hsla {
                        alpha: 0.82,
                        ..hp.fg
                    })
                    .child(instr_text)
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(ui_px(12.))
                    .text_color(hp.muted)
                    .child(crate::i18n::tr(
                        lang,
                        "Add instructions and rules to guide responses in this project.",
                        "Añade instrucciones y reglas para guiar las respuestas en este proyecto.",
                    ))
                    .into_any_element()
            })
            .when(!learned_rules.is_empty(), |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .pt_1()
                        .gap_1p5()
                        .children(learned_rules.into_iter().enumerate().map(|(ix, rule)| {
                            h_flex()
                                .id(("hub-rule-row", ix))
                                .w_full()
                                .min_w_0()
                                .p_2()
                                .rounded(crate::theme::radius::control())
                                .bg(hp.row_hover)
                                .border_1()
                                .border_color(hp.card_border)
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Icon::new(LucideIconName::ShieldCheck)
                                        .size(ui_px(12.))
                                        .flex_shrink_0()
                                        .text_color(hp.ok_col),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .whitespace_normal()
                                        .text_size(ui_px(11.))
                                        .text_color(hp.fg)
                                        .child(rule),
                                )
                        })),
                )
            })
    }
}
