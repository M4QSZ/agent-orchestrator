//! Tarjeta de memoria persistente del proyecto en el Project Hub (separada de reglas).

use super::*;

impl AgentCockpitApp {
    pub(super) fn render_hub_memory_card(
        &self,
        dir: &Path,
        hp: HubPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        // Memory & learned rules for this project (strictly separated: never mix rules into Memory).
        let mem_scope = memory_db::normalize_project_scope(dir);
        let project_memories = cached_project_memories(&mem_scope);
        let mem_count = project_memories.len();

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
                                    .text_size(ui_px(13.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(hp.fg)
                                    .child(crate::i18n::tr(lang, "Memory", "Memoria")),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_2()
                                    .py(ui_px(1.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(hp.card_border)
                                    .text_size(ui_px(10.))
                                    .text_color(hp.muted)
                                    .child(crate::i18n::tr(lang, "Local only", "Solo tú")),
                            ),
                    )
                    .child(
                        div()
                            .id("hub-toggle-memory")
                            .flex_shrink_0()
                            .px_2()
                            .py(ui_px(2.))
                            .rounded_full()
                            .cursor_pointer()
                            .text_size(ui_px(11.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(hp.fg)
                            .hover(move |s| s.bg(hp.row_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.project_hub_memory_expanded =
                                    !this.project_hub_memory_expanded;
                                cx.notify();
                            }))
                            .child(if self.project_hub_memory_expanded {
                                crate::i18n::tr(lang, "Hide", "Ocultar")
                            } else {
                                crate::i18n::tr(lang, "View memory", "Ver memoria")
                            }),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(ui_px(12.))
                    .text_color(hp.muted)
                    .child(if mem_count == 0 {
                        crate::i18n::tr(
                            lang,
                            "Chat and project context notes will appear here.",
                            "Las notas de contexto del chat y del proyecto aparecerán aquí.",
                        )
                        .to_string()
                    } else {
                        memory_counts(lang, mem_count)
                    }),
            )
            .when(self.project_hub_memory_expanded, |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .mt_1()
                        .gap_2()
                        .child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.project_hub_memory_input)
                                            .small()
                                            .bg(gpui::transparent_black()),
                                    ),
                                )
                                .child(
                                    Button::new("hub-add-memory-btn")
                                        .tab_stop(true)
                                        .small()
                                        .rounded_full()
                                        .ghost()
                                        .icon(LucideIconName::Plus)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Save memory",
                                            "Guardar en memoria",
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.submit_project_hub_memory(window, cx);
                                        })),
                                ),
                        )
                        .children(project_memories.into_iter().enumerate().map(|(ix, mem)| {
                            let mem_id = mem.id;
                            h_flex()
                                .id(("hub-mem-row", ix))
                                .w_full()
                                .min_w_0()
                                .p_2()
                                .rounded(crate::theme::radius::control())
                                .bg(hp.row_hover)
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(ui_px(2.))
                                        .when(
                                            !mem.title.trim().is_empty()
                                                && mem.title.trim() != mem.content.trim(),
                                            |col| {
                                                col.child(
                                                    div()
                                                        .w_full()
                                                        .min_w_0()
                                                        .text_size(ui_px(11.5))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(hp.fg)
                                                        .truncate()
                                                        .child(mem.title),
                                                )
                                            },
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .min_w_0()
                                                .whitespace_normal()
                                                .text_size(ui_px(11.))
                                                .text_color(hp.muted)
                                                .child(mem.content),
                                        ),
                                )
                                .child(
                                    Button::new(("hub-mem-del", ix))
                                        .xsmall()
                                        .rounded_full()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::tr(lang, "Forget", "Olvidar"))
                                        .on_click(cx.listener(move |_this, _, _, cx| {
                                            let _ = memory_db::forget(mem_id);
                                            invalidate_project_memories_cache(None);
                                            cx.notify();
                                        })),
                                )
                        })),
                )
            })
    }
}
