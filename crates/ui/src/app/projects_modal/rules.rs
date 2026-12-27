//! Rules tab for per-project instructions and learned rules.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(super) fn render_project_rules_tab(
        &self,
        proj_rules: &[String],
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let pal = floating_palette(is_dark);

        v_flex()
            .w_full()
            .gap_3()
            .child(
                v_flex()
                    .w_full()
                    .gap_2()
                    .pb_3()
                    .border_b_1()
                    .border_color(pal.hairline)
                    .child(
                        v_flex()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(ui_px(13.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Instructions",
                                        "Instrucciones",
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.5))
                                    .text_color(muted)
                                    .truncate()
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Applied automatically to every chat in this project.",
                                        "Se aplican automáticamente a todos los chats del proyecto.",
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.project_instr_input).small()),
                            )
                            .child(
                                settings_soft_button(
                                    "proj-save-instr",
                                    crate::i18n::tr(lang, "Save", "Guardar"),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_project_modal_text_fields(cx);
                                })),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        v_flex()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(ui_px(13.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Pinned rules",
                                        "Reglas fijadas",
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.5))
                                    .text_color(muted)
                                    .truncate()
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Short persistent rules shared across this project's chats.",
                                        "Reglas breves compartidas en todos los chats del proyecto.",
                                    )),
                            ),
                    )
                    .child(self.render_rule_editor(proj_rules, true, cx)),
            )
    }
}
