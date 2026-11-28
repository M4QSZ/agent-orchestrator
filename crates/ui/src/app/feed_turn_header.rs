//! Cabecera minimalista de un turno del asistente: marca, modelo, estado y accesos.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_feed_turn_header(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        turn: &ChatTurn,
        real_tool_count: usize,
        _has_activity_entries: bool,
        analyzed_count: usize,
        modified_count: usize,
        has_thought: bool,
        show_tools: bool,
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
        steps_btn_label: String,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        header_hover: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let _ = (has_thought, show_thinking, fg);
                                    // Calm minimalist turn header: brand mark + model name + quiet summary triggers
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_1p5()
                                                .child(crate::usage_ring::provider_mark_for_model(
                                                    turn.kind,
                                                    &turn.model_label,
                                                    crate::usage_ring::brand_accent_for_model(
                                                        turn.kind,
                                                        &turn.model_label,
                                                        is_dark,
                                                    ),
                                                    13.5,
                                                ))
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(fg)
                                                        .child(turn.model_label.clone()),
                                                )
                                                .when(!self.simple_mode && dir_differs, |row| {
                                                    row.child(
                                                        h_flex()
                                                            .id(("turn-dir", turn.id))
                                                            .flex_shrink_0()
                                                            .items_center()
                                                            .gap_1()
                                                            .px_1p5()
                                                            .py(px(1.))
                                                            .rounded_md()
                                                            .bg(if is_dark { rgba(0xffffff08) } else { rgba(0x00000006) })
                                                            .text_size(px(10.))
                                                            .text_color(muted)
                                                            .tooltip({
                                                                let tip = format!("Carpeta de trabajo:\n{dir_full}");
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
                                                            .text_size(px(11.))
                                                            .text_color(muted)
                                                            .child(
                                                                turn.status_reason
                                                                    .clone()
                                                                    .unwrap_or_default(),
                                                            ),
                                                    )
                                                }),
                                        )
                                        .when(!self.simple_mode, |hdr| {
                                            hdr.child(
                                                h_flex()
                                                    .flex_shrink_0()
                                                    .items_center()
                                                    .gap_1()
                                                    .text_color(muted)
                                                    .when(!is_active && has_thought, |row| {
                                                        row.child(
                                                            div()
                                                                .id(("toggle-think", turn.id))
                                                                .px_1p5()
                                                                .py(px(2.))
                                                                .rounded_md()
                                                                .cursor_pointer()
                                                                .text_size(px(10.5))
                                                                .text_color(if show_thinking { fg } else { muted })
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
                                                                            tu.show_thinking = !tu.show_thinking;
                                                                        }
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child("Pensamiento"),
                                                        )
                                                    })
                                                    .when(!is_active && (real_tool_count > 0 || analyzed_count > 0), |row| {
                                                        let has_only_analyzed = real_tool_count == 0;
                                                        let is_open = if has_only_analyzed { show_analyzed } else { show_tools };
                                                        row.child(
                                                            h_flex()
                                                                .id(("toggle-tools", turn.id))
                                                                .px_1p5()
                                                                .py(px(2.))
                                                                .rounded_md()
                                                                .items_center()
                                                                .gap_1()
                                                                .cursor_pointer()
                                                                .text_size(px(10.5))
                                                                .text_color(if is_open { fg } else { muted })
                                                                .hover(move |s| s.bg(header_hover).text_color(fg))
                                                                .when(analyzed_count > 0, |d| {
                                                                    d.tooltip(move |w, cx| {
                                                                        make_wrapped_tooltip(analyzed_tip.clone(), w, cx)
                                                                    })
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
                                                                            if has_only_analyzed {
                                                                                tu.show_analyzed = !tu.show_analyzed;
                                                                            } else {
                                                                                tu.show_tools = !tu.show_tools;
                                                                            }
                                                                        }
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child(steps_btn_label)
                                                                .child(
                                                                    Icon::new(if is_open {
                                                                        LucideIconName::ChevronUp
                                                                    } else {
                                                                        LucideIconName::ChevronDown
                                                                    })
                                                                    .size(px(11.)),
                                                                ),
                                                        )
                                                    })
                                                    .when(modified_count > 0, |row| {
                                                        let first_mod = turn.modified_files.first().map(|f| f.path.clone());
                                                        row.child(
                                                            div()
                                                                .id(("toggle-diffs", turn.id))
                                                                .px_1p5()
                                                                .py(px(2.))
                                                                .rounded_md()
                                                                .cursor_pointer()
                                                                .text_size(px(10.5))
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
                                                                .child(format!("{modified_count} editados")),
                                                        )
                                                        .child(
                                                            div()
                                                                .id(("review-diffs-right", turn.id))
                                                                .px_1p5()
                                                                .py(px(2.))
                                                                .rounded_md()
                                                                .cursor_pointer()
                                                                .text_size(px(10.5))
                                                                .text_color(muted)
                                                                .hover(move |s| s.bg(header_hover).text_color(fg))
                                                                .tooltip(|w, cx| {
                                                                    make_wrapped_tooltip(
                                                                        "Abrir cambios en el panel derecho para code review".into(),
                                                                        w,
                                                                        cx,
                                                                    )
                                                                })
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        this.open_file_in_changes_panel(first_mod.clone(), cx);
                                                                    },
                                                                ))
                                                                .child("Revisar"),
                                                        )
                                                    })
                                                    .when_some(
                                                        turn.task_plan.as_ref().filter(|p| !p.is_empty()),
                                                        |row, plan| {
                                                            let (done, total) = plan.leaf_counts();
                                                            row.child(
                                                                h_flex()
                                                                    .id(("toggle-tasks", turn.id))
                                                                    .px_1p5()
                                                                    .py(px(2.))
                                                                    .rounded_md()
                                                                    .items_center()
                                                                    .gap_1()
                                                                    .cursor_pointer()
                                                                    .text_size(px(10.5))
                                                                    .text_color(if turn.show_tasks { fg } else { muted })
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
                                                                                tu.show_tasks = !tu.show_tasks;
                                                                            }
                                                                            cx.notify();
                                                                        },
                                                                    ))
                                                                    .child(format!("{done}/{total}")),
                                                            )
                                                        },
                                                    )
                                                    .when(has_ansi, |row| {
                                                        row.child(
                                                            div()
                                                                .id(("toggle-raw", turn.id))
                                                                .size(px(20.))
                                                                .rounded_md()
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .text_color(if show_raw { fg } else { muted })
                                                                .hover(move |s| s.bg(header_hover).text_color(fg))
                                                                .tooltip(move |w, cx| {
                                                                    make_wrapped_tooltip(
                                                                        if show_raw { "Volver al chat".into() } else { "Ver salida de consola".into() },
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
                                                                .child(Icon::new(LucideIconName::SquareTerminal).size(px(11.5))),
                                                        )
                                                    }),
                                            )
                                        })
    }
}
