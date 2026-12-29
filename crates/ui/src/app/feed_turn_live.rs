//! Tarjeta unificada de ejecución (lista de tareas + actividad/pasos), pensamiento y archivos analizados.

use crate::readability::ui_px;
use super::turn_plan::ResolvedTurnPlan;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_feed_turn_live_sections(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        turn: &ChatTurn,
        resolved_plan: Option<ResolvedTurnPlan<'_>>,
        real_tool_count: usize,
        has_steers: bool,
        has_activity_entries: bool,
        analyzed_count: usize,
        analyzed_tip: String,
        has_thought: bool,
        show_tools: bool,
        show_thinking: bool,
        show_analyzed: bool,
        is_active: bool,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        header_hover: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let has_plan = resolved_plan.is_some();
        let palette = crate::theme::current_palette();
        let surface = palette.glass_card_bg();

        v_flex()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .when_some(resolved_plan, |col, plan| {
                // Tarjeta independiente y ligera para la Lista de tareas.
                col.child(self.render_turn_task_plan_section(
                    thread_id,
                    turn_ix,
                    turn.id,
                    plan,
                    header_hover,
                    cx,
                ))
            })
            .when(has_activity_entries, |col| {
                // Barra de actividad separada y ligera (1 línea desplegable cuando ya hay plan o al terminar).
                col.child(self.render_turn_activity_section(
                    thread_id,
                    turn_ix,
                    turn,
                    has_plan,
                    real_tool_count,
                    has_steers,
                    analyzed_count,
                    analyzed_tip,
                    show_tools,
                    is_active,
                    is_dark,
                    fg,
                    muted,
                    header_hover,
                    cx,
                ))
            })
            .when(show_thinking && has_thought, |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .pl_3()
                        .py_1()
                        .gap_1()
                        .border_l_2()
                        .border_color(palette.hairline)
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    crate::chat_clipboard::suppress_text_selection(cx);
                                })
                                .child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(muted)
                                        .child(crate::i18n::t("MODEL THINKING", "PENSAMIENTO DEL MODELO")),
                                )
                                .child(
                                    Clipboard::new(("copy-think", turn.id))
                                        .xsmall()
                                        .tooltip(crate::i18n::t("Copy thinking", "Copiar pensamiento"))
                                        .value(turn.thinking_text.clone()),
                                ),
                        )
                        .child(
                            div()
                                .id(("think-scroll", turn.id))
                                .max_h(ui_px(260.))
                                .min_w_0()
                                .overflow_y_scroll()
                                .overflow_x_hidden()
                                .text_xs()
                                .text_color(muted)
                                .whitespace_normal()
                                .child(
                                    gpui_kit::base::SelectableText::new(
                                        ("think-sel", turn.id),
                                        soft_wrap_long_tokens(&turn.thinking_text),
                                    )
                                    .document_order(crate::chat_clipboard::current_selection_order()),
                                ),
                        ),
                )
            })
            .when(show_analyzed && analyzed_count > 0, |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .p_2p5()
                        .gap_1()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(palette.border)
                        .bg(surface)
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    crate::chat_clipboard::suppress_text_selection(cx);
                                })
                                .child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(muted)
                                        .child(format!(
                                            "{} ({analyzed_count})",
                                            crate::i18n::t("ANALYZED FILES", "ARCHIVOS ANALIZADOS")
                                        )),
                                )
                                .child(
                                    Clipboard::new(("copy-analyzed", turn.id))
                                        .xsmall()
                                        .tooltip(crate::i18n::t("Copy file list", "Copiar lista de archivos"))
                                        .value(turn.analyzed_files.join("\n")),
                                ),
                        )
                        .children(turn.analyzed_files.iter().enumerate().map(|(f_ix, p)| {
                            div()
                                .min_w_0()
                                .text_size(ui_px(11.))
                                .text_color(muted)
                                .whitespace_normal()
                                .child(
                                    gpui_kit::base::SelectableText::new(
                                        ("analyzed-file-sel", turn.id.wrapping_mul(1024).wrapping_add(f_ix)),
                                        soft_wrap_long_tokens(&format!("• {p}")),
                                    )
                                    .document_order(crate::chat_clipboard::current_selection_order()),
                                )
                        })),
                )
            })
    }
}

