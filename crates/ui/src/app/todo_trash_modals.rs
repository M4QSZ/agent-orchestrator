//! Modales de lista To-Do (vinculada a proyectos y chats) y Papelera (retención 15 días).

use super::*;
use orchestrator_runtime::workspace_state::{
    ARCHIVE_RETENTION_DAYS, TRASH_RETENTION_DAYS, retention_days_remaining,
};

pub(in crate::app) const TODO_CHECK_ICON_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><rect x="2" y="2" width="12" height="12" rx="3" stroke="currentColor" stroke-width="1.35"/><path d="M5.25 8.15L7.1 10l3.7-4" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
pub(in crate::app) const TRASH_ICON_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path d="M2.5 4.25h11" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/><path d="M6 4.25V3c0-.55.45-1 1-1h2c.55 0 1 .45 1 1v1.25" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/><path d="M4 4.25l.65 8.35c.05.65.58 1.15 1.23 1.15h4.24c.65 0 1.18-.5 1.23-1.15L12 4.25" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

fn now_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_todo_list_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let pal = crate::theme::current_palette();
        let card_bg = pal.pill_bg;
        let hover_bg = pal.row_hover;
        let ok_col = gpui::rgb_to_hsla(pal.ok);
        let now = now_unix_secs();

        // Collect selectable projects for new todos.
        let mut projects: Vec<PathBuf> = Vec::new();
        for p in &self.open_projects {
            if !is_general_chat_dir(p) && !projects.contains(p) {
                projects.push(p.clone());
            }
        }
        if !is_general_chat_dir(&self.working_dir) && !projects.contains(&self.working_dir) {
            projects.push(self.working_dir.clone());
        }
        let selected_proj = self.todo_selected_project.clone().or_else(|| {
            if !is_general_chat_dir(&self.working_dir) {
                Some(self.working_dir.clone())
            } else {
                None
            }
        });

        // Group todos by project_dir (None -> General).
        let mut group_keys: Vec<Option<String>> = Vec::new();
        for item in &self.todos {
            if !group_keys.contains(&item.project_dir) {
                group_keys.push(item.project_dir.clone());
            }
        }
        group_keys.sort_by(|a, b| match (a, b) {
            (Some(x), Some(y)) => x.cmp(y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });

        // Candidate chats for linking.
        let linkable_chats: Vec<(ThreadId, String, String)> = self
            .threads
            .iter()
            .filter(|t| !t.is_trashed() && !t.is_assistant_bot)
            .map(|t| {
                let title = sidebar_rows::clean_sidebar_thread_title(&t.title, &t.working_dir);
                let proj = if is_general_chat_dir(&t.working_dir) {
                    crate::i18n::tr(lang, "General", "General").to_string()
                } else {
                    t.working_dir
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| t.working_dir.display().to_string())
                };
                (t.id, title, proj)
            })
            .collect();

        v_flex()
            .w_full()
            .gap_3()
            // Top composer bar: add task + choose project + optional create linked chat.
            .child(
                v_flex()
                    .w_full()
                    .gap_2()
                    .p_3()
                    .rounded(crate::theme::radius::surface())
                    .rounded_smoothing_ios()
                    .bg(card_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.todo_title_input).small()),
                            )
                            .child(
                                Button::new("todo-add-only-btn")
                                    .small()
                                    .outline()
                                    .label(crate::i18n::tr(lang, "Add", "Agregar"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.add_todo_item(false, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("todo-add-with-chat-btn")
                                    .small()
                                    .primary()
                                    .label(crate::i18n::tr(lang, "+ Chat", "+ Chat"))
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Add task and create a linked chat for it",
                                        "Agregar tarea y crear un chat vinculado",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.add_todo_item(true, window, cx);
                                    })),
                            ),
                    )
                    // Project selector chips
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(muted)
                                    .child(crate::i18n::tr(lang, "Project:", "Proyecto:")),
                            )
                            .child({
                                let is_gen = selected_proj.is_none();
                                div()
                                    .id("todo-proj-chip-general")
                                    .px_2()
                                    .py(px(2.))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .bg(if is_gen { pal.pill_active_bg } else { rgba(0x00000000) })
                                    .border_1()
                                    .border_color(if is_gen { primary } else { gpui::rgb_to_hsla(pal.hairline) })
                                    .text_color(if is_gen { fg } else { muted })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.todo_selected_project = None;
                                        cx.notify();
                                    }))
                                    .child(crate::i18n::tr(lang, "General", "General"))
                            })
                            .children(projects.iter().enumerate().map(|(ix, p)| {
                                let p_clone = p.clone();
                                let is_sel = selected_proj.as_ref() == Some(p);
                                let name = p
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| p.display().to_string());
                                div()
                                    .id(("todo-proj-chip", ix))
                                    .px_2()
                                    .py(px(2.))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .bg(if is_sel { pal.pill_active_bg } else { rgba(0x00000000) })
                                    .border_1()
                                    .border_color(if is_sel { primary } else { gpui::rgb_to_hsla(pal.hairline) })
                                    .text_color(if is_sel { fg } else { muted })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.todo_selected_project = Some(p_clone.clone());
                                        cx.notify();
                                    }))
                                    .child(name)
                            })),
                    ),
            )
            // Info hint
            .child(
                div()
                    .px_1()
                    .text_size(px(11.))
                    .text_color(muted)
                    .child(crate::i18n::tr(
                        lang,
                        "Check off a task to archive its linked chat automatically. Archived chats expire after 60 days.",
                        "Marca una tarea como completada para archivar su chat vinculado. Los chats archivados se borran tras 60 días.",
                    )),
            )
            // Grouped todo list or empty state
            .child(if self.todos.is_empty() {
                v_flex()
                    .w_full()
                    .py_8()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        div()
                            .size(px(38.))
                            .rounded_full()
                            .bg(card_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::empty()
                                    .data(TODO_CHECK_ICON_SVG)
                                    .size(px(17.))
                                    .text_color(muted),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(crate::i18n::tr(
                                lang,
                                "No tasks yet",
                                "Aún no tienes tareas",
                            )),
                    )
                    .child(
                        div()
                            .max_w(px(400.))
                            .text_center()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Break a project into tasks (e.g. Build a house → Buy materials, Assembly) and link each task to its chat.",
                                "Divide un proyecto en tareas (ej. Construir casa → Comprar materiales, Armado) y vincula cada una a su chat.",
                            )),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .w_full()
                    .gap_3()
                    .children(group_keys.into_iter().enumerate().map(|(g_ix, g_key)| {
                        let group_label = match &g_key {
                            Some(p) => Path::new(p)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| p.clone()),
                            None => crate::i18n::tr(lang, "General", "General").to_string(),
                        };
                        let items: Vec<_> = self
                            .todos
                            .iter()
                            .filter(|i| i.project_dir == g_key)
                            .cloned()
                            .collect();
                        let done_count = items.iter().filter(|i| i.completed).count();
                        let total_count = items.len();

                        v_flex()
                            .id(("todo-group", g_ix))
                            .w_full()
                            .gap_1p5()
                            .p_2p5()
                            .rounded(crate::theme::radius::surface())
                            .rounded_smoothing_ios()
                            .bg(card_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                h_flex()
                                    .w_full()
                                    .px_1p5()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(group_label),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(if done_count == total_count {
                                                ok_col
                                            } else {
                                                muted
                                            })
                                            .child(format!("{done_count}/{total_count}")),
                                    ),
                            )
                            .children(items.into_iter().enumerate().map(|(t_ix, item)| {
                                let id_toggle = item.id.clone();
                                let id_del = item.id.clone();
                                let id_pick = item.id.clone();
                                let id_new_chat = item.id.clone();
                                let id_unlink = item.id.clone();
                                let picker_open =
                                    self.todo_link_picker_for.as_deref() == Some(item.id.as_str());
                                let linked_thread = item.thread_id.as_deref().and_then(|tid_s| {
                                    self.threads
                                        .iter()
                                        .find(|t| !t.is_trashed() && t.id.to_string() == tid_s)
                                });

                                v_flex()
                                    .id(("todo-row-wrap", g_ix * 1000 + t_ix))
                                    .w_full()
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .px_2()
                                            .py_1p5()
                                            .rounded(crate::theme::radius::control())
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .hover(move |s| s.bg(hover_bg))
                                            .child(
                                                h_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap_2()
                                                    // Checkbox
                                                    .child(
                                                        div()
                                                            .id(("todo-check", g_ix * 1000 + t_ix))
                                                            .flex_shrink_0()
                                                            .size(px(17.))
                                                            .rounded(px(5.))
                                                            .border_1()
                                                            .border_color(if item.completed {
                                                                ok_col
                                                            } else {
                                                                muted
                                                            })
                                                            .bg(if item.completed {
                                                                ok_col.opacity(0.22)
                                                            } else {
                                                                gpui::hsla(0.0, 0.0, 0.0, 0.0)
                                                            })
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                this.toggle_todo_completed(&id_toggle, cx);
                                                            }))
                                                            .when(item.completed, |b| {
                                                                b.child(
                                                                    Icon::new(LucideIconName::Check)
                                                                        .size(px(11.))
                                                                        .text_color(ok_col),
                                                                )
                                                            }),
                                                    )
                                                    // Title
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_xs()
                                                            .text_color(if item.completed {
                                                                gpui::Hsla { alpha: 0.55, ..fg }
                                                            } else {
                                                                fg
                                                            })
                                                            .when(item.completed, |d| d.line_through())
                                                            .child(item.title.clone()),
                                                    ),
                                            )
                                            // Right controls: linked chat badge OR link/create buttons + delete
                                            .child(
                                                h_flex()
                                                    .flex_shrink_0()
                                                    .items_center()
                                                    .gap_1()
                                                    .when_some(linked_thread, |row, th| {
                                                        let tid = th.id;
                                                        let th_title = sidebar_rows::clean_sidebar_thread_title(
                                                            &th.title,
                                                            &th.working_dir,
                                                        );
                                                        let arch_badge = if th.archived {
                                                            let days = retention_days_remaining(
                                                                th.archived_at.unwrap_or(now),
                                                                ARCHIVE_RETENTION_DAYS,
                                                                now,
                                                            );
                                                            format!(
                                                                " · {} ({}d)",
                                                                crate::i18n::tr(lang, "Archived", "Archivado"),
                                                                days
                                                            )
                                                        } else {
                                                            String::new()
                                                        };
                                                        let id_unlink_inner = id_unlink.clone();
                                                        row.child(
                                                            h_flex()
                                                                .id(("todo-open-chat", g_ix * 1000 + t_ix))
                                                                .max_w(px(190.))
                                                                .px_2()
                                                                .py(px(2.))
                                                                .rounded_full()
                                                                .bg(pal.pill_active_bg)
                                                                .border_1()
                                                                .border_color(pal.hairline)
                                                                .items_center()
                                                                .gap_1()
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.active_modal = None;
                                                                    this.switch_to_thread(tid, window, cx);
                                                                }))
                                                                .child(
                                                                    Icon::new(LucideIconName::MessageSquare)
                                                                        .size(px(10.5))
                                                                        .flex_shrink_0()
                                                                        .text_color(primary),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .truncate()
                                                                        .text_size(px(10.5))
                                                                        .text_color(fg)
                                                                        .child(format!("{th_title}{arch_badge}")),
                                                                ),
                                                        )
                                                        .child(
                                                            Button::new(("todo-unlink", g_ix * 1000 + t_ix))
                                                                .xsmall()
                                                                .ghost()
                                                                .icon(LucideIconName::Close)
                                                                .tooltip(crate::i18n::tr(
                                                                    lang,
                                                                    "Unlink chat",
                                                                    "Desvincular chat",
                                                                ))
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    this.link_chat_to_todo(&id_unlink_inner, None, cx);
                                                                })),
                                                        )
                                                    })
                                                    .when(linked_thread.is_none(), |row| {
                                                        row.child(
                                                            Button::new(("todo-link-btn", g_ix * 1000 + t_ix))
                                                                .xsmall()
                                                                .ghost()
                                                                .label(crate::i18n::tr(lang, "Link chat", "Vincular"))
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    if this.todo_link_picker_for.as_deref() == Some(id_pick.as_str()) {
                                                                        this.todo_link_picker_for = None;
                                                                    } else {
                                                                        this.todo_link_picker_for = Some(id_pick.clone());
                                                                    }
                                                                    cx.notify();
                                                                })),
                                                        )
                                                        .child(
                                                            Button::new(("todo-new-chat-btn", g_ix * 1000 + t_ix))
                                                                .xsmall()
                                                                .ghost()
                                                                .icon(LucideIconName::Plus)
                                                                .tooltip(crate::i18n::tr(
                                                                    lang,
                                                                    "Create new linked chat",
                                                                    "Crear chat vinculado",
                                                                ))
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.create_chat_for_todo(&id_new_chat, window, cx);
                                                                })),
                                                        )
                                                    })
                                                    .child(
                                                        Button::new(("todo-del-btn", g_ix * 1000 + t_ix))
                                                            .xsmall()
                                                            .ghost()
                                                            .icon(LucideIconName::Close)
                                                            .tooltip(crate::i18n::tr(lang, "Delete task", "Eliminar tarea"))
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                this.delete_todo_item(&id_del, cx);
                                                            })),
                                                    ),
                                            ),
                                    )
                                    .when(picker_open, |wrap| {
                                        let todo_id_for_pick = item.id.clone();
                                        wrap.child(
                                            v_flex()
                                                .ml(px(24.))
                                                .p_2()
                                                .gap_1()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.card)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .child(
                                                    div()
                                                        .text_size(px(10.))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(muted)
                                                        .child(crate::i18n::tr(
                                                            lang,
                                                            "Pick a chat to link:",
                                                            "Elige un chat para vincular:",
                                                        )),
                                                )
                                                .children(linkable_chats.iter().take(12).enumerate().map(
                                                    |(c_ix, (cid, ctitle, cproj))| {
                                                        let cid = *cid;
                                                        let tid_bind = todo_id_for_pick.clone();
                                                        h_flex()
                                                            .id(("todo-pick-chat", g_ix * 10000 + t_ix * 100 + c_ix))
                                                            .px_2()
                                                            .py_1()
                                                            .rounded_full()
                                                            .cursor_pointer()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_2()
                                                            .hover(move |s| s.bg(hover_bg))
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                this.link_chat_to_todo(&tid_bind, Some(cid), cx);
                                                            }))
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .truncate()
                                                                    .text_xs()
                                                                    .text_color(fg)
                                                                    .child(ctitle.clone()),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .text_size(px(10.))
                                                                    .text_color(muted)
                                                                    .child(cproj.clone()),
                                                            )
                                                    },
                                                )),
                                        )
                                    })
                            }))
                    }))
                    .into_any_element()
            })
    }

    pub(in crate::app) fn render_trash_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = crate::theme::current_palette();
        let card_bg = pal.pill_bg;
        let hover_bg = pal.row_hover;
        let err_col = gpui::rgb_to_hsla(pal.err);
        let now = now_unix_secs();

        let trashed_threads: Vec<&ChatThread> = self
            .threads
            .iter()
            .filter(|t| t.is_trashed())
            .collect();
        let total_items = trashed_threads.len() + self.trashed_projects.len();

        v_flex()
            .w_full()
            .gap_3()
            // Retention notice + Empty Trash button
            .child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(crate::theme::radius::surface())
                    .rounded_smoothing_ios()
                    .bg(card_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Trashed chats and projects are automatically deleted after 15 days.",
                                "Los chats y proyectos en la papelera se eliminan automáticamente tras 15 días.",
                            )),
                    )
                    .when(total_items > 0, |row| {
                        row.child(
                            Button::new("trash-empty-all-btn")
                                .small()
                                .outline()
                                .label(crate::i18n::tr(lang, "Empty Trash", "Vaciar papelera"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.empty_trash(cx);
                                })),
                        )
                    }),
            )
            .child(if total_items == 0 {
                v_flex()
                    .w_full()
                    .py_10()
                    .items_center()
                    .justify_center()
                    .gap_2p5()
                    .child(
                        div()
                            .size(px(40.))
                            .rounded_full()
                            .bg(card_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::empty()
                                    .data(TRASH_ICON_SVG)
                                    .size(px(18.))
                                    .text_color(muted),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(crate::i18n::tr(lang, "Trash is empty", "La papelera está vacía")),
                    )
                    .child(
                        div()
                            .max_w(px(360.))
                            .text_center()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Deleted chats and projects will appear here for 15 days so you can recover them.",
                                "Los chats y proyectos eliminados aparecerán aquí durante 15 días para que puedas recuperarlos.",
                            )),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .w_full()
                    .gap_3()
                    .when(!self.trashed_projects.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_1p5()
                                .child(
                                    div()
                                        .px_1()
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(muted)
                                        .child(format!(
                                            "{} ({})",
                                            crate::i18n::tr(lang, "Projects", "Proyectos"),
                                            self.trashed_projects.len()
                                        )),
                                )
                                .children(self.trashed_projects.iter().enumerate().map(|(ix, proj)| {
                                    let p_restore = proj.path.clone();
                                    let p_del = proj.path.clone();
                                    let days = retention_days_remaining(
                                        proj.trashed_at,
                                        TRASH_RETENTION_DAYS,
                                        now,
                                    );
                                    h_flex()
                                        .id(("trash-proj-row", ix))
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .rounded(crate::theme::radius::surface())
                                        .rounded_smoothing_ios()
                                        .bg(card_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .hover(move |s| s.bg(hover_bg))
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Icon::new(LucideIconName::Folder)
                                                        .size(px(14.))
                                                        .flex_shrink_0()
                                                        .text_color(muted),
                                                )
                                                .child(
                                                    v_flex()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(fg)
                                                                .child(proj.name.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_size(px(10.))
                                                                .text_color(muted)
                                                                .child(format!(
                                                                    "{} · {}d {}",
                                                                    proj.path,
                                                                    days,
                                                                    crate::i18n::tr(lang, "left", "restantes")
                                                                )),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new(("trash-proj-restore", ix))
                                                        .xsmall()
                                                        .outline()
                                                        .label(crate::i18n::tr(lang, "Recover", "Recuperar"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.restore_trashed_project(&p_restore, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("trash-proj-purge", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Close)
                                                        .tooltip(crate::i18n::tr(
                                                            lang,
                                                            "Delete permanently",
                                                            "Eliminar definitivamente",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.permanently_delete_trashed_project(&p_del, cx);
                                                        })),
                                                ),
                                        )
                                })),
                        )
                    })
                    .when(!trashed_threads.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_1p5()
                                .child(
                                    div()
                                        .px_1()
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(muted)
                                        .child(format!(
                                            "{} ({})",
                                            crate::i18n::tr(lang, "Chats", "Chats"),
                                            trashed_threads.len()
                                        )),
                                )
                                .children(trashed_threads.into_iter().enumerate().map(|(ix, th)| {
                                    let tid = th.id;
                                    let title = sidebar_rows::clean_sidebar_thread_title(
                                        &th.title,
                                        &th.working_dir,
                                    );
                                    let days = retention_days_remaining(
                                        th.trashed_at.unwrap_or(now),
                                        TRASH_RETENTION_DAYS,
                                        now,
                                    );
                                    let proj_label = if is_general_chat_dir(&th.working_dir) {
                                        crate::i18n::tr(lang, "General", "General").to_string()
                                    } else {
                                        th.working_dir
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_else(|| th.working_dir.display().to_string())
                                    };
                                    h_flex()
                                        .id(("trash-chat-row", ix))
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .rounded(crate::theme::radius::surface())
                                        .rounded_smoothing_ios()
                                        .bg(card_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .hover(move |s| s.bg(hover_bg))
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Icon::new(LucideIconName::MessageSquare)
                                                        .size(px(13.5))
                                                        .flex_shrink_0()
                                                        .text_color(muted),
                                                )
                                                .child(
                                                    v_flex()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(fg)
                                                                .child(title),
                                                        )
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_size(px(10.))
                                                                .text_color(if days <= 2 { err_col } else { muted })
                                                                .child(format!(
                                                                    "{proj_label} · {}d {}",
                                                                    days,
                                                                    crate::i18n::tr(lang, "left", "restantes")
                                                                )),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new(("trash-chat-restore", ix))
                                                        .xsmall()
                                                        .outline()
                                                        .label(crate::i18n::tr(lang, "Recover", "Recuperar"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.restore_trashed_thread(tid, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("trash-chat-purge", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Close)
                                                        .tooltip(crate::i18n::tr(
                                                            lang,
                                                            "Delete permanently",
                                                            "Eliminar definitivamente",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.permanently_delete_thread(tid, cx);
                                                        })),
                                                ),
                                        )
                                })),
                        )
                    })
                    .into_any_element()
            })
    }
}
