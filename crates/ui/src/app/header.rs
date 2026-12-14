//! Barra superior de cabecera con acciones rápidas, paneles y barra de arrastre.

use crate::readability::ui_px;
use super::*;
use crate::theme::controls::{HEADER_CTRL_SIZE, HEADER_HEIGHT, HEADER_ICON_SIZE};

impl AgentCockpitApp {
    pub(super) fn simple_clear_chat_button(
        &self,
        control_id: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        if !self.simple_mode || self.project_hub_dir.is_some() {
            return None;
        }
        let thread = self.active_thread_ref().filter(|th| !th.is_trashed() && !th.turns.is_empty())?;
        let id = thread.id;
        let busy = thread.history_busy();
        let protected = thread.only_protected_history();
        let tip = if busy {
            crate::i18n::t("Wait for the chat and queue to finish", "Espera a que terminen el chat y su cola")
        } else if protected {
            crate::i18n::t("All exchanges are starred", "Todos los intercambios están destacados")
        } else {
            crate::i18n::t(
                "Clear chat and keep compact memory, starred exchanges and drafts",
                "Vaciar chat y conservar memoria compacta, destacados y borradores",
            )
        };
        Some(
            Button::new(control_id)
                .xsmall().size(ui_px(HEADER_CTRL_SIZE)).px_0()
                .rounded_full()
                .ghost()
                .tab_stop(true)
                .accessibility_label(crate::i18n::t("Clear current chat", "Vaciar chat actual"))
                .tooltip(tip)
                .disabled(busy || protected)
                .child(Icon::empty().data(todo_trash_modals::TRASH_ICON_SVG)
                    .size(ui_px(HEADER_ICON_SIZE)).text_color(crate::duotone_icons::glass_icon(&crate::theme::current_palette(), cx.theme().muted_foreground)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if this.simple_mode {
                        this.confirm_history_edit(id, chat_history::HistoryTarget::Conversation, window, cx);
                    }
                })),
        )
    }

    pub(in crate::app) fn render_header(
        &self,
        is_fullscreen: bool,
        left_traffic_inset: bool,
        reserve_right_win_controls: bool,
        docked_sidebar_open: bool,
        chat_area_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let muted = crate::duotone_icons::glass_icon(&crate::theme::current_palette(), cx.theme().muted_foreground);
        let thread = self.active_thread_ref();
        let cur_proj = self
            .project_hub_dir
            .clone()
            .unwrap_or_else(|| self.current_project());
        let is_real_proj = !is_general_chat_dir(&cur_proj);
        let personal = self.project_hub_dir.is_none() && thread.is_some_and(|t| t.is_assistant_bot);
        let project_name = if personal {
            self.active_bot().display_name().to_owned()
        } else if !is_real_proj {
            crate::i18n::t("No project", "Sin proyecto").to_string()
        } else {
            short_file_label(&cur_proj.to_string_lossy())
        };
        let hub_active = self.project_hub_dir.is_some();
        let view = cx.entity().clone();
        let active_wt = thread.and_then(|t| t.worktree.as_ref()).cloned();
        let media_count = thread.map(|t| t.cached_images.len()).unwrap_or(0);
        let user_turns = thread.map(|t| t.turns.iter().filter(|tu| tu.is_user).count()).unwrap_or(0);
        let has_turns = thread.is_some_and(|t| !t.turns.is_empty());
        let clear_thread = thread
            .filter(|t| has_turns && !hub_active && !t.is_trashed() && self.timeline_selection.is_empty())
            .map(|t| t.id);
        let is_split = self.split_thread.is_some();
        let any_right_active = self.right_panel_open
            || (!self.simple_mode && self.chat_timeline_open)
            || self.worktree_diff_open
            || self.isolate_next_chat_worktree
            || is_split;
        let changes_active = self.right_panel_open && self.right_panel_changes_open;
        let media_active = self.right_panel_open && self.right_panel_media_open;
        let explorer_open = self.right_panel_open && self.right_panel_roblox_open;
        let files_active = explorer_open && self.roblox_explorer.mode == roblox_explorer_view::ExplorerMode::Files;
        let roblox_active = explorer_open && !files_active;
        let terminal_active = self.right_panel_open && self.right_panel_terminal_open;
        let preview_active = self.right_panel_open && self.right_panel_preview_open;
        let show_roblox_explorer = self.roblox_explorer.should_show_header_pill();
        let roblox_studio_live = self.roblox_explorer.studio_online;
        let subagent_active = self.right_panel_open && self.subagent_view.is_some();
        let account_active = self.right_panel_open
            && !self.right_panel_changes_open
            && !self.right_panel_media_open
            && !self.right_panel_roblox_open
            && !self.right_panel_terminal_open
            && !self.right_panel_preview_open
            && self.subagent_view.is_none();
        let active_tid_s = self.active_thread.map(|id| id.to_string());
        let latest_subagent_id: Option<String> = self
            .delegated
            .iter()
            .rev()
            .find(|s| active_tid_s.as_deref().is_none_or(|tid| s.thread_id == tid))
            .or_else(|| self.delegated.last())
            .map(|s| s.run_id.clone());
        let subagent_count = self.delegated.len();
        let timeline_open = !self.simple_mode && self.chat_timeline_open;
        let wt_isolate = self.isolate_next_chat_worktree;
        let wt_drawer_open = self.worktree_diff_open;

        let is_dark = cx.theme().is_dark();
        let active_chat_title = thread
            .map(|t| strip_recovered_project_prefix(&t.title, &t.working_dir))
            .filter(|t| !t.trim().is_empty() && t != "Nuevo chat" && t != "New chat");

        let pal = crate::theme::current_palette();
        let is_compact = chat_area_w < 540.0;
        let is_tight = chat_area_w < 420.0;
        let left_inset = if !docked_sidebar_open && left_traffic_inset {
            let base = if pal.glass && !pal.high_contrast { 78. } else { 82. };
            px(base).max(ui_px(base))
        } else if docked_sidebar_open {
            if is_compact { ui_px(10.) } else { ui_px(16.) }
        } else if is_fullscreen {
            ui_px(14.)
        } else {
            ui_px(12.)
        };
        let closed_sep_color = pal.hairline;
        let new_chat_tip = if cfg!(target_os = "macos") {
            crate::i18n::t("New chat (⌘N)", "Nuevo chat (⌘N)")
        } else {
            crate::i18n::t("New chat (Ctrl+N)", "Nuevo chat (Ctrl+N)")
        };

        let header_content = h_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .justify_between()
            .pl(left_inset)
            .pr(if reserve_right_win_controls {
                px(108.).max(ui_px(108.))
            } else if is_compact {
                ui_px(8.)
            } else {
                ui_px(12.)
            })
            .gap(if is_compact { ui_px(4.) } else { ui_px(8.) })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .items_center()
                    .justify_start()
                    .gap(if is_compact { ui_px(4.) } else { ui_px(8.) })
                    .when(!docked_sidebar_open, |row| {
                        row.child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .when(left_traffic_inset, |r| {
                                    r.pl_2().border_l_1().border_color(closed_sep_color)
                                })
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .size(ui_px(HEADER_CTRL_SIZE))
                                        .mx(ui_px(2.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::empty()
                                                .data(COCKPIT_LOGO_SVG)
                                                .size(ui_px(HEADER_ICON_SIZE))
                                                .text_color(crate::duotone_icons::glass_icon(&pal, cx.theme().foreground)),
                                        ),
                                )
                                .child(
                                    Button::new("toggle-sidebar-btn")
                                        .xsmall().size(ui_px(HEADER_CTRL_SIZE)).px_0()
                                        .rounded_full()
                                        .ghost()
                                        .tooltip(crate::i18n::t("Show chats panel", "Mostrar panel de chats"))
                                        .child(
                                            Icon::empty()
                                                .data(PANEL_LEFT_CLOSED_SVG)
                                                .size(ui_px(HEADER_ICON_SIZE))
                                                .text_color(muted),
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.sidebar_open = true;
                                            this.sidebar_auto_collapsed = false;
                                            cx.notify();
                                        })),
                                )
                                .when(!self.sidebar_open, |row| {
                                    row.children(self.simple_clear_chat_button("header-clear-chat", cx))
                                })
                                .child(
                                    Button::new("header-new-chat")
                                        .xsmall().size(ui_px(HEADER_CTRL_SIZE)).px_0()
                                        .rounded_full()
                                        .ghost()
                                        .icon(LucideIconName::Plus)
                                        .tooltip(new_chat_tip)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.new_chat(window, cx);
                                        })),
                                )
                                .with_spring(
                                    "header-collapsed-sb-controls",
                                    gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                                    |el, t| {
                                        let k = t.clamp(0.0, 1.0);
                                        el.opacity(k)
                                    },
                                ),
                        )
                    })
                    .when(!is_tight && !personal, |row| {
                        // Top header has a full-width safe scrim + feathered fade, so the
                        // breadcrumb can use available left header width cleanly without ever
                        // colliding with scrolled chat prose or right controls.
                        let breadcrumb_cap = if is_compact {
                            (chat_area_w * 0.44).clamp(110.0, 200.0)
                        } else {
                            (chat_area_w * 0.56).clamp(180.0, 420.0)
                        };
                        row.child(
                            h_flex()
                                .min_w_0()
                                .max_w(ui_px(breadcrumb_cap))
                                .overflow_hidden()
                                .items_center()
                                .gap_1p5()
                                .text_size(ui_px(11.5))
                                .child({
                                    let cur_proj_click = cur_proj.clone();
                                    let hover_bg = crate::theme::current_palette().row_hover;
                                    div()
                                        .id("header-project-hub-btn")
                                        .flex_shrink_0()
                                        .h(ui_px(HEADER_CTRL_SIZE))
                                        .max_w(ui_px(if is_compact { 120. } else { 150. }))
                                        .px_2()
                                        .flex()
                                        .items_center()
                                        .rounded_full()
                                        .truncate()
                                        .text_color(if hub_active {
                                            cx.theme().foreground
                                        } else {
                                            gpui::Hsla { alpha: 0.78, ..muted }
                                        })
                                        .when(is_real_proj && !personal, |d| {
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(hover_bg))
                                                .tooltip(|w, cx| {
                                                    make_wrapped_tooltip(
                                                        crate::i18n::t("Open project menu", "Abrir menú interno del proyecto").to_string(),
                                                        w,
                                                        cx,
                                                    )
                                                })
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                    cx.stop_propagation();
                                                })
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    if this.project_hub_dir.as_ref() == Some(&cur_proj_click) {
                                                        this.project_hub_dir = None;
                                                        cx.notify();
                                                    } else {
                                                        this.open_project_hub(cur_proj_click.clone(), window, cx);
                                                    }
                                                }))
                                        })
                                        .child(project_name)
                                })
                                .when_some(
                                    if personal || hub_active || is_compact { None } else { active_chat_title },
                                    |row, title| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_color(gpui::Hsla { alpha: 0.35, ..muted })
                                                .child("/"),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_color(gpui::Hsla { alpha: 0.88, ..cx.theme().foreground })
                                                .child(title),
                                        )
                                    },
                                ),
                        )
                    }),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_end()
                    .gap(if is_compact { ui_px(4.) } else { ui_px(6.) })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when_some(self.render_update_banner(0, cx), |row, banner| {
                        row.child(banner)
                    })
                        .when(!self.bug_logs.is_empty(), |row| {
                            let total_bugs = self.bug_logs.len();
                            let unseen = self.unseen_bug_count;
                            let pal = crate::theme::current_palette();
                            let row_hover = pal.row_hover;
                            let err_col: gpui::Hsla = gpui::rgb_to_hsla(pal.err);
                            let icon_col: gpui::Hsla = if unseen > 0 { err_col } else { muted };
                            let count_col = if unseen > 0 {
                                cx.theme().foreground
                            } else {
                                muted
                            };
                            let err_shortcut = if cfg!(target_os = "macos") { "⌘⇧E" } else { "Ctrl+Shift+E" };
                            let tip = if unseen > 0 {
                                if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                    format!(
                                        "{total_bugs} technical error(s) ({unseen} new)\nClick or {err_shortcut} to open the error viewer"
                                    )
                                } else {
                                    format!(
                                        "{total_bugs} error(es) técnicos ({unseen} nuevo(s))\nClic o {err_shortcut} para abrir el visor de errores"
                                    )
                                }
                            } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                format!(
                                    "{total_bugs} technical error(s) recorded\nClick or {err_shortcut} to review or copy"
                                )
                            } else {
                                format!(
                                    "{total_bugs} error(es) técnicos registrados\nClic o {err_shortcut} para revisar o copiar"
                                )
                            };
                            row.child(
                                cockpit_button::keyboard_button(
                                    h_flex().id("header-errors-btn"),
                                    tip.lines().next().unwrap_or(&tip).to_owned(),
                                )
                                    .flex_shrink_0()
                                    .h(ui_px(HEADER_CTRL_SIZE))
                                    .px_1p5()
                                    .gap_1()
                                    .rounded_full()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_bug_detector(cx);
                                    }))
                                    .child(
                                        div()
                                            .relative()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(LucideIconName::Bug)
                                                    .size(ui_px(HEADER_ICON_SIZE))
                                                    .text_color(icon_col),
                                            )
                                            .when(unseen > 0, |d| {
                                                d.child(
                                                    div()
                                                        .absolute()
                                                        .top(ui_px(-1.5))
                                                        .right(ui_px(-2.))
                                                        .size(ui_px(4.5))
                                                        .rounded_full()
                                                        .bg(err_col),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .font_weight(if unseen > 0 {
                                                gpui::FontWeight::MEDIUM
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(count_col)
                                            .child(format!("{total_bugs}")),
                                    ),
                            )
                        })
                        .when_some(
                            if hub_active {
                                None
                            } else {
                                thread.filter(|t| !t.is_assistant_bot).map(|t| t.id)
                            },
                            |row, active_tid| {
                                let lang = self.ui_language;
                                let pal = crate::theme::current_palette();
                                let row_hover = pal.row_hover;
                                let ok_col = gpui::rgb_to_hsla(pal.ok);
                                let (t_done, t_total) = self.chat_todo_counts(active_tid);
                                let all_done = t_total > 0 && t_done == t_total;
                                let bar_open = (t_total > 0
                                    && !self.chat_tasks_collapsed.contains(&active_tid))
                                    || self.chat_tasks_force_open.contains(&active_tid);
                                let tip = if t_total == 0 {
                                    crate::i18n::tr(
                                        lang,
                                        "Chat tasks. Add subtasks to track progress",
                                        "Tareas del chat. Añade subtareas para seguir el progreso",
                                    )
                                    .to_string()
                                } else if all_done {
                                    crate::i18n::tr(
                                        lang,
                                        "All subtasks completed. Review tasks or finish the chat",
                                        "Todas las subtareas listas. Revisa las tareas o completa el chat",
                                    )
                                    .to_string()
                                } else if lang == crate::i18n::UiLanguage::En {
                                    format!("Chat tasks ({t_done}/{t_total} done)")
                                } else {
                                    format!("Tareas del chat ({t_done}/{t_total} listas)")
                                };
                                row.child(
                                    cockpit_button::keyboard_button(
                                        h_flex().id("header-chat-tasks-btn"),
                                        tip.clone(),
                                    )
                                        .aria_expanded(bar_open)
                                        .flex_shrink_0()
                                        .h(ui_px(HEADER_CTRL_SIZE))
                                        .px_2()
                                        .gap_1()
                                        .rounded_full()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .when(all_done, |d| {
                                            d.bg(ok_col.opacity(0.16))
                                                .border_1()
                                                .border_color(ok_col.opacity(0.4))
                                        })
                                        .when(!all_done && bar_open, |d| d.bg(pal.row_active).border_1().border_color(pal.row_active_border))
                                        .hover(move |s| {
                                            if all_done {
                                                s.bg(ok_col.opacity(0.24))
                                            } else {
                                                s.bg(row_hover)
                                            }
                                        })
                                        .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let (_, tot) = this.chat_todo_counts(active_tid);
                                            let currently_open = (tot > 0
                                                && !this.chat_tasks_collapsed.contains(&active_tid))
                                                || this.chat_tasks_force_open.contains(&active_tid);
                                            if currently_open {
                                                this.chat_tasks_collapsed.insert(active_tid);
                                                this.chat_tasks_force_open.remove(&active_tid);
                                            } else {
                                                this.chat_tasks_collapsed.remove(&active_tid);
                                                this.chat_tasks_force_open.insert(active_tid);
                                                if tot == 0 {
                                                    this.chat_todo_input
                                                        .update(cx, |i, cx| i.focus(window, cx));
                                                }
                                            }
                                            cx.notify();
                                        }))
                                        .child(
                                            Icon::empty()
                                                .data(todo_trash_modals::TODO_CHECK_ICON_SVG)
                                                .size(ui_px(HEADER_ICON_SIZE))
                                                .text_color(if all_done {
                                                    ok_col
                                                } else if bar_open || t_total > 0 {
                                                    cx.theme().foreground
                                                } else {
                                                    muted
                                                }),
                                        )
                                        .when(t_total > 0, |pill| {
                                            pill.child(
                                                div()
                                                    .text_size(ui_px(11.))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(if all_done {
                                                        ok_col
                                                    } else {
                                                        cx.theme().foreground
                                                    })
                                                    .child(format!("{t_done}/{t_total}")),
                                            )
                                        }),
                                )
                            },
                        )
                        .when_some(self.render_colab_header_pill(cx), |r, pill| r.child(pill))
                        .when(!is_tight, |r| r.child(self.render_usage_bubble(cx)))
                        .when(!docked_sidebar_open, |row| {
                            let lang_now = self.ui_language;
                            let lang_code = if lang_now == crate::i18n::UiLanguage::En { "EN" } else { "ES" };
                            let lang_tip = crate::i18n::tr(
                                lang_now,
                                "Switch language (EN / ES)",
                                "Cambiar idioma (ES / EN)",
                            );
                            let row_hover = pal.row_hover;
                            row.child(
                                cockpit_button::keyboard_button(
                                    h_flex().id("header-lang-btn"),
                                    lang_tip,
                                )
                                .flex_shrink_0()
                                .h(ui_px(HEADER_CTRL_SIZE))
                                .px_2()
                                .rounded_full()
                                .bg(pal.pill_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(row_hover))
                                .tooltip(move |w, cx| make_wrapped_tooltip(lang_tip.to_string(), w, cx))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_ui_language(window, cx);
                                }))
                                .child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(lang_code),
                                ),
                            )
                        })
                        .child({
                            let view_for_open = view.clone();
                            attach_header_panel_menu(
                                style_menu_popover(
                                    Popover::new("header-right-panels-popover")
                                        .anchor(Anchor::TopRight)
                                        .on_open_change(move |open, _, cx| {
                                            let is_open = *open;
                                            let _ = view_for_open.update(cx, |this, cx| {
                                                if this.right_panel_menu_open != is_open {
                                                    this.right_panel_menu_open = is_open;
                                                    if is_open {
                                                        this.native_browser.hide_all();
                                                    }
                                                    cx.notify();
                                                }
                                            });
                                        }),
                                    is_dark,
                                )
                                    .trigger(
                                        Button::new("header-right-panels-btn")
                                            .accessibility_label(crate::i18n::t("Right panel", "Panel derecho"))
                                            .xsmall().size(ui_px(HEADER_CTRL_SIZE)).px_0()
                                            .rounded_full()
                                            .ghost()
                                            .tooltip(crate::i18n::t(
                                                "Right panel (Built-in browser, Diff, Terminal, Explorer, Account)",
                                                "Panel derecho (Navegador interno, Diff, Terminal, Explorador, Cuenta)",
                                            ))
                                            .child(
                                                div()
                                                    .relative()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        Icon::empty()
                                                        .data(if self.right_panel_open {
                                                            PANEL_RIGHT_OPEN_SVG
                                                        } else {
                                                            PANEL_RIGHT_CLOSED_SVG
                                                        })
                                                        .size(ui_px(HEADER_ICON_SIZE))
                                                        .text_color(if any_right_active {
                                                            cx.theme().foreground
                                                        } else {
                                                            muted
                                                        }),
                                                )
                                                .when(any_right_active, |r| {
                                                    r.child(
                                                        div()
                                                            .absolute()
                                                            .top(ui_px(-2.))
                                                            .right(ui_px(-3.))
                                                            .size(ui_px(4.5))
                                                            .rounded_full()
                                                            .bg(cx.theme().foreground)
                                                            .opacity(0.85),
                                                    )
                                                }),
                                        ),
                                )
                                    ,
                                    HeaderPanelMenuCtx {
                                        view,
                                        active_wt,
                                        latest_subagent_id,
                                        changes_active,
                                        media_active,
                                        media_count,
                                        show_roblox_explorer,
                                        files_active,
                                        roblox_active,
                                        roblox_studio_live,
                                        terminal_active,
                                        preview_active,
                                        subagent_active,
                                        subagent_count,
                                        account_active,
                                        timeline_open,
                                        user_turns,
                                        clear_thread,
                                        has_turns,
                                        is_split,
                                        wt_isolate,
                                        wt_drawer_open,
                                        is_fullscreen,
                                        simple_mode: self.simple_mode,
                                    },
                                )
                        }),
                );

        // Unified 36px transparent floating drag titlebar aligned with the 36px sidebar header
        // across macOS, Windows, and Linux (right-side `— □ ×` controls render once at root).
        let _ = is_fullscreen;
        h_flex()
            .id("custom-macos-titlebar")
            .w_full()
            .h(ui_px(HEADER_HEIGHT))
            .flex_shrink_0()
            .items_center()
            .bg(rgba(0x00000000))
            .window_control_area(gpui::WindowControlArea::Drag)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &gpui::MouseDownEvent, window, _| {
                    if ev.click_count >= 2 {
                        this.titlebar_drag_armed = false;
                        if cfg!(target_os = "macos") {
                            window.titlebar_double_click();
                        } else {
                            window.zoom_window();
                        }
                    } else {
                        this.titlebar_drag_armed = true;
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.titlebar_drag_armed = false;
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.titlebar_drag_armed = false;
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, window, _| {
                if this.titlebar_drag_armed {
                    this.titlebar_drag_armed = false;
                    if ev.pressed_button == Some(MouseButton::Left) {
                        window.start_window_move();
                    }
                }
            }))
            .on_mouse_down(MouseButton::Right, |ev, window, _| {
                window.show_window_menu(ev.position);
            })
            .child(header_content)
            .into_any_element()
    }

}
