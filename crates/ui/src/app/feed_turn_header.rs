//! Cabecera minimalista de un turno del asistente: marca, modelo, estado y accesos.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_feed_turn_header(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        turn: &ChatTurn,
        real_tool_count: usize,
        analyzed_count: usize,
        modified_count: usize,
        has_thought: bool,
        show_thinking: bool,
        show_analyzed: bool,
        show_diffs: bool,
        show_raw: bool,
        has_ansi: bool,
        is_active: bool,
        dir_differs: bool,
        dir_full: String,
        dir_short: String,
        analyzed_tip: String,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        header_hover: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let _ = (has_thought, show_thinking, fg);
        let disp = self.space_display();
        let personal = self.active_thread_ref().is_some_and(|t| t.id == thread_id && t.is_assistant_bot);
                                    // Calm minimalist turn header: brand mark + model name + quiet summary triggers
                                    h_flex()
                                        .w_full()
                                        .min_w_0()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_between()
                                        .gap_x_2()
                                        .gap_y_1()
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_1p5()
                                                .when(personal, |row| row
                                                    .child(desktop_pet::avatar(self.active_bot().pet_id.as_deref(),
                                                        self.active_bot().display_emoji().to_owned(),
                                                        if is_active { "thinking" } else { "idle" },
                                                        self.theme_monochrome_accent, 32.))
                                                    .child(div().max_w(ui_px(145.)).truncate().text_sm()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .child(self.active_bot().display_name().to_owned())))
                                                .when(!personal, |row| row.child(crate::usage_ring::provider_mark_for_model(
                                                    turn.kind,
                                                    &turn.model_label,
                                                    crate::usage_ring::brand_accent_for_model(
                                                        turn.kind,
                                                        &turn.model_label,
                                                        is_dark,
                                                    ),
                                                    13.5,
                                                )))
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(fg)
                                                        .child(compact_model_label(
                                                            turn.kind,
                                                            &turn.model_label,
                                                        )),
                                                )
                                                .when(dir_differs, |row| {
                                                    row.child(
                                                        h_flex()
                                                            .id(("turn-dir", turn.id))
                                                            .flex_shrink_0()
                                                            .items_center()
                                                            .gap_1()
                                                            .px_1p5()
                                                            .py(ui_px(1.))
                                                            .rounded(crate::theme::radius::compact())
                                                            .bg(crate::theme::current_palette().pill_bg)
                                                            .text_size(ui_px(10.))
                                                            .text_color(muted)
                                                            .tooltip({
                                                                let tip = format!(
                                                                    "{}:\n{dir_full}",
                                                                    crate::i18n::t("Working folder", "Carpeta de trabajo")
                                                                );
                                                                move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx)
                                                            })
                                                            .child(Icon::new(LucideIconName::Folder).xsmall().text_color(muted))
                                                            .child(dir_short),
                                                    )
                                                })
                                                .when(!is_active && turn.status == AgentStatus::Idle && turn.status_reason.is_some(), |row| {
                                                    row.child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_size(ui_px(11.))
                                                            .text_color(muted)
                                                            .child(
                                                                turn.status_reason
                                                                    .clone()
                                                                    .unwrap_or_default(),
                                                            ),
                                                    )
                                                }),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1()
                                                .text_color(muted)
                                                .when(has_thought, |row| {
                                                    row.child(
                                                        h_flex()
                                                            .id(("toggle-think", turn.id))
                                                            .items_center()
                                                            .gap_1()
                                                            .px_1p5()
                                                            .py(ui_px(2.))
                                                            .rounded(crate::theme::radius::compact())
                                                            .cursor_pointer()
                                                            .text_size(ui_px(10.5))
                                                            .text_color(if show_thinking { fg } else { muted })
                                                            .hover(move |s| s.bg(header_hover).text_color(fg))
                                                            .tooltip(move |w, cx| {
                                                                make_wrapped_tooltip(
                                                                    if show_thinking {
                                                                        crate::i18n::t(
                                                                            "Hide model reasoning",
                                                                            "Ocultar razonamiento del modelo",
                                                                        )
                                                                        .into()
                                                                    } else {
                                                                        crate::i18n::t(
                                                                            "Show model reasoning",
                                                                            "Desplegar razonamiento del modelo",
                                                                        )
                                                                        .into()
                                                                    },
                                                                    w,
                                                                    cx,
                                                                )
                                                            })
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    if let Some(th) = this
                                                                        .threads
                                                                        .iter_mut()
                                                                        .find(|t| t.id == thread_id)
                                                                        && let Some(tu) =
                                                                            th.turns.get_mut(turn_ix)
                                                                    {
                                                                        tu.show_thinking = !tu.show_thinking;
                                                                    }
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(
                                                                Icon::new(if show_thinking {
                                                                    LucideIconName::ChevronDown
                                                                } else {
                                                                    LucideIconName::ChevronRight
                                                                })
                                                                .size(ui_px(11.)),
                                                            )
                                                            .child(if is_active {
                                                                crate::i18n::t("Thinking…", "Pensando…")
                                                            } else {
                                                                crate::i18n::t("Thinking", "Pensamiento")
                                                            }),
                                                    )
                                                })
                                                .when(!is_active && real_tool_count == 0 && analyzed_count > 0, |row| {
                                                        row.child(
                                                            h_flex()
                                                                .id(("toggle-analyzed", turn.id))
                                                                .px_1p5()
                                                                .py(ui_px(2.))
                                                                .rounded(crate::theme::radius::compact())
                                                                .items_center()
                                                                .gap_1()
                                                                .cursor_pointer()
                                                                .text_size(ui_px(10.5))
                                                                .text_color(if show_analyzed { fg } else { muted })
                                                                .hover(move |s| s.bg(header_hover).text_color(fg))
                                                                .tooltip(move |w, cx| {
                                                                    make_wrapped_tooltip(analyzed_tip.clone(), w, cx)
                                                                })
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        if let Some(th) = this
                                                                            .threads
                                                                            .iter_mut()
                                                                            .find(|t| t.id == thread_id)
                                                                            && let Some(tu) =
                                                                                th.turns.get_mut(turn_ix)
                                                                        {
                                                                            tu.show_analyzed = !tu.show_analyzed;
                                                                        }
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child(format!(
                                                                    "{analyzed_count} {}",
                                                                    crate::i18n::t("analyzed", "analizados")
                                                                ))
                                                                .child(
                                                                    Icon::new(if show_analyzed {
                                                                        LucideIconName::ChevronUp
                                                                    } else {
                                                                        LucideIconName::ChevronDown
                                                                    })
                                                                    .size(ui_px(11.)),
                                                                ),
                                                        )
                                                    })
                                                    .when(modified_count > 0, |row| {
                                                        let first_mod = turn.modified_files.first().map(|f| f.path.clone());
                                                        row.child(
                                                            div()
                                                                .id(("toggle-diffs", turn.id))
                                                                .px_1p5()
                                                                .py(ui_px(2.))
                                                                .rounded(crate::theme::radius::compact())
                                                                .cursor_pointer()
                                                                .text_size(ui_px(10.5))
                                                                .text_color(if show_diffs { fg } else { muted })
                                                                .hover(move |s| s.bg(header_hover).text_color(fg))
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        if let Some(th) = this
                                                                            .threads
                                                                            .iter_mut()
                                                                            .find(|t| t.id == thread_id)
                                                                            && let Some(tu) =
                                                                                th.turns.get_mut(turn_ix)
                                                                        {
                                                                            tu.show_diffs = !tu.show_diffs;
                                                                        }
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child(format!(
                                                                    "{modified_count} {}",
                                                                    crate::i18n::t("edited", "editados")
                                                                )),
                                                        )
                                                        .when(disp.dev_panels_and_bugs, |r| {
                                                            r.child(
                                                                div()
                                                                    .id(("review-diffs-right", turn.id))
                                                                    .px_1p5()
                                                                    .py(ui_px(2.))
                                                                    .rounded(crate::theme::radius::compact())
                                                                    .cursor_pointer()
                                                                    .text_size(ui_px(10.5))
                                                                    .text_color(muted)
                                                                    .hover(move |s| s.bg(header_hover).text_color(fg))
                                                                    .tooltip(|w, cx| {
                                                                        make_wrapped_tooltip(
                                                                            crate::i18n::t(
                                                                                "Open changes in right panel for code review",
                                                                                "Abrir cambios en el panel derecho para code review",
                                                                            )
                                                                            .into(),
                                                                            w,
                                                                            cx,
                                                                        )
                                                                    })
                                                                    .on_click(cx.listener(
                                                                        move |this, _, _, cx| {
                                                                            this.open_file_in_changes_panel(first_mod.clone(), cx);
                                                                        },
                                                                    ))
                                                                    .child(crate::i18n::t("Review", "Revisar")),
                                                            )
                                                        })
                                                    })
                                                    .when(disp.raw_console_and_tech_errors && has_ansi, |row| {
                                                        row.child(
                                                            div()
                                                                .id(("toggle-raw", turn.id))
                                                                .h(ui_px(24.))
                                                                .px_1p5()
                                                                .gap_1()
                                                                .rounded(crate::theme::radius::compact())
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .text_color(if show_raw { fg } else { muted })
                                                                .hover(move |s| s.bg(header_hover).text_color(fg))
                                                                .tooltip(move |w, cx| {
                                                                    make_wrapped_tooltip(
                                                                        if show_raw {
                                                                            crate::i18n::t("Hide terminal", "Ocultar terminal").into()
                                                                        } else {
                                                                            crate::i18n::t("View console output", "Ver salida de consola").into()
                                                                        },
                                                                        w,
                                                                        cx,
                                                                    )
                                                                })
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        if let Some(th) = this
                                                                            .threads
                                                                            .iter_mut()
                                                                            .find(|t| t.id == thread_id)
                                                                            && let Some(tu) =
                                                                                th.turns.get_mut(turn_ix)
                                                                        {
                                                                            tu.show_raw = !tu.show_raw;
                                                                        }
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child(Icon::new(LucideIconName::SquareTerminal).size(ui_px(12.)))
                                                                .child(div().text_xs().child("Terminal")),
                                                        )
                                                    }),
                                        )
    }
}
