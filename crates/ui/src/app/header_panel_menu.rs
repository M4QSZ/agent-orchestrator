//! Panel derecho de herramientas y selector de vistas (estilo tarjeta flotante unificada).
// cockpit-size: Right-panel switcher menu renders all tool panels, badges, and mode dispatch closures in one view.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_right_panel_menu(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let pm = cx.theme().muted_foreground;
        let pfg = cx.theme().foreground;
        let active_dot = gpui::Hsla { alpha: 0.85, ..pfg };

        let thread = self.active_thread_ref();
        let hub_active = self.project_hub_dir.is_some();
        let active_wt = thread.filter(|_| !hub_active).and_then(|t| t.worktree.as_ref()).cloned();
        let media_count = thread.filter(|_| !hub_active).map(|t| t.cached_images.len()).unwrap_or(0);
        let user_turns = thread
            .map(|t| t.turns.iter().filter(|tu| tu.is_user).count())
            .unwrap_or(0);
        let has_turns = !hub_active && thread.is_some_and(|t| !t.turns.is_empty());
        let clear_thread = thread
            .filter(|t| {
                has_turns
                    && !hub_active
                    && !t.is_trashed()
                    && self.timeline_selection.is_empty()
            })
            .map(|t| t.id);
        let is_split = self.split_thread.is_some();

        let lang = self.ui_language;
        let active_chat_tokens = thread
            .filter(|_| !hub_active)
            .map_or(0, ChatThread::reported_total);
        let usage_badge_tokens = if active_chat_tokens > 0 {
            active_chat_tokens
        } else {
            aggregate_session_model_breakdown(
                &self.usage_events,
                self.session_started_utc,
                self.pending_usage.values(),
            )
            .total_tokens
        };
        let usage_active =
            self.right_panel_open && self.right_panel_mode() == state::RightPanelMode::Usage;
        let changes_active = self.right_panel_changes_open;
        let media_active = self.right_panel_media_open;
        let explorer_open = self.right_panel_roblox_open;
        let files_active =
            explorer_open && self.roblox_explorer.mode == roblox_explorer_view::ExplorerMode::Files;
        let roblox_active = explorer_open && !files_active;
        let terminal_active = self.right_panel_terminal_open;
        let preview_active = self.right_panel_preview_open;
        let show_roblox_explorer = self.roblox_explorer.should_show_header_pill();
        let roblox_studio_live = self.roblox_explorer.studio_online;
        let subagent_active = self.active_subagent_session().is_some();
        let tid = thread.filter(|t| !hub_active && !t.is_trashed()).map(|t| t.id);
        let task_chat = tid.filter(|_| thread.is_some_and(|t| !t.is_assistant_bot));
        let active_tid = tid.map(|id| id.to_string());
        let mut runs = self.delegated.iter().rev()
            .filter(|s| active_tid.as_deref() == Some(s.thread_id.as_str()));
        let subagent_count = runs.clone().count();
        let latest_subagent_id = runs.next().map(|s| s.run_id.clone());
        let disp = self.space_display();
        let timeline_open = disp.timeline_and_projects && self.chat_timeline_open;
        let wt_isolate = self.isolate_next_chat_worktree;
        let wt_drawer_open = self.worktree_diff_open;

        let simple_mode = self.simple_mode;

        let view = cx.entity().clone();
        let usage_view = view.clone();
        let v1 = view.clone();
        let v2 = view.clone();
        let clear_view = view.clone();
        let v3 = view.clone();
        let v5 = view.clone();
        let v6 = view.clone();
        let v7 = view.clone();
        let v8 = view.clone();
        let v9 = view.clone();
        let studio_view = view.clone();
        let v13 = view.clone();
        let v14 = view.clone();
        let v15 = view.clone();

        let panel_row = |id: &'static str,
                         icon: LucideIconName,
                         label: String,
                         badge: Option<String>,
                         is_on: bool,
                         on_pick: std::rc::Rc<dyn Fn(&mut Window, &mut gpui::App)>| {
            let row_hover = pal.row_hover;
            div()
                .id(id)
                .w_full()
                .px_2p5()
                .py(ui_px(6.5))
                .rounded_full()
                .cursor_pointer()
                .hover(move |s| s.bg(row_hover))
                .on_click(move |_, window, cx| {
                    on_pick(window, cx);
                })
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .child(if id == "rp-menu-clear-chat" {
                                    Icon::empty()
                                        .data(todo_trash_modals::TRASH_ICON_SVG)
                                        .size(ui_px(13.))
                                        .text_color(pm)
                                } else if id == "rp-menu-roblox-explorer" {
                                    Icon::empty()
                                        .path("bridges/roblox.svg")
                                        .size(ui_px(13.))
                                        .text_color(if is_on { pfg } else { pm })
                                } else {
                                    Icon::new(icon)
                                        .size(ui_px(13.))
                                        .text_color(if is_on { pfg } else { pm })
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .font_weight(if is_on {
                                            gpui::FontWeight::MEDIUM
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(if is_on {
                                            pfg
                                        } else {
                                            gpui::Hsla { alpha: 0.9, ..pfg }
                                        })
                                        .child(label),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1p5()
                                .when_some(badge, |r, b| {
                                    let badge_active = b == "ON" || is_on;
                                    r.child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(if badge_active { pfg } else { pm })
                                            .child(b),
                                    )
                                })
                                .when(is_on, |r| {
                                    r.child(div().size(ui_px(5.)).rounded_full().bg(active_dot))
                                }),
                        ),
                )
        };

        let menu_scroll = self.header_panel_menu_scroll.clone();
        let menu_scroll_bar = menu_scroll.clone();

        v_flex()
            .w_full().max_h(gpui::relative(1.0))
            .min_w_0()
            .min_h_0()
            .child(
                h_flex()
                    .w_full()
                    .h(ui_px(36.))
                    .flex_shrink_0()
                    .px_3()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .min_w_0()
                            .overflow_hidden()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Icon::empty()
                                    .data(PANEL_RIGHT_OPEN_SVG)
                                    .size(ui_px(13.5))
                                    .text_color(pm),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .truncate()
                                    .child(crate::i18n::t(
                                        "Chat & project",
                                        "Chat y proyecto",
                                    )),
                            ),
                    )
                    .child(
                        Button::new("rp-menu-close")
                            .xsmall()
                            .rounded_full()
                            .ghost()
                            .icon(LucideIconName::Close)
                            .tooltip(crate::i18n::t("Close right panel", "Cerrar panel derecho"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.right_panel_menu_open = false;
                                this.right_panel_open = false;
                                orchestrator_runtime::ui_sounds::play(
                                    orchestrator_runtime::ui_sounds::SoundCue::PanelClose,
                                );
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .relative()
                    .min_h_0()
                    .w_full()
                    .child(
                        v_flex()
                            .id("header-panel-menu-scroll")
                            .track_scroll(&menu_scroll)
                            .w_full().max_h(gpui::relative(1.0))
                            .overflow_y_scroll()
                            .px_2p5()
                            .py_2()
                            .gap(ui_px(2.))
                            .child(menu_section_header(
                                crate::i18n::tr(lang, "PANELS & VIEWS", "PANELES Y VISTAS"),
                                pm,
                            ))
                            .child(panel_row(
                                "rp-menu-usage",
                                LucideIconName::Zap,
                                crate::i18n::tr(lang, "Session & performance", "Sesión y rendimiento").into(),
                                (usage_badge_tokens > 0)
                                    .then(|| fmt_tokens(usage_badge_tokens)),
                                usage_active,
                                std::rc::Rc::new(move |_, cx| {
                                    usage_view.update(cx, |this, cx| {
                                        this.set_right_panel_mode(state::RightPanelMode::Usage);
                                        this.right_panel_open = true;
                                        this.right_panel_tab_seq =
                                            this.right_panel_tab_seq.wrapping_add(1);
                                        this.native_browser.hide_all();
                                        this.refresh_all_accounts_telemetry(cx);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(panel_row(
                                "rp-menu-preview",
                                LucideIconName::Monitor,
                                crate::i18n::t("Built-in browser", "Navegador interno").into(),
                                Some(if preview_active {
                                    "ON".into()
                                } else {
                                    "Web".into()
                                }),
                                preview_active,
                                std::rc::Rc::new(move |_, cx| {
                                    v15.update(cx, |this, cx| this.open_preview_panel(cx));
                                }),
                            ))
                            .when(disp.dev_panels_and_bugs, |col| {
                                col.child(panel_row(
                                    "rp-menu-diff",
                                    LucideIconName::FileText,
                                    crate::i18n::t("Code review (Diff)", "Revisión de código (Diff)")
                                        .into(),
                                    None,
                                    changes_active,
                                    std::rc::Rc::new(move |_, cx| {
                                        v1.update(cx, |this, cx| this.open_changes_diff(cx));
                                    }),
                                ))
                            })
                            .when(disp.dev_panels_and_bugs, |col| {
                                col.child(panel_row(
                                    "rp-menu-terminal",
                                    LucideIconName::Terminal,
                                    crate::i18n::t(
                                        "Interactive terminal",
                                        "Terminal interactivo",
                                    )
                                    .into(),
                                    None,
                                    terminal_active,
                                    std::rc::Rc::new(move |_, cx| {
                                        v14.update(cx, |this, cx| this.open_terminal_panel(cx));
                                    }),
                                ))
                            })
                            .when(disp.timeline_and_projects, |col| {
                                col.child(panel_row(
                                    "rp-menu-timeline",
                                    LucideIconName::List,
                                    crate::i18n::t("Timeline", "Línea temporal").into(),
                                    (user_turns > 0).then(|| user_turns.to_string()),
                                    timeline_open,
                                    std::rc::Rc::new(move |_, cx| {
                                        v2.update(cx, |this, cx| {
                                            if !this.space_display().timeline_and_projects {
                                                return;
                                            }
                                            this.reset_timeline_selection();
                                            this.chat_timeline_open = !this.chat_timeline_open;
                                            cx.notify();
                                        });
                                    }),
                                ))
                            })
                            .when(show_roblox_explorer && (disp.timeline_and_projects || disp.dev_panels_and_bugs), |col| {
                                col.child(panel_row(
                                    "rp-menu-files",
                                    LucideIconName::FolderOpen,
                                    crate::i18n::t("File explorer", "Explorador de archivos")
                                        .into(),
                                    None,
                                    files_active,
                                    std::rc::Rc::new(move |_, cx| {
                                        v9.update(cx, |this, cx| {
                                            this.toggle_explorer_panel(
                                                roblox_explorer_view::ExplorerMode::Files,
                                                cx,
                                            );
                                        });
                                    }),
                                ))
                                .when(disp.dev_panels_and_bugs, |c| {
                                    c.child(panel_row(
                                        "rp-menu-roblox-explorer",
                                        LucideIconName::Gamepad2,
                                        "Roblox Studio".into(),
                                        roblox_studio_live.then(|| "LIVE".into()),
                                        roblox_active,
                                        std::rc::Rc::new(move |_, cx| {
                                            studio_view.update(cx, |this, cx| {
                                                this.toggle_explorer_panel(
                                                    roblox_explorer_view::ExplorerMode::Roblox,
                                                    cx,
                                                );
                                            });
                                        }),
                                    ))
                                })
                            })
                            .when(media_count > 0, |col| {
                                col.child(panel_row(
                                    "rp-menu-media",
                                    LucideIconName::Image,
                                    crate::i18n::t(
                                        "Screenshots & images",
                                        "Capturas e imágenes",
                                    )
                                    .into(),
                                    Some(media_count.to_string()),
                                    media_active,
                                    std::rc::Rc::new(move |_, cx| {
                                        v3.update(cx, |this, cx| {
                                            this.set_right_panel_mode(state::RightPanelMode::Media);
                                            this.right_panel_open = true;
                                            this.right_panel_tab_seq =
                                                this.right_panel_tab_seq.wrapping_add(1);
                                            this.native_browser.hide_all();
                                            if let Some(tid) = this.active_thread {
                                                this.ensure_thread_images_indexed_async(tid, cx);
                                            }
                                            cx.notify();
                                        });
                                    }),
                                ))
                            })
                            .when_some(latest_subagent_id.filter(|_| disp.tool_activity_and_subagents), |col, sid| {
                                col.child(panel_row(
                                    "rp-menu-subagents",
                                    LucideIconName::Bot,
                                    crate::i18n::t("Live subagents", "Subagentes en vivo").into(),
                                    Some(subagent_count.to_string()),
                                    subagent_active,
                                    std::rc::Rc::new(move |_, cx| {
                                        let sid = sid.clone();
                                        v7.update(cx, |this, cx| {
                                            this.set_right_panel_mode(
                                                state::RightPanelMode::Subagent,
                                            );
                                            this.set_active_subagent_view(Some(sid));
                                            this.right_panel_open = true;
                                            this.right_panel_tab_seq =
                                                this.right_panel_tab_seq.wrapping_add(1);
                                            this.native_browser.hide_all();
                                            cx.notify();
                                        });
                                    }),
                                ))
                            })
                            .when_some(task_chat, |col, id| {
                                let (done, total) = self.chat_todo_counts(id);
                                let open = (total > 0 && !self.chat_tasks_collapsed.contains(&id))
                                    || self.chat_tasks_force_open.contains(&id);
                                col.child(panel_row(
                                    "rp-menu-tasks",
                                    LucideIconName::List,
                                    crate::i18n::t("Chat tasks", "Tareas del chat").into(),
                                    (total > 0).then(|| format!("{done}/{total}")),
                                    open,
                                    std::rc::Rc::new(move |window, cx| {
                                        view.update(cx, |this, cx| {
                                            if open {
                                                this.chat_tasks_collapsed.insert(id);
                                                this.chat_tasks_force_open.remove(&id);
                                            } else {
                                                this.chat_tasks_collapsed.remove(&id);
                                                this.chat_tasks_force_open.insert(id);
                                                if total == 0 {
                                                    this.chat_todo_input.update(cx, |i, cx| i.focus(window, cx));
                                                }
                                            }
                                            cx.notify();
                                        });
                                    }),
                                ))
                            })
                            .when(disp.dev_panels_and_bugs || has_turns || active_wt.is_some(), |col| {
                                col.child(
                                    div().pt_2().child(menu_section_header(
                                        crate::i18n::t("ACTIONS", "ACCIONES"),
                                        pm,
                                    )),
                                )
                            })
                            .when(disp.dev_panels_and_bugs, |col| {
                                col.child(panel_row(
                                    "rp-menu-git-publish",
                                    LucideIconName::FileText,
                                    crate::i18n::t(
                                        "Git Publish (Commit / PR)",
                                        "Publicar en Git (Commit / PR)",
                                    )
                                    .into(),
                                    None,
                                    false,
                                    std::rc::Rc::new(move |window, cx| {
                                        v13.update(cx, |this, cx| {
                                            this.open_git_publish_modal(window, cx);
                                        });
                                    }),
                                ))
                            })
                            .when_some(clear_thread.filter(|_| !simple_mode), |col, id| {
                                col.child(panel_row(
                                    "rp-menu-clear-chat",
                                    LucideIconName::Trash,
                                    crate::i18n::t(
                                        "Clear conversation",
                                        "Vaciar conversación",
                                    )
                                    .into(),
                                    None,
                                    false,
                                    std::rc::Rc::new(move |window, cx| {
                                        clear_view.update(cx, |this, cx| {
                                            if !this.simple_mode
                                                && this.timeline_selection.is_empty()
                                            {
                                                this.confirm_history_edit(
                                                    id,
                                                    chat_history::HistoryTarget::Conversation,
                                                    window,
                                                    cx,
                                                );
                                            }
                                        });
                                    }),
                                ))
                            })
                            .when(has_turns, |col| {
                                col.child(panel_row(
                                    "rp-menu-split-fork",
                                    LucideIconName::Copy,
                                    crate::i18n::t(
                                        "Split view (Fork)",
                                        "Vista dividida (Bifurcar)",
                                    )
                                    .into(),
                                    None,
                                    is_split,
                                    std::rc::Rc::new(move |_, cx| {
                                        v8.update(cx, |this, cx| {
                                            this.fork_active_thread(cx);
                                        });
                                    }),
                                ))
                            })
                            .when(disp.dev_panels_and_bugs, |col| {
                                col.child(panel_row(
                                    "rp-menu-wt-toggle",
                                    LucideIconName::FolderOpen,
                                    crate::i18n::t(
                                        "Isolate next chat (Worktree)",
                                        "Aislar próximo chat (Worktree)",
                                    )
                                    .into(),
                                    Some(if wt_isolate {
                                        "ON".into()
                                    } else {
                                        "OFF".into()
                                    }),
                                    wt_isolate,
                                    std::rc::Rc::new(move |_, cx| {
                                        v5.update(cx, |this, cx| {
                                            this.isolate_next_chat_worktree =
                                                !this.isolate_next_chat_worktree;
                                            this.save_workspace_snapshot();
                                            cx.notify();
                                        });
                                    }),
                                ))
                            })
                            .when_some(active_wt, |col, wt| {
                                let short_branch: String = wt
                                    .branch
                                    .strip_prefix("cockpit/")
                                    .unwrap_or(&wt.branch)
                                    .chars()
                                    .take(16)
                                    .collect();
                                col.child(panel_row(
                                    "rp-menu-wt-drawer",
                                    LucideIconName::FileText,
                                    format!("Worktree: {short_branch}"),
                                    Some("Diff/PR".into()),
                                    wt_drawer_open,
                                    std::rc::Rc::new(move |_, cx| {
                                        v6.update(cx, |this, cx| {
                                            this.worktree_diff_open = !this.worktree_diff_open;
                                            if this.worktree_diff_open {
                                                this.refresh_active_worktree_diff(cx);
                                            }
                                            cx.notify();
                                        });
                                    }),
                                ))
                            }),
                    )
                    .child(
                        Scrollbar::vertical(&menu_scroll_bar)
                            .id("header-panel-menu-scrollbar"),
                    ),
            )
    }
}
