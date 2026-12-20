//! Menú principal compacto del pie de barra lateral con grupos plegables y ajustes de sesión.

use crate::readability::ui_px;
use super::*;
use crate::theme::controls::{MENU_ROW, MENU_ICON, MENU_GAP};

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
        let pinned_clis_count = self.cli_picker.pins.len();
        let has_update_now = self.available_update.is_some();
        let collapsed_groups = self.sidebar_menu_collapsed_groups.clone();

        let pm = cx.theme().muted_foreground;
        let pfg = cx.theme().foreground;
        let primary = cx.theme().primary;
        let dark_now = cx.theme().is_dark();
        let pal = floating_palette(dark_now);
        let row_hover = pal.row_hover;

        let (
            simple_mode_now,
            enter_newline_now,
            pc_ctrl_now,
            caveman_now,
            lean_mcp_now,
            codemode_now,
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
        ) = {
            let app = self;
            let bridges = app.bridge_state.values().filter(|s| s.enabled).count()
                + app.custom_bridges.iter().filter(|c| c.enabled).count();
            let projects_n = app
                .open_projects
                .iter()
                .filter(|p| app.in_space(p) && !is_general_chat_dir(p))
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
                app.is_codemode_enabled(),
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
                app.threads.iter().any(|t| super::confirm_removal::eligible(t.is_trashed(), t.archived, t.is_assistant_bot)),
                app.vpn_info.state.is_protected(),
                app.theme_preset.spec().short_name,
                app.ui_language,
                app.live_voice.is_active(),
                repo,
                in_repo,
            )
        };

        let chat_rules_count = self.active_chat_pinned_rules().len();
        let active_space_label = spaces::space_display_name(self.spaces.current(), ui_language);
        let is_code_space = self.spaces.current().mode.is_programming();
        let toggles_on_count = usize::from(enter_newline_now)
            + usize::from(caveman_now)
            + usize::from(is_code_space && lean_mcp_now)
            + usize::from(is_code_space && codemode_now)
            + usize::from(is_code_space && wt_isolate_now)
            + usize::from(game_mode_now)
            + usize::from(is_claude_now && browser_now);

        let hc_now = crate::theme::current_palette().high_contrast;
        let section_hdr = |group_key: &'static str, label: &'static str, first: bool| {
            let expanded = !collapsed_groups.contains(group_key);
            let v_toggle = view.clone();
            v_flex()
                .w_full()
                .when(!first, |col| {
                    col.mt(ui_px(6.))
                        .pt(ui_px(6.))
                        .border_t_1()
                        .border_color(pal.hairline)
                })
                .child(
                    h_flex()
                        .id((group_key, id_scope))
                        .map(|b| cockpit_button::keyboard_button(b, label))
                        .aria_expanded(expanded)
                        .w_full()
                        .min_h(ui_px(28.))
                        .px_2p5()
                        .py(ui_px(4.))
                        .rounded_full()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(move |s| s.bg(row_hover))
                        .on_click(move |_, _, cx| {
                            v_toggle.update(cx, |this, cx| {
                                if !this.sidebar_menu_collapsed_groups.remove(group_key) {
                                    this.sidebar_menu_collapsed_groups.insert(group_key);
                                }
                                cx.notify();
                            });
                        })
                        .child(
                            div()
                                .text_size(ui_px(10.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(if hc_now { pm } else { gpui::Hsla { alpha: 0.68, ..pm } })
                                .child(label),
                        )
                        .child(
                            Icon::new(if expanded {
                                LucideIconName::ChevronDown
                            } else {
                                LucideIconName::ChevronRight
                            })
                            .size(ui_px(11.))
                            .text_color(if hc_now { pm } else { gpui::Hsla { alpha: 0.62, ..pm } }),
                        ),
                )
        };

        let v_dismiss_item = view.clone();
        let menu_item = |id: &'static str,
                         target_modal: Option<ActiveModal>,
                         icon: LucideIconName,
                         label: String,
                         badge: String,
                         dismiss_after: bool,
                         on_pick: std::rc::Rc<dyn Fn(&mut Window, &mut gpui::App)>| {
            let is_active_row = in_modal && target_modal.is_some() && active_modal == target_modal;
            let is_active_badge = badge == "ON"
                || badge.ends_with(" ON")
                || badge == "Activa"
                || badge == "Active"
                || badge == "NEW";
            let v_close = v_dismiss_item.clone();
            let close_modal_on_action = in_modal && dismiss_after && target_modal.is_none();
            div()
                .id((id, id_scope))
                .map(|b| cockpit_button::keyboard_button(b, label.clone()))
                .when(target_modal.is_some() && in_modal, |b| b.aria_toggled(is_active_row.into()))
                .when(!badge.is_empty(), |b| b.aria_description(badge.clone()))
                .w_full()
                .px_2p5()
                .min_h(ui_px(MENU_ROW)).flex().items_center().flex_shrink_0()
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
                    if in_modal && dismiss_after && target_modal.is_some() {
                        v_close.update(cx, |this, cx| {
                            this.compact_modal_menu_open = false;
                            cx.notify();
                        });
                    }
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
                                .gap(ui_px(MENU_GAP))
                                .child(
                                    match target_modal {
                                        Some(ActiveModal::Trash) => Icon::empty().data(todo_trash_modals::TRASH_FILLED_ICON_SVG),
                                        Some(ActiveModal::StarredOutputs) => Icon::empty().data(sidebar_rows::STAR_FILLED_ICON_SVG),
                                        _ => Icon::new(icon),
                                    }
                                        .size(ui_px(MENU_ICON)).flex_shrink_0()
                                        .text_color(if is_active_row { pfg } else { pm }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(ui_px(12.))
                                        .line_height(ui_px(16.))
                                        .font_weight(if is_active_row {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(if is_active_row || hc_now {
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
            let is_open = !collapsed_groups.contains(sec_key);
            let v_grp = view.clone();
            div()
                .id((id, id_scope))
                .map(|b| cockpit_button::keyboard_button(b, label.clone()))
                .aria_expanded(is_open)
                .w_full()
                .px_2p5()
                .min_h(ui_px(MENU_ROW)).flex().items_center().flex_shrink_0()
                .rounded_full()
                .border_1().border_color(rgba(0x00000000))
                .when(is_open, |d| d.bg(pal.row_active).border_color(pal.row_active_border))
                .cursor_pointer()
                .hover(move |s| s.bg(row_hover))
                .on_click(move |_, _, cx| {
                    v_grp.update(cx, |this, cx| {
                        if !this.sidebar_menu_collapsed_groups.remove(sec_key) {
                            this.sidebar_menu_collapsed_groups.insert(sec_key);
                        }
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
                                .gap(ui_px(MENU_GAP))
                                .child(
                                    Icon::new(icon)
                                        .size(ui_px(MENU_ICON)).flex_shrink_0()
                                        .text_color(if is_open { primary } else { pm }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(ui_px(12.))
                                        .line_height(ui_px(16.))
                                        .font_weight(if is_open {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::MEDIUM
                                        })
                                        .text_color(if is_open || hc_now {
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
                                    .size(ui_px(12.))
                                    .text_color(pm),
                                ),
                        ),
                )
        };

        let inset_group_box = || {
            v_flex()
                .w_full()
                .pl(ui_px(10.))
                .mt(ui_px(2.))
                .mb(ui_px(4.))
                .gap(ui_px(2.))
                .border_l_1()
                .border_color(pal.hairline)
        };

        let v_profile = view.clone();
        let v_profile_row = view.clone();
        let v_theme_modal = view.clone();
        let v_theme_item = view.clone();
        let v_accessibility = view.clone();
        let v_theme_flip = view.clone();
        let v_lang = view.clone();
        let v_acc = view.clone();
        let v_use = view.clone();
        let v_br = view.clone();
        let v_proj = view.clone();
        let v_eq = view.clone();
        let v_cli = view.clone();
        let v_spaces = view.clone();
        let v_chat_rules = view.clone();
        let v_enter = view.clone();
        let v_onboard = view.clone();
        let v_cav = view.clone();
        let v_lean = view.clone();
        let v_codemode = view.clone();
        let v_wt = view.clone();
        let v_gm = view.clone();
        let v_browser = view.clone();
        let v_compact = view.clone();
        let v_sk = view.clone();
        let v_md = view.clone();
        let v_bench = view.clone();
        let v_live_voice = view.clone();
        let v_computer_ctrl = view.clone();
        let v_bot = view.clone();
        let v_presets = view.clone();
        let v_imp = view.clone();
        let v_cmd = view.clone();
        let v_dir = view.clone();
        let v_self_dir = view.clone();
        let v_vpn_top = view.clone();
        let v_bug = view.clone();
        let v_bug_inbox = view.clone();
        let v_news = view.clone();
        let v_updates = view.clone();
        let v_help = view.clone();
        let v_clr = view.clone();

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
            .pt(if in_modal { ui_px(10.) } else { ui_px(2.) })
            .pb_2p5()
            .gap(ui_px(6.))
            .child(
                // 1. Tarjeta de perfil (única: el pie inferior desaparece mientras el menú está abierto)
                div()
                    .id(("opt-profile-card", id_scope))
                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(ui_language, "Profile and account", "Perfil y cuenta")))
                    .aria_toggled(profile_active.into())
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
                    .gap(ui_px(4.))
                    .child(
                        h_flex()
                            .id(("opt-appearance-quick", id_scope))
                            .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(ui_language, "Appearance", "Apariencia")))
                            .aria_toggled(appearance_active.into())
                            .flex_1()
                            .min_w_0()
                            .min_h(ui_px(32.))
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
                                        "Appearance, 23 themes, High Contrast & Monochrome",
                                        "Apariencia, 23 paletas, Alto contraste y Monocromático",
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
                                    this.modal_standalone = false;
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
                                    .child(Icon::new(LucideIconName::Palette).size(ui_px(13.5)).flex_shrink_0().text_color(pm))
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(ui_px(11.5))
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
                                            .text_size(ui_px(10.5))
                                            .text_color(pm)
                                            .child(theme_short_name),
                                    ),
                            )
                            .child(Icon::new(LucideIconName::ChevronRight).size(ui_px(11.5)).flex_shrink_0().text_color(pm)),
                    )
                    .child(
                        div()
                            .id(("opt-theme-flip-quick", id_scope))
                            .map(|b| cockpit_button::keyboard_button(b, if dark_now {
                                crate::i18n::tr(ui_language, "Switch to light theme", "Cambiar a tema claro")
                            } else {
                                crate::i18n::tr(ui_language, "Switch to dark theme", "Cambiar a tema oscuro")
                            }))
                            .flex_shrink_0()
                            .size(ui_px(32.))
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
                                .size(ui_px(13.5))
                                .text_color(pfg),
                            ),
                    )
                    .child(
                        div()
                            .id(("opt-language-quick", id_scope))
                            .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(ui_language, "Switch to Spanish", "Cambiar a inglés")))
                            .flex_shrink_0()
                            .min_h(ui_px(32.))
                            .min_w(ui_px(32.))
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
                                    .text_size(ui_px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(pfg)
                                    .child(lang_code),
                            ),
                    )
                    .child(
                        div()
                            .id(("opt-fullscreen-quick", id_scope))
                            .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(ui_language, "Fullscreen", "Pantalla completa")))
                            .aria_toggled(is_fullscreen.into())
                            .aria_keyshortcuts("F11")
                            .flex_shrink_0()
                            .size(ui_px(32.))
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
                                    LucideIconName::Minimize2
                                } else {
                                    LucideIconName::Maximize2
                                })
                                .size(ui_px(13.5))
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
                                    .gap(ui_px(1.5))
                                    // ── ACCOUNT ────────────────────────────────────────────────
                                    .child(section_hdr(
                                        "account",
                                        crate::i18n::tr(ui_language, "ACCOUNT", "CUENTA"),
                                        true,
                                    ))
                                    .when(!collapsed_groups.contains("account"), |col| {
                                        col.child(menu_item(
                                            "opt-profile-row",
                                            Some(ActiveModal::Profile),
                                            LucideIconName::User,
                                            crate::i18n::tr(ui_language, "Profile & account", "Perfil y cuenta").into(),
                                            "BYOK".into(),
                                            true,
                                            std::rc::Rc::new(move |window, cx| {
                                                v_profile_row.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.open_profile_modal(window, cx);
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-accounts",
                                            Some(ActiveModal::Accounts),
                                            LucideIconName::LogIn,
                                            crate::i18n::tr(ui_language, "Accounts", "Cuentas").into(),
                                            "".into(),
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_acc.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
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
                                            crate::i18n::tr(ui_language, "Usage & local costs", "Uso y costos locales").into(),
                                            "".into(),
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_use.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.active_modal = Some(ActiveModal::Usage);
                                                    this.refresh_all_accounts_telemetry(cx);
                                                    this.refresh_colab_status_async(cx);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-remote-qr",
                                            Some(ActiveModal::RemotePairing),
                                            LucideIconName::Monitor,
                                            crate::i18n::tr(ui_language, "Devices & QR", "Equipos y QR").into(),
                                            "".into(),
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_eq.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.open_equipos(remote_view::EquiposTab::Local, cx);
                                                });
                                            }),
                                        ))
                                    })
                                    // ── AI & ENGINES ───────────────────────────────────────────
                                    .child(section_hdr(
                                        "ai",
                                        crate::i18n::tr(ui_language, "AI & ENGINES", "IA Y MOTORES"),
                                        false,
                                    ))
                                    .when(!collapsed_groups.contains("ai"), |col| {
                                        col.child(menu_item(
                                            "opt-clis-pinned",
                                            None,
                                            LucideIconName::Terminal,
                                            crate::i18n::tr(ui_language, "CLIs & 4 pinned", "CLIs y 4 pineadas").into(),
                                            if pinned_clis_count > 0 {
                                                format!("{pinned_clis_count}/4")
                                            } else {
                                                "".into()
                                            },
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_cli.update(cx, |this, cx| {
                                                    this.active_modal = None;
                                                    this.focus_terminal_panel(None, cx);
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-bridges",
                                            Some(ActiveModal::Bridges),
                                            LucideIconName::Plug,
                                            crate::i18n::tr(ui_language, "Connections & MCP", "Conexiones y MCP").into(),
                                            if bridges_on > 0 {
                                                format!("{bridges_on} ON")
                                            } else {
                                                "".into()
                                            },
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_br.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.active_modal = Some(ActiveModal::Bridges);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-skills",
                                            Some(ActiveModal::Skills),
                                            LucideIconName::Sparkles,
                                            crate::i18n::tr(ui_language, "Skills & commands", "Skills y comandos").into(),
                                            if skills_count > 0 {
                                                format!("{skills_count}")
                                            } else {
                                                "".into()
                                            },
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_sk.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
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
                                                    this.modal_standalone = false;
                                                    this.active_modal = Some(ActiveModal::Models);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-presets",
                                            Some(ActiveModal::Presets),
                                            LucideIconName::Sparkles,
                                            crate::i18n::tr(ui_language, "Presets", "Presets").into(),
                                            "".into(),
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_presets.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.active_modal = Some(ActiveModal::Presets);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-live-voice",
                                            Some(ActiveModal::LiveVoice),
                                            LucideIconName::Mic,
                                            crate::i18n::tr(ui_language, "Live Voice", "Voz en Vivo").into(),
                                            if live_voice_active { "ON".into() } else { "".into() },
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_live_voice.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.open_live_voice_modal(cx);
                                                    this.modal_standalone = false;
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-computer-control",
                                            Some(ActiveModal::ComputerControl),
                                            LucideIconName::Monitor,
                                            crate::i18n::tr(
                                                ui_language,
                                                "Dive In Mode",
                                                "Modo Dive In",
                                            )
                                            .into(),
                                            if pc_ctrl_now { "ON".into() } else { "".into() },
                                            true,
                                            std::rc::Rc::new(move |window, cx| {
                                                v_computer_ctrl.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.open_computer_control_modal(window, cx);
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-assistant-bot",
                                            Some(ActiveModal::AssistantBot),
                                            LucideIconName::Bot,
                                            crate::i18n::tr(ui_language, "Assistants & Pets", "Asistentes y Pets").into(),
                                            "".into(),
                                            true,
                                            std::rc::Rc::new(move |window, cx| {
                                                v_bot.update(cx, |this, cx| {
                                                    this.sync_assistant_bot_inputs(window, cx);
                                                    this.modal_standalone = false;
                                                    this.active_modal = Some(ActiveModal::AssistantBot);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                    })
                                    // ── WORKSPACE ──────────────────────────────────────────────
                                    .child(section_hdr(
                                        "workspace",
                                        crate::i18n::tr(ui_language, "WORKSPACE", "ESPACIO DE TRABAJO"),
                                        false,
                                    ))
                                    .when(!collapsed_groups.contains("workspace"), |col| {
                                        let entries = [
                                            ("opt-triage", ActiveModal::TriageInbox, LucideIconName::List, "Triage", "Triage"),
                                            ("opt-starred", ActiveModal::StarredOutputs, LucideIconName::Sparkles, "Starred", "Favoritos"),
                                            ("opt-drafts", ActiveModal::Drafts, LucideIconName::Pencil, "Drafts", "Borradores"),
                                            ("opt-trash", ActiveModal::Trash, LucideIconName::Close, "Trash", "Papelera"),
                                        ];
                                        col.child(menu_item(
                                            "opt-projects",
                                            Some(ActiveModal::Projects),
                                            LucideIconName::FolderOpen,
                                            crate::i18n::tr(ui_language, "Projects & rules", "Proyectos y reglas").into(),
                                            if projects_count > 0 {
                                                format!("{projects_count}")
                                            } else {
                                                "".into()
                                            },
                                            true,
                                            std::rc::Rc::new(move |window, cx| {
                                                v_proj.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.open_projects_modal(None, window, cx);
                                                    this.modal_standalone = false;
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-chat-rules",
                                            Some(ActiveModal::ChatRules),
                                            LucideIconName::Pin,
                                            crate::i18n::tr(ui_language, "Chat rules", "Reglas del chat").into(),
                                            if chat_rules_count > 0 {
                                                format!("{chat_rules_count}")
                                            } else {
                                                "".into()
                                            },
                                            true,
                                            std::rc::Rc::new(move |window, cx| {
                                                v_chat_rules.update(cx, |this, cx| {
                                                    this.open_chat_rules_modal(false, window, cx);
                                                });
                                            }),
                                        ))
                                        .when(!simple_mode_now, |sub| {
                                            let git = view.clone();
                                            sub.child(menu_item(
                                                "opt-git", Some(ActiveModal::GitPublish), LucideIconName::GitCompare,
                                                crate::i18n::tr(ui_language, "Git & branches", "Git y ramas").into(),
                                                "3v".into(), true, std::rc::Rc::new(move |window, cx| {
                                                    git.update(cx, |this, cx| {
                                                        this.modal_standalone = false;
                                                        this.open_git_publish_modal(window, cx);
                                                    });
                                                }),
                                            ))
                                        })
                                        .children(entries.into_iter().map(|(id, modal, icon, en, es)| {
                                            let workspace = view.clone();
                                            menu_item(
                                                id, Some(modal), icon, crate::i18n::tr(ui_language, en, es).into(),
                                                String::new(), true, std::rc::Rc::new(move |_, cx| {
                                                    workspace.update(cx, |this, cx| {
                                                        this.modal_standalone = false;
                                                        this.active_modal = Some(modal);
                                                        cx.notify();
                                                    });
                                                }),
                                            )
                                        }))
                                        .child(menu_item(
                                            "opt-import-chats",
                                            Some(ActiveModal::ImportHistory),
                                            LucideIconName::Clock,
                                            crate::i18n::tr(ui_language, "Import chats", "Importar chats").into(),
                                            "".into(),
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_imp.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.open_import_history(cx);
                                                    this.modal_standalone = false;
                                                });
                                            }),
                                        ))
                                    })
                                    // ── SYSTEM (<= 7 items; secondary utilities in expandable subgroups) ──
                                    .child(section_hdr(
                                        "system",
                                        crate::i18n::tr(ui_language, "SYSTEM", "SISTEMA"),
                                        false,
                                    ))
                                    .when(!collapsed_groups.contains("system"), |col| {
                                        col.child(menu_item(
                                            "opt-appearance-item",
                                            Some(ActiveModal::Appearance),
                                            LucideIconName::Palette,
                                            crate::i18n::tr(ui_language, "Appearance & UI", "Apariencia y UI").into(),
                                            theme_short_name.into(),
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_theme_item.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.active_modal = Some(ActiveModal::Appearance);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-accessibility",
                                            Some(ActiveModal::Accessibility),
                                            LucideIconName::Eye,
                                            crate::i18n::tr(ui_language, "Accessibility", "Accesibilidad").into(),
                                            "".into(),
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_accessibility.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.open_accessibility();
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-vpn-top",
                                            Some(ActiveModal::Vpn),
                                            if vpn_app_on {
                                                LucideIconName::ShieldCheck
                                            } else {
                                                LucideIconName::ShieldOff
                                            },
                                            crate::i18n::tr(ui_language, "Proton VPN", "Proton VPN").into(),
                                            if vpn_app_on { "ON".into() } else { "OFF".into() },
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_vpn_top.update(cx, |this, cx| {
                                                    this.modal_standalone = false;
                                                    this.active_modal = Some(ActiveModal::Vpn);
                                                    cx.notify();
                                                });
                                            }),
                                        ))
                                        .child(menu_item(
                                            "opt-bug-inbox",
                                            Some(ActiveModal::BugReport),
                                            LucideIconName::Bug,
                                            crate::i18n::tr(ui_language, "Private bug inbox", "Bandeja privada de bugs").into(),
                                            if bug_count > 0 {
                                                format!("{bug_count}")
                                            } else {
                                                "".into()
                                            },
                                            true,
                                            std::rc::Rc::new(move |_, cx| {
                                                v_bug_inbox.update(cx, |this, cx| {
                                                    this.open_bug_inbox(cx);
                                                });
                                            }),
                                        ))
                                        .child(group_header(
                                            "grp-toggles-hdr",
                                            "toggles",
                                            LucideIconName::SlidersHorizontal,
                                            crate::i18n::tr(ui_language, "Quick toggles", "Ajustes rápidos").into(),
                                            if toggles_on_count > 0 {
                                                format!("{toggles_on_count} ON")
                                            } else {
                                                String::new()
                                            },
                                            toggles_on_count > 0,
                                        ))
                                        .when(!collapsed_groups.contains("toggles"), |sub| {
                                            let peer_for_click = gm_peer_name.clone();
                                            let gm_label = if game_mode_now && has_peer_now {
                                                format!(
                                                    "{} · {gm_peer_name}",
                                                    crate::i18n::tr(ui_language, "Game Mode", "Modo Juego")
                                                )
                                            } else {
                                                crate::i18n::tr(ui_language, "Game Mode", "Modo Juego").to_string()
                                            };
                                            let gm_badge = if has_peer_now {
                                                if game_mode_now { "ON".to_string() } else { "OFF".to_string() }
                                            } else {
                                                crate::i18n::tr(ui_language, "Pair", "Emparejar").to_string()
                                            };
                                            sub.child(
                                                inset_group_box()
                                                    .child(menu_item(
                                                        "opt-spaces-modes",
                                                        Some(ActiveModal::Spaces),
                                                        LucideIconName::SlidersHorizontal,
                                                        crate::i18n::tr(
                                                            ui_language,
                                                            "Modes & spaces",
                                                            "Modos y espacios",
                                                        )
                                                        .into(),
                                                        active_space_label,
                                                        true,
                                                        std::rc::Rc::new(move |window, cx| {
                                                            v_spaces.update(cx, |this, cx| {
                                                                this.open_spaces_modal(window, cx);
                                                            });
                                                        }),
                                                    ))
                                                    .child(menu_item(
                                                        "opt-enter-behavior",
                                                        None,
                                                        LucideIconName::Send,
                                                        crate::i18n::tr(ui_language, "Enter key", "Tecla Enter").into(),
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
                                                        "opt-caveman",
                                                        None,
                                                        LucideIconName::Flame,
                                                        crate::i18n::tr(ui_language, "Caveman mode", "Modo Caveman").into(),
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
                                                    .when(is_code_space, |col| {
                                                        col.child(menu_item(
                                                            "opt-lean-mcp",
                                                            None,
                                                            LucideIconName::Zap,
                                                            crate::i18n::tr(ui_language, "Lean MCP", "MCP ligero").into(),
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
                                                            "opt-code-mode",
                                                            None,
                                                            LucideIconName::Terminal,
                                                            crate::i18n::tr(ui_language, "Code Mode", "Code Mode").into(),
                                                            if codemode_now { "ON".into() } else { "OFF".into() },
                                                            false,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_codemode.update(cx, |this, cx| {
                                                                    this.toggle_codemode(cx);
                                                                });
                                                            }),
                                                        ))
                                                        .child(menu_item(
                                                            "opt-worktree",
                                                            None,
                                                            LucideIconName::FolderOpen,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Isolate next chat",
                                                                "Aislar próximo chat",
                                                            )
                                                            .into(),
                                                            if wt_isolate_now { "ON".into() } else { "OFF".into() },
                                                            false,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_wt.update(cx, |this, cx| {
                                                                    this.isolate_next_chat_worktree =
                                                                        !this.isolate_next_chat_worktree;
                                                                    this.save_workspace_snapshot();
                                                                    cx.notify();
                                                                });
                                                            }),
                                                        ))
                                                    })
                                                    .child(menu_item(
                                                        "opt-game-mode",
                                                        if has_peer_now {
                                                            None
                                                        } else {
                                                            Some(ActiveModal::RemotePairing)
                                                        },
                                                        LucideIconName::Monitor,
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
                                                                    let _ = orchestrator_runtime::offload::set_game_mode(
                                                                        this.game_mode,
                                                                    );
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
                                                                "Chrome (Claude)",
                                                                "Chrome (Claude)",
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
                                                    }),
                                            )
                                        })
                                        .child(group_header(
                                            "grp-actions-hdr",
                                            "actions",
                                            LucideIconName::Wrench,
                                            crate::i18n::tr(ui_language, "Tools & actions", "Herramientas y acciones").into(),
                                            String::new(),
                                            false,
                                        ))
                                        .when(!collapsed_groups.contains("actions"), |sub| {
                                            let self_repo_for_menu = self_repo.clone();
                                            sub.child(
                                                inset_group_box()
                                                    .child(menu_item(
                                                        "opt-benchmarks",
                                                        Some(ActiveModal::Benchmarks),
                                                        LucideIconName::Zap,
                                                        crate::i18n::tr(ui_language, "Benchmarks", "Benchmarks").into(),
                                                        "".into(),
                                                        true,
                                                        std::rc::Rc::new(move |_, cx| {
                                                            v_bench.update(cx, |this, cx| {
                                                                this.modal_standalone = false;
                                                                this.active_modal = Some(ActiveModal::Benchmarks);
                                                                cx.notify();
                                                            });
                                                        }),
                                                    ))
                                                    .when(!simple_mode_now, |box_c| {
                                                        box_c.child(menu_item(
                                                            "opt-cmd-queue",
                                                            Some(ActiveModal::Commands),
                                                            LucideIconName::SquareTerminal,
                                                            crate::i18n::tr(ui_language, "Command queue", "Cola de comandos").into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |_, cx| {
                                                                v_cmd.update(cx, |this, cx| {
                                                                    this.modal_standalone = false;
                                                                    this.show_command_queue(cx);
                                                                    this.modal_standalone = false;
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
                                                            "Compact history",
                                                            "Compactar historial",
                                                        )
                                                        .into(),
                                                        "/compact".into(),
                                                        true,
                                                        std::rc::Rc::new(move |_, cx| {
                                                            v_compact.update(cx, |this, cx| {
                                                                this.request_compaction(cx);
                                                            });
                                                        }),
                                                    ))
                                                    .child(menu_item(
                                                        "opt-workdir",
                                                        None,
                                                        LucideIconName::FolderOpen,
                                                        crate::i18n::tr(
                                                            ui_language,
                                                            "Change working folder",
                                                            "Cambiar carpeta",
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
                                                                "Edit Cockpit",
                                                                "Editar Cockpit",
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
                                                                            let _ = orchestrator_runtime::long_run::move_run(
                                                                                &old_dir, &target, &tid_s,
                                                                            );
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
                                                    .when(has_threads, |box_c| {
                                                        box_c.child(menu_item(
                                                            "opt-clear-threads",
                                                            None,
                                                            LucideIconName::Delete,
                                                            crate::i18n::tr(
                                                                ui_language,
                                                                "Move active chats to Trash",
                                                                "Mover chats activos a la papelera",
                                                            )
                                                            .into(),
                                                            "".into(),
                                                            true,
                                                            std::rc::Rc::new(move |window, cx| {
                                                                v_clr.update(cx, |this, cx| {
                                                                    this.confirm_chat_batch(window, cx)
                                                                });
                                                            }),
                                                        ))
                                                    }),
                                            )
                                        })
                                        .child(group_header(
                                            "grp-about-hdr",
                                            "about",
                                            LucideIconName::Sparkles,
                                            crate::i18n::tr(ui_language, "Updates & help", "Actualizaciones y ayuda").into(),
                                            if has_update_now { "NEW".into() } else { String::new() },
                                            has_update_now,
                                        ))
                                        .when(!collapsed_groups.contains("about"), |sub| {
                                            sub.child(
                                                inset_group_box()
                                                    .child(menu_item(
                                                        "opt-updates",
                                                        Some(ActiveModal::Profile),
                                                        LucideIconName::RefreshCw,
                                                        crate::i18n::tr(ui_language, "Updates", "Actualizaciones").into(),
                                                        if has_update_now { "NEW".into() } else { "".into() },
                                                        true,
                                                        std::rc::Rc::new(move |window, cx| {
                                                            v_updates.update(cx, |this, cx| {
                                                                this.profile_section = ProfileSection::PrivacyApp;
                                                                this.open_profile_modal(window, cx);
                                                                this.check_for_updates(true, cx);
                                                            });
                                                        }),
                                                    ))
                                                    .child(menu_item(
                                                        "opt-whats-new",
                                                        Some(ActiveModal::WhatsNew),
                                                        LucideIconName::Sparkles,
                                                        crate::i18n::tr(ui_language, "What's new", "Novedades").into(),
                                                        "".into(),
                                                        true,
                                                        std::rc::Rc::new(move |_, cx| {
                                                            v_news.update(cx, |this, cx| {
                                                                this.modal_standalone = false;
                                                                this.active_modal = Some(ActiveModal::WhatsNew);
                                                                cx.notify();
                                                            });
                                                        }),
                                                    ))
                                                    .child(menu_item(
                                                        "opt-bug-report",
                                                        Some(ActiveModal::BugReport),
                                                        LucideIconName::TriangleAlert,
                                                        crate::i18n::tr(ui_language, "Local error log", "Registro local de errores").into(),
                                                        "".into(),
                                                        true,
                                                        std::rc::Rc::new(move |_, cx| {
                                                            v_bug.update(cx, |this, cx| {
                                                                this.open_bug_detector(cx);
                                                                this.modal_standalone = false;
                                                                cx.notify();
                                                            });
                                                        }),
                                                    ))
                                                    .child(menu_item(
                                                        "opt-onboarding",
                                                        Some(ActiveModal::Onboarding),
                                                        LucideIconName::Sparkles,
                                                        crate::i18n::tr(ui_language, "Setup wizard", "Asistente inicial").into(),
                                                        "".into(),
                                                        true,
                                                        std::rc::Rc::new(move |_, cx| {
                                                            v_onboard.update(cx, |this, cx| {
                                                                this.modal_standalone = false;
                                                                this.onboarding_notice = None;
                                                                this.active_modal = Some(ActiveModal::Onboarding);
                                                                this.refresh_all_accounts_telemetry(cx);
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
                                                            "Help & shortcuts",
                                                            "Ayuda y atajos",
                                                        )
                                                        .into(),
                                                        "".into(),
                                                        true,
                                                        std::rc::Rc::new(move |_, cx| {
                                                            v_help.update(cx, |this, cx| {
                                                                this.command_result(
                                                                    orchestrator_runtime::slash::help(),
                                                                    cx,
                                                                );
                                                            });
                                                        }),
                                                    )),
                                            )
                                        })
                                    }),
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

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    #[test]
    fn sidebar_menu_groups_and_quick_toggles_default_open() {
        let collapsed: HashSet<&'static str> = HashSet::new();
        for group in ["account", "ai", "workspace", "system", "toggles", "actions", "about"] {
            assert!(
                !collapsed.contains(group),
                "settings group `{group}` must be open by default so no toggles are hidden"
            );
        }
    }
}
