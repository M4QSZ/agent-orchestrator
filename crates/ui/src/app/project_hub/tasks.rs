//! Tarjeta de tareas del proyecto dentro del Project Hub.

use super::*;

impl AgentCockpitApp {
    /// Tarjeta de tareas del proyecto dentro del Project Hub: agrupa subtareas por chat
    /// (con progreso y botón «Completar chat» al terminar todas) + tareas sueltas del proyecto.
    pub(super) fn render_project_hub_tasks_card(
        &self,
        dir: &Path,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let hp = HubPalette::from_cx(cx);

        let proj_todos: Vec<orchestrator_runtime::workspace_state::TodoItem> = self
            .todos
            .iter()
            .filter(|item| thread_manage::todo_belongs_to_project(item, &self.threads, dir))
            .cloned()
            .collect();

        let total_tasks = proj_todos.len();
        let done_tasks = proj_todos.iter().filter(|i| i.completed).count();

        // Agrupar tareas vinculadas por chat (preservando orden y poniendo activos primero).
        let mut chat_groups: Vec<(
            ThreadId,
            String,
            bool,
            Vec<orchestrator_runtime::workspace_state::TodoItem>,
        )> = Vec::new();
        let mut unlinked_tasks: Vec<orchestrator_runtime::workspace_state::TodoItem> = Vec::new();
        for item in proj_todos {
            let linked = item.thread_id.as_deref().and_then(|tid_s| {
                self.threads
                    .iter()
                    .find(|t| !t.is_trashed() && !t.is_assistant_bot && t.id.to_string() == tid_s)
            });
            if let Some(th) = linked {
                if let Some((_, _, _, list)) =
                    chat_groups.iter_mut().find(|(id, _, _, _)| *id == th.id)
                {
                    list.push(item);
                } else {
                    let title = strip_recovered_project_prefix(&th.title, &th.working_dir);
                    chat_groups.push((th.id, title, th.archived, vec![item]));
                }
            } else {
                unlinked_tasks.push(item);
            }
        }
        chat_groups.sort_by_key(|(_, _, archived, _)| *archived);

        let target_chat_label: Option<(ThreadId, String)> =
            self.project_hub_todo_target_chat.and_then(|tid| {
                self.threads
                    .iter()
                    .find(|t| t.id == tid && !t.is_trashed() && !t.is_assistant_bot)
                    .map(|t| (tid, strip_recovered_project_prefix(&t.title, &t.working_dir)))
            });

        v_flex()
            .w_full()
            .p_3p5()
            .gap_2p5()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(hp.card_bg)
            .border_1()
            .border_color(hp.card_border)
            // Header
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Icon::empty()
                                    .data(todo_trash_modals::TODO_CHECK_ICON_SVG)
                                    .size(ui_px(13.5))
                                    .text_color(if total_tasks > 0 && done_tasks == total_tasks {
                                        hp.ok_col
                                    } else {
                                        hp.muted
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(13.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(hp.fg)
                                    .child(crate::i18n::tr(lang, "Tasks", "Tareas")),
                            )
                            .when(total_tasks > 0, |row| {
                                let all_done = done_tasks == total_tasks;
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py(ui_px(1.))
                                        .rounded_full()
                                        .bg(if all_done {
                                            hp.ok_col.opacity(0.16)
                                        } else {
                                            gpui::rgb_to_hsla(hp.pill_bg)
                                        })
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(if all_done { hp.ok_col } else { hp.muted })
                                        .child(format!("{done_tasks}/{total_tasks}")),
                                )
                            }),
                    )
                    .child(
                        Button::new("hub-open-all-todos-btn")
                            .xsmall()
                            .ghost()
                            .rounded_full()
                            .label(crate::i18n::tr(lang, "All tasks", "Todas"))
                            .on_click(cx.listener({
                                let proj_dir = dir.to_path_buf();
                                move |this, _, window, cx| {
                                    this.todo_selected_project = Some(proj_dir.clone());
                                    this.todo_selected_chat = None;
                                    this.todo_link_picker_for = None;
                                    this.modal_standalone = true;
                                    this.active_modal = Some(ActiveModal::TodoList);
                                    this.todo_title_input.update(cx, |s, cx| s.focus(window, cx));
                                    cx.notify();
                                }
                            })),
                    ),
            )
            // Optional active target chat pill when adding subtasks to a specific chat
            .when_some(target_chat_label, |col, (_, chat_title)| {
                col.child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .text_size(ui_px(10.5))
                                .text_color(hp.muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "Adding subtask to:",
                                    "Añadiendo subtarea a:",
                                )),
                        )
                        .child(
                            h_flex()
                                .id("hub-todo-clear-target-chat")
                                .px_2()
                                .py(ui_px(1.5))
                                .rounded_full()
                                .bg(hp.primary.opacity(0.14))
                                .border_1()
                                .border_color(hp.primary.opacity(0.35))
                                .items_center()
                                .gap_1()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.project_hub_todo_target_chat = None;
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .max_w(ui_px(220.))
                                        .truncate()
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(hp.fg)
                                        .child(chat_title),
                                )
                                .child(
                                    Icon::new(LucideIconName::Close)
                                        .size(ui_px(10.))
                                        .text_color(hp.muted),
                                ),
                        ),
                )
            })
            // Inline quick-add bar (sleek pill container — #29)
            .child(
                h_flex()
                    .w_full()
                    .px_2p5()
                    .py_1p5()
                    .rounded_full()
                    .bg(hp.pill_bg)
                    .border_1()
                    .border_color(hp.card_border)
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Input::new(&self.project_hub_todo_input)
                                    .small()
                                    .appearance(false)
                                    .bg(gpui::transparent_black()),
                            ),
                    )
                    .child(
                        Button::new("hub-todo-add-btn")
                            .xsmall()
                            .rounded_full()
                            .outline()
                            .label(if self.project_hub_todo_target_chat.is_some() {
                                crate::i18n::tr(lang, "+ Subtask", "+ Subtarea")
                            } else {
                                crate::i18n::tr(lang, "Add", "Añadir")
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_todo_from_project_hub(false, window, cx);
                            })),
                    )
                    .when(self.project_hub_todo_target_chat.is_none(), |row| {
                        row.child(
                            Button::new("hub-todo-add-chat-btn")
                                .xsmall()
                                .rounded_full()
                                .primary()
                                .label("+ Chat")
                                .tooltip(crate::i18n::tr(
                                    lang,
                                    "Add task and create a linked chat in this project",
                                    "Añadir tarea y crear un chat vinculado en este proyecto",
                                ))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_todo_from_project_hub(true, window, cx);
                                })),
                        )
                    }),
            )
            // Body: empty state OR chat-grouped subtasks + unlinked tasks
            .child(if chat_groups.is_empty() && unlinked_tasks.is_empty() {
                div()
                    .py_1()
                    .text_size(ui_px(11.5))
                    .text_color(hp.muted)
                    .child(crate::i18n::tr(
                        lang,
                        "No tasks in this project yet. Add one above or create subtasks inside any chat.",
                        "Aún no hay tareas en este proyecto. Añade una arriba o crea subtareas dentro de cualquier chat.",
                    ))
                    .into_any_element()
            } else {
                let has_both = !chat_groups.is_empty() && !unlinked_tasks.is_empty();
                v_flex()
                    .w_full()
                    .gap_2p5()
                    .children(chat_groups.into_iter().enumerate().map(
                        |(cg_ix, (tid, chat_title, is_archived, subtasks))| {
                            self.render_hub_task_chat_group(
                                cg_ix,
                                tid,
                                chat_title,
                                is_archived,
                                subtasks,
                                lang,
                                hp,
                                cx,
                            )
                        },
                    ))
                    .when(!unlinked_tasks.is_empty(), |col| {
                        col.child(self.render_hub_unlinked_tasks_section(
                            unlinked_tasks,
                            has_both,
                            lang,
                            hp,
                            cx,
                        ))
                    })
                    .into_any_element()
            })
    }
}
