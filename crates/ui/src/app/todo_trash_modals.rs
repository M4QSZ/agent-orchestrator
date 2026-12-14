//! Modales de lista To-Do (vinculada a proyectos y chats) y Papelera (retención 15 días).

use crate::readability::ui_px;
use super::*;
use orchestrator_runtime::workspace_state::{
    ARCHIVE_RETENTION_DAYS, TRASH_RETENTION_DAYS, retention_days_remaining,
};

pub(in crate::app) const TODO_CHECK_ICON_SVG: &[u8] = crate::duotone_icons::TODO_CHECK_DUOTONE_SVG;
pub(in crate::app) const TODO_CHECK_FILLED_ICON_SVG: &[u8] = crate::duotone_icons::TODO_CHECK_SOLID_SVG;
pub(in crate::app) const TRASH_ICON_SVG: &[u8] = crate::duotone_icons::TRASH_DUOTONE_SVG;
pub(in crate::app) const TRASH_FILLED_ICON_SVG: &[u8] = crate::duotone_icons::TRASH_SOLID_SVG;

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

        // Group todos by resolved project_dir (fallback to linked chat's working_dir if real project).
        let resolve_project_key = |item: &orchestrator_runtime::workspace_state::TodoItem| -> Option<String> {
            if let Some(p) = item.project_dir.as_ref().filter(|s| !s.is_empty()) {
                return Some(p.clone());
            }
            item.thread_id.as_deref().and_then(|tid_s| {
                self.threads
                    .iter()
                    .find(|t| !t.is_trashed() && t.id.to_string() == tid_s)
                    .filter(|t| !is_general_chat_dir(&t.working_dir))
                    .map(|t| t.working_dir.display().to_string())
            })
        };
        let mut group_keys: Vec<Option<String>> = Vec::new();
        for item in &self.todos {
            let key = resolve_project_key(item);
            if !group_keys.contains(&key) {
                group_keys.push(key);
            }
        }
        group_keys.sort_by(|a, b| match (a, b) {
            (Some(x), Some(y)) => x.cmp(y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });

        let selected_chat_label: Option<(ThreadId, String)> = self
            .todo_selected_chat
            .and_then(|tid| {
                self.threads
                    .iter()
                    .find(|t| t.id == tid && !t.is_trashed() && !t.is_assistant_bot)
                    .map(|t| (tid, sidebar_rows::clean_sidebar_thread_title(&t.title, &t.working_dir)))
            });

        // Candidate chats for linking.
        let linkable_chats: Vec<(ThreadId, String, String, Option<String>)> = self
            .threads
            .iter()
            .filter(|t| !t.is_trashed() && !t.is_assistant_bot)
            .map(|t| {
                let title = sidebar_rows::clean_sidebar_thread_title(&t.title, &t.working_dir);
                let is_gen = is_general_chat_dir(&t.working_dir);
                let proj = if is_gen {
                    crate::i18n::tr(lang, "General", "General").to_string()
                } else {
                    t.working_dir
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| t.working_dir.display().to_string())
                };
                let dir_key = (!is_gen).then(|| t.working_dir.display().to_string());
                (t.id, title, proj, dir_key)
            })
            .collect();

        let selected_proj_name: String = selected_proj
            .as_ref()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::i18n::tr(lang, "General", "General").to_string());
        let pending_total = self.todos.iter().filter(|t| !t.completed).count();
        let done_total = self.todos.iter().filter(|t| t.completed).count();
        let is_dark = cx.theme().is_dark();
        let view_proj = cx.entity().clone();
        let projects_menu = projects.clone();
        let selected_proj_menu = selected_proj.clone();

        v_flex()
            .w_full()
            .gap_3p5()
            // Top sleek task composer card (#29: compact project dropdown replaces 3-row pill wall)
            .child(
                v_flex()
                    .w_full()
                    .gap_2p5()
                    .p_3p5()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(pal.surface_tint)
                    .border_1()
                    .border_color(pal.hairline)
                    .when_some(selected_chat_label, |col, (_, chat_title)| {
                        col.child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .child(crate::i18n::tr(
                                            lang,
                                            "Subtask for:",
                                            "Subtarea para:",
                                        )),
                                )
                                .child(
                                    h_flex()
                                        .id("todo-modal-clear-target-chat")
                                        .px_2p5()
                                        .py(ui_px(2.))
                                        .rounded_full()
                                        .bg(pal.accent_tint)
                                        .border_1()
                                        .border_color(pal.accent_border)
                                        .items_center()
                                        .gap_1()
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.todo_selected_chat = None;
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .max_w(ui_px(240.))
                                                .truncate()
                                                .text_size(ui_px(11.))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(fg)
                                                .child(chat_title),
                                        )
                                        .child(
                                            Icon::new(LucideIconName::Close)
                                                .size(ui_px(10.))
                                                .text_color(muted),
                                        ),
                                ),
                        )
                    })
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
                                    .rounded_full()
                                    .label(if self.todo_selected_chat.is_some() {
                                        crate::i18n::tr(lang, "+ Subtask", "+ Subtarea")
                                    } else {
                                        crate::i18n::tr(lang, "Add", "Agregar")
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.add_todo_item(false, window, cx);
                                    })),
                            )
                            .when(self.todo_selected_chat.is_none(), |row| {
                                row.child(
                                    Button::new("todo-add-with-chat-btn")
                                        .small()
                                        .primary()
                                        .rounded_full()
                                        .label(crate::i18n::tr(lang, "+ Chat", "+ Chat"))
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Add task and create a linked chat for it",
                                            "Agregar tarea y crear un chat vinculado",
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.add_todo_item(true, window, cx);
                                        })),
                                )
                            }),
                    )
                    // Compact inline row: Project dropdown selector + clean task summary pills
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                style_menu_popover(
                                    Popover::new("todo-project-picker-popover")
                                        .anchor(Anchor::TopLeft),
                                    is_dark,
                                )
                                .trigger(
                                    Button::new("todo-project-picker-trigger")
                                        .xsmall()
                                        .ghost()
                                        .rounded_full()
                                        .child(
                                            h_flex()
                                                .px_1()
                                                .gap_1p5()
                                                .items_center()
                                                .child(
                                                    Icon::new(LucideIconName::FolderOpen)
                                                        .size(ui_px(12.5))
                                                        .text_color(primary),
                                                )
                                                .child(
                                                    div()
                                                        .max_w(ui_px(210.))
                                                        .truncate()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(fg)
                                                        .child(selected_proj_name),
                                                )
                                                .child(
                                                    Icon::new(LucideIconName::ChevronDown)
                                                        .size(ui_px(11.5))
                                                        .text_color(muted),
                                                ),
                                        ),
                                )
                                .content(move |_, _, pop_cx| {
                                    let v_gen = view_proj.clone();
                                    let view_proj_list = view_proj.clone();
                                    let sel_is_gen = selected_proj_menu.is_none();
                                    let p_list = projects_menu.clone();
                                    let sel_ref = selected_proj_menu.clone();
                                    v_flex()
                                        .id("todo-project-dropdown-scroll")
                                        .w(ui_px(240.))
                                        .max_h(ui_px(280.))
                                        .overflow_y_scroll()
                                        .p_1p5()
                                        .gap_1()
                                        .child(
                                            h_flex()
                                                .id("todo-proj-opt-general")
                                                .w_full()
                                                .px_2p5()
                                                .py_1p5()
                                                .gap_2()
                                                .items_center()
                                                .justify_between()
                                                .rounded_full()
                                                .cursor_pointer()
                                                .bg(if sel_is_gen { pal.accent_tint } else { rgba(0x00000000) })
                                                .hover(move |s| s.bg(hover_bg))
                                                .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                                    v_gen.update(cx, |this, cx| {
                                                        this.todo_selected_project = None;
                                                        this.todo_selected_chat = None;
                                                        cx.notify();
                                                    });
                                                    pop.dismiss(window, cx);
                                                }))
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .child(Icon::new(LucideIconName::Sparkles).size(ui_px(12.)).text_color(primary))
                                                        .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(fg).child(crate::i18n::tr(lang, "General", "General"))),
                                                )
                                                .when(sel_is_gen, |r| {
                                                    r.child(Icon::new(LucideIconName::Check).size(ui_px(12.)).text_color(primary))
                                                }),
                                        )
                                        .children(p_list.into_iter().enumerate().map(move |(ix, p)| {
                                            let v_p = view_proj_list.clone();
                                            let is_sel = sel_ref.as_ref() == Some(&p);
                                            let name = p
                                                .file_name()
                                                .map(|n| n.to_string_lossy().to_string())
                                                .filter(|s| !s.is_empty())
                                                .unwrap_or_else(|| p.display().to_string());
                                            h_flex()
                                                .id(("todo-proj-opt", ix))
                                                .w_full()
                                                .px_2p5()
                                                .py_1p5()
                                                .gap_2()
                                                .items_center()
                                                .justify_between()
                                                .rounded_full()
                                                .cursor_pointer()
                                                .bg(if is_sel { pal.accent_tint } else { rgba(0x00000000) })
                                                .hover(move |s| s.bg(hover_bg))
                                                .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                                    let chosen = p.clone();
                                                    v_p.update(cx, |this, cx| {
                                                        this.todo_selected_project = Some(chosen);
                                                        this.todo_selected_chat = None;
                                                        cx.notify();
                                                    });
                                                    pop.dismiss(window, cx);
                                                }))
                                                .child(
                                                    h_flex()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .child(Icon::new(LucideIconName::FolderOpen).size(ui_px(12.)).text_color(if is_sel { primary } else { muted }))
                                                        .child(div().truncate().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(fg).child(name)),
                                                )
                                                .when(is_sel, |r| {
                                                    r.child(Icon::new(LucideIconName::Check).size(ui_px(12.)).text_color(primary))
                                                })
                                        }))
                                }),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .px_2()
                                            .py(ui_px(2.5))
                                            .rounded_full()
                                            .bg(pal.pill_bg)
                                            .text_size(ui_px(10.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(muted)
                                            .child(format!(
                                                "{pending_total} {}",
                                                crate::i18n::tr(lang, "pending", "pendientes")
                                            )),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py(ui_px(2.5))
                                            .rounded_full()
                                            .bg(crate::theme::rgba_with_alpha(pal.ok_hex, 0.14))
                                            .text_size(ui_px(10.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(ok_col)
                                            .child(format!(
                                                "{done_total} {}",
                                                crate::i18n::tr(lang, "done", "completadas")
                                            )),
                                    ),
                            ),
                    ),
            )
            // Grouped todo list (Project -> Chat subgroups + unlinked tasks) or empty state
            .child(if self.todos.is_empty() {
                v_flex()
                    .w_full()
                    .py_8()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        div()
                            .size(ui_px(38.))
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
                                    .size(ui_px(17.))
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
                            .max_w(ui_px(420.))
                            .text_center()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Add project tasks or multiple subtasks inside a chat. Once all subtasks in a chat are checked off, you can complete the chat in one click.",
                                "Añade tareas por proyecto o varias subtareas en un chat. Cuando marques todas las subtareas de un chat, podrás completarlo en un clic.",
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
                            .filter(|i| resolve_project_key(i) == g_key)
                            .cloned()
                            .collect();
                        let done_count = items.iter().filter(|i| i.completed).count();
                        let total_count = items.len();

                        // Split items in this project into chat-grouped subtasks + unlinked tasks.
                        let mut chat_groups: Vec<(
                            ThreadId,
                            String,
                            bool,
                            Option<i64>,
                            Vec<orchestrator_runtime::workspace_state::TodoItem>,
                        )> = Vec::new();
                        let mut unlinked_items: Vec<orchestrator_runtime::workspace_state::TodoItem> =
                            Vec::new();
                        for item in items {
                            let linked = item.thread_id.as_deref().and_then(|tid_s| {
                                self.threads
                                    .iter()
                                    .find(|t| !t.is_trashed() && !t.is_assistant_bot && t.id.to_string() == tid_s)
                            });
                            if let Some(th) = linked {
                                if let Some((_, _, _, _, list)) =
                                    chat_groups.iter_mut().find(|(id, _, _, _, _)| *id == th.id)
                                {
                                    list.push(item);
                                } else {
                                    let th_title = sidebar_rows::clean_sidebar_thread_title(
                                        &th.title,
                                        &th.working_dir,
                                    );
                                    chat_groups.push((
                                        th.id,
                                        th_title,
                                        th.archived,
                                        th.archived_at,
                                        vec![item],
                                    ));
                                }
                            } else {
                                unlinked_items.push(item);
                            }
                        }
                        chat_groups.sort_by_key(|(_, _, archived, _, _)| *archived);

                        let g_dir_for_hub = g_key.as_ref().map(PathBuf::from);
                        let g_key_for_picker = g_key.clone();

                        v_flex()
                            .id(("todo-group", g_ix))
                            .w_full()
                            .gap_2()
                            .p_2p5()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .bg(card_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            // Project group header
                            .child(
                                h_flex()
                                    .w_full()
                                    .px_1p5()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        h_flex()
                                            .id(("todo-open-proj-hub", g_ix))
                                            .items_center()
                                            .gap_1p5()
                                            .when_some(g_dir_for_hub, |r, pdir| {
                                                r.cursor_pointer()
                                                    .hover(|s| s.opacity(0.8))
                                                    .tooltip(move |w, cx| {
                                                        make_wrapped_tooltip(
                                                            crate::i18n::tr(
                                                                lang,
                                                                "Open Project Hub",
                                                                "Abrir Project Hub",
                                                            )
                                                            .to_string(),
                                                            w,
                                                            cx,
                                                        )
                                                    })
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.active_modal = None;
                                                        this.open_project_hub(pdir.clone(), window, cx);
                                                    }))
                                            })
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
                                            .text_size(ui_px(10.5))
                                            .text_color(if done_count == total_count {
                                                ok_col
                                            } else {
                                                muted
                                            })
                                            .child(format!("{done_count}/{total_count}")),
                                    ),
                            )
                            // Chat subgroups (with subtasks + Complete chat CTA)
                            .children(chat_groups.into_iter().enumerate().map(
                                |(cg_ix, (tid, th_title, is_archived, archived_at, subtasks))| {
                                    let done_n = subtasks.iter().filter(|s| s.completed).count();
                                    let total_n = subtasks.len();
                                    let all_done = total_n > 0 && done_n == total_n;
                                    let remaining = total_n.saturating_sub(done_n);
                                    let arch_badge = if is_archived {
                                        let days = retention_days_remaining(
                                            archived_at.unwrap_or(now),
                                            ARCHIVE_RETENTION_DAYS,
                                            now,
                                        );
                                        format!(
                                            " · {} ({}d)",
                                            crate::i18n::tr(lang, "Completed", "Completado"),
                                            days
                                        )
                                    } else {
                                        String::new()
                                    };

                                    v_flex()
                                        .id(("todo-chat-subgroup", g_ix * 100 + cg_ix))
                                        .w_full()
                                        .p_2()
                                        .gap_1()
                                        .rounded(crate::theme::radius::control())
                                        .bg(pal.card)
                                        .border_1()
                                        .border_color(if all_done && !is_archived {
                                            ok_col.opacity(0.45)
                                        } else {
                                            gpui::rgb_to_hsla(pal.hairline)
                                        })
                                        // Chat header row
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    h_flex()
                                                        .id(("todo-open-chat", g_ix * 100 + cg_ix))
                                                        .flex_1()
                                                        .min_w_0()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .cursor_pointer()
                                                        .hover(|s| s.opacity(0.8))
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.active_modal = None;
                                                            this.switch_to_thread(tid, window, cx);
                                                        }))
                                                        .child(
                                                            Icon::new(LucideIconName::MessageSquare)
                                                                .size(ui_px(11.5))
                                                                .flex_shrink_0()
                                                                .text_color(if is_archived { muted } else { primary }),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(if is_archived { muted } else { fg })
                                                                .when(is_archived, |d| d.line_through())
                                                                .child(format!("{th_title}{arch_badge}")),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_shrink_0()
                                                                .px_1p5()
                                                                .py(ui_px(0.5))
                                                                .rounded_full()
                                                                .bg(if all_done {
                                                                    ok_col.opacity(0.16)
                                                                } else {
                                                                    gpui::rgb_to_hsla(pal.pill_active_bg)
                                                                })
                                                                .text_size(ui_px(10.))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(if all_done { ok_col } else { muted })
                                                                .child(format!("{done_n}/{total_n}")),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .flex_shrink_0()
                                                        .items_center()
                                                        .gap_1()
                                                        .child(
                                                            Button::new(("todo-chat-add-sub", g_ix * 100 + cg_ix))
                                                                .xsmall()
                                                                .ghost()
                                                                .icon(LucideIconName::Plus)
                                                                .tooltip(crate::i18n::tr(
                                                                    lang,
                                                                    "Add subtask to this chat",
                                                                    "Añadir subtarea a este chat",
                                                                ))
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.todo_selected_chat = Some(tid);
                                                                    this.todo_title_input
                                                                        .update(cx, |i, cx| i.focus(window, cx));
                                                                    cx.notify();
                                                                })),
                                                        )
                                                        .child(if is_archived {
                                                            Button::new(("todo-chat-reopen", g_ix * 100 + cg_ix))
                                                                .xsmall()
                                                                .ghost()
                                                                .label(crate::i18n::tr(lang, "Reopen", "Reabrir"))
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    this.reopen_chat_from_todos(tid, cx);
                                                                }))
                                                                .into_any_element()
                                                        } else if all_done {
                                                            h_flex()
                                                                .id(("todo-chat-complete", g_ix * 100 + cg_ix))
                                                                .items_center()
                                                                .gap_1()
                                                                .px_2()
                                                                .py(ui_px(2.5))
                                                                .rounded_full()
                                                                .bg(ok_col.opacity(0.20))
                                                                .border_1()
                                                                .border_color(ok_col.opacity(0.5))
                                                                .text_size(ui_px(10.5))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(ok_col)
                                                                .cursor_pointer()
                                                                .hover(move |s| s.bg(ok_col.opacity(0.30)))
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.complete_chat_from_todos(tid, window, cx);
                                                                }))
                                                                .child(
                                                                    Icon::new(LucideIconName::Check)
                                                                        .size(ui_px(10.5))
                                                                        .text_color(ok_col),
                                                                )
                                                                .child(crate::i18n::tr(
                                                                    lang,
                                                                    "Complete chat",
                                                                    "Completar chat",
                                                                ))
                                                                .into_any_element()
                                                        } else {
                                                            div()
                                                                .px_1p5()
                                                                .text_size(ui_px(10.))
                                                                .text_color(muted)
                                                                .child(if lang == crate::i18n::UiLanguage::En {
                                                                    format!("{remaining} left")
                                                                } else {
                                                                    format!("Faltan {remaining}")
                                                                })
                                                                .into_any_element()
                                                        }),
                                                ),
                                        )
                                        // Subtasks inside this chat
                                        .children(subtasks.into_iter().enumerate().map(|(s_ix, sub)| {
                                            let id_toggle = sub.id.clone();
                                            let id_unlink = sub.id.clone();
                                            let id_del = sub.id.clone();
                                            let row_key = g_ix * 10000 + cg_ix * 100 + s_ix;
                                            let completed = sub.completed;
                                            h_flex()
                                                .id(("todo-sub-row", row_key))
                                                .w_full()
                                                .pl_4()
                                                .pr_1()
                                                .py(ui_px(3.5))
                                                .rounded(crate::theme::radius::compact())
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .hover(move |s| s.bg(hover_bg))
                                                .child(
                                                    h_flex()
                                                        .id(("todo-sub-toggle", row_key))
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
                                                                .size(ui_px(16.))
                                                                .rounded(crate::theme::radius::compact())
                                                                .border_1()
                                                                .border_color(if completed { ok_col } else { muted })
                                                                .bg(if completed {
                                                                    ok_col.opacity(0.22)
                                                                } else {
                                                                    gpui::hsla(0.0, 0.0, 0.0, 0.0)
                                                                })
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .when(completed, |b| {
                                                                    b.child(
                                                                        Icon::new(LucideIconName::Check)
                                                                            .size(ui_px(10.5))
                                                                            .text_color(ok_col),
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
                                                                    gpui::Hsla { alpha: 0.55, ..fg }
                                                                } else {
                                                                    fg
                                                                })
                                                                .when(completed, |d| d.line_through())
                                                                .child(sub.title),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .flex_shrink_0()
                                                        .items_center()
                                                        .gap_0p5()
                                                        .child(
                                                            Button::new(("todo-sub-unlink", row_key))
                                                                .xsmall()
                                                                .ghost()
                                                                .label(crate::i18n::tr(lang, "Unlink", "Soltar"))
                                                                .tooltip(crate::i18n::tr(
                                                                    lang,
                                                                    "Move out of this chat",
                                                                    "Desvincular de este chat",
                                                                ))
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    this.link_chat_to_todo(&id_unlink, None, cx);
                                                                })),
                                                        )
                                                        .child(
                                                            Button::new(("todo-sub-del", row_key))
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
                                                        ),
                                                )
                                        }))
                                },
                            ))
                            // Unlinked project tasks
                            .children(unlinked_items.into_iter().enumerate().map(|(t_ix, item)| {
                                let id_toggle = item.id.clone();
                                let id_del = item.id.clone();
                                let id_pick = item.id.clone();
                                let id_new_chat = item.id.clone();
                                let picker_open =
                                    self.todo_link_picker_for.as_deref() == Some(item.id.as_str());
                                let completed = item.completed;

                                // Prioritize chats from the same project in the link picker.
                                let mut ordered_chats = linkable_chats.clone();
                                let proj_pref = g_key_for_picker.clone();
                                ordered_chats.sort_by_key(|(_, _, _, dir_k)| dir_k != &proj_pref);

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
                                                    .id(("todo-unlinked-toggle", g_ix * 1000 + t_ix))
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
                                                            .id(("todo-check", g_ix * 1000 + t_ix))
                                                            .flex_shrink_0()
                                                            .size(ui_px(17.))
                                                            .rounded(crate::theme::radius::compact())
                                                            .border_1()
                                                            .border_color(if completed {
                                                                ok_col
                                                            } else {
                                                                muted
                                                            })
                                                            .bg(if completed {
                                                                ok_col.opacity(0.22)
                                                            } else {
                                                                gpui::hsla(0.0, 0.0, 0.0, 0.0)
                                                            })
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .when(completed, |b| {
                                                                b.child(
                                                                    Icon::new(LucideIconName::Check)
                                                                        .size(ui_px(11.))
                                                                        .text_color(ok_col),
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
                                                                gpui::Hsla { alpha: 0.55, ..fg }
                                                            } else {
                                                                fg
                                                            })
                                                            .when(completed, |d| d.line_through())
                                                            .child(item.title.clone()),
                                                    ),
                                            )
                                            .child(
                                                h_flex()
                                                    .flex_shrink_0()
                                                    .items_center()
                                                    .gap_1()
                                                    .child(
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
                                                    .child(
                                                        Button::new(("todo-del-btn", g_ix * 1000 + t_ix))
                                                            .xsmall()
                                                            .ghost()
                                                            .icon(LucideIconName::Close)
                                                            .tooltip(crate::i18n::tr(lang, "Delete task", "Eliminar tarea"))
                                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                                this.confirm_todo_delete(&id_del, window, cx);
                                                            })),
                                                    ),
                                            ),
                                    )
                                    .when(picker_open, |wrap| {
                                        let todo_id_for_pick = item.id.clone();
                                        wrap.child(
                                            v_flex()
                                                .ml(ui_px(24.))
                                                .p_2()
                                                .gap_1()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.card)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(muted)
                                                        .child(crate::i18n::tr(
                                                            lang,
                                                            "Pick a chat to link:",
                                                            "Elige un chat para vincular:",
                                                        )),
                                                )
                                                .children(ordered_chats.into_iter().take(12).enumerate().map(
                                                    |(c_ix, (cid, ctitle, cproj, _))| {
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
                                                                    .child(ctitle),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .text_size(ui_px(10.))
                                                                    .text_color(muted)
                                                                    .child(cproj),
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
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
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
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let title = crate::i18n::t("Empty Trash?", "¿Vaciar la papelera?");
                                    this.confirm_permanent_removal(title.into(), window, cx, |app, cx| app.empty_trash(cx));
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
                            .size(ui_px(40.))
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
                                    .size(ui_px(18.))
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
                            .max_w(ui_px(360.))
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
                                        .text_size(ui_px(10.5))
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
                                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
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
                                                        .size(ui_px(14.))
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
                                                                .text_size(ui_px(10.))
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
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            let path = p_del.clone();
                                                            let info = crate::i18n::t("Delete the project and its trashed chats?", "¿Eliminar el proyecto y sus chats en la papelera?");
                                                            this.confirm_permanent_removal(format!("{info}\n{path}"), window, cx, move |app, cx| {
                                                                if app.trashed_projects.iter().any(|p| p.path == path) {
                                                                    app.permanently_delete_trashed_project(&path, cx);
                                                                }
                                                            });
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
                                        .text_size(ui_px(10.5))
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
                                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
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
                                                        .size(ui_px(13.5))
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
                                                                .text_size(ui_px(10.))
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
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            let Some(chat) = this.threads.iter().find(|t| t.id == tid && t.is_trashed()) else { return; };
                                                            this.confirm_permanent_removal(chat.title.clone(), window, cx, move |app, cx| {
                                                                if app.threads.iter().any(|t| t.id == tid && t.is_trashed()) {
                                                                    app.permanently_delete_thread(tid, cx);
                                                                }
                                                            });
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
