//! Feed principal de mensajes del chat, burbujas, herramientas y cola pendiente.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_messages_feed(&self, thread: &ChatThread, cx: &mut Context<Self>) -> impl IntoElement {
        let thread_id = thread.id;
        let view = cx.entity().clone();

        gpui::list(self.chat_list_state.clone(), move |turn_ix, _window, cx| {
            view.update(cx, |this, cx| {
                this.render_single_chat_turn(thread_id, turn_ix, cx)
            })
        })
        .w_full()
        .min_w_0()
        .flex_1()
        .min_h_0()
        .px_4()
        .pt(px(46.))
        .pb_5()
        .overflow_x_hidden()
    }

    pub(in crate::app) fn render_single_chat_turn(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(thread) = self.threads.iter().find(|t| t.id == thread_id) else {
            return div().into_any_element();
        };
        let Some(turn) = thread.turns.get(turn_ix) else {
            return div().into_any_element();
        };
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let thread_id_str = thread_id.to_string();
        let total_turns = thread.turns.len();
        let is_last_user_turn = turn.is_user
            && !thread.is_running()
            && thread.turns.iter().rposition(|t| t.is_user) == Some(turn_ix);

        h_flex()
            .w_full()
            .min_w_0()
            .justify_center()
            .when(turn_ix + 1 < total_turns, |row| row.pb_5())
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .max_w(px(780.))
                    .overflow_x_hidden()
                    .child(
                        if turn.is_user {
                            self.render_feed_user_turn(
                                thread_id,
                                thread.interrupting,
                                turn_ix,
                                is_last_user_turn,
                                turn,
                                is_dark,
                                muted,
                                cx,
                            )
                        } else {
                            let real_tool_count = turn.tools.iter().filter(|(k, _)| k != STEER_TOOL_KEY).count();
                            let has_steers = turn.tools.iter().any(|(k, _)| k == STEER_TOOL_KEY);
                            let has_activity_entries = !turn.tools.is_empty();
                            let analyzed_count = turn.analyzed_files.len();
                            let modified_count = turn.modified_files.len();
                            let has_thought = !turn.thinking_text.trim().is_empty();
                            let show_tools = turn.show_tools;
                            let delegated = self
                                .delegated
                                .iter()
                                .filter(|session| {
                                    session.thread_id == thread_id_str
                                        && session.parent_run.as_ref() == self.turn_run_ids.get(&turn.id)
                                })
                                .collect::<Vec<_>>();
                            let show_thinking = turn.show_thinking;
                            let show_analyzed = turn.show_analyzed;
                            let show_diffs = turn.show_diffs;
                            let show_raw = turn.show_raw;
                            let has_ansi = !turn.ansi_lines.is_empty();
                            let is_active = turn.status.is_active();
                            let dir_differs = turn.working_dir != thread.working_dir;
                            let dir_full = if dir_differs || analyzed_count > 0 {
                                turn.working_dir.display().to_string()
                            } else {
                                String::new()
                            };
                            let dir_short = if dir_differs {
                                turn.working_dir
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| dir_full.clone())
                            } else {
                                String::new()
                            };
                            let analyzed_tip = if analyzed_count > 0 {
                                format!(
                                    "Archivos analizados ({analyzed_count}) en {dir_full}:\n{}",
                                    turn.analyzed_files
                                        .iter()
                                        .take(20)
                                        .map(|p| format!("• {p}"))
                                        .collect::<Vec<_>>()
                                        .join("\n")
                                )
                            } else {
                                String::new()
                            };
                            let thought_live_tail = if is_active && has_thought {
                                turn.thinking_text
                                    .lines()
                                    .rev()
                                    .take(5)
                                    .collect::<Vec<_>>()
                                    .into_iter()
                                    .rev()
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            } else {
                                String::new()
                            };
                            let fg = cx.theme().foreground;
                            let header_hover = if is_dark { rgba(0xffffff0c) } else { rgba(0x00000008) };
                            let steps_btn_label = if real_tool_count > 0 && analyzed_count > 0 {
                                format!("{real_tool_count} pasos · {analyzed_count} arch")
                            } else if real_tool_count > 0 {
                                format!("{real_tool_count} pasos")
                            } else {
                                format!("{analyzed_count} analizados")
                            };

                            v_flex()
                                .w_full()
                                .min_w_0()
                                .overflow_x_hidden()
                                .gap_2()
                                .when_some(if self.simple_mode { None } else { turn.compacted_note.clone() }, |col, note| {
                                    let line_col = if is_dark { rgba(0xffffff0f) } else { rgba(0x00000010) };
                                    let pill_bg = if is_dark { rgba(0xffffff06) } else { rgba(0x00000005) };
                                    let pill_bd = if is_dark { rgba(0xffffff0f) } else { rgba(0x0000000e) };
                                    let soft_m = gpui::Hsla { alpha: 0.72, ..muted };
                                    col.child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .gap_2p5()
                                            .py_0p5()
                                            .child(div().flex_1().h(px(1.)).bg(line_col))
                                            .child(
                                                h_flex()
                                                    .flex_shrink_0()
                                                    .items_center()
                                                    .gap_1()
                                                    .px_2()
                                                    .py(px(1.5))
                                                    .rounded_full()
                                                    .bg(pill_bg)
                                                    .border_1()
                                                    .border_color(pill_bd)
                                                    .text_size(px(10.))
                                                    .text_color(soft_m)
                                                    .child(
                                                        Icon::new(LucideIconName::Minimize2)
                                                            .size(px(10.))
                                                            .text_color(soft_m),
                                                    )
                                                    .child(format!("Contexto compactado · {note}")),
                                            )
                                            .child(div().flex_1().h(px(1.)).bg(line_col)),
                                    )
                                })
                                .child(self.render_feed_turn_header(
                                    thread_id,
                                    turn_ix,
                                    turn,
                                    real_tool_count,
                                    has_activity_entries,
                                    analyzed_count,
                                    modified_count,
                                    has_thought,
                                    show_tools,
                                    show_thinking,
                                    show_analyzed,
                                    show_diffs,
                                    show_raw,
                                    has_ansi,
                                    is_active,
                                    dir_differs,
                                    dir_full,
                                    dir_short,
                                    analyzed_tip,
                                    steps_btn_label,
                                    is_dark,
                                    fg,
                                    muted,
                                    header_hover,
                                    cx,
                                ))
                                .when_some(
                                    turn.task_plan
                                        .as_ref()
                                        .filter(|p| {
                                            turn.show_tasks
                                                && !p.is_empty()
                                                && p.leaf_counts().1 <= 5
                                                && (thread.action_plan.is_none() || thread.action_plan_collapsed)
                                        }),
                                    |col, plan| {
                                        col.child(self.render_turn_task_plan(
                                            thread_id,
                                            turn_ix,
                                            turn.id,
                                            plan,
                                            is_active,
                                            is_dark,
                                            cx,
                                        ))
                                    },
                                )
                                .when(
                                    (is_active && has_activity_entries)
                                        || (!is_active && !show_tools && has_steers)
                                        || (!is_active && show_thinking && has_thought)
                                        || (show_analyzed && analyzed_count > 0),
                                    |col| {
                                        col.child(self.render_feed_turn_live_sections(
                                            thread_id,
                                            turn_ix,
                                            turn,
                                            real_tool_count,
                                            has_steers,
                                            has_activity_entries,
                                            analyzed_count,
                                            has_thought,
                                            show_tools,
                                            show_thinking,
                                            show_analyzed,
                                            is_active,
                                            is_dark,
                                            fg,
                                            muted,
                                            header_hover,
                                            cx,
                                        ))
                                    },
                                )
                                .when(!delegated.is_empty(), |col| {
                                    col.child(self.render_feed_turn_subagents(
                                        turn,
                                        delegated,
                                        is_dark,
                                        muted,
                                        cx,
                                    ))
                                })
                                .when(!is_active && show_tools && has_activity_entries, |col| {
                                    col.child(self.render_feed_turn_tools(
                                        thread_id,
                                        turn_ix,
                                        real_tool_count,
                                        turn,
                                        is_dark,
                                        fg,
                                        muted,
                                        cx,
                                    ))
                                })
                                .when(show_raw, |col| {
                                    col.child(render_ansi_lines(&turn.ansi_lines, cx))
                                })
                                .when(!show_raw && !turn.markdown_text.is_empty(), |col| {
                                    col.child(
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .overflow_x_hidden()
                                            .child(
                                                TextView::new(&turn.markdown_state)
                                                    .w_full()
                                                    .min_w_0()
                                                    .overflow_x_hidden()
                                                    .style(Self::markdown_view_style(is_dark))
                                                    .markdown_block_parser(crate::markdown_table::parse_cockpit_table)
                                                    .markdown_block_renderer("cockpit-table", |node, _, cx| {
                                                        crate::markdown_table::render_cockpit_table(node, cx)
                                                    })
                                                    .selectable(true)
                                                    .stream_fade(is_active && turn.markdown_text.len() < 12_000)
                                                    // One-click copy in the corner of every ``` block (prompts, commands, code).
                                                    .code_block_actions(|block, _, cx| {
                                                        let code = block.code();
                                                        div()
                                                            .rounded_md()
                                                            .bg(cx.theme().popover)
                                                            .border_1()
                                                            .border_color(cx.theme().border)
                                                            .child(
                                                                gpui_kit::component::clipboard::Clipboard::new(remote_view::element_key("md-code-copy", &code))
                                                                    .xsmall()
                                                                    .tooltip("Copiar bloque")
                                                                    .value(code),
                                                            )
                                                    }),
                                            ),
                                    )
                                })
                                .when(!show_raw && !is_active && !turn.markdown_text.trim().is_empty(), |col| {
                                    col.child(self.render_copy_bar(turn, cx))
                                })
                                .when(!show_raw && show_diffs && modified_count > 0, |col| {
                                    col.child(self.render_feed_turn_diffs(
                                        thread,
                                        turn,
                                        modified_count,
                                        is_dark,
                                        muted,
                                        cx,
                                    ))
                                })
                                .when(
                                    !show_raw
                                        && turn.markdown_text.is_empty()
                                        && turn.status.is_active()
                                        && !has_activity_entries,
                                    |col| {
                                        let live_thought_line = thought_live_tail
                                            .lines()
                                            .rev()
                                            .map(str::trim)
                                            .find(|l| !l.is_empty())
                                            .map(|l| clip_chars(l, 110))
                                            .unwrap_or_default();
                                        col.child(
                                            v_flex()
                                                .w_full()
                                                .gap_1()
                                                .py_1()
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_2()
                                                        // Bespoke concentric sonar ripple (never duplicates the AI brand logo)
                                                        .child(crate::usage_ring::thinking_ripple(turn.id, fg))
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(fg)
                                                                .child("Pensando…"),
                                                        ),
                                                )
                                                .when(!live_thought_line.is_empty(), |v| {
                                                    v.child(
                                                        div()
                                                            .w_full()
                                                            .pl(px(24.))
                                                            .truncate()
                                                            .text_size(px(11.))
                                                            .text_color(muted)
                                                            .child(live_thought_line),
                                                    )
                                                }),
                                        )
                                    },
                                )
                                .when_some(turn.error_text.as_deref(), |col, error| {
                                    col.child(self.render_failure_card(turn, error, cx))
                                })
                                .when(!turn.is_user && !turn.cached_image_paths.is_empty(), |col| {
                                    let turn_imgs = turn.cached_image_paths.clone();
                                    col.when(true, |col| {
                                        col.child(
                                            h_flex()
                                                .flex_wrap()
                                                .gap_2()
                                                .pt_1()
                                                .children(turn_imgs.into_iter().enumerate().map(|(ix, path)| {
                                                    let open_path = path.clone();
                                                    let panel_path = path.clone();
                                                    let name = path
                                                        .file_name()
                                                        .map(|n| n.to_string_lossy().to_string())
                                                        .unwrap_or_else(|| format!("Imagen {}", ix + 1));
                                                    v_flex()
                                                        .id(("assistant-img", turn.id * 100 + ix))
                                                        .w(px(210.))
                                                        .p_1p5()
                                                        .gap_1()
                                                        .rounded_lg()
                                                        .border_1()
                                                        .border_color(if is_dark { rgba(0xffffff18) } else { rgba(0x00000014) })
                                                        .bg(if is_dark { rgba(0xffffff06) } else { rgba(0x00000003) })
                                                        .child(
                                                            div()
                                                                .id(("assistant-img-open", turn.id * 100 + ix))
                                                                .w_full()
                                                                .cursor_pointer()
                                                                .rounded_md()
                                                                .overflow_hidden()
                                                                .tooltip(|window, cx| make_wrapped_tooltip("Clic para abrir en el visor del sistema (Windows / Linux)".into(), window, cx))
                                                                .on_click(move |_, _, _| {
                                                                    open_path_in_system(&open_path);
                                                                })
                                                                .child(
                                                                    gpui::img(path)
                                                                        .w_full()
                                                                        .h(px(116.))
                                                                        .rounded_md(),
                                                                ),
                                                        )
                                                        .child(
                                                            h_flex()
                                                                .w_full()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap_1()
                                                                .child(div().flex_1().min_w_0().truncate().text_size(px(10.)).text_color(muted).child(name))
                                                                .child(
                                                                    Button::new(("assistant-img-panel", turn.id * 100 + ix))
                                                                        .xsmall()
                                                                        .ghost()
                                                                        .icon(LucideIconName::Eye)
                                                                        .tooltip("Ver en el panel derecho")
                                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                                            this.open_image_in_right_panel(panel_path.clone(), cx);
                                                                        })),
                                                                ),
                                                        )
                                                })),
                                        )
                                    })
                                })
                                .into_any_element()
                        }
                    ),
            )
            .into_any_element()
    }

}
