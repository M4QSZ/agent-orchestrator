// cockpit-size: Modal de bienvenida acopla selección de modo, banner gratis, grid de motores y extras con estado compartido.
//! Modal de bienvenida inicial sobrio y minimalista para elegir modo y conectar motores en 1 clic.

use crate::readability::ui_px;
use super::*;
use workspace_state::spaces::SpaceMode;

impl AgentCockpitApp {
    pub(in crate::app) fn render_onboarding_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let card = cx.theme().sidebar;
        let surface = modal_surface_bg(is_dark);
        let card_hover = gpui::rgb_to_hsla(if is_dark { rgba(0xffffff0b) } else { rgba(0x00000006) });
        let sel_bg = gpui::rgb_to_hsla(if is_dark { rgba(0xffffff12) } else { rgba(0x0000000a) });
        let sel_border = gpui::rgb_to_hsla(if is_dark { rgba(0xffffff48) } else { rgba(0x00000044) });
        let simple = self.simple_mode;
        let active_mode = self.spaces.current().mode;
        let p2p = orchestrator_runtime::p2p_iroh::status();
        let lan_ready = p2p.lan_url.is_some();

        let any_ready = self
            .account_telemetry
            .iter()
            .any(|t| t.as_ref().is_some_and(|acc| acc.logged_in));
        let connecting_kind = self.onboarding_connecting;
        let engines: [(&str, &str, &str, AgentKind, bool); 4] = if simple {
            [
                (
                    crate::i18n::t("Free AI (no account needed)", "IA Gratis (sin crear cuenta)"),
                    crate::i18n::t("Works instantly with no signup or payment ($0)", "Funciona al instante sin registrarte ni pagar ($0)"),
                    crate::i18n::t("Enable", "Activar"),
                    AgentKind::OpenCode,
                    true,
                ),
                (
                    "Google Gemini",
                    crate::i18n::t("Sign in with your Google account", "Inicia sesión con tu cuenta de Google"),
                    crate::i18n::t("Connect", "Conectar"),
                    AgentKind::Antigravity,
                    false,
                ),
                (
                    "ChatGPT",
                    crate::i18n::t("Sign in with your OpenAI account", "Inicia sesión con tu cuenta de OpenAI"),
                    crate::i18n::t("Connect", "Conectar"),
                    AgentKind::CodexCli,
                    false,
                ),
                (
                    "Claude",
                    crate::i18n::t("Sign in with your Anthropic account", "Inicia sesión con tu cuenta de Anthropic"),
                    crate::i18n::t("Connect", "Conectar"),
                    AgentKind::ClaudeCode,
                    false,
                ),
            ]
        } else {
            [
                (
                    crate::i18n::t("OpenCode Zen (Free)", "OpenCode Zen (Gratis)"),
                    crate::i18n::t("Ready with no account or subscription ($0)", "Listo sin cuenta ni suscripción ($0)"),
                    crate::i18n::t("Enable", "Activar"),
                    AgentKind::OpenCode,
                    true,
                ),
                (
                    "Google Gemini (Antigravity)",
                    crate::i18n::t("Access with your Google account", "Acceso con tu cuenta de Google"),
                    crate::i18n::t("Connect", "Conectar"),
                    AgentKind::Antigravity,
                    false,
                ),
                (
                    "ChatGPT (Codex)",
                    crate::i18n::t("Access with your OpenAI account", "Acceso con tu cuenta de OpenAI"),
                    crate::i18n::t("Connect", "Conectar"),
                    AgentKind::CodexCli,
                    false,
                ),
                (
                    "Claude",
                    crate::i18n::t("Access with your Anthropic account", "Acceso con tu cuenta de Anthropic"),
                    crate::i18n::t("Connect", "Conectar"),
                    AgentKind::ClaudeCode,
                    false,
                ),
            ]
        };

