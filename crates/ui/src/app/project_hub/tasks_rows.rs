//! Renderizado de grupos de subtareas por chat y tareas sueltas del proyecto en el Project Hub.

use super::*;

impl AgentCockpitApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_hub_task_chat_group(
        &self,
        cg_ix: usize,
        tid: ThreadId,
        chat_title: String,
        is_archived: bool,
        subtasks: Vec<orchestrator_runtime::workspace_state::TodoItem>,
        lang: UiLanguage,
        hp: HubPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let done_n = subtasks.iter().filter(|s| s.completed).count();
        let total_n = subtasks.len();
        let all_done = total_n > 0 && done_n == total_n;
        let remaining = total_n.saturating_sub(done_n);

        v_flex()
            .id(("hub-todo-chat-grp", cg_ix))
            .w_full()
            .gap_1()
            .p_2()
            .rounded(crate::theme::radius::control())
            .bg(hp.pill_idle_bg)
            .border_1()
            .border_color(if all_done && !is_archived {
                hp.ok_col.opacity(0.45)
            } else {
                gpui::rgb_to_hsla(hp.card_border)
            })
            // Chat group header
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .id(("hub-todo-open-chat", cg_ix))
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.8))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.switch_to_thread(tid, window, cx);
                            }))
                            .child(
                                Icon::new(LucideIconName::MessageSquare)
                                    .size(ui_px(11.5))
                                    .flex_shrink_0()
                                    .text_color(if is_archived { hp.muted } else { hp.primary }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if is_archived { hp.muted } else { hp.fg })
                                    .when(is_archived, |d| d.line_through())
                                    .child(chat_title),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_1p5()
                                    .py(ui_px(0.5))
                                    .rounded_full()
                                    .bg(if all_done {
                                        hp.ok_col.opacity(0.16)
                                    } else {
                                        gpui::rgb_to_hsla(hp.pill_bg)
                                    })
                                    .text_size(ui_px(10.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(if all_done { hp.ok_col } else { hp.muted })
                                    .child(format!("{done_n}/{total_n}")),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new(("hub-todo-add-sub", cg_ix))
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Plus)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Add subtask to this chat",
                                        "Añadir subtarea a este chat",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.project_hub_todo_target_chat = Some(tid);
                                        this.project_hub_todo_input
                                            .update(cx, |i, cx| i.focus(window, cx));
                                        cx.notify();
                                    })),
                            )
                            .child(if is_archived {
                                Button::new(("hub-todo-reopen-chat", cg_ix))
                                    .xsmall()
                                    .ghost()
                                    .label(crate::i18n::tr(lang, "Reopen", "Reabrir"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.reopen_chat_from_todos(tid, cx);
                                    }))
                                    .into_any_element()
                            } else if all_done {
                                div()
                                    .id(("hub-todo-complete-chat", cg_ix))
                                    .px_2()
                                    .py(ui_px(2.5))
                                    .rounded_full()
                                    .bg(hp.ok_col.opacity(0.20))
                                    .border_1()
                                    .border_color(hp.ok_col.opacity(0.5))
                                    .text_size(ui_px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(hp.ok_col)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hp.ok_col.opacity(0.30)))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.complete_chat_from_todos(tid, window, cx);
                                    }))
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Complete chat",
                                        "Completar chat",
                                    ))
                                    .into_any_element()
                            } else {
                                let rem_tip = if lang == crate::i18n::UiLanguage::En {
                                    format!(
                                        "Complete {remaining} remaining subtask(s) to finish this chat"
                                    )
                                } else {
                                    format!(
                                        "Completa las {remaining} subtarea(s) pendientes para cerrar este chat"
                                    )
                                };
                                div()
                                    .id(("hub-todo-pending-hint", cg_ix))
                                    .px_1p5()
                                    .py(ui_px(1.5))
                                    .rounded_full()
                                    .text_size(ui_px(10.))
                                    .text_color(hp.muted)
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(rem_tip.clone(), w, cx)
                                    })
                                    .child(if lang == crate::i18n::UiLanguage::En {
                                        format!("{remaining} left")
                                    } else {
                                        format!("Faltan {remaining}")
                                    })
                                    .into_any_element()
                            }),
                    ),
            )
            // Subtask checklist rows
            .children(subtasks.into_iter().enumerate().map(|(s_ix, sub)| {
                let id_toggle = sub.id.clone();
                let id_del = sub.id.clone();
                let completed = sub.completed;
                h_flex()
                    .id(("hub-sub-row", cg_ix * 1000 + s_ix))
                    .w_full()
                    .pl_4()
                    .pr_1()
                    .py(ui_px(3.))
                    .rounded(crate::theme::radius::control())
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .hover(move |s| s.bg(hp.row_hover))
                    .child(
                        h_flex()
                            .id(("hub-sub-toggle", cg_ix * 1000 + s_ix))
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_todo_completed(&id_toggle, cx);
                            }))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(ui_px(15.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(if completed { hp.ok_col } else { hp.muted })
                                    .bg(if completed {
                                        hp.ok_col.opacity(0.22)
                                    } else {
                                        gpui::hsla(0.0, 0.0, 0.0, 0.0)
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(completed, |b| {
                                        b.child(
                                            Icon::new(LucideIconName::Check)
                                                .size(ui_px(10.))
                                                .text_color(hp.ok_col),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(if completed {
                                        gpui::Hsla {
                                            alpha: 0.55,
                                            ..hp.fg
                                        }
                                    } else {
                                        hp.fg
                                    })
                                    .when(completed, |d| d.line_through())
                                    .child(sub.title),
                            ),
                    )
                    .child(
                        Button::new(("hub-sub-del", cg_ix * 1000 + s_ix))
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::Close)
                            .tooltip(crate::i18n::tr(
                                lang,
                                "Delete subtask",
                                "Eliminar subtarea",
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_todo_delete(&id_del, window, cx);
                            })),
                    )
            }))
    }

    pub(super) fn render_hub_unlinked_tasks_section(
        &self,
        unlinked_tasks: Vec<orchestrator_runtime::workspace_state::TodoItem>,
        has_both: bool,
        lang: UiLanguage,
        hp: HubPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_1()
            .when(has_both, |v| {
                v.child(
                    div()
                        .px_1()
                        .text_size(ui_px(10.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(hp.muted)
                        .child(crate::i18n::tr(
                            lang,
                            "Project tasks",
                            "Tareas del proyecto",
                        )),
                )
            })
            .children(unlinked_tasks.into_iter().enumerate().map(|(u_ix, item)| {
                let id_toggle = item.id.clone();
                let id_chat = item.id.clone();
                let id_del = item.id.clone();
                let completed = item.completed;
                h_flex()
                    .id(("hub-unlinked-todo", u_ix))
                    .w_full()
                    .px_1p5()
                    .py(ui_px(3.5))
                    .rounded(crate::theme::radius::control())
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .hover(move |s| s.bg(hp.row_hover))
                    .child(
                        h_flex()
                            .id(("hub-unlinked-toggle", u_ix))
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_todo_completed(&id_toggle, cx);
                            }))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(ui_px(15.5))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(if completed { hp.ok_col } else { hp.muted })
                                    .bg(if completed {
                                        hp.ok_col.opacity(0.22)
                                    } else {
                                        gpui::hsla(0.0, 0.0, 0.0, 0.0)
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(completed, |b| {
                                        b.child(
                                            Icon::new(LucideIconName::Check)
                                                .size(ui_px(10.))
                                                .text_color(hp.ok_col),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(if completed {
                                        gpui::Hsla {
                                            alpha: 0.55,
                                            ..hp.fg
                                        }
                                    } else {
                                        hp.fg
                                    })
                                    .when(completed, |d| d.line_through())
                                    .child(item.title),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new(("hub-todo-start-chat", u_ix))
                                    .xsmall()
                                    .ghost()
                                    .label("+ Chat")
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Create linked chat for this task",
                                        "Crear chat vinculado para esta tarea",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.create_chat_for_todo(&id_chat, window, cx);
                                    })),
                            )
                            .child(
                                Button::new(("hub-todo-del-unlinked", u_ix))
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Close)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Delete task",
                                        "Eliminar tarea",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.confirm_todo_delete(&id_del, window, cx);
                                    })),
                            ),
                    )
            }))
    }
}
