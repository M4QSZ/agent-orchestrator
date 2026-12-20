//! Panel derecho de herramientas y selector de vistas (estilo tarjeta flotante unificada).

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_right_panel_menu(
        &self,
        is_fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let pm = cx.theme().muted_foreground;
        let pfg = cx.theme().foreground;
        let active_dot = gpui::Hsla { alpha: 0.85, ..pfg };

        let thread = self.active_thread_ref();
        let hub_active = self.project_hub_dir.is_some();
        let active_wt = thread.and_then(|t| t.worktree.as_ref()).cloned();
        let media_count = thread.map(|t| t.cached_images.len()).unwrap_or(0);
        let user_turns = thread
            .map(|t| t.turns.iter().filter(|tu| tu.is_user).count())
            .unwrap_or(0);
        let has_turns = thread.is_some_and(|t| !t.turns.is_empty());
        let clear_thread = thread
            .filter(|t| {
                has_turns
                    && !hub_active
                    && !t.is_trashed()
                    && self.timeline_selection.is_empty()
            })
            .map(|t| t.id);
        let is_split = self.split_thread.is_some();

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
        let subagent_active = self.subagent_view.is_some();
        let account_active = !self.right_panel_changes_open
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
        let disp = self.space_display();
        let timeline_open = disp.timeline_and_projects && self.chat_timeline_open;
        let wt_isolate = self.isolate_next_chat_worktree;
        let wt_drawer_open = self.worktree_diff_open;
        let cloud_no_mcp = self.cloud_no_mcp;
        let simple_mode = self.simple_mode;

        let view = cx.entity().clone();
        let v1 = view.clone();
        let v2 = view.clone();
        let clear_view = view.clone();
        let v3 = view.clone();
        let v4 = view.clone();
        let v5 = view.clone();
        let v6 = view.clone();
        let v7 = view.clone();
        let v8 = view.clone();
        let v9 = view.clone();
        let studio_view = view.clone();
        let v10 = view.clone();
        let v12 = view.clone();
        let v13 = view.clone();
        let v14 = view.clone();
        let v15 = view.clone();
        let v_cloud = view.clone();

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
                .when(is_on, |d| d.bg(pal.row_active))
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
                                    r.child(menu_pill_badge(b, badge_active, false, is_dark, pfg, pm))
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
            .size_full()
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
                    .border_b_1()
                    .border_color(theme_pal.hairline)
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
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(crate::i18n::t(
                                        "Panels & tools",
                                        "Paneles y herramientas",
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
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        v_flex()
                            .id("header-panel-menu-scroll")
                            .track_scroll(&menu_scroll)
                            .size_full()
                            .overflow_y_scroll()
                            .px_2p5()
                            .py_2()
                            .gap(ui_px(2.))
                            .child(menu_section_header(
                                crate::i18n::t("PANELS & VIEWS", "PANELES Y VISTAS"),
                                pm,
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
                                            this.subagent_view = None;
                                            this.right_panel_menu_open = false;
                                            this.right_panel_changes_open = false;
                                            this.right_panel_roblox_open = false;
                                            this.right_panel_terminal_open = false;
                                            this.right_panel_preview_open = false;
                                            this.right_panel_media_open = true;
                                            this.right_panel_open = true;
                                            this.right_panel_tab_seq =
                                                this.right_panel_tab_seq.wrapping_add(1);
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
                                            this.right_panel_menu_open = false;
                                            this.right_panel_changes_open = false;
                                            this.right_panel_media_open = false;
                                            this.right_panel_roblox_open = false;
                                            this.right_panel_terminal_open = false;
                                            this.right_panel_preview_open = false;
                                            this.subagent_view = Some(sid);
                                            this.right_panel_open = true;
                                            this.right_panel_tab_seq =
                                                this.right_panel_tab_seq.wrapping_add(1);
                                            cx.notify();
                                        });
                                    }),
                                ))
                            })
                            .child(panel_row(
                                "rp-menu-account",
                                LucideIconName::User,
                                crate::i18n::t("Account & quotas", "Cuenta y cuotas").into(),
                                None,
                                account_active,
                                std::rc::Rc::new(move |_, cx| {
                                    v4.update(cx, |this, cx| {
                                        this.subagent_view = None;
                                        this.right_panel_menu_open = false;
                                        this.right_panel_changes_open = false;
                                        this.right_panel_media_open = false;
                                        this.right_panel_roblox_open = false;
                                        this.right_panel_terminal_open = false;
                                        this.right_panel_preview_open = false;
                                        this.right_panel_open = true;
                                        this.right_panel_tab_seq =
                                            this.right_panel_tab_seq.wrapping_add(1);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(menu_divider(is_dark))
                            .child(menu_section_header(
                                crate::i18n::t("TOOLS", "HERRAMIENTAS"),
                                pm,
                            ))
                            .child(panel_row(
                                "rp-menu-triage-inbox",
                                LucideIconName::List,
                                crate::i18n::t("Triage Inbox", "Bandeja Triage (Inbox)").into(),
                                None,
                                false,
                                std::rc::Rc::new(move |_, cx| {
                                    v10.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::TriageInbox);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(panel_row(
                                "rp-menu-blind-compare",
                                LucideIconName::Zap,
                                crate::i18n::t("Blind A/B comparison", "Comparativa A/B ciega")
                                    .into(),
                                None,
                                false,
                                std::rc::Rc::new(move |window, cx| {
                                    v12.update(cx, |this, cx| {
                                        this.open_blind_compare_modal("", window, cx);
                                    });
                                }),
                            ))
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
                            .child(menu_divider(is_dark))
                            .child(menu_section_header(
                                crate::i18n::t("WORKSPACE", "ESPACIO DE TRABAJO"),
                                pm,
                            ))
                            .child(panel_row(
                                "rp-menu-fullscreen",
                                if is_fullscreen {
                                    LucideIconName::Minimize2
                                } else {
                                    LucideIconName::Maximize2
                                },
                                if is_fullscreen {
                                    crate::i18n::t(
                                        "Exit full screen",
                                        "Salir de pantalla completa",
                                    )
                                    .into()
                                } else {
                                    crate::i18n::t("Full screen", "Pantalla completa").into()
                                },
                                Some(if is_fullscreen {
                                    "ON".into()
                                } else {
                                    "F11".into()
                                }),
                                is_fullscreen,
                                std::rc::Rc::new(move |window, _| {
                                    window.toggle_fullscreen();
                                }),
                            ))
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
                                    "rp-menu-cloud-no-mcp",
                                    LucideIconName::Globe,
                                    crate::i18n::t(
                                        "Work in cloud (no MCP)",
                                        "Trabajar en la nube (sin MCP)",
                                    )
                                    .into(),
                                    Some(if cloud_no_mcp {
                                        "ON".into()
                                    } else {
                                        "OFF".into()
                                    }),
                                    cloud_no_mcp,
                                    std::rc::Rc::new(move |_, cx| {
                                        v_cloud.update(cx, |this, cx| {
                                            this.cloud_no_mcp = !this.cloud_no_mcp;
                                            cx.notify();
                                        });
                                    }),
                                ))
                                .child(panel_row(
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