        let mode_card = |id: &'static str,
                         mode: SpaceMode,
                         icon: LucideIconName,
                         title: &'static str,
                         desc: &'static str,
                         cx: &mut Context<Self>| {
            let picked = active_mode == mode;
            v_flex()
                .id(id)
                .flex_1()
                .min_w_0()
                .p_3()
                .gap_1p5()
                .rounded(crate::theme::radius::surface())
                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .cursor_pointer()
                .border_1()
                .border_color(if picked { sel_border } else { border })
                .bg(if picked { sel_bg } else { card })
                .hover(move |s| s.bg(if picked { sel_bg } else { card_hover }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_or_create_space_mode(mode, window, cx);
                }))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            h_flex()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(Icon::new(icon).size(ui_px(14.)).flex_shrink_0().text_color(fg))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(title),
                                ),
                        )
                        .when(picked, |row| {
                            row.child(menu_pill_badge(
                                crate::i18n::t("Active", "Activo"),
                                true,
                                false,
                                is_dark,
                                fg,
                                muted,
                            ))
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .whitespace_normal()
                        .child(desc),
                )
        };

        v_flex()
            .gap_4()
            // ── 1. Perfil / Modo de uso (cuadrícula 2x2 de 4 perfiles) ──
            .child(
                v_flex()
                    .gap_2()
                    .child(modal_section_label(crate::i18n::t("1 · USAGE PROFILE", "1 · PERFIL DE USO"), muted))
                    .child(
                        v_flex()
                            .w_full()
                            .gap_2p5()
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_2p5()
                                    .child(mode_card(
                                        "onboard-mode-chat",
                                        SpaceMode::SimpleChat,
                                        LucideIconName::MessageSquare,
                                        crate::i18n::t("Chat / Everyday", "Chat / Diario"),
                                        crate::i18n::t(
                                            "Clean interface without technical jargon. Ideal for writing, questions, and quick help.",
                                            "Interfaz limpia sin jerga técnica. Ideal para redactar, dudas y ayuda rápida.",
                                        ),
                                        cx,
                                    ))
                                    .child(mode_card(
                                        "onboard-mode-work",
                                        SpaceMode::Work,
                                        LucideIconName::FolderOpen,
                                        crate::i18n::t("Work / Study", "Trabajo / Estudio"),
                                        crate::i18n::t(
                                            "Projects, documents, PDFs, Office files, and daily workflows without dev clutter.",
                                            "Proyectos, documentos, PDFs, Office y tareas diarias sin ruido técnico.",
                                        ),
                                        cx,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_2p5()
                                    .child(mode_card(
                                        "onboard-mode-creative",
                                        SpaceMode::Creative,
                                        LucideIconName::Palette,
                                        crate::i18n::t("Creative / Studio", "Creativo / Studio"),
                                        crate::i18n::t(
                                            "Canva templates, Blender 3D, Roblox Studio, and visual media with clean studio tools.",
                                            "Plantillas Canva, Blender 3D, Roblox Studio y media visual en un entorno limpio.",
                                        ),
                                        cx,
                                    ))
                                    .child(mode_card(
                                        "onboard-mode-dev",
                                        SpaceMode::Programming,
                                        LucideIconName::SquareTerminal,
                                        crate::i18n::t("Developer / Dev", "Programador / Dev"),
                                        crate::i18n::t(
                                            "Full environment with diffs, terminal, model selector, quotas, MCP bridges, and Git.",
                                            "Entorno completo con diffs, terminal, selector de modelos, cuotas, puentes MCP y Git.",
                                        ),
                                        cx,
                                    )),
                            ),
                    ),
            )
            // ── 2. Motores de IA (lista limpia plana con divisores sutiles, sin cajas anidadas) ──
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(modal_section_label(crate::i18n::t("2 · CONNECT AN AI", "2 · CONECTA UNA IA"), muted))
                            .when(!simple, |row| {
                                row.child(
                                    Button::new("onboard-open-accounts")
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Manage accounts", "Gestionar cuentas"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.active_modal = Some(ActiveModal::Accounts);
                                            this.refresh_all_accounts_telemetry(cx);
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    // Option 5: Top Free ($0) banner + symmetric 2-column grid for subscription engines
                    .child({
                        let (free_label, free_desc, free_btn, free_kind, free_zero) = engines[0];
                        let ready = self.account_telemetry[kind_slot(free_kind)]
                            .as_ref()
                            .is_some_and(|t| t.logged_in);
                        let is_busy = connecting_kind == Some(free_kind);
                        let installed = self.detected_clis.map(|v| v[kind_slot(free_kind)]);
                        let ok_col = theme_pal.ok;
                        let dot_col = if ready { ok_col } else { rgba(0x71717a99) };
                        let banner_bg = gpui::rgb_to_hsla(gpui::Rgba {
                            alpha: if is_dark { 0.10 } else { 0.08 },
                            ..ok_col
                        });
                        let banner_border = gpui::rgb_to_hsla(gpui::Rgba {
                            alpha: if is_dark { 0.34 } else { 0.38 },
                            ..ok_col
                        });
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .px_3p5()
                            .py_2p5()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(banner_border)
                            .bg(banner_bg)
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2p5()
                                    .child(
                                        div()
                                            .size(ui_px(28.))
                                            .rounded(crate::theme::radius::control())
                                            .bg(pal.pill_bg)
                                            .border_1()
                                            .border_color(banner_border)
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(LucideIconName::Sparkles)
                                                    .size(ui_px(15.5))
                                                    .text_color(gpui::rgb_to_hsla(ok_col)),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(fg)
                                                            .child(free_label),
                                                    )
                                                    .child(status_dot(dot_col))
                                                    .when(ready, |r| {
                                                        r.child(
                                                            div()
                                                                .text_size(ui_px(10.5))
                                                                .text_color(gpui::rgb_to_hsla(ok_col))
                                                                .child(crate::i18n::t("Ready", "Listo")),
                                                        )
                                                    })
                                                    .when(!any_ready && !ready, |r| {
                                                        r.child(menu_pill_badge(
                                                            crate::i18n::t("Easiest", "Más fácil"),
                                                            true,
                                                            false,
                                                            is_dark,
                                                            fg,
                                                            muted,
                                                        ))
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(11.))
                                                    .text_color(muted)
                                                    .truncate()
                                                    .child(match (ready, installed) {
                                                        (false, Some(true)) => crate::i18n::t("CLI detected. Activate to connect.", "CLI detectada. Actívala para conectar."),
                                                        (false, Some(false)) if cfg!(target_os = "macos") => crate::i18n::t("Installs Homebrew and Node if needed", "Instala Homebrew y Node si faltan"),
                                                        (false, Some(false)) => crate::i18n::t("Installs Node and the CLI if needed", "Instala Node y la CLI si faltan"),
                                                        _ => free_desc,
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new(("onboard-connect-engine", 0usize))
                                    .xsmall()
                                    .rounded_full()
                                    .disabled(connecting_kind.is_some())
                                    .loading(is_busy)
                                    .when(!ready && !any_ready, |b| b.primary())
                                    .when(!ready && any_ready, |b| b.outline())
                                    .when(ready, |b| b.ghost())
                                    .label(if is_busy {
                                        crate::i18n::t("Preparing…", "Preparando…")
                                    } else if ready {
                                        crate::i18n::t("Reconnect", "Reconectar")
                                    } else {
                                        match installed {
                                            Some(true) => crate::i18n::t("Activate CLI", "Activar CLI"),
                                            Some(false) => crate::i18n::t("Install & connect", "Instalar y conectar"),
                                            None => free_btn,
                                        }
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.start_onboarding_engine_connect(free_kind, free_zero, cx);
                                    })),
                            )
                    })
                    .child({
                        let grok_ready = orchestrator_runtime::cli_catalog::resolve("grok").is_some()
                            || std::env::var("XAI_API_KEY")
                                .ok()
                                .is_some_and(|v| !v.trim().is_empty());
                        let grok_accent = if is_dark { rgb(0xf4f4f5) } else { rgb(0x18181b) };
                        let grok_dot = if grok_ready { theme_pal.ok } else { rgba(0x71717a99) };
                        let grok_card = h_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .p_2p5()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(pal.hairline)
                            .bg(surface)
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .size(ui_px(26.))
                                            .rounded(crate::theme::radius::control())
                                            .bg(pal.pill_bg)
                                            .border_1()
                                            .border_color(pal.hairline)
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(crate::usage_ring::provider_mark_by_slug(
                                                "xai",
                                                grok_accent,
                                                16.0,
                                            )),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(fg)
                                                            .child(if simple { "Grok" } else { "Grok (xAI)" }),
                                                    )
                                                    .child(status_dot(grok_dot))
                                                    .when(grok_ready, |r| {
                                                        r.child(
                                                            div()
                                                                .text_size(ui_px(10.))
                                                                .text_color(gpui::rgb_to_hsla(theme_pal.ok))
                                                                .child(crate::i18n::t("Ready", "Listo")),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.5))
                                                    .text_color(muted)
                                                    .truncate()
                                                    .child(crate::i18n::t(
                                                        "SuperGrok / xAI API · Grok CLI",
                                                        "SuperGrok / xAI API · Grok CLI",
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("onboard-connect-grok")
                                    .xsmall()
                                    .rounded_full()
                                    .when(!grok_ready, |b| b.outline())
                                    .when(grok_ready, |b| b.ghost())
                                    .label(if grok_ready {
                                        crate::i18n::t("Manage", "Gestionar")
                                    } else {
                                        crate::i18n::t("Connect", "Conectar")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.account_tab_grok = true;
                                        this.active_modal = Some(ActiveModal::Accounts);
                                        cx.notify();
                                    })),
                            );

                        let render_paid_card = |ix: usize, (label, desc, btn_label, kind, free_zero): (&'static str, &'static str, &'static str, AgentKind, bool), cx: &mut Context<Self>| {
                            let ready = self.account_telemetry[kind_slot(kind)]
                                .as_ref()
                                .is_some_and(|t| t.logged_in);
                            let is_busy = connecting_kind == Some(kind);
                            let installed = self.detected_clis.map(|v| v[kind_slot(kind)]);
                            let brand = crate::usage_ring::brand_accent_for_model(kind, "", is_dark);
                            let dot_col = if ready { theme_pal.ok } else { rgba(0x71717a99) };
                            let icon_el = match kind {
                                AgentKind::Antigravity => {
                                    crate::usage_ring::provider_mark_by_slug("gemini", brand, 16.0)
                                }
                                _ => crate::usage_ring::provider_mark_for_model(kind, "", brand, 16.0),
                            };
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .p_2p5()
                                .rounded(crate::theme::radius::surface())
                                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .size(ui_px(26.))
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(icon_el),
                                        )
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_1()
                                                        .child(
                                                            div()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(fg)
                                                                .child(label),
                                                        )
                                                        .child(status_dot(dot_col))
                                                        .when(ready, |r| {
                                                            r.child(
                                                                div()
                                                                    .text_size(ui_px(10.))
                                                                    .text_color(gpui::rgb_to_hsla(theme_pal.ok))
                                                                    .child(crate::i18n::t("Ready", "Listo")),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.5))
                                                        .text_color(muted)
                                                        .truncate()
                                                        .child(match (ready, installed) {
                                                            (false, Some(true)) => crate::i18n::t("CLI detected. Activate to connect.", "CLI detectada. Actívala para conectar."),
                                                            (false, Some(false)) if kind == AgentKind::Antigravity => crate::i18n::t("Install Google CLI, then sign in", "Instala la CLI de Google e inicia sesión"),
                                                            (false, Some(false)) if cfg!(target_os = "macos") => crate::i18n::t("Installs Homebrew and Node if needed", "Instala Homebrew y Node si faltan"),
                                                            (false, Some(false)) => crate::i18n::t("Installs Node and the CLI if needed", "Instala Node y la CLI si faltan"),
                                                            _ => desc,
                                                        }),
                                                ),
                                        ),
                                )
                                .child(
                                    Button::new(("onboard-connect-engine", ix))
                                        .xsmall()
                                        .rounded_full()
                                        .disabled(connecting_kind.is_some())
                                        .loading(is_busy)
                                        .when(!ready, |b| b.outline())
                                        .when(ready, |b| b.ghost())
                                        .label(if is_busy {
                                            crate::i18n::t("Preparing…", "Preparando…")
                                        } else if ready {
                                            crate::i18n::t("Reconnect", "Reconectar")
                                        } else {
                                            match installed {
                                                Some(true) => crate::i18n::t("Activate", "Activar"),
                                                Some(false) => crate::i18n::t("Install", "Instalar"),
                                                None => btn_label,
                                            }
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.start_onboarding_engine_connect(kind, free_zero, cx);
                                        })),
                                )
                        };

                        v_flex()
                            .w_full()
                            .gap_2()
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_2()
                                    .child(render_paid_card(1, engines[1], cx))
                                    .child(render_paid_card(2, engines[2], cx)),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_2()
                                    .child(render_paid_card(3, engines[3], cx))
                                    .child(grok_card),
                            )
                    })
                    .when_some(
                        self.render_agy_login_assistant("onboard-agy", true, cx),
                        |col, card| col.child(card),
                    )
                    .when_some(self.onboarding_notice.clone(), |col, msg| {
                        col.child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .rounded(crate::theme::radius::control())
                                .bg(pal.pill_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                .child(div().flex_1().min_w_0().text_xs().text_color(fg).whitespace_normal().child(msg))
                                .child(
                                    div()
                                        .id("onboard-clear-notice")
                                        .cursor_pointer()
                                        .text_xs()
                                        .text_color(muted)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.onboarding_notice = None;
                                            cx.notify();
                                        }))
                                        .child("×"),
                                ),
                        )
                    }),
            )
            // ── 3. Extras rápidos (misma estética sobria de 2 tarjetas que arriba) ──
            .when(!simple, |col| {
                col.child(
                    v_flex()
                        .gap_2()
                        .child(modal_section_label(crate::i18n::t("3 · OPTIONAL CONNECTIONS", "3 · CONEXIONES OPCIONALES"), muted))
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2p5()
                                .flex_wrap()
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w(ui_px(260.))
                                        .p_3()
                                        .justify_between()
                                        .items_center()
                                        .gap_2p5()
                                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .bg(surface)
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .child(Icon::new(LucideIconName::Plug).size(ui_px(13.)).text_color(muted))
                                                        .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg).child(crate::i18n::t("MCP Bridges", "Puentes MCP"))),
                                                )
                                                .child(div().text_size(ui_px(11.)).text_color(muted).child(crate::i18n::t("Sync tools across all your engines.", "Sincroniza herramientas en todos tus motores."))),
                                        )
                                        .child(
                                            Button::new("onboard-sync-mcp")
                                                .xsmall()
                                                .outline()
                                                .label(crate::i18n::t("Sync", "Sincronizar"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    let _ = bridges::regenerate_mcp_file(
                                                        &this.bridge_state,
                                                        &this.custom_bridges,
                                                        this.pc_control,
                                                    );
                                                    this.onboarding_notice = Some(crate::i18n::t("MCP bridges synced.", "Puentes MCP sincronizados.").into());
                                                    cx.notify();
                                                })),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w(ui_px(260.))
                                        .p_3()
                                        .justify_between()
                                        .items_center()
                                        .gap_2p5()
                                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .bg(surface)
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .child(Icon::new(LucideIconName::QrCode).size(ui_px(13.)).text_color(muted))
                                                        .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg).child(crate::i18n::t("Phone & Laptop", "Teléfono y Laptop"))),
                                                )
                                                .child(div().text_size(ui_px(11.)).text_color(muted).child(
                                                    if lan_ready {
                                                        crate::i18n::t("Pair in 1 scan over Wi-Fi or 4G.", "Empareja en 1 escaneo por Wi-Fi o 4G.")
                                                    } else {
                                                        crate::i18n::t("Link your phone with a QR code.", "Vincula tu teléfono con código QR.")
                                                    }
                                                )),
                                        )
                                        .child(
                                            Button::new("onboard-open-qr")
                                                .xsmall()
                                                .outline()
                                                .label(crate::i18n::t("Open QR", "Abrir QR"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.active_modal = Some(ActiveModal::RemotePairing);
                                                    this.check_pairing(cx);
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        ),
                )
            })
            .when(!simple, |col| col.child(self.render_privacy_transparency_card(true, cx)))
            .child(
                h_flex()
                    .pt_1()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(ui_px(11.))
                            .text_color(muted)
                            .child(if any_ready {
                                crate::i18n::t(
                                    "All set. You can switch modes anytime from your profile.",
                                    "Todo listo. Puedes cambiar de modo cuando quieras desde tu perfil.",
                                )
                            } else if simple {
                                crate::i18n::t(
                                    "Your chats are stored on your device. You can start free in 1 click.",
                                    "Tus chats se guardan en tu equipo. Puedes empezar gratis en 1 clic.",
                                )
                            } else {
                                crate::i18n::t(
                                    "Enable Free AI above in 1 click or connect your favorite account.",
                                    "Activa la IA Gratis arriba en 1 clic o conecta tu cuenta favorita.",
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .when(!any_ready && simple, |row| {
                                row.child(
                                    Button::new("onboard-quick-free")
                                        .small()
                                        .primary()
                                        .label(crate::i18n::t("Start free ($0)", "Empezar gratis ($0)"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.start_onboarding_engine_connect(AgentKind::OpenCode, true, cx);
                                            let done = orchestrator_runtime::skills::app_data_dir().join("onboarding_done.json");
                                            let _ = orchestrator_runtime::workspace_state::atomic_write_bytes(&done, b"true");
                                            this.save_workspace_snapshot();
                                            this.active_modal = None;
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                Button::new("onboard-finish")
                                    .small()
                                    .when(any_ready || !simple, |b| b.primary())
                                    .when(!any_ready && simple, |b| b.ghost())
                                    .label(if any_ready {
                                        crate::i18n::t("Start chatting", "Empezar a chatear")
                                    } else if simple {
                                        crate::i18n::t("Not now", "Ahora no")
                                    } else {
                                        crate::i18n::t("Get started", "Empezar")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let done = orchestrator_runtime::skills::app_data_dir().join("onboarding_done.json");
                                        let _ = orchestrator_runtime::workspace_state::atomic_write_bytes(&done, b"true");
                                        let _ = bridges::regenerate_mcp_file(
                                            &this.bridge_state,
                                            &this.custom_bridges,
                                            this.pc_control,
                                        );
                                        this.save_workspace_snapshot();
                                        this.active_modal = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }
}
