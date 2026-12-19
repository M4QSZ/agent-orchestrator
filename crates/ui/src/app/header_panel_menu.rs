//! Menú desplegable de paneles derechos y vistas auxiliares en la barra superior.

use crate::readability::ui_px;
use super::*;

pub(in crate::app) struct HeaderPanelMenuCtx {
    pub(in crate::app) view: Entity<AgentCockpitApp>,
    pub(in crate::app) active_wt: Option<orchestrator_runtime::worktree::WorktreeInfo>,
    pub(in crate::app) latest_subagent_id: Option<String>,
    pub(in crate::app) changes_active: bool,
    pub(in crate::app) media_active: bool,
    pub(in crate::app) media_count: usize,
    pub(in crate::app) show_roblox_explorer: bool,
    pub(in crate::app) files_active: bool,
    pub(in crate::app) roblox_active: bool,
    pub(in crate::app) roblox_studio_live: bool,
    pub(in crate::app) terminal_active: bool,
    pub(in crate::app) preview_active: bool,
    pub(in crate::app) subagent_active: bool,
    pub(in crate::app) subagent_count: usize,
    pub(in crate::app) account_active: bool,
    pub(in crate::app) timeline_open: bool,
    pub(in crate::app) user_turns: usize,
    pub(in crate::app) clear_thread: Option<ThreadId>,
    pub(in crate::app) has_turns: bool,
    pub(in crate::app) is_split: bool,
    pub(in crate::app) wt_isolate: bool,
    pub(in crate::app) wt_drawer_open: bool,
    pub(in crate::app) cloud_no_mcp: bool,
    pub(in crate::app) menu_scroll: ScrollHandle,
    pub(in crate::app) is_fullscreen: bool,
    pub(in crate::app) simple_mode: bool,
}

