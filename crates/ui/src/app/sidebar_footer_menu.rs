//! Contenido desplegable del menú de cuenta, modo y herramientas del pie de barra lateral.

use super::*;

pub(in crate::app) struct SidebarFooterMenuCtx {
    pub(in crate::app) view: Entity<AgentCockpitApp>,
    pub(in crate::app) menu_scroll: ScrollHandle,
    pub(in crate::app) profile_name: String,
    pub(in crate::app) profile_subtitle: String,
    pub(in crate::app) profile_initial: String,
    pub(in crate::app) profile_avatar_path: Option<PathBuf>,
    pub(in crate::app) avatar_rev: usize,
    pub(in crate::app) simple_mode_now: bool,
    pub(in crate::app) pc_ctrl_now: bool,
    pub(in crate::app) bridges_on: usize,
    pub(in crate::app) skills_count: usize,
    pub(in crate::app) bug_count: usize,
    pub(in crate::app) has_threads: bool,
    pub(in crate::app) vpn_app_on: bool,
    pub(in crate::app) theme_short_name: &'static str,
    pub(in crate::app) is_fullscreen: bool,
    pub(in crate::app) self_repo: Option<PathBuf>,
    pub(in crate::app) in_self_repo: bool,
}

pub(in crate::app) fn attach_sidebar_footer_menu(
    popover: Popover,
    ctx: SidebarFooterMenuCtx,
) -> Popover {
    let SidebarFooterMenuCtx {
        view,
        menu_scroll,
        profile_name,
        profile_subtitle,
        profile_initial,
        profile_avatar_path,
        avatar_rev,
        simple_mode_now,
        pc_ctrl_now,
        bridges_on,
        skills_count,
        bug_count,
        has_threads,
        vpn_app_on,
        theme_short_name,
        is_fullscreen,
        self_repo,
        in_self_repo,
    } = ctx;
    popover.content(move |_, _, pop_cx| {
        let pm = pop_cx.theme().muted_foreground;
        let pfg = pop_cx.theme().foreground;
        let dark_now = pop_cx.theme().is_dark();
        let pal = floating_palette(dark_now);
        let row_hover = pal.row_hover;
        let sep_col = pal.hairline;

        let menu_item = |id: &'static str,
                         icon: LucideIconName,
                         label: String,
                         badge: String,
                         on_pick: std::rc::Rc<dyn Fn(&mut Window, &mut gpui::App)>| {
            let is_active_badge = badge == "ON" || badge.ends_with(" ON") || badge == "Activa";
            div()
                .id(id)
                .w_full()
                .px_2p5()
                .py(px(6.5))
                .rounded(px(9.))
                .cursor_pointer()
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
                        .gap_2()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .child(
                                    Icon::new(icon)
                                        .size(px(13.))
                                        .text_color(pm),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::NORMAL)
                                        .text_color(gpui::Hsla { alpha: 0.9, ..pfg })
                                        .truncate()
                                        .child(label),
                                ),
                        )
                        .when(!badge.is_empty(), |r| {
                            r.child(menu_pill_badge(badge, is_active_badge, true, dark_now, pfg, pm))
                        }),
                )
        };

        let v_profile = view.clone();
        let v_simple = view.clone();
        let v_onboard = view.clone();
        let v_pc_menu = view.clone();
        let v_acc = view.clone();
        let v_use = view.clone();
        let v_bench = view.clone();
        let v_eq = view.clone();
        let v_dir = view.clone();
        let v_self_dir = view.clone();
        let self_repo_for_menu = self_repo.clone();
        let v_br = view.clone();
        let v_sk = view.clone();
        let v_md = view.clone();
        let v_imp = view.clone();
        let v_vpn = view.clone();
        let v_bug = view.clone();
        let v_theme_modal = view.clone();
        let v_theme_flip = view.clone();
        let v_clr = view.clone();
        let v_quit = view.clone();
        let v_cmd = view.clone();
        let v_help = view.clone();

        v_flex()
            .w(px(292.))
            .gap(px(4.))
            .child(
                div()
                    .id("opt-profile-card")
                    .w_full()
                    .rounded(px(10.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                        v_profile.update(cx, |this, cx| {
                            this.open_profile_modal(window, cx);
                        });
                        pop.dismiss(window, cx);
                    }))
                    .child(sidebar_footer::render_footer_menu_chrome_top(
                        avatar_rev,
                        profile_avatar_path.clone(),
                        profile_initial.clone(),
                        profile_name.clone(),
                        profile_subtitle.clone(),
                        dark_now,
                        pfg,
                        pm,
                    )),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .max_h(px(460.))
                    .child(
                        div()
                            .id("sidebar-opt-scroll")
                            .track_scroll(&menu_scroll)
                            .w_full()
                            .max_h(px(460.))
                            .pr_2p5()
                            .overflow_y_scroll()
                            .child(
                                v_flex()
                                    .w_full()
                                    .gap(px(2.))
                                    // ── 1. MODO Y CUENTA ──────────────────────────────────────
                                    .child(menu_section_header("MODO Y CUENTA", pm))
                                    .child(menu_item(
                                        "opt-simple-mode",
                                        LucideIconName::Sparkles,
                                        "Modo sencillo (uso diario)".into(),
                                        if simple_mode_now { "ON".into() } else { "OFF".into() },
                                        std::rc::Rc::new(move |_, cx| {
                                            v_simple.update(cx, |this, cx| {
                                                this.set_simple_mode(!this.simple_mode, cx);
                                            });
                                        }),
                                    ))
                                    .child(menu_item(
                                        "opt-accounts",
                                        LucideIconName::LogIn,
                                        if simple_mode_now {
                                            "Cuentas (Google, ChatGPT, Claude)".into()
                                        } else {
                                            "Cuentas (Claude, Codex, AGY)".into()
                                        },
                                        "".into(),
                                        std::rc::Rc::new(move |_, cx| {
                                            v_acc.update(cx, |this, cx| {
                                                this.active_modal = Some(ActiveModal::Accounts);
                                                this.refresh_all_accounts_telemetry(cx);
                                                cx.notify();
                                            });
                                        }),
                                    ))
                                    .when(!simple_mode_now, |c| {
                                        c.child(menu_item(
                                            "opt-usage",
                                            LucideIconName::Zap,
                                            "Usos y límites".into(),
                                            "".into(),
                                            std::rc::Rc::new(move |_, cx| {
                                                v_use.update(cx, |this, cx| {
                                                    this.active_modal = Some(ActiveModal::Usage);
                                                    this.refresh_all_accounts_telemetry(cx);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-benchmarks",
                                            LucideIconName::Sparkles,
                                            "Benchmarks y comparativa".into(),
                                            "".into(),
                                            std::rc::Rc::new(move |_, cx| {
                                                v_bench.update(cx, |this, cx| {
                                                    this.active_modal = Some(ActiveModal::Benchmarks);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                    })
                                    .child(menu_item(
                                        "opt-onboarding",
                                        LucideIconName::SlidersHorizontal,
                                        "Asistente inicial (conectar IA)".into(),
                                        "".into(),
                                        std::rc::Rc::new(move |_, cx| {
                                            v_onboard.update(cx, |this, cx| {
                                                this.onboarding_notice = None;
                                                this.active_modal = Some(ActiveModal::Onboarding);
                                                this.refresh_all_accounts_telemetry(cx);
                                                cx.notify();
                                            });
                                        }),
                                    ))
                                    // ── 2. TRABAJO Y CONEXIONES ───────────────────────────────
                                    .child(div().my_1().mx_1().h(px(1.)).bg(sep_col))
                                    .child(menu_section_header(
                                        if simple_mode_now { "CONEXIONES" } else { "TRABAJO Y CONEXIONES" },
                                        pm,
                                    ))
                                    .when(simple_mode_now, |c| {
                                        c.child(menu_item(
                                            "opt-pc-help",
                                            LucideIconName::Monitor,
                                            "Ayuda en pantalla (Control PC)".into(),
                                            if pc_ctrl_now { "ON".into() } else { "OFF".into() },
                                            std::rc::Rc::new(move |_, cx| {
                                                v_pc_menu.update(cx, |this, cx| {
                                                    this.pc_control = !this.pc_control;
                                                    let _ = bridges::save_state_with_pc(&this.bridge_state, this.pc_control);
                                                    let pc_now = this.pc_control;
                                                    cx.background_spawn(async move {
                                                        let _ = bridges::sync_to_antigravity(pc_now);
                                                    })
                                                    .detach();
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                    })
                                    .child(menu_item(
                                        "opt-remote-qr",
                                        LucideIconName::Monitor,
                                        "Equipos y QR para teléfono".into(),
                                        "".into(),
                                        std::rc::Rc::new(move |_, cx| {
                                            v_eq.update(cx, |this, cx| {
                                                this.open_equipos(remote_view::EquiposTab::Local, cx);
                                            });
                                        }),
                                    ))
                                    .when(!simple_mode_now, |c| {
                                        c.child(menu_item(
                                            "opt-workdir",
                                            LucideIconName::FolderOpen,
                                            "Cambiar carpeta de trabajo".into(),
                                            "".into(),
                                            std::rc::Rc::new(move |_, cx| {
                                                v_dir.update(cx, |this, cx| this.pick_working_dir(cx));
                                            }),
                                        ))
                                        .when_some(self_repo_for_menu.clone(), |c, repo| {
                                            let repo_pick = repo;
                                            c.child(menu_item(
                                                "opt-self-repo",
                                                LucideIconName::Wrench,
                                                "Editar esta app (Carpeta Cockpit)".into(),
                                                if in_self_repo {
                                                    "Activa".into()
                                                } else {
                                                    "Abrir repo".into()
                                                },
                                                std::rc::Rc::new(move |_, cx| {
                                                    let target = repo_pick.clone();
                                                    v_self_dir.update(cx, |this, cx| {
                                                        this.ensure_project_open(&target);
                                                        this.working_dir = target.clone();
                                                        if let Some(t) = this.active_thread_mut() {
                                                            let old_dir = t.working_dir.clone();
                                                            let tid_s = t.id.to_string();
                                                            if old_dir != target {
                                                                let _ = orchestrator_runtime::long_run::move_run(&old_dir, &target, &tid_s);
                                                            }
                                                            t.working_dir = target;
                                                        }
                                                        this.refresh_workspace_entries(cx);
                                                        this.save_workspace_snapshot();
                                                        cx.notify();
                                                    });
                                                }),
                                            ))
                                        })
                                        .child(menu_item(
                                            "opt-bridges",
                                            LucideIconName::Plug,
                                            "Puentes MCP y PC".into(),
                                            if bridges_on > 0 {
                                                format!("{bridges_on} ON")
                                            } else {
                                                "OFF".into()
                                            },
                                            std::rc::Rc::new(move |_, cx| {
                                                v_br.update(cx, |this, cx| {
                                                    this.active_modal = Some(ActiveModal::Bridges);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-skills",
                                            LucideIconName::Sparkles,
                                            "Skills (/comandos)".into(),
                                            format!("{skills_count}"),
                                            std::rc::Rc::new(move |_, cx| {
                                                v_sk.update(cx, |this, cx| {
                                                    this.skills = skills::discover_skills(&this.working_dir);
                                                    this.active_modal = Some(ActiveModal::Skills);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-models",
                                            LucideIconName::SlidersHorizontal,
                                            "Modelos personalizados".into(),
                                            "".into(),
                                            std::rc::Rc::new(move |_, cx| {
                                                v_md.update(cx, |this, cx| {
                                                    this.active_modal = Some(ActiveModal::Models);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-import-chats",
                                            LucideIconName::Clock,
                                            "Traer chats existentes".into(),
                                            "".into(),
                                            std::rc::Rc::new(move |_, cx| {
                                                v_imp.update(cx, |this, cx| this.open_import_history(cx));
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-cmd-queue",
                                            LucideIconName::SquareTerminal,
                                            "Cola de comandos".into(),
                                            "".into(),
                                            std::rc::Rc::new(move |window, cx| {
                                                v_cmd.update(cx, |this, cx| {
                                                    this.show_command_queue(cx);
                                                    let _ = window;
                                                });
                                            }),
                                        ))
                                    })
                                    // ── 3. APARIENCIA Y SISTEMA ───────────────────────────────
                                    .child(div().my_1().mx_1().h(px(1.)).bg(sep_col))
                                    .child(menu_section_header("APARIENCIA Y SISTEMA", pm))
                                    .child(menu_item(
                                        "opt-appearance",
                                        LucideIconName::SlidersHorizontal,
                                        "Apariencia y paletas".into(),
                                        theme_short_name.into(),
                                        std::rc::Rc::new(move |_, cx| {
                                            v_theme_modal.update(cx, |this, cx| {
                                                this.active_modal = Some(ActiveModal::Appearance);
                                                cx.notify();
                                            });
                                        }),
                                    ))
                                    .child(menu_item(
                                        "opt-theme-flip",
                                        if dark_now {
                                            LucideIconName::Sun
                                        } else {
                                            LucideIconName::Moon
                                        },
                                        if dark_now {
                                            "Cambiar a claro (Paper)".into()
                                        } else {
                                            "Cambiar a oscuro (Graphite)".into()
                                        },
                                        "".into(),
                                        std::rc::Rc::new(move |window, cx| {
                                            v_theme_flip.update(cx, |this, cx| {
                                                this.toggle_quick_light_dark(window, cx);
                                            });
                                        }),
                                    ))
                                    .child(menu_item(
                                        "opt-fullscreen",
                                        if is_fullscreen {
                                            LucideIconName::Minimize
                                        } else {
                                            LucideIconName::Maximize
                                        },
                                        if is_fullscreen {
                                            "Salir de pantalla completa".into()
                                        } else {
                                            "Pantalla completa".into()
                                        },
                                        if is_fullscreen { "ON".into() } else { "F11".into() },
                                        std::rc::Rc::new(move |window, _| {
                                            window.toggle_fullscreen();
                                        }),
                                    ))
                                    .when(!simple_mode_now, |c| {
                                        c.child(menu_item(
                                            "opt-vpn",
                                            if vpn_app_on {
                                                LucideIconName::ShieldCheck
                                            } else {
                                                LucideIconName::ShieldOff
                                            },
                                            "Proton VPN Solo App".into(),
                                            if vpn_app_on { "ON".into() } else { "OFF".into() },
                                            std::rc::Rc::new(move |_, cx| {
                                                v_vpn.update(cx, |this, _| {
                                                    if vpn_app_on {
                                                        this.orchestrator.vpn_disconnect();
                                                    } else {
                                                        this.orchestrator.vpn_connect(None);
                                                    }
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-bug-report",
                                            LucideIconName::Bug,
                                            "Errores técnicos".into(),
                                            if bug_count > 0 {
                                                format!("{bug_count}")
                                            } else {
                                                "0".into()
                                            },
                                            std::rc::Rc::new(move |_, cx| {
                                                v_bug.update(cx, |this, cx| {
                                                    this.open_bug_detector(cx);
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-help",
                                            LucideIconName::Wrench,
                                            "Ayuda de Cockpit".into(),
                                            "".into(),
                                            std::rc::Rc::new(move |_, cx| {
                                                v_help.update(cx, |this, cx| {
                                                    this.command_result(orchestrator_runtime::slash::help(), cx);
                                                });
                                            }),
                                        ))
                                    })
                                    .when(has_threads, |c| {
                                        c.child(menu_item(
                                            "opt-clear-threads",
                                            LucideIconName::Delete,
                                            "Borrar todos los chats".into(),
                                            "".into(),
                                            std::rc::Rc::new(move |_, cx| {
                                                v_clr.update(cx, |this, cx| this.clear_all_threads(cx));
                                            }),
                                        ))
                                    })
                                    .child(menu_item(
                                        "opt-quit-app",
                                        LucideIconName::Close,
                                        "Salir completamente de Cockpit".into(),
                                        "Cerrar".into(),
                                        std::rc::Rc::new(move |_, cx| {
                                            v_quit.update(cx, |this, cx| {
                                                this.save_workspace_snapshot();
                                                #[cfg(target_os = "windows")]
                                                {
                                                    crate::tray::remove_tray_icon();
                                                    crate::tray::exit_completely();
                                                }
                                                cx.quit();
                                            });
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        Scrollbar::vertical(&menu_scroll)
                            .id("sidebar-opt-scrollbar")
                            .mode(ScrollbarMode::Always),
                    ),
            )
            .child(sidebar_footer::render_footer_menu_scroll_hint(sep_col, pm))
    })
}
