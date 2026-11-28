//! Menú de herramientas extra y contenedor de superposición para modales flotantes.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_extras_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let browser = self.browser;
        let is_claude = self.current_model().kind == AgentKind::ClaudeCode;
        let caveman = self.caveman_mode;
        let pc_ctrl = self.pc_control;
        let lean_mcp = self.lean_mcp;
        let wt_isolate = self.isolate_next_chat_worktree;
        let game_mode = self.game_mode;
        let has_peer = !self.peers.peers.is_empty();
        let peer_name = self
            .peers
            .peers
            .first()
            .map(|p| p.label.clone())
            .unwrap_or_else(|| "Equipo remoto".into());
        let active_toggles = usize::from(caveman)
            + usize::from(pc_ctrl)
            + usize::from(lean_mcp)
            + usize::from(wt_isolate)
            + usize::from(game_mode)
            + usize::from(is_claude && browser);
        let view = cx.entity().clone();

        let chrome_line = if is_claude {
            format!("\n• Chrome (Claude): {}", if browser { "ON" } else { "OFF" })
        } else {
            String::new()
        };
        let game_mode_line = if game_mode {
            format!("ON ({peer_name})")
        } else if has_peer {
            format!("OFF ({peer_name})")
        } else {
            "OFF (sin equipo emparejado)".into()
        };
        let active_summary = format!(
            "Ajustes de sesión:\n• Caveman: {}\n• MCP ligero: {}\n• Control PC: {}\n• Worktree aislado: {}\n• Modo Juego: {}{}",
            if caveman { "ON (~70% ahorro)" } else { "OFF" },
            if lean_mcp { "ON (solo Cockpit)" } else { "OFF" },
            if pc_ctrl { "ON (JPEG + clics)" } else { "OFF" },
            if wt_isolate { "ON" } else { "OFF" },
            game_mode_line,
            chrome_line,
        );

        let is_dark = cx.theme().is_dark();
        let pill_bg = if is_dark { rgba(0xffffff09) } else { rgba(0x00000005) };
        let pill_border = if is_dark { rgba(0xffffff16) } else { rgba(0x00000012) };
        let icon_color = cx.theme().muted_foreground;
        let count_color = cx.theme().foreground;

        style_menu_popover(
            Popover::new("composer-tools-popover")
                .anchor(Anchor::BottomLeft),
            is_dark,
        )
            .trigger(
                Button::new("composer-tools-trigger")
                    .xsmall()
                    .ghost()
                    .rounded_full()
                    .bg(pill_bg)
                    .border_1()
                    .border_color(pill_border)
                    .tooltip(active_summary)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(Icon::new(LucideIconName::Settings).xsmall().text_color(icon_color))
                            .when(active_toggles > 0, |row| {
                                row.child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(count_color)
                                        .child(format!("{active_toggles}")),
                                )
                            }),
                    ),
            )
            .content(move |_, _, pop_cx| {
                let is_dark = pop_cx.theme().is_dark();
                let pal = floating_palette(is_dark);
                let fg = pop_cx.theme().foreground;
                let muted = pop_cx.theme().muted_foreground;
                let row_hover = pal.row_hover;
                let v_b = view.clone();
                let v_cav = view.clone();
                let v_pc = view.clone();
                let v_lean = view.clone();
                let v_wt = view.clone();
                let v_gm = view.clone();
                let v_cmp = view.clone();
                let v_usage = view.clone();
                let gm_peer_name = peer_name.clone();

                let state_badge = move |on: bool| {
                    menu_pill_badge(if on { "ON" } else { "OFF" }, on, false, is_dark, fg, muted)
                };

                v_flex()
                    .w(px(292.))
                    .gap(px(2.))
                    .child(menu_section_header("SESIÓN Y AHORRO", muted))
                    .child(
                        div()
                            .id("tool-caveman-toggle")
                            .px_2p5()
                            .py(px(6.5))
                            .rounded(px(9.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(pop_cx.listener(move |_, _, _, cx| {
                                v_cav.update(cx, |this, cx| {
                                    this.caveman_mode = !this.caveman_mode;
                                    cx.notify();
                                });
                            }))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(Icon::new(LucideIconName::Flame).size(px(13.)).text_color(muted))
                                            .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..fg }).child("Modo Caveman (ahorro tokens)")),
                                    )
                                    .child(state_badge(caveman)),
                            ),
                    )
                    .child(
                        div()
                            .id("tool-lean-mcp-toggle")
                            .px_2p5()
                            .py(px(6.5))
                            .rounded(px(9.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(pop_cx.listener(move |_, _, _, cx| {
                                v_lean.update(cx, |this, cx| {
                                    this.lean_mcp = !this.lean_mcp;
                                    cx.notify();
                                });
                            }))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(Icon::new(LucideIconName::Zap).size(px(13.)).text_color(muted))
                                            .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..fg }).child("MCP ligero (solo Cockpit)")),
                                    )
                                    .child(state_badge(lean_mcp)),
                            ),
                    )
                    .child(
                        div()
                            .id("tool-pc-toggle")
                            .px_2p5()
                            .py(px(6.5))
                            .rounded(px(9.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(pop_cx.listener(move |_, _, _, cx| {
                                v_pc.update(cx, |this, cx| {
                                    this.pc_control = !this.pc_control;
                                    let _ = bridges::save_state_with_pc(&this.bridge_state, this.pc_control);
                                    let pc_now = this.pc_control;
                                    cx.background_spawn(async move {
                                        let _ = bridges::sync_to_antigravity(pc_now);
                                    })
                                    .detach();
                                    cx.notify();
                                });
                            }))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(Icon::new(LucideIconName::Monitor).size(px(13.)).text_color(muted))
                                            .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..fg }).child("Control PC y visión JPEG")),
                                    )
                                    .child(state_badge(pc_ctrl)),
                            ),
                    )
                    .child(
                        div()
                            .id("tool-worktree-toggle")
                            .px_2p5()
                            .py(px(6.5))
                            .rounded(px(9.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(pop_cx.listener(move |_, _, _, cx| {
                                v_wt.update(cx, |this, cx| {
                                    this.isolate_next_chat_worktree = !this.isolate_next_chat_worktree;
                                    cx.notify();
                                });
                            }))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(Icon::new(LucideIconName::FolderOpen).size(px(13.)).text_color(muted))
                                            .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..fg }).child("Aislar próximo chat (Worktree)")),
                                    )
                                    .child(state_badge(wt_isolate)),
                            ),
                    )
                    .child({
                        let peer_for_click = gm_peer_name.clone();
                        let gm_label = if game_mode && has_peer {
                            format!("Modo Juego · {gm_peer_name}")
                        } else {
                            "Modo Juego (offload)".to_string()
                        };
                        let gm_badge = if has_peer {
                            state_badge(game_mode)
                        } else {
                            menu_pill_badge("Emparejar", false, false, is_dark, fg, muted)
                        };
                        div()
                            .id("tool-game-mode-toggle")
                            .px_2p5()
                            .py(px(6.5))
                            .rounded(px(9.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                let mut should_dismiss = false;
                                v_gm.update(cx, |this, cx| {
                                    if this.peers.peers.is_empty() {
                                        this.open_equipos(remote_view::EquiposTab::Add, cx);
                                        this.prompt_opt_notice = Some(
                                            "Empareja otro equipo en Equipos (Wi-Fi directo, 0 apps externas) para activar Modo Juego.".into(),
                                        );
                                        should_dismiss = true;
                                    } else {
                                        this.game_mode = !this.game_mode;
                                        let _ = orchestrator_runtime::offload::set_game_mode(this.game_mode);
                                        this.prompt_opt_notice = Some(if this.game_mode {
                                            format!("Modo Juego ACTIVADO: los próximos prompts correrán en {peer_for_click}.")
                                        } else {
                                            "Modo Juego desactivado: prompts corren en este equipo.".into()
                                        });
                                    }
                                    cx.notify();
                                });
                                if should_dismiss {
                                    pop.dismiss(window, cx);
                                }
                            }))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_2()
                                            .items_center()
                                            .child(Icon::new(LucideIconName::SlidersHorizontal).size(px(13.)).text_color(muted))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_xs()
                                                    .text_color(gpui::Hsla { alpha: 0.9, ..fg })
                                                    .child(gm_label),
                                            ),
                                    )
                                    .child(gm_badge),
                            )
                    })
                    .when(is_claude, |col| {
                        col.child(
                            div()
                                .id("pick-browser-toggle")
                                .px_2p5()
                                .py(px(6.5))
                                .rounded(px(9.))
                                .cursor_pointer()
                                .hover(move |s| s.bg(row_hover))
                                .on_click(pop_cx.listener(move |_, _, _, cx| {
                                    v_b.update(cx, |this, cx| {
                                        this.browser = !this.browser;
                                        cx.notify();
                                    });
                                }))
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .items_center()
                                                .child(Icon::new(LucideIconName::Eye).size(px(13.)).text_color(muted))
                                                .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..fg }).child("Navegador Chrome (Claude)")),
                                        )
                                        .child(state_badge(browser)),
                                ),
                        )
                    })
                    .child(menu_divider(is_dark))
                    .child(menu_section_header("CONTEXTO Y USO", muted))
                    .child(
                        div()
                            .id("tool-compact-now")
                            .px_2p5()
                            .py(px(6.5))
                            .rounded(px(9.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                v_cmp.update(cx, |this, cx| {
                                    this.request_compaction(cx);
                                });
                                pop.dismiss(window, cx);
                            }))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(Icon::new(LucideIconName::Minimize2).size(px(13.)).text_color(muted))
                                            .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..fg }).child("Compactar historial ahora")),
                                    )
                                    .child(menu_pill_badge("/compact", false, false, is_dark, fg, muted)),
                            ),
                    )
                    .child(
                        div()
                            .id("tool-usage-action")
                            .px_2p5()
                            .py(px(6.5))
                            .rounded(px(9.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                v_usage.update(cx, |this, cx| {
                                    this.active_modal = Some(ActiveModal::Usage);
                                    this.refresh_all_accounts_telemetry(cx);
                                    cx.notify();
                                });
                                pop.dismiss(window, cx);
                            }))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(Icon::new(LucideIconName::Clock).size(px(13.)).text_color(muted))
                                            .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..fg }).child("Usos y cuotas en vivo")),
                                    )
                                    .child(Icon::new(LucideIconName::ChevronRight).size(px(12.)).text_color(muted)),
                            ),
                    )
            })
    }

    // =========================================================================
    // Rendering: Floating Card Views (Bridges, Skills, Accounts, Usage, Equipos, etc.)
    // =========================================================================
    pub(in crate::app) fn render_floating_modal_overlay(&self, modal: ActiveModal, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let scrim = if is_dark { rgba(0x00000084) } else { rgba(0x00000038) };
        let row_hover = pal.row_hover;

        let (icon, title, max_w, compact_height) = match modal {
            ActiveModal::Bridges => (LucideIconName::Plug, "Proveedores, MCP y Skills", px(1040.), false),
            ActiveModal::Skills => (LucideIconName::Sparkles, "Skills (/comandos)", px(920.), false),
            ActiveModal::Models => (LucideIconName::SlidersHorizontal, "Modelos personalizados", px(940.), false),
            ActiveModal::Changes => (LucideIconName::FileText, "Cambios en el Código (Diff)", px(1020.), false),
            ActiveModal::Accounts => (LucideIconName::LogIn, "Cuentas e Inicio de Sesión", px(640.), true),
            ActiveModal::Usage => (LucideIconName::Zap, "Usos y Límites Reales", px(980.), false),
            ActiveModal::Benchmarks => (LucideIconName::Sparkles, "Benchmarks y Comparativa Real", px(980.), false),
            ActiveModal::Commands => (LucideIconName::SquareTerminal, "Cola de comandos", px(840.), true),
            ActiveModal::RemotePairing => (LucideIconName::Monitor, "Equipos y QR para teléfono", px(760.), false),
            ActiveModal::ImportHistory => (LucideIconName::Clock, "Traer conversaciones existentes", px(860.), false),
            ActiveModal::BugReport => (LucideIconName::Bug, "Detector de bugs (sin tokens)", px(860.), false),
            ActiveModal::QuickSearch => (LucideIconName::Search, "Búsqueda global en chats", px(680.), true),
            ActiveModal::CommandPalette => (LucideIconName::Search, "Paleta de comandos", px(620.), true),
            ActiveModal::Onboarding => (LucideIconName::Sparkles, "Asistente inicial", px(820.), false),
            ActiveModal::Appearance => (LucideIconName::SlidersHorizontal, "Apariencia y paletas (18 temas)", px(900.), false),
            ActiveModal::Profile => (LucideIconName::LogIn, "Tu perfil, sesión y privacidad", px(760.), false),
            ActiveModal::GitPublish => (LucideIconName::FileText, "Git Publish · Commit, Push y PR", px(820.), false),
            ActiveModal::TriageInbox => (LucideIconName::List, "Bandeja Triage (Chats activos)", px(760.), true),
            ActiveModal::Presets => (LucideIconName::Sparkles, "Presets 1-clic (Pro y Modo Simple)", px(720.), true),
            ActiveModal::BlindCompare => (LucideIconName::Zap, "Comparativa A/B ciega + Síntesis", px(980.), false),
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
            .px_6()
            .py_6()
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_modal = None;
                cx.notify();
            }))
            .child(
                v_flex()
                    .id("floating-modal-card")
                    .occlude()
                    .w_full()
                    .max_w(max_w)
                    .when(compact_height, |c| c.max_h(px(660.)))
                    .when(!compact_height, |c| c.h_full().max_h(px(780.)))
                    .min_w_0()
                    .min_h_0()
                    .rounded(px(16.))
                    .bg(pal.card_bg)
                    .border_1()
                    .border_color(pal.border)
                    .shadow(floating_card_shadow(is_dark, true))
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .w_full()
                            .flex_shrink_0()
                            .rounded_tl(px(15.))
                            .rounded_tr(px(15.))
                            .px_5()
                            .py_3()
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
                                            .size(px(24.))
                                            .rounded(px(7.))
                                            .bg(pal.pill_bg)
                                            .border_1()
                                            .border_color(pal.hairline)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .flex_shrink_0()
                                            .child(Icon::new(icon).size(px(13.)).text_color(muted)),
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
                                            .rounded(px(8.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(row_hover))
                                            .tooltip(|w, cx| make_wrapped_tooltip("Cerrar (Esc)".into(), w, cx))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.active_modal = None;
                                                cx.notify();
                                            }))
                                            .child(Icon::new(LucideIconName::Close).size(px(13.5)).text_color(muted)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("modal-scroll-body")
                            .flex_1()
                            .w_full()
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
                                ActiveModal::Profile => {
                                    self.render_profile_modal(cx).into_any_element()
                                }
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
                            }),
                    ),
            )
    }

}