pub(in crate::app) fn attach_header_panel_menu(
    popover: Popover,
    ctx: HeaderPanelMenuCtx,
) -> Popover {
    let HeaderPanelMenuCtx {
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
        cloud_no_mcp,
        menu_scroll,
        is_fullscreen,
        simple_mode,
    } = ctx;
    popover.content(move |_, window, pop_cx| {
                                    let dark_now = pop_cx.theme().is_dark();
                                    let pal = floating_palette(dark_now);
                                    let pm = pop_cx.theme().muted_foreground;
                                    let pfg = pop_cx.theme().foreground;
                                    let active_dot = gpui::Hsla { alpha: 0.85, ..pfg };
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
                                    let wt_info = active_wt.clone();
                                    let sub_pick_id = latest_subagent_id.clone();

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
                                            .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                                on_pick(window, cx);
                                                pop.dismiss(window, cx);
                                            }))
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
                                                                Icon::empty().data(todo_trash_modals::TRASH_ICON_SVG).size(ui_px(13.)).text_color(pm)
                                                            } else if id == "rp-menu-roblox-explorer" {
                                                                Icon::empty().path("bridges/roblox.svg").size(ui_px(13.)).text_color(if is_on { pfg } else { pm })
                                                            } else {
                                                                Icon::new(icon).size(ui_px(13.)).text_color(if is_on { pfg } else { pm })
                                                            })
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .truncate()
                                                                    .text_xs()
                                                                    .font_weight(if is_on { gpui::FontWeight::MEDIUM } else { gpui::FontWeight::NORMAL })
                                                                    .text_color(if is_on { pfg } else { gpui::Hsla { alpha: 0.9, ..pfg } })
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
                                                                r.child(menu_pill_badge(b, badge_active, false, dark_now, pfg, pm))
                                                            })
                                                            .when(is_on, |r| {
                                                                r.child(div().size(ui_px(5.)).rounded_full().bg(active_dot))
                                                            }),
                                                    ),
                                            )
                                    };

                                    let menu_scroll_bar = menu_scroll.clone();
                                    let pop_w = clamped_popover_w(POPOVER_MENU_W, window);
                                    let pop_max_h = clamped_popover_max_h(POPOVER_MENU_MAX_H + 80., window);
                                    let scroll_hint_border = if dark_now { rgba(0xffffff18) } else { rgba(0x00000014) };

                                    v_flex()
                                        .w(pop_w)
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .child(
                                                    v_flex()
                                                        .id("header-panel-menu-scroll")
                                                        .track_scroll(&menu_scroll)
                                                        .w_full()
                                                        .max_h(pop_max_h)
                                                        .overflow_y_scroll()
                                                        .pr(ui_px(10.))
                                                        .gap(ui_px(2.))
                                                        .child(menu_section_header(crate::i18n::t("PANELS & VIEWS", "PANELES Y VISTAS"), pm))
                                        .child(panel_row(
                                            "rp-menu-preview",
                                            LucideIconName::Monitor,
                                            crate::i18n::t("Built-in browser", "Navegador interno").into(),
                                            Some(if preview_active { "ON".into() } else { "Web".into() }),
                                            preview_active,
                                            std::rc::Rc::new(move |_, cx| {
                                                v15.update(cx, |this, cx| this.open_preview_panel(cx));
                                            }),
                                        ))
                                        .child(panel_row(
                                            "rp-menu-diff",
                                            LucideIconName::FileText,
                                            crate::i18n::t("Code review (Diff)", "Revisión de código (Diff)").into(),
                                            None,
                                            changes_active,
                                            std::rc::Rc::new(move |_, cx| {
                                                v1.update(cx, |this, cx| this.open_changes_diff(cx));
                                            }),
                                        ))
                                        .when(!simple_mode, |col| {
                                            col.child(panel_row(
                                                "rp-menu-terminal",
                                                LucideIconName::Terminal,
                                                crate::i18n::t("Interactive terminal", "Terminal interactivo").into(),
                                                None,
                                                terminal_active,
                                                std::rc::Rc::new(move |_, cx| {
                                                    v14.update(cx, |this, cx| this.open_terminal_panel(cx));
                                                }),
                                            ))
                                        })
                                        .when(!simple_mode, |col| col.child(panel_row(
                                            "rp-menu-timeline",
                                            LucideIconName::List,
                                            crate::i18n::t("Timeline", "Línea temporal").into(),
                                            (user_turns > 0).then(|| user_turns.to_string()),
                                            timeline_open,
                                            std::rc::Rc::new(move |_, cx| {
                                                v2.update(cx, |this, cx| {
                                                    if this.simple_mode { return; }
                                                    this.reset_timeline_selection();
                                                    this.chat_timeline_open = !this.chat_timeline_open;
                                                    cx.notify();
                                                });
                                            }),
                                        )))
                                        .when_some(clear_thread.filter(|_| !simple_mode), |col, id| {
                                            col.child(panel_row(
                                                "rp-menu-clear-chat",
                                                LucideIconName::Trash,
                                                crate::i18n::t("Clear conversation", "Vaciar conversación").into(),
                                                None,
                                                false,
                                                std::rc::Rc::new(move |window, cx| {
                                                    clear_view.update(cx, |this, cx| {
                                                        if !this.simple_mode && this.timeline_selection.is_empty() {
                                                            this.confirm_history_edit(id, chat_history::HistoryTarget::Conversation, window, cx);
                                                        }
                                                    });
                                                }),
                                            ))
                                        })
                                        .when(show_roblox_explorer, |col| {
                                            col.child(panel_row(
                                                "rp-menu-files",
                                                LucideIconName::FolderOpen,
                                                crate::i18n::t("File explorer", "Explorador de archivos").into(),
                                                None,
                                                files_active,
                                                std::rc::Rc::new(move |_, cx| {
                                                    v9.update(cx, |this, cx| {
                                                        this.toggle_explorer_panel(roblox_explorer_view::ExplorerMode::Files, cx);
                                                    });
                                                }),
                                            ))
                                            .child(panel_row(
                                                "rp-menu-roblox-explorer",
                                                LucideIconName::Gamepad2,
                                                "Roblox Studio".into(),
                                                roblox_studio_live.then(|| "LIVE".into()),
                                                roblox_active,
                                                std::rc::Rc::new(move |_, cx| {
                                                    studio_view.update(cx, |this, cx| {
                                                        this.toggle_explorer_panel(roblox_explorer_view::ExplorerMode::Roblox, cx);
                                                    });
                                                }),
                                            ))
                                        })
                                        .when(media_count > 0, |col| {
                                            col.child(panel_row(
                                                "rp-menu-media",
                                                LucideIconName::Image,
                                                crate::i18n::t("Screenshots & images", "Capturas e imágenes").into(),
                                                Some(media_count.to_string()),
                                                media_active,
                                                std::rc::Rc::new(move |_, cx| {
                                                    v3.update(cx, |this, cx| {
                                                        if this.right_panel_open && this.right_panel_media_open {
                                                            this.right_panel_media_open = false;
                                                            this.right_panel_open = false;
                                                        } else {
                                                            this.subagent_view = None;
                                                            this.right_panel_changes_open = false;
                                                            this.right_panel_roblox_open = false;
                                                            this.right_panel_terminal_open = false;
                                                            this.right_panel_preview_open = false;
                                                            this.right_panel_media_open = true;
                                                            this.right_panel_open = true;
                                                            if let Some(tid) = this.active_thread {
                                                                this.ensure_thread_images_indexed_async(tid, cx);
                                                            }
                                                        }
                                                        cx.notify();
                                                    });
                                                }),
                                            ))
                                        })
                                        .when_some(sub_pick_id, |col, sid| {
                                            col.child(panel_row(
                                                "rp-menu-subagents",
                                                LucideIconName::Bot,
                                                crate::i18n::t("Live subagents", "Subagentes en vivo").into(),
                                                Some(subagent_count.to_string()),
                                                subagent_active,
                                                std::rc::Rc::new(move |_, cx| {
                                                    let sid = sid.clone();
                                                    v7.update(cx, |this, cx| {
                                                        if this.right_panel_open && this.subagent_view.is_some() {
                                                            this.subagent_view = None;
                                                            this.right_panel_open = false;
                                                        } else {
                                                            this.right_panel_changes_open = false;
                                                            this.right_panel_media_open = false;
                                                            this.right_panel_roblox_open = false;
                                                            this.right_panel_terminal_open = false;
                                                            this.right_panel_preview_open = false;
                                                            this.subagent_view = Some(sid);
                                                            this.right_panel_open = true;
                                                        }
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
                                                    if this.right_panel_open && !this.right_panel_changes_open && !this.right_panel_media_open && !this.right_panel_roblox_open && !this.right_panel_terminal_open && !this.right_panel_preview_open && this.subagent_view.is_none() {
                                                        this.right_panel_open = false;
                                                    } else {
                                                        this.subagent_view = None;
                                                        this.right_panel_changes_open = false;
                                                        this.right_panel_media_open = false;
                                                        this.right_panel_roblox_open = false;
                                                        this.right_panel_terminal_open = false;
                                                        this.right_panel_preview_open = false;
                                                        this.right_panel_open = true;
                                                    }
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_divider(dark_now))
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
                                            crate::i18n::t("Blind A/B comparison", "Comparativa A/B ciega").into(),
                                            None,
                                            false,
                                            std::rc::Rc::new(move |window, cx| {
                                                v12.update(cx, |this, cx| {
                                                    this.open_blind_compare_modal("", window, cx);
                                                });
                                            }),
                                        ))
                                        .child(panel_row(
                                            "rp-menu-git-publish",
                                            LucideIconName::FileText,
                                            crate::i18n::t("Git Publish (Commit / PR)", "Publicar en Git (Commit / PR)").into(),
                                            None,
                                            false,
                                            std::rc::Rc::new(move |window, cx| {
                                                v13.update(cx, |this, cx| {
                                                    this.open_git_publish_modal(window, cx);
                                                });
                                            }),
                                        ))
                                        .child(menu_divider(dark_now))
                                        .child(panel_row(
                                            "rp-menu-fullscreen",
                                            if is_fullscreen {
                                                LucideIconName::Minimize2
                                            } else {
                                                LucideIconName::Maximize2
                                            },
                                            if is_fullscreen {
                                                crate::i18n::t("Exit full screen", "Salir de pantalla completa").into()
                                            } else {
                                                crate::i18n::t("Full screen", "Pantalla completa").into()
                                            },
                                            Some(if is_fullscreen { "ON".into() } else { "F11".into() }),
                                            is_fullscreen,
                                            std::rc::Rc::new(move |window, _| {
                                                window.toggle_fullscreen();
                                            }),
                                        ))
                                        .when(has_turns, |col| {
                                            col.child(panel_row(
                                                "rp-menu-split-fork",
                                                LucideIconName::Copy,
                                                crate::i18n::t("Split view (Fork)", "Vista dividida (Bifurcar)").into(),
                                                None,
                                                is_split,
                                                std::rc::Rc::new(move |_, cx| {
                                                    v8.update(cx, |this, cx| {
                                                        this.fork_active_thread(cx);
                                                    });
                                                }),
                                            ))
                                        })
                                        .child(panel_row(
                                            "rp-menu-cloud-no-mcp",
                                            LucideIconName::Globe,
                                            crate::i18n::t("Work in cloud (no MCP)", "Trabajar en la nube (sin MCP)").into(),
                                            Some(if cloud_no_mcp { "ON".into() } else { "OFF".into() }),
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
                                            crate::i18n::t("Isolate next chat (Worktree)", "Aislar próximo chat (Worktree)").into(),
                                            Some(if wt_isolate { "ON".into() } else { "OFF".into() }),
                                            wt_isolate,
                                            std::rc::Rc::new(move |_, cx| {
                                                v5.update(cx, |this, cx| {
                                                    this.isolate_next_chat_worktree = !this.isolate_next_chat_worktree;
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .when_some(wt_info, |col, wt| {
                                            let short_branch: String = wt.branch.strip_prefix("cockpit/").unwrap_or(&wt.branch).chars().take(16).collect();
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
                                                        .id("header-panel-menu-scrollbar")
                                                        .mode(ScrollbarMode::Always),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .pt(ui_px(4.))
                                                .mt(ui_px(2.))
                                                .border_t_1()
                                                .border_color(scroll_hint_border)
                                                .items_center()
                                                .justify_center()
                                                .gap_1()
                                                .child(
                                                    Icon::new(LucideIconName::ChevronDown)
                                                        .size(ui_px(10.))
                                                        .text_color(pm),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(9.5))
                                                        .text_color(pm)
                                                        .child(crate::i18n::t(
                                                            "Scroll for more options",
                                                            "Desliza para más opciones",
                                                        )),
                                                ),
                                        )
                                        .map(|el| crate::theme::motion::dialog(el, "header-panel-menu-in"))
    })
}
