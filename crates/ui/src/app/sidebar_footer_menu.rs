//! Menú principal compacto del pie de barra lateral con grupos plegables y ajustes de sesión.

use super::*;

impl AgentCockpitApp {
    /// Menú de cuenta y ajustes abierto directamente sobre la barra lateral existente
    /// (ocultando el pie de perfil inferior para no duplicar avatar, nombre ni correo).
    pub(in crate::app) fn render_sidebar_menu_panel(
        &self,
        is_fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.render_account_menu_contents(is_fullscreen, None, cx)
    }

    /// Unified account & settings menu rendered both in the sidebar profile dropdown
    /// (`active_modal == None`) and inside every floating submenu/modal window's persistent
    /// left navigation rail (`active_modal == Some(current)`), so every option is 1 click away.
    pub(in crate::app) fn render_account_menu_contents(
        &self,
        is_fullscreen: bool,
        active_modal: Option<ActiveModal>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let in_modal = active_modal.is_some();
        let id_scope: usize = usize::from(in_modal);
        let view = cx.entity().clone();
        let menu_scroll = if in_modal {
            self.modal_menu_scroll.clone()
        } else {
            self.sidebar_menu_scroll.clone()
        };
        let (profile_name, profile_subtitle, profile_initial, profile_avatar_path) =
            self.resolved_user_identity();
        let avatar_rev = self.avatar_revision as usize;

        let pm = cx.theme().muted_foreground;
        let pfg = cx.theme().foreground;
        let primary = cx.theme().primary;
        let dark_now = cx.theme().is_dark();
        let pal = floating_palette(dark_now);
        let row_hover = pal.row_hover;
        let sep_col = pal.hairline;

        let (
            simple_mode_now,
            enter_newline_now,
            _pc_ctrl_now,
            caveman_now,
            lean_mcp_now,
            wt_isolate_now,
            game_mode_now,
            browser_now,
            is_claude_now,
            has_peer_now,
            peer_name_now,
            bridges_on,
            projects_count,
            skills_count,
            bug_count,
            has_threads,
            vpn_app_on,
            theme_short_name,
            ui_language,
            live_voice_active,
            self_repo,
            in_self_repo,
            open_sec,
        ) = {
            let app = self;
            let bridges = app.bridge_state.values().filter(|s| s.enabled).count()
                + app.custom_bridges.iter().filter(|c| c.enabled).count();
            let projects_n = app
                .open_projects
                .iter()
                .filter(|p| !is_general_chat_dir(p))
                .count();
            let repo = app.cockpit_repo_root.clone();
            let in_repo = repo.as_ref().is_some_and(|r| r == &app.working_dir);
            let peer_lbl = app
                .peers
                .peers
                .first()
                .map(|p| p.label.clone())
                .unwrap_or_else(|| {
                    crate::i18n::t("Remote device", "Equipo remoto").into()
                });
            (
                app.simple_mode,
                app.enter_starts_new_line,
                app.pc_control,
                app.caveman_mode,
                app.lean_mcp,
                app.isolate_next_chat_worktree,
                app.game_mode,
                app.browser,
                app.current_model().kind == AgentKind::ClaudeCode,
                !app.peers.peers.is_empty(),
                peer_lbl,
                bridges,
                projects_n,
                app.skills.len(),
                app.bug_logs.len(),
                !app.threads.is_empty(),
                app.vpn_info.state.is_protected(),
                app.theme_preset.spec().short_name,
                app.ui_language,
                app.live_voice.is_active(),
                repo,
                in_repo,
                app.sidebar_menu_section,
            )
        };

        let session_on_count = usize::from(caveman_now)
            + usize::from(lean_mcp_now)
            + usize::from(wt_isolate_now)
            + usize::from(game_mode_now)
            + usize::from(is_claude_now && browser_now);

        let todo_pending_count = self.todos.iter().filter(|i| !i.completed).count();
        let starred_count: usize = self
            .threads
            .iter()
            .filter(|t| !t.is_trashed())
            .flat_map(|t| t.turns.iter())
            .filter(|tu| !tu.is_user && tu.starred)
            .count();
        let trash_count = self.threads.iter().filter(|t| t.is_trashed()).count()
            + self.trashed_projects.len();
        let lists_badge_count = todo_pending_count + starred_count + trash_count;

        let v_dismiss_item = view.clone();
        let menu_item = |id: &'static str,
                         target_modal: Option<ActiveModal>,
                         icon: LucideIconName,
                         label: String,
                         badge: String,
                         dismiss_after: bool,
                         on_pick: std::rc::Rc<dyn Fn(&mut Window, &mut gpui::App)>| {
            let is_active_row = in_modal && target_modal.is_some() && active_modal == target_modal;
            let is_active_badge =
                badge == "ON" || badge.ends_with(" ON") || badge == "Activa" || badge == "Active";
            let v_close = v_dismiss_item.clone();
            let close_modal_on_action = in_modal && dismiss_after && target_modal.is_none();
            div()
                .id((id, id_scope))
                .w_full()
                .px_2p5()
                .py(px(6.))
                .rounded_full()
                .when(is_active_row, |d| {
                    d.bg(pal.row_active)
                        .border_1()
                        .border_color(pal.row_active_border)
                })
                .when(!is_active_row, |d| {
                    d.border_1()
                        .border_color(rgba(0x00000000))
                        .hover(move |s| s.bg(row_hover))
                })
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    on_pick(window, cx);
                    if !in_modal && dismiss_after {
                        v_close.update(cx, |this, cx| {
                            this.sidebar_menu_open = false;
                            cx.notify();
                        });
                    } else if close_modal_on_action {
                        v_close.update(cx, |this, cx| {
                            this.active_modal = None;
                            cx.notify();
                        });
                    }
                })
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
                                        .flex_shrink_0()
                                        .text_color(if is_active_row { pfg } else { pm }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .font_weight(if is_active_row {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(if is_active_row {
                                            pfg
                                        } else {
                                            gpui::Hsla { alpha: 0.92, ..pfg }
                                        })
                                        .truncate()
                                        .child(label),
                                ),
                        )
                        .when(!badge.is_empty(), |r| {
                            r.child(menu_pill_badge(badge, is_active_badge, true, dark_now, pfg, pm))
                        }),
                )
        };

        let group_header = |id: &'static str,
                            sec_key: &'static str,
                            icon: LucideIconName,
                            label: String,
                            badge: String,
                            active_badge: bool| {
            let is_open = open_sec == Some(sec_key);
            let v_grp = view.clone();
            div()
                .id((id, id_scope))
                .w_full()
                .px_2p5()
                .py(px(6.))
                .rounded_full()
                .when(is_open, |d| d.bg(pal.row_active))
                .cursor_pointer()
                .hover(move |s| s.bg(row_hover))
                .on_click(move |_, _, cx| {
                    v_grp.update(cx, |this, cx| {
                        this.sidebar_menu_section = if this.sidebar_menu_section == Some(sec_key) {
                            None
                        } else {
                            Some(sec_key)
                        };
                        cx.notify();
                    });
                })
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
                                        .text_color(if is_open { primary } else { pm }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .font_weight(if is_open {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::MEDIUM
                                        })
                                        .text_color(if is_open {
                                            pfg
                                        } else {
                                            gpui::Hsla { alpha: 0.92, ..pfg }
                                        })
                                        .truncate()
                                        .child(label),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1p5()
                                .when(!badge.is_empty(), |r| {
                                    r.child(menu_pill_badge(
                                        badge,
                                        active_badge,
                                        active_badge,
                                        dark_now,
                                        pfg,
                                        pm,
                                    ))
                                })
                                .child(
                                    Icon::new(if is_open {
                                        LucideIconName::ChevronDown
                                    } else {
                                        LucideIconName::ChevronRight
                                    })
                                    .size(px(12.))
                                    .text_color(pm),
                                ),
                        ),
                )
        };

        let inset_group_box = || {
            v_flex()
                .w_full()
                .mt(px(2.))
                .mb(px(3.))
                .p(px(3.))
                .gap(px(1.))
                .rounded(crate::theme::radius::control())
                .bg(pal.pill_bg)
                .border_1()
                .border_color(pal.hairline)
        };

        let v_profile = view.clone();
        let v_theme_modal = view.clone();
        let v_theme_flip = view.clone();
        let v_lang = view.clone();
        let v_acc = view.clone();
        let v_use = view.clone();
        let v_br = view.clone();
        let v_proj = view.clone();
        let v_eq = view.clone();
        let v_simple = view.clone();
        let v_enter = view.clone();
        let v_onboard = view.clone();
        let v_cav = view.clone();
        let v_lean = view.clone();
        let v_wt = view.clone();
        let v_gm = view.clone();
        let v_browser = view.clone();
        let v_compact = view.clone();
        let v_sk = view.clone();
        let v_md = view.clone();
        let v_bench = view.clone();
        let v_live_voice = view.clone();
        let v_bot = view.clone();
        let v_presets = view.clone();
        let v_imp = view.clone();
        let v_cmd = view.clone();
        let v_dir = view.clone();
        let v_self_dir = view.clone();
        let v_vpn = view.clone();
        let v_bug = view.clone();
        let v_news = view.clone();
        let v_help = view.clone();
        let v_clr = view.clone();
        let v_todo = view.clone();
        let v_star = view.clone();
        let v_trash = view.clone();
        let v_triage = view.clone();
        let v_quit = view.clone();

        let gm_peer_name = peer_name_now.clone();
        let lang_code = if ui_language == crate::i18n::UiLanguage::En {
            "EN"
        } else {
            "ES"
        };

        let v_fs_close = view.clone();
        let profile_active = active_modal == Some(ActiveModal::Profile);
        let appearance_active = active_modal == Some(ActiveModal::Appearance);
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .w_full()
            .px_2p5()
            .pt(if in_modal { px(10.) } else { px(2.) })
            .pb_2p5()
            .gap(px(6.))
            .child(
                // 1. Tarjeta de perfil (única: el pie inferior desaparece mientras el menú está abierto)
                div()
                    .id(("opt-profile-card", id_scope))
                    .w_full()
                    .flex_shrink_0()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .on_click(move |_, window, cx| {
                        v_profile.update(cx, |this, cx| {
                            if !in_modal {
                                this.sidebar_menu_open = false;
                            }
                            this.open_profile_modal(window, cx);
                        });
                    })
                    .child(sidebar_footer::render_footer_menu_chrome_top(
                        if in_modal {
                            "modal-menu-avatar"
                        } else {
                            "sb-menu-avatar"
                        },
                        avatar_rev,
                        profile_avatar_path.clone(),
                        profile_initial.clone(),
                        profile_name.clone(),
                        profile_subtitle.clone(),
                        profile_active,
                        dark_now,
                        pfg,
                        pm,
                    )),
            )
            .child(
                // 2. Barra rápida compacta: Apariencia + Claro/Oscuro + Idioma + F11
                h_flex()
                    .w_full()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        h_flex()
                            .id(("opt-appearance-quick", id_scope))
                            .flex_1()
                            .min_w_0()
                            .h(px(28.))
                            .px_2p5()
                            .rounded_full()
                            .bg(if appearance_active {
                                pal.row_active
                            } else {
                                pal.pill_bg
                            })
                            .border_1()
                            .border_color(if appearance_active {
                                pal.row_active_border
                            } else {
                                pal.hairline
                            })
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .tooltip(move |w, cx| {
                                make_wrapped_tooltip(
                                    crate::i18n::tr(
                                        ui_language,
                                        "Appearance, 18 themes, High Contrast & Monochrome",
                                        "Apariencia, 18 paletas, Alto contraste y Monocromático",
                                    )
                                    .into(),
                                    w,
                                    cx,
                                )
                            })
                            .on_click(move |_, _, cx| {
                                v_theme_modal.update(cx, |this, cx| {
                                    if !in_modal {
                                        this.sidebar_menu_open = false;
                                    }
                                    this.active_modal = Some(ActiveModal::Appearance);
                                    cx.notify();
                                });
                            })
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(Icon::new(LucideIconName::Palette).size(px(12.5)).text_color(pm))
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(11.))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(pfg)
                                            .child(crate::i18n::tr(ui_language, "Themes", "Temas")),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_right()
                                            .text_size(px(10.))
                                            .text_color(pm)
                                            .child(theme_short_name),
                                    ),
                            )
                            .child(Icon::new(LucideIconName::ChevronRight).size(px(11.)).text_color(pm)),
                    )
                    .child(
                        div()
                            .id(("opt-theme-flip-quick", id_scope))
                            .flex_shrink_0()
                            .size(px(28.))
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .tooltip(move |w, cx| {
                                make_wrapped_tooltip(
                                    if dark_now {
                                        crate::i18n::tr(ui_language, "Switch to light theme", "Cambiar a tema claro")
                                    } else {
                                        crate::i18n::tr(ui_language, "Switch to dark theme", "Cambiar a tema oscuro")
                                    }
                                    .into(),
                                    w,
                                    cx,
                                )
                            })
                            .on_click(move |_, window, cx| {
                                v_theme_flip.update(cx, |this, cx| {
                                    this.toggle_quick_light_dark(window, cx);
                                });
                            })
                            .child(
                                Icon::new(if dark_now {
                                    LucideIconName::Sun
                                } else {
                                    LucideIconName::Moon
                                })
                                .size(px(12.5))
                                .text_color(pfg),
                            ),
                    )
                    .child(
                        div()
                            .id(("opt-language-quick", id_scope))
                            .flex_shrink_0()
                            .h(px(28.))
                            .px_2p5()
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .tooltip(move |w, cx| {
                                make_wrapped_tooltip(
                                    crate::i18n::tr(ui_language, "Toggle language (EN / ES)", "Cambiar idioma (ES / EN)")
                                        .into(),
                                    w,
                                    cx,
                                )
                            })
                            .on_click(move |_, window, cx| {
                                v_lang.update(cx, |this, cx| {
                                    this.toggle_ui_language(window, cx);
                                });
                            })
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(pfg)
                                    .child(lang_code),
                            ),
                    )
                    .child(
                        div()
                            .id(("opt-fullscreen-quick", id_scope))
                            .flex_shrink_0()
                            .size(px(28.))
                            .rounded_full()
                            .bg(if is_fullscreen { pal.pill_active_bg } else { pal.pill_bg })
                            .border_1()
                            .border_color(if is_fullscreen { pal.row_active_border } else { pal.hairline })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .tooltip(move |w, cx| {
                                make_wrapped_tooltip(
                                    if is_fullscreen {
                                        crate::i18n::tr(
                                            ui_language,
                                            "Exit fullscreen (F11)",
                                            "Salir de pantalla completa (F11)",
                                        )
                                    } else {
                                        crate::i18n::tr(
                                            ui_language,
                                            "Fullscreen (F11)",
                                            "Pantalla completa (F11)",
                                        )
                                    }
                                    .into(),
                                    w,
                                    cx,
                                )
                            })
                            .on_click(move |_, window, cx| {
                                window.toggle_fullscreen();
                                if !in_modal {
                                    v_fs_close.update(cx, |this, cx| {
                                        this.sidebar_menu_open = false;
                                        cx.notify();
                                    });
                                }
                            })
                            .child(
                                Icon::new(if is_fullscreen {
                                    LucideIconName::Minimize
                                } else {
                                    LucideIconName::Maximize
                                })
                                .size(px(12.5))
                                .text_color(pfg),
                            ),
                    ),
            )
            .child(
                // 3. Cuerpo principal compacto con scroll automático ocupando toda la altura disponible de la barra lateral
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id(("sidebar-opt-scroll", id_scope))
                            .track_scroll(&menu_scroll)
                            .size_full()
                            .pr_1p5()
                            .overflow_y_scroll()
                            .child(
                                v_flex()
                                    .w_full()
                                    .gap(px(2.))
                                    // ── ACCESOS DIRECTOS ───────────────────────────────────────
                                    .child(menu_item(
                                        "opt-accounts",
                                        Some(ActiveModal::Accounts),
                                        LucideIconName::LogIn,
                                        crate::i18n::tr(
                                            ui_language,
                                            "Accounts (Claude, Codex, AGY)",
                                            "Cuentas (Claude, Codex, AGY)",
                                        )
                                        .into(),
                                        "".into(),
                                        true,
                                        std::rc::Rc::new(move |_, cx| {
                                            v_acc.update(cx, |this, cx| {
                                                this.active_modal = Some(ActiveModal::Accounts);
                                                this.refresh_all_accounts_telemetry(cx);
                                                cx.notify();
                                            });
                                        }),
                                    ))
                                    .child(menu_item(
                                        "opt-usage",
                                        Some(ActiveModal::Usage),
                                        LucideIconName::Zap,
                                        crate::i18n::tr(ui_language, "Usage & limits", "Usos y límites").into(),
                                        "".into(),
                                        true,
                                        std::rc::Rc::new(move |_, cx| {
                                            v_use.update(cx, |this, cx| {
                                                this.active_modal = Some(ActiveModal::Usage);
                                                this.refresh_all_accounts_telemetry(cx);
                                                this.refresh_colab_status_async(cx);
                                                cx.notify();
                                            });
                                        }),
                                    ))
                                    .child(menu_item(
                                        "opt-bridges",
                                        Some(ActiveModal::Bridges),
                                        LucideIconName::Plug,
                                        crate::i18n::tr(ui_language, "MCP & PC bridges", "Puentes MCP y PC").into(),
                                        if bridges_on > 0 {
                                            format!("{bridges_on} ON")
                                        } else {
                                            "OFF".into()
                                        },
                                        true,
                                        std::rc::Rc::new(move |_, cx| {
                                            v_br.update(cx, |this, cx| {
                                                this.active_modal = Some(ActiveModal::Bridges);
                                                cx.notify();
                                            });
                                        }),
                                    ))
                                    .child(menu_item(
                                        "opt-projects",
                                        Some(ActiveModal::Projects),
                                        LucideIconName::FolderOpen,
                                        crate::i18n::tr(ui_language, "Projects", "Proyectos").into(),
                                        if projects_count > 0 {
                                            format!("{projects_count}")
                                        } else {
                                            "".into()
                                        },
                                        true,
                                        std::rc::Rc::new(move |window, cx| {
                                            v_proj.update(cx, |this, cx| {
                                                this.open_projects_modal(None, window, cx);
                                            });
                                        }),
                                    ))
                                    .child(menu_item(
                                        "opt-remote-qr",
                                        Some(ActiveModal::RemotePairing),
                                        LucideIconName::Monitor,
                                        crate::i18n::tr(
                                            ui_language,
                                            "Devices & phone QR",
                                            "Equipos y QR para teléfono",
                                        )
                                        .into(),
                                        "".into(),
                                        true,
                                        std::rc::Rc::new(move |_, cx| {
                                            v_eq.update(cx, |this, cx| {
                                                this.open_equipos(remote_view::EquiposTab::Local, cx);
                                            });
                                        }),
                                    ))
                                    // ── GRUPOS PLEGABLES (MODO SIMPLE Y DESARROLLADOR) ─────────
                                    .child(div().my_1().mx_1().h(px(1.)).bg(sep_col))
                                    // Grupo 1: Sesión y ahorro (reemplaza la tuerca del composer)
                                    .child(group_header(
                                                "grp-session-hdr",
                                                "session",
                                                LucideIconName::Flame,
                                                crate::i18n::tr(ui_language, "Session & tokens", "Sesión y ahorro").into(),
                                                if session_on_count > 0 {
                                                    format!("{session_on_count} ON")
                                                } else {
                                                    String::new()
                                                },
                                                session_on_count > 0,
                                            ))
                                            .when(open_sec == Some("session"), |col| {
                                                let peer_for_click = gm_peer_name.clone();
                                                let gm_label = if game_mode_now && has_peer_now {
                                                    format!(
                                                        "{} · {gm_peer_name}",
                                                        crate::i18n::tr(ui_language, "Game Mode", "Modo Juego")
                                                    )
                                                } else {
                                                    crate::i18n::tr(
                                                        ui_language,
                                                        "Game Mode (offload)",
                                                        "Modo Juego (offload)",
                                                    )
                                                    .to_string()
                                                };
                                                let gm_badge = if has_peer_now {
                                                    if game_mode_now { "ON".to_string() } else { "OFF".to_string() }
                                                } else {
                                                    crate::i18n::tr(ui_language, "Pair", "Emparejar").to_string()
                                                };
                                                col.child(
                                                    inset_group_box()
                                                        .child(menu_item(
                                                            "opt-caveman",
                                                            None,
                                                            LucideIconName::Flame,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Caveman Mode (token saver)",
                                                                "Modo Caveman (ahorro tokens)",
                                                            )
                                                            .into(),
                                                            if caveman_now { "ON".into() } else { "OFF".into() },
                                                            false,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_cav.update(cx, |this, cx| {
                                                                    this.caveman_mode = !this.caveman_mode;
                                                                    this.save_workspace_snapshot();
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-lean-mcp",
                                                            None,
                                                            LucideIconName::Zap,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Lean MCP (Cockpit only)",
                                                                "MCP ligero (solo Cockpit)",
                                                            )
                                                            .into(),
                                                            if lean_mcp_now { "ON".into() } else { "OFF".into() },
                                                            false,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_lean.update(cx, |this, cx| {
                                                                    this.lean_mcp = !this.lean_mcp;
                                                                    this.save_workspace_snapshot();
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-worktree",
                                                            None,
                                                            LucideIconName::FolderOpen,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Isolate next chat (Worktree)",
                                                                "Aislar próximo chat (Worktree)",
                                                            )
                                                            .into(),
                                                            if wt_isolate_now { "ON".into() } else { "OFF".into() },
                                                            false,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_wt.update(cx, |this, cx| {
                                                                    this.isolate_next_chat_worktree = !this.isolate_next_chat_worktree;
                                                                    this.save_workspace_snapshot();
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-game-mode",
                                                            if has_peer_now {
                                                                None
                                                            } else {
                                                                Some(ActiveModal::RemotePairing)
                                                            },
                                                            LucideIconName::SlidersHorizontal,
                                                            gm_label,
                                                            gm_badge,
                                                            !has_peer_now,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_gm.update(cx, |this, cx| {
                                                                    if this.peers.peers.is_empty() {
                                                                        this.open_equipos(remote_view::EquiposTab::Add, cx);
                                                                        this.prompt_opt_notice = Some(
                                                                            crate::i18n::t(
                                                                                "Pair another device in Devices to enable Game Mode.",
                                                                                "Empareja otro equipo en Equipos para activar Modo Juego.",
                                                                            )
                                                                            .into(),
                                                                        );
                                                                    } else {
                                                                        this.game_mode = !this.game_mode;
                                                                        let _ = orchestrator_runtime::offload::set_game_mode(this.game_mode);
                                                                        this.save_workspace_snapshot();
                                                                        this.prompt_opt_notice = Some(if this.game_mode {
                                                                            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                                                format!("Game Mode ON: prompts run on {peer_for_click}.")
                                                                            } else {
                                                                                format!("Modo Juego ACTIVADO: prompts corren en {peer_for_click}.")
                                                                            }
                                                                        } else {
                                                                            crate::i18n::t(
                                                                                "Game Mode off: prompts run on this device.",
                                                                                "Modo Juego desactivado: prompts corren en este equipo.",
                                                                            )
                                                                            .into()
                                                                        });
                                                                    }
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .when(is_claude_now, |box_c| {
                                                            box_c.child(menu_item(
                                                                "opt-claude-chrome",
                                                                None,
                                                                LucideIconName::Eye,
                                                                crate::i18n::tr(
                                                                    ui_language,
                                                                    "Chrome browser (Claude)",
                                                                    "Navegador Chrome (Claude)",
                                                                )
                                                                .into(),
                                                                if browser_now { "ON".into() } else { "OFF".into() },
                                                                false,
                                                                std::rc::Rc::new(move |_, cx| {
                                                                    v_browser.update(cx, |this, cx| {
                                                                        this.browser = !this.browser;
                                                                        this.save_workspace_snapshot();
                                                                        cx.notify();
                                                                    });
                                                                }),
                                                            ))
                                                        })
                                                        .child(menu_item(
                                                            "opt-compact-now",
                                                            None,
                                                            LucideIconName::Minimize2,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Compact history now",
                                                                "Compactar historial ahora",
                                                            )
                                                            .into(),
                                                            "/compact".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_compact.update(cx, |this, cx| {
                                                                    this.request_compaction(cx);
                                                                });
                                                            }),
                                                        )),
                                                )
                                            })
                                            // Grupo 2: Herramientas y proyecto
                                            .child(group_header(
                                                "grp-tools-hdr",
                                                "tools",
                                                LucideIconName::Sparkles,
                                                crate::i18n::tr(ui_language, "Tools & workspace", "Herramientas y proyecto").into(),
                                                if skills_count > 0 {
                                                    format!("{skills_count}")
                                                } else {
                                                    String::new()
                                                },
                                                false,
                                            ))
                                            .when(open_sec == Some("tools"), |col| {
                                                let self_repo_for_menu = self_repo.clone();
                                                col.child(
                                                    inset_group_box()
                                                        .child(menu_item(
                                                            "opt-skills",
                                                            Some(ActiveModal::Skills),
                                                            LucideIconName::Sparkles,
                                                            crate::i18n::tr(ui_language, "Skills (/commands)", "Skills (/comandos)").into(),
                                                            format!("{skills_count}"),
                                                            true,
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
                                                            Some(ActiveModal::Models),
                                                            LucideIconName::SlidersHorizontal,
                                                            crate::i18n::tr(ui_language, "Custom models", "Modelos personalizados").into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_md.update(cx, |this, cx| {
                                                                    this.active_modal = Some(ActiveModal::Models);
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-benchmarks",
                                                            Some(ActiveModal::Benchmarks),
                                                            LucideIconName::Sparkles,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Benchmarks & comparison",
                                                                "Benchmarks y comparativa",
                                                            )
                                                            .into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_bench.update(cx, |this, cx| {
                                                                    this.active_modal = Some(ActiveModal::Benchmarks);
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-live-voice",
                                                            Some(ActiveModal::LiveVoice),
                                                            LucideIconName::Mic,
                                                            crate::i18n::tr(ui_language, "Live Voice (Gemini Live)", "Voz en Vivo (Gemini Live)").into(),
                                                            if live_voice_active { "ON".into() } else { "BYOK".into() },
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_live_voice.update(cx, |this, cx| {
                                                                    this.open_live_voice_modal(cx);
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-assistant-bot",
                                                            Some(ActiveModal::AssistantBot),
                                                            LucideIconName::Bot,
                                                            crate::i18n::tr(ui_language, "Personal Assistant", "Asistente Personal").into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_bot.update(cx, |this, cx| {
                                                                    this.active_modal = Some(ActiveModal::AssistantBot);
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-presets",
                                                            Some(ActiveModal::Presets),
                                                            LucideIconName::Sparkles,
                                                            crate::i18n::tr(ui_language, "1-Click Presets", "Presets 1-clic").into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_presets.update(cx, |this, cx| {
                                                                    this.active_modal = Some(ActiveModal::Presets);
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-import-chats",
                                                            Some(ActiveModal::ImportHistory),
                                                            LucideIconName::Clock,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Import existing chats",
                                                                "Traer chats existentes",
                                                            )
                                                            .into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_imp.update(cx, |this, cx| this.open_import_history(cx));
                                                            }),
                                                        ))
                                                        .when(!simple_mode_now, |box_c| {
                                                            box_c.child(menu_item(
                                                                "opt-cmd-queue",
                                                                Some(ActiveModal::Commands),
                                                                LucideIconName::SquareTerminal,
                                                                crate::i18n::tr(
                                                                    ui_language,
                                                                    "Command queue",
                                                                    "Cola de comandos",
                                                                )
                                                                .into(),
                                                                "".into(),
                                                                true,
                                                                std::rc::Rc::new(move |_, cx| {
                                                                    v_cmd.update(cx, |this, cx| {
                                                                        this.show_command_queue(cx);
                                                                    });
                                                                }),
                                                            ))
                                                        })
                                                        .child(menu_item(
                                                            "opt-workdir",
                                                            None,
                                                            LucideIconName::FolderOpen,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Change working folder",
                                                                "Cambiar carpeta de trabajo",
                                                            )
                                                            .into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_dir.update(cx, |this, cx| this.pick_working_dir(cx));
                                                            }),
                                                        ))
                                                        .when_some(self_repo_for_menu, |box_c, repo| {
                                                            box_c.child(menu_item(
                                                                "opt-self-repo",
                                                                None,
                                                                LucideIconName::Wrench,
                                                                crate::i18n::tr(
                                                                    ui_language,
                                                                    "Edit this app (Cockpit)",
                                                                    "Editar esta app (Cockpit)",
                                                                )
                                                                .into(),
                                                                if in_self_repo {
                                                                    crate::i18n::tr(ui_language, "Active", "Activa").into()
                                                                } else {
                                                                    crate::i18n::tr(ui_language, "Open", "Abrir").into()
                                                                },
                                                                true,
                                                                std::rc::Rc::new(move |_, cx| {
                                                                    let target = repo.clone();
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
                                                        }),
                                                )
                                            })
                                            // Grupo 3: Sistema y preferencias
                                            .child(group_header(
                                                "grp-system-hdr",
                                                "system",
                                                LucideIconName::Wrench,
                                                crate::i18n::tr(ui_language, "System & preferences", "Sistema y preferencias").into(),
                                                if vpn_app_on {
                                                    "VPN".into()
                                                } else if bug_count > 0 {
                                                    format!("{bug_count}")
                                                } else {
                                                    String::new()
                                                },
                                                vpn_app_on,
                                            ))
                                            .when(open_sec == Some("system"), |col| {
                                                col.child(
                                                    inset_group_box()
                                                        .child(menu_item(
                                                            "opt-simple-mode",
                                                            None,
                                                            LucideIconName::Sparkles,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Simple mode (hide terminal)",
                                                                "Modo simple (ocultar terminal)",
                                                            )
                                                            .into(),
                                                            if simple_mode_now { "ON".into() } else { "OFF".into() },
                                                            false,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_simple.update(cx, |this, cx| {
                                                                    this.set_simple_mode(!this.simple_mode, cx);
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-enter-behavior",
                                                            None,
                                                            LucideIconName::Send,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Press Enter to…",
                                                                "Al pulsar Enter…",
                                                            )
                                                            .into(),
                                                            if enter_newline_now {
                                                                if cfg!(target_os = "macos") {
                                                                    "⌘↵".into()
                                                                } else {
                                                                    "Ctrl+↵".into()
                                                                }
                                                            } else {
                                                                crate::i18n::tr(ui_language, "Send", "Enviar").into()
                                                            },
                                                            false,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_enter.update(cx, |this, cx| {
                                                                    this.set_enter_starts_new_line(
                                                                        !this.enter_starts_new_line,
                                                                        cx,
                                                                    );
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-onboarding",
                                                            Some(ActiveModal::Onboarding),
                                                            LucideIconName::SlidersHorizontal,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Setup wizard (connect AI)",
                                                                "Asistente inicial (conectar IA)",
                                                            )
                                                            .into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_onboard.update(cx, |this, cx| {
                                                                    this.onboarding_notice = None;
                                                                    this.active_modal = Some(ActiveModal::Onboarding);
                                                                    this.refresh_all_accounts_telemetry(cx);
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-vpn",
                                                            None,
                                                            if vpn_app_on {
                                                                LucideIconName::ShieldCheck
                                                            } else {
                                                                LucideIconName::ShieldOff
                                                            },
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Proton VPN App-Only",
                                                                "Proton VPN Solo App",
                                                            )
                                                            .into(),
                                                            if vpn_app_on { "ON".into() } else { "OFF".into() },
                                                            false,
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
                                                            Some(ActiveModal::BugReport),
                                                            LucideIconName::Bug,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Technical errors",
                                                                "Errores técnicos",
                                                            )
                                                            .into(),
                                                            format!("{bug_count}"),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_bug.update(cx, |this, cx| {
                                                                    this.open_bug_detector(cx);
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-whats-new",
                                                            Some(ActiveModal::WhatsNew),
                                                            LucideIconName::Sparkles,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "What's new",
                                                                "Novedades",
                                                            )
                                                            .into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_news.update(cx, |this, cx| {
                                                                    this.active_modal = Some(ActiveModal::WhatsNew);
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-help",
                                                            None,
                                                            LucideIconName::Wrench,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Cockpit help",
                                                                "Ayuda de Cockpit",
                                                            )
                                                            .into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_help.update(cx, |this, cx| {
                                                                    this.command_result(orchestrator_runtime::slash::help(), cx);
                                                                });
                                                            }),
                                                        ))
                                                        .when(has_threads, |box_c| {
                                                            box_c.child(menu_item(
                                                                "opt-clear-threads",
                                                                None,
                                                                LucideIconName::Delete,
                                                                crate::i18n::tr(
                                                                    ui_language,
                                                                    "Clear all chats",
                                                                    "Borrar todos los chats",
                                                                )
                                                                .into(),
                                                                "".into(),
                                                                true,
                                                                std::rc::Rc::new(move |_, cx| {
                                                                    v_clr.update(cx, |this, cx| this.clear_all_threads(cx));
                                                                }),
                                                            ))
                                                        }),
                                                )
                                            })
                                    // Grupo 4: Listas y archivos (To-Do, Favoritos, Papelera, Triage)
                                    .child(group_header(
                                        "grp-lists-hdr",
                                        "lists",
                                        LucideIconName::List,
                                        crate::i18n::tr(ui_language, "Lists & archive", "Listas y archivo").into(),
                                        if lists_badge_count > 0 {
                                            format!("{lists_badge_count}")
                                        } else {
                                            String::new()
                                        },
                                        false,
                                    ))
                                    .when(open_sec == Some("lists"), |col| {
                                        col.child(
                                            inset_group_box()
                                                .child(menu_item(
                                                    "opt-todos",
                                                    Some(ActiveModal::TodoList),
                                                    LucideIconName::Check,
                                                    crate::i18n::tr(ui_language, "To-Do List", "Lista de tareas").into(),
                                                    if todo_pending_count > 0 {
                                                        format!("{todo_pending_count}")
                                                    } else {
                                                        "".into()
                                                    },
                                                    true,
                                                    std::rc::Rc::new(move |_, cx| {
                                                        v_todo.update(cx, |this, cx| {
                                                            this.todo_link_picker_for = None;
                                                            this.active_modal = Some(ActiveModal::TodoList);
                                                            cx.notify();
                                                        });
                                                    }),
                                                ))
                                                .child(menu_item(
                                                    "opt-starred",
                                                    Some(ActiveModal::StarredOutputs),
                                                    LucideIconName::Sparkles,
                                                    crate::i18n::tr(ui_language, "Starred outputs", "Favoritos").into(),
                                                    if starred_count > 0 {
                                                        format!("{starred_count}")
                                                    } else {
                                                        "".into()
                                                    },
                                                    true,
                                                    std::rc::Rc::new(move |_, cx| {
                                                        v_star.update(cx, |this, cx| {
                                                            this.active_modal = Some(ActiveModal::StarredOutputs);
                                                            cx.notify();
                                                        });
                                                    }),
                                                ))
                                                .child(menu_item(
                                                    "opt-trash",
                                                    Some(ActiveModal::Trash),
                                                    LucideIconName::Delete,
                                                    crate::i18n::tr(ui_language, "Trash", "Papelera").into(),
                                                    if trash_count > 0 {
                                                        format!("{trash_count}")
                                                    } else {
                                                        "".into()
                                                    },
                                                    true,
                                                    std::rc::Rc::new(move |_, cx| {
                                                        v_trash.update(cx, |this, cx| {
                                                            this.active_modal = Some(ActiveModal::Trash);
                                                            cx.notify();
                                                        });
                                                    }),
                                                ))
                                                .child(menu_item(
                                                    "opt-triage",
                                                    Some(ActiveModal::TriageInbox),
                                                    LucideIconName::List,
                                                    crate::i18n::tr(ui_language, "Triage inbox", "Bandeja Triage").into(),
                                                    "".into(),
                                                    true,
                                                    std::rc::Rc::new(move |_, cx| {
                                                        v_triage.update(cx, |this, cx| {
                                                            this.active_modal = Some(ActiveModal::TriageInbox);
                                                            cx.notify();
                                                        });
                                                    }),
                                                )),
                                        )
                                    })
                                    // ── SALIR ──────────────────────────────────────────────────
                                    .child(div().my_1().mx_1().h(px(1.)).bg(sep_col))
                                    .child(menu_item(
                                        "opt-quit-app",
                                        None,
                                        LucideIconName::Close,
                                        crate::i18n::tr(
                                            ui_language,
                                            "Quit Cockpit completely",
                                            "Salir completamente de Cockpit",
                                        )
                                        .into(),
                                        crate::i18n::tr(ui_language, "Quit", "Cerrar").into(),
                                        true,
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
                            .id(("sidebar-opt-scrollbar", id_scope))
                            .mode(ScrollbarMode::Scrolling),
                    ),
            )
    }
}
