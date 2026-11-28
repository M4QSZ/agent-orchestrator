//! Tarjeta unificada de actividad en vivo, notas de steer, pensamiento y archivos analizados.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_feed_turn_live_sections(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        turn: &ChatTurn,
        real_tool_count: usize,
        has_steers: bool,
        has_activity_entries: bool,
        analyzed_count: usize,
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
        let _ = real_tool_count;
        v_flex()
            .w_full()
            .min_w_0()
            .gap_1p5()
                                .when(is_active && has_activity_entries, |col| {
                                    // SINGLE unified live activity card (replaces stacked live card + giant Pasos box)
                                    let short_activity = turn
                                        .tools
                                        .iter()
                                        .rev()
                                        .find(|(t, _)| t != STEER_TOOL_KEY)
                                        .map(|(t, s)| {
                                            let raw = orchestrator_core::agent::friendly_activity(t, s);
                                            if let Some((verb, rest)) = raw.split_once(" · ") {
                                                let compact_rest = if rest.contains('\\') || rest.contains('/') {
                                                    short_file_label(rest)
                                                } else {
                                                    clip_chars(rest, 56)
                                                };
                                                format!("{verb} · {compact_rest}")
                                            } else {
                                                clip_chars(&raw, 64)
                                            }
                                        })
                                        .or_else(|| {
                                            turn.status_reason
                                                .as_deref()
                                                .map(|s| clip_chars(s, 64))
                                        })
                                        .unwrap_or_else(|| "Trabajando…".into());
                                    let mut meta_parts: Vec<String> = Vec::new();
                                    if real_tool_count > 0 {
                                        meta_parts.push(format!("{real_tool_count} pasos"));
                                    }
                                    if analyzed_count > 0 {
                                        meta_parts.push(format!("{analyzed_count} arch"));
                                    }
                                    let meta_summary = meta_parts.join(" · ");
                                    let divider = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000e) };
                                    let is_turn_error = turn.status == orchestrator_core::agent::AgentStatus::Error;
                                    let last_real_idx = turn
                                        .tools
                                        .iter()
                                        .rposition(|(k, _)| k != STEER_TOOL_KEY);
                                    let total_entries = turn.tools.len();
                                    // Compact live mode shows last 3 entries + any earlier pending/recent steer;
                                    // clicking header toggles full scrollable timeline.
                                    let compact_start = total_entries.saturating_sub(3);
                                    let step_scroll = self
                                        .steps_scroll_handles
                                        .borrow_mut()
                                        .entry(turn.id)
                                        .or_insert_with(ScrollHandle::new)
                                        .clone();
                                    let mut step_num = 0usize;
                                    let indexed_entries: Vec<(usize, Option<usize>, &String, &String)> = turn
                                        .tools
                                        .iter()
                                        .enumerate()
                                        .map(|(i, (k, v))| {
                                            if k == STEER_TOOL_KEY {
                                                (i, None, k, v)
                                            } else {
                                                step_num += 1;
                                                (i, Some(step_num), k, v)
                                            }
                                        })
                                        .collect();

                                    col.child(
                                        v_flex()
                                            .w_full()
                                            .overflow_hidden()
                                            .rounded_xl()
                                            .border_1()
                                            .border_color(if is_dark { rgba(0xffffff14) } else { rgba(0x00000012) })
                                            .bg(cx.theme().sidebar)
                                            .child(
                                                h_flex()
                                                    .id(("live-activity-hdr", turn.id))
                                                    .w_full()
                                                    .px_3()
                                                    .py_2()
                                                    .rounded_tl(px(11.))
                                                    .rounded_tr(px(11.))
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .cursor_pointer()
                                                    .hover(move |s| s.bg(header_hover))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id)
                                                            && let Some(tu) = th.turns.get_mut(turn_ix)
                                                        {
                                                            tu.show_tools = !tu.show_tools;
                                                        }
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        h_flex()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .child(
                                                                        Icon::new(LucideIconName::Sparkles)
                                                                            .size(px(11.5))
                                                                            .text_color(muted),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .truncate()
                                                                    .text_xs()
                                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                                    .text_color(fg)
                                                                    .child(short_activity),
                                                            ),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .flex_shrink_0()
                                                            .items_center()
                                                            .gap_1()
                                                            .text_size(px(10.))
                                                            .text_color(muted)
                                                            .when(!meta_summary.is_empty(), |r| r.child(meta_summary))
                                                            .child(
                                                                Icon::new(if show_tools {
                                                                    LucideIconName::ChevronUp
                                                                } else {
                                                                    LucideIconName::ChevronDown
                                                                })
                                                                .size(px(11.5)),
                                                            ),
                                                    ),
                                            )
                                            .when(!show_tools, |card| {
                                                let visible = indexed_entries.iter().filter(|(i, _, k, _)| {
                                                    *i >= compact_start || *k == STEER_TOOL_KEY
                                                });
                                                card.child(
                                                    v_flex()
                                                        .w_full()
                                                        .border_t_1()
                                                        .border_color(divider)
                                                        .px_2()
                                                        .py_1p5()
                                                        .gap(px(2.))
                                                        .children(visible.map(|(i, num_opt, tool, sum)| {
                                                            if *tool == STEER_TOOL_KEY {
                                                                Self::render_steer_inline_row(
                                                                    turn.id, *i, sum, is_dark, fg, muted,
                                                                )
                                                                .into_any_element()
                                                            } else {
                                                                let is_running_step = Some(*i) == last_real_idx;
                                                                let is_failed_step = is_turn_error && is_running_step;
                                                                let friendly = orchestrator_core::agent::friendly_activity(tool, sum);
                                                                let (verb, target_opt) = if let Some((v, rest)) = friendly.split_once(" · ") {
                                                                    let clean_rest = if rest.contains('\\') || rest.contains('/') {
                                                                        short_file_label(rest)
                                                                    } else {
                                                                        clip_chars(rest, 84)
                                                                    };
                                                                    (v.to_string(), (!clean_rest.is_empty()).then_some(clean_rest))
                                                                } else {
                                                                    (clip_chars(&friendly, 92), None)
                                                                };
                                                                Self::render_unified_step_row(
                                                                    num_opt.unwrap_or(1),
                                                                    is_running_step,
                                                                    is_failed_step,
                                                                    verb,
                                                                    target_opt,
                                                                    is_dark,
                                                                    fg,
                                                                    muted,
                                                                )
                                                                .into_any_element()
                                                            }
                                                        })),
                                                )
                                            })
                                            .when(show_tools, |card| {
                                                card.child(
                                                    div()
                                                        .relative()
                                                        .w_full()
                                                        .border_t_1()
                                                        .border_color(divider)
                                                        .child(
                                                            v_flex()
                                                                .id(("live-steps-scroll", turn.id))
                                                                .track_scroll(&step_scroll)
                                                                .w_full()
                                                                .max_h(px(240.))
                                                                .overflow_y_scroll()
                                                                .p_1p5()
                                                                .pr_3()
                                                                .gap(px(2.))
                                                                .children(indexed_entries.iter().map(|(i, num_opt, tool, sum)| {
                                                                    if *tool == STEER_TOOL_KEY {
                                                                        Self::render_steer_inline_row(
                                                                            turn.id, *i, sum, is_dark, fg, muted,
                                                                        )
                                                                        .into_any_element()
                                                                    } else {
                                                                        let is_running_step = Some(*i) == last_real_idx;
                                                                        let is_failed_step = is_turn_error && is_running_step;
                                                                        let friendly = orchestrator_core::agent::friendly_activity(tool, sum);
                                                                        let (verb, target_opt) = if let Some((v, rest)) = friendly.split_once(" · ") {
                                                                            let clean_rest = if rest.contains('\\') || rest.contains('/') {
                                                                                short_file_label(rest)
                                                                            } else {
                                                                                clip_chars(rest, 84)
                                                                            };
                                                                            (v.to_string(), (!clean_rest.is_empty()).then_some(clean_rest))
                                                                        } else {
                                                                            (clip_chars(&friendly, 92), None)
                                                                        };
                                                                        Self::render_unified_step_row(
                                                                            num_opt.unwrap_or(1),
                                                                            is_running_step,
                                                                            is_failed_step,
                                                                            verb,
                                                                            target_opt,
                                                                            is_dark,
                                                                            fg,
                                                                            muted,
                                                                        )
                                                                        .into_any_element()
                                                                    }
                                                                })),
                                                        )
                                                        .child(
                                                            Scrollbar::vertical(&step_scroll)
                                                                .id(("live-steps-scrollbar", turn.id))
                                                                .mode(ScrollbarMode::Always),
                                                        ),
                                                )
                                            }),
                                    )
                                })
                                // When steps are collapsed on a finished turn, still show inline Guiar notes right above the answer
                                .when(!is_active && !show_tools && has_steers, |col| {
                                    col.child(
                                        v_flex()
                                            .w_full()
                                            .gap_1()
                                            .children(turn.tools.iter().enumerate().filter_map(|(i, (k, v))| {
                                                if k == STEER_TOOL_KEY {
                                                    Some(Self::render_steer_inline_row(
                                                        turn.id, i, v, is_dark, fg, muted,
                                                    ))
                                                } else {
                                                    None
                                                }
                                            })),
                                    )
                                })
                                .when(!is_active && show_thinking && has_thought, |col| {
                                    col.child(
                                        v_flex()
                                            .w_full()
                                            .p_2p5()
                                            .gap_1()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(cx.theme().sidebar)
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .text_size(px(10.))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(muted)
                                                            .child("PENSAMIENTO DEL MODELO"),
                                                    )
                                                    .child(
                                                        gpui_kit::component::clipboard::Clipboard::new(("copy-think", turn.id))
                                                            .xsmall()
                                                            .tooltip("Copiar pensamiento")
                                                            .value(turn.thinking_text.clone()),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .whitespace_normal()
                                                    .child(turn.thinking_text.clone()),
                                            ),
                                    )
                                })
                                .when(show_analyzed && analyzed_count > 0, |col| {
                                    col.child(
                                        v_flex()
                                            .w_full()
                                            .p_2()
                                            .gap_1()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(cx.theme().sidebar)
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .text_size(px(10.))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(muted)
                                                            .child(format!("ARCHIVOS ANALIZADOS ({analyzed_count})")),
                                                    )
                                                    .child(
                                                        gpui_kit::component::clipboard::Clipboard::new(("copy-analyzed", turn.id))
                                                            .xsmall()
                                                            .tooltip("Copiar lista de archivos")
                                                            .value(turn.analyzed_files.join("\n")),
                                                    ),
                                            )
                                            .children(turn.analyzed_files.iter().map(|p| {
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(muted)
                                                    .whitespace_normal()
                                                    .child(format!("• {p}"))
                                            })),
                                    )
                                })
    }
}
