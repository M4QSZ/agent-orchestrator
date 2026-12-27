//! Lista de chats recientes del proyecto dentro del Project Hub.

use super::*;

impl AgentCockpitApp {
    pub(super) fn render_hub_recents(
        &self,
        dir: &Path,
        hp: HubPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;

        // Threads belonging to this project (pinned first, then recent).
        let chat_filter = self
            .project_hub_chat_search
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let mut project_threads: Vec<&ChatThread> = self
            .threads
            .iter()
            .filter(|t| {
                !t.is_assistant_bot && !t.archived && !t.is_trashed() && t.working_dir == dir
            })
            .filter(|t| {
                if chat_filter.is_empty() {
                    true
                } else {
                    t.title.to_ascii_lowercase().contains(&chat_filter)
                        || thread_preview_snippet(t)
                            .to_ascii_lowercase()
                            .contains(&chat_filter)
                }
            })
            .collect();
        project_threads.sort_by_key(|t| std::cmp::Reverse(t.pinned));
        let total_project_chats = self
            .threads
            .iter()
            .filter(|t| {
                !t.is_assistant_bot && !t.archived && !t.is_trashed() && t.working_dir == dir
            })
            .count();

        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(ui_px(12.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(hp.muted)
                                    .child(crate::i18n::tr(lang, "Recents", "Chats recientes")),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py(ui_px(1.))
                                    .rounded_full()
                                    .bg(hp.pill_bg)
                                    .text_size(ui_px(10.5))
                                    .text_color(hp.muted)
                                    .child(total_project_chats.to_string()),
                            ),
                    )
                    .child(
                        div().w(ui_px(210.)).child(
                            Input::new(&self.project_hub_chat_search)
                                .small()
                                .bg(gpui::transparent_black()),
                        ),
                    ),
            )
            .child(if project_threads.is_empty() {
                div()
                    .p_5()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(hp.card_border)
                    .text_size(ui_px(12.5))
                    .text_color(hp.muted)
                    .child(if chat_filter.is_empty() {
                        crate::i18n::tr(
                            lang,
                            "No chats in this project yet. Type above to start one.",
                            "Todavía no hay chats en este proyecto. Escribe arriba para iniciar uno.",
                        )
                    } else {
                        crate::i18n::tr(
                            lang,
                            "No chats match your filter.",
                            "Ningún chat coincide con el filtro.",
                        )
                    })
                    .into_any_element()
            } else {
                v_flex()
                    .children(project_threads.into_iter().enumerate().map(|(ix, t)| {
                        let tid = t.id;
                        let title = strip_recovered_project_prefix(&t.title, &t.working_dir);
                        let snippet = thread_preview_snippet(t);
                        let turn_count = t.turns.len();
                        let model_lbl = t.last_model_label.clone();
                        let pinned = t.pinned;
                        let running = t.is_running();
                        let (t_done, t_total) = self.chat_todo_counts(tid);
                        let t_all_done = t_total > 0 && t_done == t_total;
                        let tid_s = tid.to_string();
                        let pending_subtasks: Vec<String> = self
                            .todos
                            .iter()
                            .filter(|item| {
                                !item.completed && item.thread_id.as_deref() == Some(tid_s.as_str())
                            })
                            .map(|item| item.title.clone())
                            .collect();
                        div()
                            .id(("hub-chat-row", ix))
                            .px_2p5()
                            .py_2p5()
                            .rounded(crate::theme::radius::control())
                            .cursor_pointer()
                            .hover(move |s| s.bg(hp.row_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.switch_to_thread(tid, window, cx);
                            }))
                            .child(
                                h_flex()
                                    .items_start()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(ui_px(2.))
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .when(pinned, |r| {
                                                        r.child(
                                                            Icon::new(LucideIconName::Pin)
                                                                .size(ui_px(11.))
                                                                .text_color(hp.primary),
                                                        )
                                                    })
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(13.))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(hp.fg)
                                                            .truncate()
                                                            .child(title),
                                                    )
                                                    .when(t_total > 0, |r| {
                                                        r.child(
                                                            h_flex()
                                                                .flex_shrink_0()
                                                                .items_center()
                                                                .gap_1()
                                                                .px_1p5()
                                                                .py(ui_px(0.5))
                                                                .rounded_full()
                                                                .bg(if t_all_done {
                                                                    hp.ok_col.opacity(0.16)
                                                                } else {
                                                                    gpui::rgb_to_hsla(hp.pill_bg)
                                                                })
                                                                .text_size(ui_px(9.5))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(if t_all_done {
                                                                    hp.ok_col
                                                                } else {
                                                                    hp.muted
                                                                })
                                                                .child(
                                                                    Icon::empty()
                                                                        .data(todo_trash_modals::TODO_CHECK_ICON_SVG)
                                                                        .size(ui_px(9.5))
                                                                        .text_color(if t_all_done {
                                                                            hp.ok_col
                                                                        } else {
                                                                            hp.muted
                                                                        }),
                                                                )
                                                                .child(format!("{t_done}/{t_total}")),
                                                        )
                                                    })
                                                    .when(t_all_done, |r| {
                                                        r.child(
                                                            div()
                                                                .id(("hub-chat-complete-btn", ix))
                                                                .flex_shrink_0()
                                                                .px_2()
                                                                .py(ui_px(1.))
                                                                .rounded_full()
                                                                .bg(hp.ok_col.opacity(0.20))
                                                                .border_1()
                                                                .border_color(hp.ok_col.opacity(0.45))
                                                                .text_size(ui_px(9.5))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(hp.ok_col)
                                                                .cursor_pointer()
                                                                .hover(move |s| s.bg(hp.ok_col.opacity(0.30)))
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    cx.stop_propagation();
                                                                    this.complete_chat_from_todos(tid, window, cx);
                                                                }))
                                                                .child(crate::i18n::tr(
                                                                    lang,
                                                                    "Complete chat",
                                                                    "Completar chat",
                                                                )),
                                                        )
                                                    })
                                                    .when(running, |r| {
                                                        r.child(
                                                            div()
                                                                .px_1p5()
                                                                .py(ui_px(0.5))
                                                                .rounded_full()
                                                                .bg(hp.primary.opacity(0.16))
                                                                .text_size(ui_px(9.5))
                                                                .text_color(hp.primary)
                                                                .child(crate::i18n::tr(
                                                                    lang,
                                                                    "Running",
                                                                    "En curso",
                                                                )),
                                                        )
                                                    }),
                                            )
                                            .when(!pending_subtasks.is_empty(), |col| {
                                                let shown: Vec<String> =
                                                    pending_subtasks.iter().take(3).cloned().collect();
                                                let extra = pending_subtasks.len().saturating_sub(3);
                                                col.child(
                                                    h_flex()
                                                        .flex_wrap()
                                                        .items_center()
                                                        .gap_1()
                                                        .pt(ui_px(2.))
                                                        .children(shown.into_iter().map(|st| {
                                                            div()
                                                                .max_w(ui_px(180.))
                                                                .truncate()
                                                                .px_1p5()
                                                                .py(ui_px(1.))
                                                                .rounded(crate::theme::radius::compact())
                                                                .bg(hp.pill_bg)
                                                                .text_size(ui_px(10.))
                                                                .text_color(hp.muted)
                                                                .child(format!("○ {st}"))
                                                        }))
                                                        .when(extra > 0, |r| {
                                                            r.child(
                                                                div()
                                                                    .text_size(ui_px(10.))
                                                                    .text_color(hp.muted)
                                                                    .child(format!("+{extra}")),
                                                            )
                                                        }),
                                                )
                                            })
                                            .when(pending_subtasks.is_empty() && !snippet.is_empty(), |col| {
                                                col.child(
                                                    div()
                                                        .text_size(ui_px(11.5))
                                                        .text_color(gpui::Hsla {
                                                            alpha: 0.72,
                                                            ..hp.muted
                                                        })
                                                        .truncate()
                                                        .child(snippet),
                                                )
                                            }),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_shrink_0()
                                            .items_end()
                                            .gap(ui_px(2.))
                                            .child(
                                                div()
                                                    .text_size(ui_px(11.))
                                                    .text_color(hp.muted)
                                                    .child(format!("{turn_count} msgs")),
                                            )
                                            .when(!model_lbl.is_empty(), |col| {
                                                col.child(
                                                    div()
                                                        .text_size(ui_px(10.))
                                                        .text_color(gpui::Hsla {
                                                            alpha: 0.62,
                                                            ..hp.muted
                                                        })
                                                        .child(model_lbl),
                                                )
                                            }),
                                    ),
                            )
                    }))
                    .into_any_element()
            })
    }
}
