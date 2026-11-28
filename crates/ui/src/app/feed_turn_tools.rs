//! Cronología expandible de pasos y herramientas ejecutadas en un turno finalizado.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_feed_turn_tools(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        real_tool_count: usize,
        turn: &ChatTurn,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let col = v_flex().w_full().min_w_0();
                                    let is_turn_error = turn.status == orchestrator_core::agent::AgentStatus::Error;
                                    let border = cx.theme().border;
                                    let divider = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000e) };
                                    let mut copy_num = 0usize;
                                    let tools_text = turn
                                        .tools
                                        .iter()
                                        .map(|(tool, sum)| {
                                            if tool == STEER_TOOL_KEY {
                                                let (_, hm, _, txt) = parse_steer_entry(sum);
                                                format!("→ Guiaste ({hm}): {txt}")
                                            } else {
                                                copy_num += 1;
                                                format!("{copy_num}. {}", orchestrator_core::agent::friendly_activity(tool, sum))
                                            }
                                        })
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    let step_scroll = self
                                        .steps_scroll_handles
                                        .borrow_mut()
                                        .entry(turn.id)
                                        .or_insert_with(ScrollHandle::new)
                                        .clone();
                                    let step_scroll_top = step_scroll.clone();
                                    let step_scroll_bot = step_scroll.clone();
                                    let last_real_idx = turn.tools.iter().rposition(|(k, _)| k != STEER_TOOL_KEY);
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
                                            .rounded_xl()
                                            .border_1()
                                            .border_color(border)
                                            .bg(cx.theme().sidebar)
                                            .overflow_hidden()
                                            .child(
                                                h_flex()
                                                    .w_full()
                                                    .px_3()
                                                    .py_1p5()
                                                    .border_b_1()
                                                    .border_color(divider)
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .child(
                                                                Icon::new(LucideIconName::List)
                                                                    .size(px(12.))
                                                                    .text_color(muted),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                    .text_color(fg)
                                                                    .child(format!("Pasos ({real_tool_count})")),
                                                            )
                                                            .when(is_turn_error, |r| {
                                                                r.child(
                                                                    div()
                                                                        .px_1p5()
                                                                        .py(px(1.))
                                                                        .rounded_full()
                                                                        .bg(rgba(0xef444420))
                                                                        .text_size(px(9.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(if is_dark { rgb(0xf87171) } else { rgb(0xb91c1c) })
                                                                        .child("Con error"),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .items_center()
                                                            .gap_1()
                                                            .when(real_tool_count > 6, |hdr| {
                                                                hdr.child(
                                                                    Button::new(("steps-top-btn", turn.id))
                                                                        .xsmall()
                                                                        .ghost()
                                                                        .label("↑")
                                                                        .tooltip("Ir al primer paso")
                                                                        .on_click(move |_, _, _| {
                                                                            step_scroll_top.scroll_to_item(0);
                                                                        }),
                                                                )
                                                                .child(
                                                                    Button::new(("steps-bot-btn", turn.id))
                                                                        .xsmall()
                                                                        .ghost()
                                                                        .label("↓")
                                                                        .tooltip("Ir al último paso")
                                                                        .on_click(move |_, _, _| {
                                                                            step_scroll_bot.scroll_to_bottom();
                                                                        }),
                                                                )
                                                            })
                                                            .child(
                                                                gpui_kit::component::clipboard::Clipboard::new(("copy-tools", turn.id))
                                                                    .xsmall()
                                                                    .tooltip("Copiar listado de pasos")
                                                                    .value(tools_text),
                                                            )
                                                            .child(
                                                                Button::new(("close-steps-card", turn.id))
                                                                    .xsmall()
                                                                    .ghost()
                                                                    .icon(LucideIconName::Close)
                                                                    .tooltip("Ocultar pasos")
                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                        if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id)
                                                                            && let Some(tu) = th.turns.get_mut(turn_ix)
                                                                        {
                                                                            tu.show_tools = false;
                                                                        }
                                                                        cx.notify();
                                                                    })),
                                                            ),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .relative()
                                                    .w_full()
                                                    .child(
                                                        v_flex()
                                                            .id(("unified-steps-scroll", turn.id))
                                                            .track_scroll(&step_scroll)
                                                            .w_full()
                                                            .max_h(px(240.))
                                                            .overflow_y_scroll()
                                                            .p_1p5()
                                                            .pr_3()
                                                            .gap(px(2.))
                                                            .children(indexed_entries.iter().map(|(idx, num_opt, tool, sum)| {
                                                                if *tool == STEER_TOOL_KEY {
                                                                    Self::render_steer_inline_row(
                                                                        turn.id, *idx, sum, is_dark, fg, muted,
                                                                    )
                                                                    .into_any_element()
                                                                } else {
                                                                    let is_failed_step = is_turn_error && Some(*idx) == last_real_idx;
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
                                                                        false,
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
                                                            .id(("steps-scrollbar", turn.id))
                                                            .mode(ScrollbarMode::Always),
                                                    ),
                                            ),
                                    )
    }
}
