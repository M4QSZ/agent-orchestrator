//! Barra ligera e independiente de actividad/pasos ejecutados (en vivo y finalizado).

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_turn_activity_section(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        turn: &ChatTurn,
        has_plan: bool,
        real_tool_count: usize,
        has_steers: bool,
        analyzed_count: usize,
        analyzed_tip: String,
        show_tools: bool,
        is_active: bool,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        header_hover: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let pal = crate::theme::current_palette();
        let divider = pal.hairline;
        let ok_col: gpui::Hsla = gpui::rgb_to_hsla(pal.ok);
        let err_col: gpui::Hsla = gpui::rgb_to_hsla(pal.err);
        let is_turn_error = turn.status == orchestrator_core::agent::AgentStatus::Error;

        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let log_count = turn.process_logs.len();
        let mut meta_parts: Vec<String> = Vec::new();
        if real_tool_count > 0 {
            if is_en {
                meta_parts.push(format!(
                    "{real_tool_count} step{}",
                    if real_tool_count == 1 { "" } else { "s" }
                ));
            } else {
                meta_parts.push(format!(
                    "{real_tool_count} paso{}",
                    if real_tool_count == 1 { "" } else { "s" }
                ));
            }
        }
        if log_count > 0 {
            if is_en {
                meta_parts.push(format!(
                    "{log_count} log{}",
                    if log_count == 1 { "" } else { "s" }
                ));
            } else {
                meta_parts.push(format!(
                    "{log_count} registro{}",
                    if log_count == 1 { "" } else { "s" }
                ));
            }
        }
        if analyzed_count > 0 {
            if is_en {
                meta_parts.push(format!(
                    "{analyzed_count} file{}",
                    if analyzed_count == 1 { "" } else { "s" }
                ));
            } else {
                meta_parts.push(format!("{analyzed_count} arch"));
            }
        }
        let meta_summary = meta_parts.join(" · ");
        let finished_label = if !meta_summary.is_empty() {
            format!(
                "{} · {meta_summary}",
                crate::i18n::t("Processes", "Procesos")
            )
        } else {
            crate::i18n::t("Processes", "Procesos").to_string()
        };

        let last_real_idx = turn.tools.iter().rposition(|(k, _)| k != STEER_TOOL_KEY);
        // Keep raw tool steps and process/stderr logs tucked inside the collapsible dropdown
        // so the chat only displays the task list, a calm "Pensando…" status, and the output.
        let show_steers_body = !show_tools && has_steers;
        let has_body = show_tools || show_steers_body;
        let _ = has_plan;

        let step_scroll = self
            .steps_scroll_handles
            .borrow_mut()
            .entry(turn.id)
            .or_insert_with(ScrollHandle::new)
            .clone();
        let step_scroll_top = step_scroll.clone();
        let step_scroll_bot = step_scroll.clone();

        let indexed_entries: Vec<(usize, Option<usize>, &String, &String)> = if has_body {
            let mut step_num = 0usize;
            turn.tools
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
                .collect()
        } else {
            Vec::new()
        };

        let tools_text = if show_tools {
            let mut copy_num = 0usize;
            let mut lines = turn
                .tools
                .iter()
                .map(|(tool, sum)| {
                    if tool == STEER_TOOL_KEY {
                        let (_, hm, _, txt) = parse_steer_entry(sum);
                        format!("→ {} ({hm}): {txt}", crate::i18n::t("You steered", "Guiaste"))
                    } else {
                        copy_num += 1;
                        format!(
                            "{copy_num}. {}",
                            orchestrator_core::agent::friendly_activity(tool, sum)
                        )
                    }
                })
                .collect::<Vec<_>>();
            if !turn.process_logs.is_empty() {
                if !lines.is_empty() {
                    lines.push(String::new());
                }
                lines.push(
                    crate::i18n::t("--- Process logs ---", "--- Registros del proceso ---").to_string(),
                );
                lines.extend(turn.process_logs.iter().cloned());
            }
            lines.join("\n")
        } else {
            String::new()
        };

        let primary = cx.theme().primary;

        let render_step_item = |(i, num_opt, tool, sum): &(usize, Option<usize>, &String, &String)| {
            if *tool == STEER_TOOL_KEY {
                Self::render_steer_inline_row(turn.id, *i, sum, is_dark, fg, muted)
                    .into_any_element()
            } else {
                let is_running_step = is_active && Some(*i) == last_real_idx;
                let is_failed_step = is_turn_error && Some(*i) == last_real_idx;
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
                    primary,
                )
                .into_any_element()
            }
        };

        let tip_left = analyzed_tip.clone();
        let tip_right = analyzed_tip;

        v_flex()
            .w_full()
            .min_w_0()
            .when(has_body, |card| {
                card.rounded(crate::theme::radius::surface()).rounded_smoothing_ios()
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.glass_card_bg())
            })
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .px(if has_body { px(12.) } else { px(10.) })
                    .py(if has_body { px(8.) } else { px(5.5) })
                    .when(has_body, |h| h.rounded_tl(crate::theme::radius::surface_inner()).rounded_tr(crate::theme::radius::surface_inner()))
                    .when(!has_body, |h| {
                        h.rounded(crate::theme::radius::control())
                            .when(pal.high_contrast, |hc| hc.border_1().border_color(pal.hairline))
                    })
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .hover(move |s| s.bg(header_hover))
                    .child(
                        h_flex()
                            .id(("live-activity-hdr", turn.id))
                            .flex_1()
                            .flex_basis(px(120.))
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .cursor_pointer()
                            .when(!is_active && analyzed_count > 0, |d| {
                                d.tooltip(move |w, cx| {
                                    make_wrapped_tooltip(tip_left.clone(), w, cx)
                                })
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id)
                                    && let Some(tu) = th.turns.get_mut(turn_ix)
                                {
                                    tu.show_tools = !tu.show_tools;
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(if is_active {
                                        crate::usage_ring::orbital_arc(
                                            ("live-activity-arc", turn.id),
                                            13.5,
                                            primary,
                                            is_dark,
                                        )
                                    } else if is_turn_error {
                                        Icon::new(LucideIconName::Close)
                                            .size(px(11.5))
                                            .text_color(err_col)
                                            .into_any_element()
                                    } else {
                                        Icon::new(LucideIconName::Check)
                                            .size(px(11.5))
                                            .text_color(gpui::Hsla { alpha: 0.78, ..ok_col })
                                            .into_any_element()
                                    }),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(if is_active || show_tools {
                                        gpui::FontWeight::MEDIUM
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(if is_active || show_tools {
                                        fg
                                    } else {
                                        gpui::Hsla { alpha: 0.82, ..fg }
                                    })
                                    .child(if is_active {
                                        crate::i18n::t("Thinking…", "Pensando…").to_string()
                                    } else {
                                        finished_label
                                    }),
                            )
                            .when(!is_active && is_turn_error, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(err_col)
                                        .child(crate::i18n::t("· Error", "· Con error")),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .when(show_tools, |hdr| {
                                hdr.when(real_tool_count > 6, |r| {
                                    r.child(
                                        Button::new(("steps-top-btn", turn.id))
                                            .xsmall()
                                            .ghost()
                                            .label("↑")
                                            .tooltip(crate::i18n::t("Go to first step", "Ir al primer paso"))
                                            .on_click(move |_, _, _| {
                                                step_scroll_top.scroll_to_item(0);
                                            }),
                                    )
                                    .child(
                                        Button::new(("steps-bot-btn", turn.id))
                                            .xsmall()
                                            .ghost()
                                            .label("↓")
                                            .tooltip(crate::i18n::t("Go to last step", "Ir al último paso"))
                                            .on_click(move |_, _, _| {
                                                step_scroll_bot.scroll_to_bottom();
                                            }),
                                    )
                                })
                                .child(
                                    Clipboard::new(("copy-tools", turn.id))
                                        .xsmall()
                                        .tooltip(crate::i18n::t("Copy step list", "Copiar listado de pasos"))
                                        .value(tools_text),
                                )
                            })
                            .child(
                                h_flex()
                                    .id(("live-activity-toggle-r", turn.id))
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .text_size(px(10.))
                                    .text_color(muted)
                                    .when(is_active && analyzed_count > 0, |d| {
                                        d.tooltip(move |w, cx| {
                                            make_wrapped_tooltip(tip_right.clone(), w, cx)
                                        })
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(th) =
                                            this.threads.iter_mut().find(|t| t.id == thread_id)
                                            && let Some(tu) = th.turns.get_mut(turn_ix)
                                        {
                                            tu.show_tools = !tu.show_tools;
                                        }
                                        cx.notify();
                                    }))
                                    .when(is_active && !meta_summary.is_empty(), |r| {
                                        r.child(div().max_w(px(105.)).truncate().child(meta_summary))
                                    })
                                    .child(
                                        Icon::new(if show_tools {
                                            LucideIconName::ChevronUp
                                        } else {
                                            LucideIconName::ChevronDown
                                        })
                                        .size(px(11.5)),
                                    ),
                            ),
                    ),
            )
            .when(show_steers_body, |section| {
                section.child(
                    v_flex()
                        .w_full()
                        .border_t_1()
                        .border_color(divider)
                        .px_2()
                        .py_1p5()
                        .gap_1()
                        .children(turn.tools.iter().enumerate().filter_map(|(i, (k, v))| {
                            (k == STEER_TOOL_KEY).then(|| {
                                Self::render_steer_inline_row(turn.id, i, v, is_dark, fg, muted)
                            })
                        })),
                )
            })
            .when(show_tools, |section| {
                section.child(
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
                                .max_h(px(260.))
                                .overflow_y_scroll()
                                .p_1p5()
                                .pr_3()
                                .gap(px(2.))
                                .children(indexed_entries.iter().map(render_step_item))
                                .when(!turn.process_logs.is_empty(), |col| {
                                    col.child(
                                        v_flex()
                                            .w_full()
                                            .min_w_0()
                                            .when(!indexed_entries.is_empty(), |c| {
                                                c.mt_1p5()
                                                    .pt_1p5()
                                                    .border_t_1()
                                                    .border_color(divider)
                                            })
                                            .gap(px(2.))
                                            .child(
                                                div()
                                                    .text_size(px(10.))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(muted)
                                                    .child(format!(
                                                        "{} ({})",
                                                        crate::i18n::t("PROCESS LOGS", "REGISTROS DEL PROCESO"),
                                                        turn.process_logs.len()
                                                    )),
                                            )
                                            .children(turn.process_logs.iter().map(|line| {
                                                div()
                                                    .min_w_0()
                                                    .text_size(px(10.5))
                                                    .font_family(
                                                        cx.theme().mono_font_family.clone(),
                                                    )
                                                    .text_color(gpui::Hsla {
                                                        alpha: 0.78,
                                                        ..muted
                                                    })
                                                    .whitespace_normal()
                                                    .child(soft_wrap_long_tokens(line))
                                            })),
                                    )
                                }),
                        )
                        .child(
                            Scrollbar::vertical(&step_scroll)
                                .id(("live-steps-scrollbar", turn.id))
                                .mode(ScrollbarMode::Always),
                        ),
                )
            })
            .into_any_element()
    }
}

