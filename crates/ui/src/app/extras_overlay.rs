//! Contenedor de superposición para modales flotantes de Cockpit.

use super::*;

/// Returns `true` for settings/menu/workspace hub modals that display the persistent
/// left navigation sidebar so users can jump between any menu option in one click
/// without closing the modal and re-opening the profile dropdown.
pub(in crate::app) fn is_menu_hub_modal(modal: ActiveModal) -> bool {
    matches!(
        modal,
        ActiveModal::Profile
            | ActiveModal::Appearance
            | ActiveModal::Accounts
            | ActiveModal::Usage
            | ActiveModal::Bridges
            | ActiveModal::Projects
            | ActiveModal::RemotePairing
            | ActiveModal::Skills
            | ActiveModal::Models
            | ActiveModal::Benchmarks
            | ActiveModal::LiveVoice
            | ActiveModal::ImportHistory
            | ActiveModal::Commands
            | ActiveModal::Onboarding
            | ActiveModal::BugReport
            | ActiveModal::Presets
            | ActiveModal::WhatsNew
            | ActiveModal::TodoList
            | ActiveModal::StarredOutputs
            | ActiveModal::Trash
            | ActiveModal::TriageInbox
            | ActiveModal::AssistantBot
    )
}

impl AgentCockpitApp {
    /// Persistent left navigation sidebar rendered inside all hub modals so every option
    /// from the profile dropdown menu is one click away from any submenu window.
    fn render_modal_hub_sidebar(
        &self,
        active_modal: ActiveModal,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let row_hover = pal.row_hover;
        let (display, subtitle, initial, avatar_path) = self.resolved_user_identity();
        let avatar_rev = self.avatar_revision as usize;
        let menu_scroll = self.modal_menu_scroll.clone();

        let bridges_on = self.bridge_state.values().filter(|s| s.enabled).count()
            + self.custom_bridges.iter().filter(|c| c.enabled).count();
        let projects_count = self
            .open_projects
            .iter()
            .filter(|p| !is_general_chat_dir(p))
            .count();
        let skills_count = self.skills.len();
        let bug_count = self.bug_logs.len();
        let live_voice_active = self.live_voice.is_active();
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
        let simple_mode_now = self.simple_mode;
        let lang_code = if lang == crate::i18n::UiLanguage::En { "EN" } else { "ES" };

        let view = cx.entity().clone();
        let nav_row = |id: &'static str,
                       target: ActiveModal,
                       icon: LucideIconName,
                       label: &'static str,
                       badge: Option<String>,
                       on_pick: std::rc::Rc<dyn Fn(&mut Window, &mut gpui::App)>| {
            let active = active_modal == target;
            h_flex()
                .id(id)
                .w_full()
                .px_2p5()
                .py(px(6.))
                .rounded(crate::theme::radius::control())
                .items_center()
                .justify_between()
                .gap_2()
                .cursor_pointer()
                .when(active, |r| {
                    r.bg(pal.row_active)
                        .border_1()
                        .border_color(pal.row_active_border)
                })
                .when(!active, |r| {
                    r.border_1()
                        .border_color(rgba(0x00000000))
                        .hover(move |s| s.bg(row_hover))
                })
                .on_click(move |_, window, cx| on_pick(window, cx))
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
                                .text_color(if active { fg } else { muted }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .font_weight(if active {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(if active {
                                    fg
                                } else {
                                    gpui::Hsla { alpha: 0.88, ..fg }
                                })
                                .child(label),
                        ),
                )
                .when_some(badge.filter(|b| !b.is_empty()), |r, b| {
                    let is_on = b == "ON" || b.ends_with(" ON");
                    r.child(menu_pill_badge(b, is_on, false, is_dark, fg, muted))
                })
        };

        let section_hdr = |label: &'static str| {
            div()
                .px_2p5()
                .pt_2()
                .pb(px(2.))
                .text_size(px(9.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::Hsla { alpha: 0.62, ..muted })
                .child(label)
        };

        let v_profile = view.clone();
        let v_theme = view.clone();
        let v_flip = view.clone();
        let v_lang = view.clone();
        let v_simple = view.clone();
        let v_acc = view.clone();
        let v_use = view.clone();
        let v_br = view.clone();
        let v_proj = view.clone();
        let v_eq = view.clone();
        let v_sk = view.clone();
        let v_md = view.clone();
        let v_bench = view.clone();
        let v_live = view.clone();
        let v_bot = view.clone();
        let v_imp = view.clone();
        let v_cmd = view.clone();
        let v_todo = view.clone();
        let v_star = view.clone();
        let v_trash = view.clone();
        let v_onb = view.clone();
        let v_bug = view.clone();
        let v_news = view.clone();

        v_flex()
            .w(px(236.))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .bg(modal_surface_bg(is_dark))
            .border_r_1()
            .border_color(pal.hairline)
            .p_2p5()
            .gap_2()
            // Top profile pill
            .child(
                h_flex()
                    .id("modal-hub-profile-card")
                    .w_full()
                    .px_2()
                    .py_2()
                    .rounded(crate::theme::radius::control())
                    .bg(if active_modal == ActiveModal::Profile {
                        pal.row_active
                    } else {
                        pal.pill_bg
                    })
                    .border_1()
                    .border_color(if active_modal == ActiveModal::Profile {
                        pal.row_active_border
                    } else {
                        pal.hairline
                    })
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .on_click(move |_, window, cx| {
                        v_profile.update(cx, |this, cx| {
                            this.open_profile_modal(window, cx);
                        });
                    })
                    .child(profile_modal::render_user_avatar_circle(
                        "modal-hub-avatar",
                        avatar_rev,
                        30.,
                        avatar_path,
                        initial,
                        fg,
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(display),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(10.))
                                    .text_color(muted)
                                    .child(subtitle),
                            ),
                    ),
            )
            // Compact quick strip: Themes · Light/Dark · Language · Simple/Dev
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_1()
                    .child(
                        h_flex()
                            .id("modal-hub-quick-themes")
                            .flex_1()
                            .min_w_0()
                            .h(px(26.))
                            .px_2()
                            .rounded_full()
                            .bg(if active_modal == ActiveModal::Appearance {
                                pal.row_active
                            } else {
                                pal.pill_bg
                            })
                            .border_1()
                            .border_color(if active_modal == ActiveModal::Appearance {
                                pal.row_active_border
                            } else {
                                pal.hairline
                            })
                            .items_center()
                            .gap_1()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(move |_, _, cx| {
                                v_theme.update(cx, |this, cx| {
                                    this.active_modal = Some(ActiveModal::Appearance);
                                    cx.notify();
                                });
                            })
                            .child(Icon::new(LucideIconName::Palette).size(px(12.)).text_color(muted))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(crate::i18n::tr(lang, "Themes", "Temas")),
                            ),
                    )
                    .child(
                        div()
                            .id("modal-hub-quick-flip")
                            .flex_shrink_0()
                            .size(px(26.))
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(move |_, window, cx| {
                                v_flip.update(cx, |this, cx| {
                                    this.toggle_quick_light_dark(window, cx);
                                });
                            })
                            .child(
                                Icon::new(if is_dark {
                                    LucideIconName::Sun
                                } else {
                                    LucideIconName::Moon
                                })
                                .size(px(12.))
                                .text_color(fg),
                            ),
                    )
                    .child(
                        div()
                            .id("modal-hub-quick-lang")
                            .flex_shrink_0()
                            .h(px(26.))
                            .px_2()
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(move |_, window, cx| {
                                v_lang.update(cx, |this, cx| {
                                    this.toggle_ui_language(window, cx);
                                });
                            })
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(lang_code),
                            ),
                    )
                    .child(
                        div()
                            .id("modal-hub-quick-simple")
                            .flex_shrink_0()
                            .h(px(26.))
                            .px_2()
                            .rounded_full()
                            .bg(if simple_mode_now { pal.pill_active_bg } else { pal.pill_bg })
                            .border_1()
                            .border_color(if simple_mode_now {
                                pal.row_active_border
                            } else {
                                pal.hairline
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .tooltip(move |w, cx| {
                                make_wrapped_tooltip(
                                    if simple_mode_now {
                                        crate::i18n::tr(
                                            lang,
                                            "Simple mode ON (terminal hidden) — click for Developer mode",
                                            "Modo simple activo (terminal oculta) — clic para Modo desarrollador",
                                        )
                                    } else {
                                        crate::i18n::tr(
                                            lang,
                                            "Developer mode (terminal visible) — click for Simple mode",
                                            "Modo desarrollador (terminal visible) — clic para Modo simple",
                                        )
                                    }
                                    .into(),
                                    w,
                                    cx,
                                )
                            })
                            .on_click(move |_, _, cx| {
                                v_simple.update(cx, |this, cx| {
                                    this.set_simple_mode(!this.simple_mode, cx);
                                });
                            })
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(if simple_mode_now { "Simple" } else { "Dev" }),
                            ),
                    ),
            )
            // Scrollable menu navigation list
            .child(
                div()
                    .id("modal-hub-sidebar-scroll")
                    .track_scroll(&menu_scroll)
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pr_0p5()
                    .child(
                        v_flex()
                            .w_full()
                            .gap(px(1.5))
                            .child(section_hdr(crate::i18n::tr(lang, "ACCOUNT & WORKSPACE", "CUENTA Y ESPACIO")))
                            .child(nav_row(
                                "hub-nav-accounts",
                                ActiveModal::Accounts,
                                LucideIconName::LogIn,
                                crate::i18n::tr(lang, "Accounts", "Cuentas"),
                                None,
                                std::rc::Rc::new(move |_, cx| {
                                    v_acc.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::Accounts);
                                        this.refresh_all_accounts_telemetry(cx);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-usage",
                                ActiveModal::Usage,
                                LucideIconName::Zap,
                                crate::i18n::tr(lang, "Usage & limits", "Usos y límites"),
                                None,
                                std::rc::Rc::new(move |_, cx| {
                                    v_use.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::Usage);
                                        this.refresh_all_accounts_telemetry(cx);
                                        this.refresh_colab_status_async(cx);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-bridges",
                                ActiveModal::Bridges,
                                LucideIconName::Plug,
                                crate::i18n::tr(lang, "MCP & PC bridges", "Puentes MCP y PC"),
                                Some(if bridges_on > 0 {
                                    format!("{bridges_on} ON")
                                } else {
                                    "OFF".into()
                                }),
                                std::rc::Rc::new(move |_, cx| {
                                    v_br.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::Bridges);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-projects",
                                ActiveModal::Projects,
                                LucideIconName::FolderOpen,
                                crate::i18n::tr(lang, "Projects", "Proyectos"),
                                (projects_count > 0).then(|| format!("{projects_count}")),
                                std::rc::Rc::new(move |window, cx| {
                                    v_proj.update(cx, |this, cx| {
                                        this.open_projects_modal(None, window, cx);
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-devices",
                                ActiveModal::RemotePairing,
                                LucideIconName::Monitor,
                                crate::i18n::tr(lang, "Devices & phone QR", "Equipos y QR"),
                                None,
                                std::rc::Rc::new(move |_, cx| {
                                    v_eq.update(cx, |this, cx| {
                                        this.open_equipos(remote_view::EquiposTab::Local, cx);
                                    });
                                }),
                            ))
                            .child(section_hdr(crate::i18n::tr(lang, "TOOLS & AI", "HERRAMIENTAS E IA")))
                            .child(nav_row(
                                "hub-nav-skills",
                                ActiveModal::Skills,
                                LucideIconName::Sparkles,
                                crate::i18n::tr(lang, "Skills (/commands)", "Skills (/comandos)"),
                                (skills_count > 0).then(|| format!("{skills_count}")),
                                std::rc::Rc::new(move |_, cx| {
                                    v_sk.update(cx, |this, cx| {
                                        this.skills = skills::discover_skills(&this.working_dir);
                                        this.active_modal = Some(ActiveModal::Skills);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-models",
                                ActiveModal::Models,
                                LucideIconName::SlidersHorizontal,
                                crate::i18n::tr(lang, "Custom models", "Modelos personalizados"),
                                None,
                                std::rc::Rc::new(move |_, cx| {
                                    v_md.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::Models);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-benchmarks",
                                ActiveModal::Benchmarks,
                                LucideIconName::Sparkles,
                                crate::i18n::tr(lang, "Benchmarks", "Benchmarks"),
                                None,
                                std::rc::Rc::new(move |_, cx| {
                                    v_bench.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::Benchmarks);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-live-voice",
                                ActiveModal::LiveVoice,
                                LucideIconName::Mic,
                                crate::i18n::tr(lang, "Live Voice", "Voz en Vivo"),
                                Some(if live_voice_active { "ON".into() } else { "BYOK".into() }),
                                std::rc::Rc::new(move |_, cx| {
                                    v_live.update(cx, |this, cx| this.open_live_voice_modal(cx));
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-assistant-bot",
                                ActiveModal::AssistantBot,
                                LucideIconName::Bot,
                                crate::i18n::tr(lang, "Personal Assistant", "Asistente Personal"),
                                None,
                                std::rc::Rc::new(move |_, cx| {
                                    v_bot.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::AssistantBot);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-import",
                                ActiveModal::ImportHistory,
                                LucideIconName::Clock,
                                crate::i18n::tr(lang, "Import chats", "Traer chats"),
                                None,
                                std::rc::Rc::new(move |_, cx| {
                                    v_imp.update(cx, |this, cx| this.open_import_history(cx));
                                }),
                            ))
                            .when(!simple_mode_now, |col| {
                                col.child(nav_row(
                                    "hub-nav-commands",
                                    ActiveModal::Commands,
                                    LucideIconName::SquareTerminal,
                                    crate::i18n::tr(lang, "Command queue", "Cola de comandos"),
                                    None,
                                    std::rc::Rc::new(move |_, cx| {
                                        v_cmd.update(cx, |this, cx| this.show_command_queue(cx));
                                    }),
                                ))
                            })
                            .child(section_hdr(crate::i18n::tr(lang, "LISTS & SYSTEM", "LISTAS Y SISTEMA")))
                            .child(nav_row(
                                "hub-nav-todos",
                                ActiveModal::TodoList,
                                LucideIconName::Check,
                                crate::i18n::tr(lang, "To-Do List", "Tareas"),
                                (todo_pending_count > 0).then(|| format!("{todo_pending_count}")),
                                std::rc::Rc::new(move |_, cx| {
                                    v_todo.update(cx, |this, cx| {
                                        this.todo_link_picker_for = None;
                                        this.active_modal = Some(ActiveModal::TodoList);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-starred",
                                ActiveModal::StarredOutputs,
                                LucideIconName::Sparkles,
                                crate::i18n::tr(lang, "Starred", "Favoritos"),
                                (starred_count > 0).then(|| format!("{starred_count}")),
                                std::rc::Rc::new(move |_, cx| {
                                    v_star.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::StarredOutputs);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-trash",
                                ActiveModal::Trash,
                                LucideIconName::Delete,
                                crate::i18n::tr(lang, "Trash", "Papelera"),
                                (trash_count > 0).then(|| format!("{trash_count}")),
                                std::rc::Rc::new(move |_, cx| {
                                    v_trash.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::Trash);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-onboarding",
                                ActiveModal::Onboarding,
                                LucideIconName::SlidersHorizontal,
                                crate::i18n::tr(lang, "Setup wizard", "Asistente inicial"),
                                None,
                                std::rc::Rc::new(move |_, cx| {
                                    v_onb.update(cx, |this, cx| {
                                        this.onboarding_notice = None;
                                        this.active_modal = Some(ActiveModal::Onboarding);
                                        this.refresh_all_accounts_telemetry(cx);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-bugs",
                                ActiveModal::BugReport,
                                LucideIconName::Bug,
                                crate::i18n::tr(lang, "Technical errors", "Errores técnicos"),
                                (bug_count > 0).then(|| format!("{bug_count}")),
                                std::rc::Rc::new(move |_, cx| {
                                    v_bug.update(cx, |this, cx| this.open_bug_detector(cx));
                                }),
                            ))
                            .child(nav_row(
                                "hub-nav-whats-new",
                                ActiveModal::WhatsNew,
                                LucideIconName::Sparkles,
                                crate::i18n::tr(lang, "What's new", "Novedades"),
                                None,
                                std::rc::Rc::new(move |_, cx| {
                                    v_news.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::WhatsNew);
                                        cx.notify();
                                    });
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .px_2()
                    .pt_1p5()
                    .border_t_1()
                    .border_color(pal.hairline)
                    .text_size(px(10.))
                    .text_color(gpui::Hsla { alpha: 0.62, ..muted })
                    .child(format!("Cockpit v{}", env!("CARGO_PKG_VERSION"))),
            )
    }

    // =========================================================================
    // Rendering: Floating Card Views (Bridges, Skills, Accounts, Usage, Equipos, etc.)
    // =========================================================================
    pub(in crate::app) fn render_floating_modal_overlay(&self, modal: ActiveModal, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let modal_bg = crate::theme::current_palette().glass_hub_modal_bg();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let scrim = if is_dark { rgba(0x00000084) } else { rgba(0x00000038) };
        let row_hover = pal.row_hover;

        let (icon, title) = match modal {
            ActiveModal::Bridges => (
                LucideIconName::Plug,
                crate::i18n::tr(lang, "Providers, MCP & Skills", "Proveedores, MCP y Skills"),
            ),
            ActiveModal::Skills => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Skills (/commands)", "Skills (/comandos)"),
            ),
            ActiveModal::Models => (
                LucideIconName::SlidersHorizontal,
                crate::i18n::tr(lang, "Custom Models", "Modelos personalizados"),
            ),
            ActiveModal::Changes => (
                LucideIconName::FileText,
                crate::i18n::tr(lang, "Code Changes (Diff)", "Cambios en el Código (Diff)"),
            ),
            ActiveModal::Accounts => (
                LucideIconName::LogIn,
                crate::i18n::tr(lang, "Accounts & Sign-In", "Cuentas e Inicio de Sesión"),
            ),
            ActiveModal::Usage => (
                LucideIconName::Zap,
                crate::i18n::tr(lang, "Usage & Live Quotas", "Usos y Límites Reales"),
            ),
            ActiveModal::Benchmarks => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Benchmarks & Comparison", "Benchmarks y Comparativa Real"),
            ),
            ActiveModal::Commands => (
                LucideIconName::SquareTerminal,
                crate::i18n::tr(lang, "Command Queue", "Cola de comandos"),
            ),
            ActiveModal::RemotePairing => (
                LucideIconName::Monitor,
                crate::i18n::tr(lang, "Devices & Phone QR", "Equipos y QR para teléfono"),
            ),
            ActiveModal::ImportHistory => (
                LucideIconName::Clock,
                crate::i18n::tr(lang, "Import Existing Chats", "Traer conversaciones existentes"),
            ),
            ActiveModal::BugReport => (
                LucideIconName::Bug,
                crate::i18n::tr(lang, "Bug Detector (0 tokens)", "Detector de bugs (sin tokens)"),
            ),
            ActiveModal::QuickSearch => (
                LucideIconName::Search,
                crate::i18n::tr(lang, "Global Chat Search", "Búsqueda global en chats"),
            ),
            ActiveModal::CommandPalette => (
                LucideIconName::Search,
                crate::i18n::tr(lang, "Command Palette", "Paleta de comandos"),
            ),
            ActiveModal::Onboarding => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Getting Started", "Asistente inicial"),
            ),
            ActiveModal::Appearance => (
                LucideIconName::SlidersHorizontal,
                crate::i18n::tr(lang, "Appearance & Themes (18 presets)", "Apariencia y paletas (18 temas)"),
            ),
            ActiveModal::Profile => (
                LucideIconName::User,
                crate::i18n::tr(lang, "Your Profile & Account", "Tu perfil y cuenta"),
            ),
            ActiveModal::GitPublish => (
                LucideIconName::FileText,
                crate::i18n::tr(lang, "Git Publish · Commit, Push & PR", "Git Publish · Commit, Push y PR"),
            ),
            ActiveModal::TriageInbox => (
                LucideIconName::List,
                crate::i18n::tr(lang, "Triage Inbox (Active Chats)", "Bandeja Triage (Chats activos)"),
            ),
            ActiveModal::Presets => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "1-Click Presets (Pro & Simple)", "Presets 1-clic (Pro y Modo Simple)"),
            ),
            ActiveModal::BlindCompare => (
                LucideIconName::Zap,
                crate::i18n::tr(lang, "Blind A/B Compare + Synthesis", "Comparativa A/B ciega + Síntesis"),
            ),
            ActiveModal::LiveVoice => (
                LucideIconName::Mic,
                crate::i18n::tr(lang, "Live Voice (Gemini Live · BYOK)", "Voz en Vivo (Gemini Live · BYOK)"),
            ),
            ActiveModal::Projects => (
                LucideIconName::FolderOpen,
                crate::i18n::tr(lang, "Projects & Rules", "Proyectos y reglas"),
            ),
            ActiveModal::AssistantBot => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Personal Assistant Bot", "Asistente Personal (Bot)"),
            ),
            ActiveModal::WhatsNew => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "What's new in Cockpit", "Novedades de Cockpit"),
            ),
            ActiveModal::StarredOutputs => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Starred outputs", "Outputs favoritos"),
            ),
            ActiveModal::TodoList => (
                LucideIconName::Check,
                crate::i18n::tr(lang, "To-Do List", "Lista de Tareas"),
            ),
            ActiveModal::Trash => (
                LucideIconName::Close,
                crate::i18n::tr(lang, "Trash", "Papelera"),
            ),
        };

        let modal_seq = self.modal_anim_seq;
        let show_hub_sidebar = is_menu_hub_modal(modal);
        let modal_max_w = if show_hub_sidebar {
            MODAL_HUB_MAX_W
        } else {
            MODAL_MAX_W
        };
        div()
            .id("floating-modal-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .bg(scrim)
            .flex()
            .items_center()
            .justify_center()
            .px_4()
            .py_4()
            .on_click(cx.listener(|this, _, _, cx| {
                if this.active_modal == Some(ActiveModal::WhatsNew) {
                    orchestrator_runtime::updater::mark_current_version_seen();
                }
                this.active_modal = None;
                cx.notify();
            }))
            .child(
                v_flex()
                    .id("floating-modal-card")
                    .occlude()
                    .w_full()
                    .max_w(px(modal_max_w))
                    .h_full()
                    .max_h(px(MODAL_MAX_H))
                    .min_w_0()
                    .min_h_0()
                    .rounded(crate::theme::radius::panel())
                    .rounded_smoothing_ios()
                    .bg(modal_bg)
                    .border_1()
                    .border_color(pal.border)
                    .shadow(floating_card_shadow(is_dark, true))
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .w_full()
                            .h(px(50.))
                            .flex_shrink_0()
                            .rounded_tl(crate::theme::radius::panel_inner())
                            .rounded_tr(crate::theme::radius::panel_inner())
                            .px_5()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .border_b_1()
                            .border_color(pal.hairline)
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2p5()
                                    .child(
                                        div()
                                            .size(px(26.))
                                            .rounded_full()
                                            .bg(pal.pill_bg)
                                            .border_1()
                                            .border_color(pal.hairline)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .flex_shrink_0()
                                            .child(if modal == ActiveModal::StarredOutputs {
                                                let star_gold = gpui::rgb_to_hsla(if is_dark {
                                                    rgb(0xfbbf24)
                                                } else {
                                                    rgb(0xd97706)
                                                });
                                                Icon::empty()
                                                    .data(sidebar_rows::STAR_FILLED_ICON_SVG)
                                                    .size(px(13.))
                                                    .text_color(star_gold)
                                                    .into_any_element()
                                            } else if modal == ActiveModal::TodoList {
                                                Icon::empty()
                                                    .data(todo_trash_modals::TODO_CHECK_ICON_SVG)
                                                    .size(px(13.))
                                                    .text_color(cx.theme().primary)
                                                    .into_any_element()
                                            } else if modal == ActiveModal::Trash {
                                                Icon::empty()
                                                    .data(todo_trash_modals::TRASH_ICON_SVG)
                                                    .size(px(13.))
                                                    .text_color(muted)
                                                    .into_any_element()
                                            } else {
                                                Icon::new(icon)
                                                    .size(px(13.))
                                                    .text_color(muted)
                                                    .into_any_element()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(title),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_2()
                                    .child(menu_pill_badge("Esc", false, false, is_dark, fg, muted))
                                    .child(
                                        div()
                                            .id("close-modal-btn")
                                            .size(px(26.))
                                            .rounded_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(row_hover))
                                            .tooltip(move |w, cx| {
                                                make_wrapped_tooltip(
                                                    crate::i18n::tr(lang, "Close (Esc)", "Cerrar (Esc)").into(),
                                                    w,
                                                    cx,
                                                )
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if this.active_modal == Some(ActiveModal::WhatsNew) {
                                                    orchestrator_runtime::updater::mark_current_version_seen();
                                                }
                                                this.active_modal = None;
                                                cx.notify();
                                            }))
                                            .child(Icon::new(LucideIconName::Close).size(px(13.5)).text_color(muted)),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .w_full()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .when(show_hub_sidebar, |row| {
                                row.child(self.render_modal_hub_sidebar(modal, cx))
                            })
                            .child(if modal == ActiveModal::Profile {
                                div()
                                    .flex_1()
                                    .h_full()
                                    .min_w_0()
                                    .min_h_0()
                                    .overflow_hidden()
                                    .child(self.render_profile_modal(cx))
                                    .into_any_element()
                            } else {
                                div()
                                    .id("modal-scroll-body")
                                    .flex_1()
                                    .h_full()
                                    .min_w_0()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .overflow_x_hidden()
                                    .px_5()
                                    .py_4()
                                    .child(match modal {
                                        ActiveModal::Bridges => self.render_bridges_modal(cx).into_any_element(),
                                        ActiveModal::Skills => self.render_skills_modal(cx).into_any_element(),
                                        ActiveModal::Models => self.render_models_modal(cx).into_any_element(),
                                        ActiveModal::Changes => self.render_changes_modal(cx).into_any_element(),
                                        ActiveModal::Accounts => self.render_accounts_modal(cx).into_any_element(),
                                        ActiveModal::Usage => self.render_usage_modal(cx).into_any_element(),
                                        ActiveModal::Benchmarks => self.render_benchmarks_modal(cx).into_any_element(),
                                        ActiveModal::Commands => self.render_commands(cx).into_any_element(),
                                        ActiveModal::RemotePairing => self.render_equipos(cx).into_any_element(),
                                        ActiveModal::ImportHistory => {
                                            self.render_import_modal(cx).into_any_element()
                                        }
                                        ActiveModal::BugReport => {
                                            self.render_bug_modal(cx).into_any_element()
                                        }
                                        ActiveModal::QuickSearch => {
                                            self.render_quick_search_modal(cx).into_any_element()
                                        }
                                        ActiveModal::CommandPalette => {
                                            self.render_command_palette_modal(cx).into_any_element()
                                        }
                                        ActiveModal::Onboarding => {
                                            self.render_onboarding_modal(cx).into_any_element()
                                        }
                                        ActiveModal::Appearance => {
                                            self.render_appearance_modal(cx).into_any_element()
                                        }
                                        ActiveModal::Profile => unreachable!(),
                                        ActiveModal::GitPublish => {
                                            self.render_git_publish_modal(cx).into_any_element()
                                        }
                                        ActiveModal::TriageInbox => {
                                            self.render_triage_inbox_modal(cx).into_any_element()
                                        }
                                        ActiveModal::Presets => {
                                            self.render_presets_modal(cx).into_any_element()
                                        }
                                        ActiveModal::BlindCompare => {
                                            self.render_blind_compare_modal(cx).into_any_element()
                                        }
                                        ActiveModal::LiveVoice => {
                                            self.render_live_voice_settings_body(cx).into_any_element()
                                        }
                                        ActiveModal::Projects => {
                                            self.render_projects_modal(cx).into_any_element()
                                        }
                                        ActiveModal::AssistantBot => {
                                            self.render_assistant_bot_modal(cx).into_any_element()
                                        }
                                        ActiveModal::WhatsNew => {
                                            self.render_whats_new_modal(cx).into_any_element()
                                        }
                                        ActiveModal::StarredOutputs => {
                                            self.render_starred_outputs_modal(cx).into_any_element()
                                        }
                                        ActiveModal::TodoList => {
                                            self.render_todo_list_modal(cx).into_any_element()
                                        }
                                        ActiveModal::Trash => {
                                            self.render_trash_modal(cx).into_any_element()
                                        }
                                    })
                                    .into_any_element()
                            }),
                    )
                    .with_spring(
                        ("floating-modal-card-in", modal_seq),
                        gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                        |card, t| {
                            let k = t.clamp(0.0, 1.0);
                            card.opacity(k).mt(px(18.0 * (1.0 - k)))
                        },
                    ),
            )
            .with_animation(
                ("floating-modal-backdrop-in", modal_seq),
                Animation::new(Duration::from_millis(240)).with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                |bg, delta| bg.opacity(delta),
            )
    }

    pub(in crate::app) fn render_starred_outputs_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = crate::theme::current_palette();
        let star_gold = gpui::rgb_to_hsla(if is_dark {
            rgb(0xfbbf24)
        } else {
            rgb(0xd97706)
        });
        let card_bg = pal.pill_bg;
        let hover_bg = pal.row_hover;

        struct StarredItem {
            thread_id: ThreadId,
            thread_title: String,
            archived: bool,
            turn_ix: usize,
            turn_id: usize,
            model_label: String,
            preview: String,
            full_markdown: String,
        }

        let mut items: Vec<StarredItem> = Vec::new();
        for th in &self.threads {
            if th.is_trashed() {
                continue;
            }
            let clean_title = sidebar_rows::clean_sidebar_thread_title(&th.title, &th.working_dir);
            for (turn_ix, tu) in th.turns.iter().enumerate() {
                if !tu.is_user && tu.starred {
                    let full = tu.markdown_text.trim().to_string();
                    let collapsed: String = full.split_whitespace().collect::<Vec<_>>().join(" ");
                    let mut preview: String = collapsed.chars().take(240).collect();
                    if collapsed.chars().count() > 240 {
                        preview.push('…');
                    }
                    items.push(StarredItem {
                        thread_id: th.id,
                        thread_title: clean_title.clone(),
                        archived: th.archived,
                        turn_ix,
                        turn_id: tu.id,
                        model_label: tu.model_label.clone(),
                        preview,
                        full_markdown: full,
                    });
                }
            }
        }
        items.sort_by(|a, b| b.turn_id.cmp(&a.turn_id));

        if items.is_empty() {
            return v_flex()
                .w_full()
                .py_10()
                .items_center()
                .justify_center()
                .gap_2p5()
                .child(
                    div()
                        .size(px(40.))
                        .rounded_full()
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::empty()
                                .data(sidebar_rows::STAR_OUTLINE_ICON_SVG)
                                .size(px(18.))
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
                            "No starred outputs yet",
                            "Aún no tienes outputs favoritos",
                        )),
                )
                .child(
                    div()
                        .max_w(px(380.))
                        .text_center()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::tr(
                            lang,
                            "Click the star icon on any assistant response to save it here for quick access.",
                            "Haz clic en la estrella de cualquier respuesta del asistente para guardarla aquí y volver rápido.",
                        )),
                );
        }

        v_flex()
            .w_full()
            .gap_2p5()
            .children(items.into_iter().map(|item| {
                let tid = item.thread_id;
                let turn_ix = item.turn_ix;
                let turn_id = item.turn_id;
                let full_md = item.full_markdown;
                let copied = self
                    .copied_turn
                    .is_some_and(|(id, at)| id == turn_id && at.elapsed() < std::time::Duration::from_secs(2));
                v_flex()
                    .id(("starred-output-card", turn_id))
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .rounded_smoothing_ios()
                    .bg(card_bg)
                    .border_1()
                    .border_color(pal.hairline)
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
                                    .gap_1p5()
                                    .child(
                                        Icon::empty()
                                            .data(sidebar_rows::STAR_FILLED_ICON_SVG)
                                            .size(px(12.))
                                            .flex_shrink_0()
                                            .text_color(star_gold),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(item.thread_title),
                                    )
                                    .when(item.archived, |row| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .px(px(6.))
                                                .py(px(1.))
                                                .rounded_full()
                                                .bg(hover_bg)
                                                .text_size(px(9.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(lang, "Archived", "Archivado")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(10.5))
                                    .text_color(muted)
                                    .child(item.model_label),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_xs()
                            .line_height(px(17.))
                            .text_color(gpui::Hsla { alpha: 0.86, ..fg })
                            .child(item.preview),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_end()
                            .gap_1()
                            .child(
                                Button::new(("starred-open-btn", turn_id))
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::ArrowUpRight)
                                    .label(crate::i18n::tr(lang, "Open", "Abrir"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.switch_to_thread(tid, window, cx);
                                        this.jump_to_turn(turn_ix, cx);
                                        this.active_modal = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(("starred-copy-btn", turn_id))
                                    .xsmall()
                                    .ghost()
                                    .icon(if copied {
                                        LucideIconName::Check
                                    } else {
                                        LucideIconName::Copy
                                    })
                                    .label(if copied {
                                        crate::i18n::tr(lang, "Copied", "Copiado")
                                    } else {
                                        crate::i18n::tr(lang, "Copy", "Copiar")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            full_md.clone(),
                                        ));
                                        this.copied_turn =
                                            Some((turn_id, std::time::Instant::now()));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(("starred-unstar-btn", turn_id))
                                    .xsmall()
                                    .ghost()
                                    .label(crate::i18n::tr(lang, "Unstar", "Quitar"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_star_turn(tid, turn_id, cx);
                                    })),
                            ),
                    )
            }))
    }

}

#[cfg(test)]
mod modal_hub_tests {
    use super::*;

    #[test]
    fn menu_hub_sidebar_applies_to_settings_windows_and_skips_ephemeral_overlays() {
        assert!(is_menu_hub_modal(ActiveModal::Profile));
        assert!(is_menu_hub_modal(ActiveModal::Appearance));
        assert!(is_menu_hub_modal(ActiveModal::Accounts));
        assert!(is_menu_hub_modal(ActiveModal::Bridges));
        assert!(is_menu_hub_modal(ActiveModal::TodoList));
        assert!(is_menu_hub_modal(ActiveModal::Trash));
        assert!(is_menu_hub_modal(ActiveModal::StarredOutputs));
        assert!(is_menu_hub_modal(ActiveModal::AssistantBot));
        assert!(!is_menu_hub_modal(ActiveModal::QuickSearch));
        assert!(!is_menu_hub_modal(ActiveModal::CommandPalette));
        assert!(!is_menu_hub_modal(ActiveModal::Changes));
        assert!(!is_menu_hub_modal(ActiveModal::GitPublish));
    }
}
