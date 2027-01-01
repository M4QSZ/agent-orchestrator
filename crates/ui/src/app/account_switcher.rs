// cockpit-size: El selector comparte estado de perfiles y eventos de autenticación entre el menú y la página.
//! Selector de cuentas por motor y enrutador del panel lateral derecho.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_account_switcher_body(
        &self,
        prefix: &'static str,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let kind = self.account_tab;
        let is_busy = self.account_busy == Some(kind);
        let disable_actions = self.account_busy.is_some();
        let slot = kind_slot(kind);
        let kdot = kind_accent(kind, is_dark);
        let telemetry = self.account_telemetry[slot].clone().unwrap_or_default();
        let supports = accounts::supports_profiles(kind);
        let current_profile = self.account_choice[slot].clone();
        let mut profile_opts: Vec<(String, Option<String>)> = vec![("Default".into(), None)];
        if supports {
            profile_opts.extend(
                self.account_list[slot]
                    .iter()
                    .map(|p| (p.clone(), Some(p.clone()))),
            );
        }

        let fg = cx.theme().foreground;
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let surface = modal_surface_bg(is_dark);
        let seg_active_bg = pal.pill_active_bg;
        let seg_hover_bg = pal.row_hover;

        let (status_pill_text, status_dot_col) =
            match telemetry.auth_state.as_ref() {
                Some(accounts::AuthState::TokenNeedsRefresh { .. }) => (
                    crate::i18n::t("Auto-refresh on next turn", "Token se renovará al usar"),
                    theme_pal.warn,
                ),
                Some(accounts::AuthState::ProbeError {
                    transient: true,
                    proxy_error,
                }) => (
                    if *proxy_error {
                        crate::i18n::t("Waiting for VPN…", "Esperando VPN…")
                    } else {
                        crate::i18n::t("Verifying…", "Comprobando…")
                    },
                    theme_pal.warn,
                ),
                Some(accounts::AuthState::SessionExpired) => (
                    crate::i18n::t("Session expired", "Sesión expirada"),
                    theme_pal.warn,
                ),
                Some(accounts::AuthState::CliUnavailable) => (
                    crate::i18n::t("CLI not installed", "CLI no instalado"),
                    theme_pal.warn,
                ),
                Some(accounts::AuthState::Connected) => (
                    crate::i18n::t("Connected", "Conectado"),
                    theme_pal.ok,
                ),
                _ if telemetry.logged_in => (
                    crate::i18n::t("Connected", "Conectado"),
                    theme_pal.ok,
                ),
                _ => (
                    crate::i18n::t("Signed out", "Sin sesión"),
                    theme_pal.warn,
                ),
            };
        let subtitle_text = {
            let base = telemetry
                .plan_label
                .clone()
                .unwrap_or_else(|| telemetry.account_label.clone());
            if compact
                && telemetry
                    .auth_state
                    .as_ref()
                    .is_some_and(accounts::AuthState::is_transient)
            {
                if base.is_empty() {
                    status_pill_text.to_string()
                } else {
                    format!("{base} · {status_pill_text}")
                }
            } else {
                base
            }
        };
        let engine_login_status = (kind != AgentKind::Antigravity)
            .then(|| accounts::engine_login_status(kind));
        let engine_login_active = engine_login_status
            .as_ref()
            .is_some_and(|s| s.phase.is_active());

        let engine_list = [
            AgentKind::ClaudeCode,
            AgentKind::CodexCli,
            AgentKind::Antigravity,
            AgentKind::OpenCode,
        ];
        let engine_label = |k: AgentKind| -> &'static str {
            if self.simple_mode {
                match k {
                    AgentKind::ClaudeCode => "Claude",
                    AgentKind::CodexCli => "ChatGPT",
                    AgentKind::Antigravity => "Gemini",
                    AgentKind::OpenCode => crate::i18n::t("Free", "Gratis"),
                }
            } else if compact {
                kind_short(k)
            } else {
                k.display_name()
            }
        };
        let engine_icon = |k: AgentKind| -> gpui::AnyElement {
            if self.simple_mode && k == AgentKind::Antigravity {
                crate::usage_ring::provider_mark_by_slug("gemini", kind_accent(k, is_dark), 14.)
            } else if self.simple_mode && k == AgentKind::OpenCode {
                Icon::new(LucideIconName::Sparkles)
                    .size(ui_px(13.))
                    .text_color(gpui::rgb_to_hsla(theme_pal.ok))
                    .into_any_element()
            } else {
                crate::usage_ring::provider_mark(k, kind_accent(k, is_dark), 14.)
            }
        };

        let grok_accent = if is_dark { rgb(0xf4f4f5) } else { rgb(0x18181b) };
        let grok_cli_installed = orchestrator_runtime::cli_catalog::resolve("grok").is_some();
        let grok_api_configured = std::env::var("XAI_API_KEY")
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
            || self.custom_models.iter().any(|m| {
                let hay = format!("{} {} {}", m.id, m.label, m.hint).to_ascii_lowercase();
                hay.contains("grok") || hay.contains("xai") || hay.contains("x.ai")
            });
        let grok_connected = grok_cli_installed || grok_api_configured;
        let grok_active = self.account_tab_grok;

        let detail_col = if grok_active {
            let grok_status_text = if grok_cli_installed && grok_api_configured {
                crate::i18n::t("Connected (CLI + API)", "Conectado (CLI + API)")
            } else if grok_cli_installed {
                crate::i18n::t("CLI detected", "CLI detectado")
            } else if grok_api_configured {
                crate::i18n::t("API configured", "API configurada")
            } else {
                crate::i18n::t("Signed out", "Sin sesión")
            };
            let grok_dot_col = if grok_connected { theme_pal.ok } else { theme_pal.warn };
            let grok_sub = if grok_cli_installed {
                crate::i18n::t("SuperGrok / xAI · grok CLI installed", "SuperGrok / xAI · grok CLI instalado")
            } else {
                crate::i18n::t("SuperGrok / xAI API · npm i -g @vibe-kit/grok-cli", "SuperGrok / xAI API · npm i -g @vibe-kit/grok-cli")
            };
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(if compact { ui_px(8.) } else { ui_px(12.) })
                .child(
                    h_flex()
                        .p(if compact { ui_px(9.) } else { ui_px(12.) })
                        .gap_2p5()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .map(|group| settings_section(group, surface, pal.hairline))
                        .items_center()
                        .child(
                            div()
                                .size(if compact { ui_px(28.) } else { ui_px(34.) })
                                .rounded_full()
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
                                    if compact { 14. } else { 17. },
                                )),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .truncate()
                                        .child("Grok CLI · xAI"),
                                )
                                .child(
                                    h_flex()
                                        .min_w_0()
                                        .items_center()
                                        .gap_1p5()
                                        .child(status_dot(grok_dot_col))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .truncate()
                                                .child(grok_sub),
                                        ),
                                ),
                        )
                        .when(!compact, |row| {
                            row.child(settings_status_text(grok_status_text, grok_dot_col, muted))
                        }),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .flex_wrap()
                        .gap_1p5()
                        .child(
                            Button::new((prefix, 4901usize))
                                .xsmall()
                                .primary()
                                .icon(LucideIconName::Plug)
                                .label(crate::i18n::t("Configure xAI API key", "Configurar xAI API key"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_modal = Some(ActiveModal::Models);
                                    cx.notify();
                                })),
                        )
                        .when(!grok_cli_installed, |row| {
                            row.child(
                                Button::new((prefix, 4902usize))
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::Copy)
                                    .label(crate::i18n::t("Copy CLI install", "Copiar comando CLI"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            "npm i -g @vibe-kit/grok-cli".into(),
                                        ));
                                        this.account_notice = Some(
                                            crate::i18n::t(
                                                "Copied: npm i -g @vibe-kit/grok-cli",
                                                "Copiado: npm i -g @vibe-kit/grok-cli",
                                            )
                                            .into(),
                                        );
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .when_some(self.account_notice.clone(), |card, msg| {
                    card.child(div().text_size(ui_px(10.)).text_color(muted).child(msg))
                })
        } else {
            v_flex()
            .flex_1()
            .min_w_0()
            .gap(if compact { ui_px(8.) } else { ui_px(12.) })
            .child(
                h_flex()
                    .p(if compact { ui_px(9.) } else { ui_px(12.) })
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, surface, pal.hairline))
                    .items_center()
                    .child(
                        div()
                            .size(if compact { ui_px(28.) } else { ui_px(34.) })
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if self.simple_mode && kind == AgentKind::Antigravity {
                                crate::usage_ring::provider_mark_by_slug(
                                    "gemini",
                                    kdot,
                                    if compact { 14. } else { 17. },
                                )
                            } else if self.simple_mode && kind == AgentKind::OpenCode {
                                Icon::new(LucideIconName::Sparkles)
                                    .size(ui_px(if compact { 13. } else { 16. }))
                                    .text_color(gpui::rgb_to_hsla(theme_pal.ok))
                                    .into_any_element()
                            } else {
                                crate::usage_ring::provider_mark(
                                    kind,
                                    kdot,
                                    if compact { 14. } else { 17. },
                                )
                            }),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .truncate()
                                    .child(telemetry.email.clone().unwrap_or_else(|| {
                                        if telemetry.account_label.is_empty() {
                                            kind.display_name().into()
                                        } else {
                                            telemetry.account_label.clone()
                                        }
                                    })),
                            )
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(status_dot(status_dot_col))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(ui_px(10.5))
                                            .text_color(muted)
                                            .truncate()
                                            .child(subtitle_text),
                                    ),
                            ),
                    )
                    .when(!compact, |row| {
                        row.child(settings_status_text(
                            status_pill_text,
                            status_dot_col,
                            muted,
                        ))
                    }),
            )
            .when(!telemetry.providers.is_empty(), |card| {
                card.child(
                    h_flex()
                        .gap_1p5()
                        .flex_wrap()
                        .children(telemetry.providers.iter().enumerate().map(|(p_ix, pid)| {
                            let p_slug = pid.clone();
                            let err_col = theme_pal.err;
                            let p_col = crate::usage_ring::brand_accent_for_model(
                                AgentKind::OpenCode,
                                pid,
                                is_dark,
                            );
                            h_flex()
                                .px_2p5()
                                .py(ui_px(3.))
                                .gap_1p5()
                                .rounded_full()
                                .map(|group| settings_section(group, pal.pill_bg, pal.hairline))
                                .items_center()
                                .child(crate::usage_ring::provider_mark_for_model(
                                    AgentKind::OpenCode,
                                    pid,
                                    p_col,
                                    12.,
                                ))
                                .child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(pretty_provider_name(pid)),
                                )
                                .child(
                                    div()
                                        .id((prefix, 1000 + p_ix))
                                        .cursor_pointer()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .hover(move |s| s.text_color(err_col))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.disconnect_opencode_provider(p_slug.clone(), cx);
                                        }))
                                        .child("×"),
                                )
                        })),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(if supports {
                        h_flex()
                            .gap_1()
                            .items_center()
                            .flex_wrap()
                            .children(profile_opts.into_iter().enumerate().map(|(ix, (label, val))| {
                                let active = current_profile == val;
                                div()
                                    .id((prefix, 2000 + ix))
                                    .px_2p5()
                                    .min_h(ui_px(crate::theme::controls::ROW_H)).flex().items_center().justify_center().rounded_full()
                                    .cursor_pointer()
                                    .text_size(ui_px(11.))
                                    .when(active, |d| {
                                        d.bg(seg_active_bg)
                                            .text_color(fg)
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                    })
                                    .when(!active, |d| {
                                        d.text_color(muted).hover(move |s| s.bg(seg_hover_bg).text_color(fg))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select_account(val.clone(), cx);
                                    }))
                                    .child(label)
                            }))
                            .child(
                                Button::new((prefix, 3000usize))
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Plus)
                                    .tooltip(crate::i18n::t(
                                        "Add another account. Each profile stores an independent session so you can switch in 1 click.",
                                        "Añadir otra cuenta. Cada perfil guarda una sesión independiente para alternar cuentas en 1 clic.",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| this.add_account(cx))),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .text_size(ui_px(11.))
                            .text_color(muted)
                            .child(if kind == AgentKind::OpenCode {
                                crate::i18n::t("Connected providers", "Proveedores conectados")
                            } else {
                                crate::i18n::t("Google / Antigravity session", "Sesión Google / Antigravity")
                            })
                            .into_any_element()
                    })
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .flex_wrap()
                            .when(!telemetry.logged_in, |r| {
                                r.child(
                                    Button::new((prefix, 4001usize))
                                        .xsmall()
                                        .disabled(disable_actions)
                                        .loading(is_busy)
                                        .primary()
                                        .icon(LucideIconName::LogIn)
                                        .label(if kind == AgentKind::OpenCode {
                                            crate::i18n::t(
                                                "Connect Copilot Free",
                                                "Conectar Copilot Free",
                                            )
                                        } else {
                                            crate::i18n::t("Sign in", "Entrar")
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.login_current_account(cx);
                                        })),
                                )
                            })
                            .when(
                                !telemetry.logged_in
                                    && kind == AgentKind::CodexCli
                                    && !engine_login_active
                                    && !compact,
                                |r| {
                                    r.child(
                                        Button::new((prefix, 4005usize))
                                            .xsmall()
                                            .disabled(disable_actions)
                                            .ghost()
                                            .icon(LucideIconName::QrCode)
                                            .label(crate::i18n::t("Device code", "Código dispositivo"))
                                            .tooltip(crate::i18n::t(
                                                "Sign in via device code (codex login --device-auth)",
                                                "Iniciar sesión por código de dispositivo (codex login --device-auth)",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.login_current_account_device_auth(
                                                    AgentKind::CodexCli,
                                                    cx,
                                                );
                                            })),
                                    )
                                },
                            )
                            .when(
                                telemetry.logged_in
                                    && kind == AgentKind::OpenCode
                                    && !telemetry.providers.iter().any(|p| p == "github-copilot"),
                                |r| {
                                    r.child(
                                        settings_soft_button(
                                            (prefix, 4001usize),
                                            crate::i18n::t(
                                                "Connect Copilot Free",
                                                "Conectar Copilot Free",
                                            ),
                                            is_dark,
                                            fg,
                                        )
                                        .when(disable_actions, |b| b.opacity(0.5))
                                        .when(!disable_actions, |b| {
                                            b.on_click(cx.listener(|this, _, _, cx| {
                                                this.login_current_account(cx);
                                            }))
                                        }),
                                    )
                                },
                            )
                            .when(telemetry.logged_in, |r| {
                                r.child(
                                    settings_soft_button(
                                        (prefix, 4002usize),
                                        crate::i18n::t("Sign out", "Salir"),
                                        is_dark,
                                        fg,
                                    )
                                    .when(disable_actions, |b| b.opacity(0.5))
                                    .when(!disable_actions, |b| {
                                        b.on_click(cx.listener(|this, _, _, cx| {
                                            this.logout_current_account(cx);
                                        }))
                                    })
                                    .tooltip(|w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::t(
                                                "Sign out of this service/profile",
                                                "Cerrar sesión de este servicio/perfil",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    }),
                                )
                            })
                            .child(
                                Button::new((prefix, 4003usize))
                                    .xsmall()
                                    .disabled(disable_actions)
                                    .loading(is_busy)
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .tooltip(crate::i18n::t("Refresh", "Actualizar"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.check_account_status(cx);
                                    })),
                            )
                            .when(current_profile.is_some(), |r| {
                                let profile_name = current_profile
                                    .clone()
                                    .unwrap_or_default();
                                r.child(
                                    Button::new((prefix, 4004usize))
                                        .xsmall()
                                        .danger()
                                        .icon(LucideIconName::Delete)
                                        .tooltip(crate::i18n::t("Delete this profile", "Borrar este perfil"))
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            let view = cx.entity().downgrade();
                                            let desc = format!(
                                                "{profile_name}\n{}",
                                                crate::i18n::t(
                                                    "This saved AI account profile will be removed from Cockpit.",
                                                    "Este perfil de cuenta IA guardado se eliminará de Cockpit.",
                                                )
                                            );
                                            super::confirm_removal::ask(
                                                desc,
                                                true,
                                                false,
                                                window,
                                                cx,
                                                move |_, _, cx| {
                                                    let _ = view.update(cx, |this, cx| {
                                                        this.remove_current_account(cx);
                                                    });
                                                },
                                            );
                                        })),
                                )
                            }),
                    ),
            )
            .when(kind == AgentKind::Antigravity, |card| {
                let allow_input = !(compact
                    && matches!(
                        self.active_modal,
                        Some(ActiveModal::Accounts | ActiveModal::Onboarding)
                    ));
                card.when_some(self.render_agy_login_assistant(prefix, allow_input, cx), |c, el| {
                    c.child(el)
                })
            })
            .when_some(engine_login_status, |card, status| {
                card.when_some(
                    self.render_engine_login_assistant(prefix, kind, status, cx),
                    |c, el| c.child(el),
                )
            })
            .child(
                div()
                    .id((prefix, 4980usize))
                    .w_full()
                    .px_2p5()
                    .py_2()
                    .rounded(crate::theme::radius::control())
                    .border_t_1()
                    .border_color(pal.hairline)
                    .cursor_pointer()
                    .hover(move |s| s.bg(seg_hover_bg))
                    .tooltip(|w, cx| {
                        make_wrapped_tooltip(
                            crate::i18n::t(
                                "Configure BYOK API keys and custom providers in Models",
                                "Configurar claves API propias y proveedores externos en Modelos",
                            )
                            .into(),
                            w,
                            cx,
                        )
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.active_modal = Some(ActiveModal::Models);
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(LucideIconName::Plug)
                                            .size(ui_px(13.))
                                            .text_color(muted),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(12.))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(if self.custom_models.is_empty() {
                                                crate::i18n::t(
                                                    "Own API keys",
                                                    "Claves API propias",
                                                )
                                                .to_string()
                                            } else {
                                                let count = self.custom_models.len();
                                                crate::i18n::format_text!(
                                                    "Own API keys ({count})",
                                                    "Claves API propias ({count})"
                                                )
                                            }),
                                    ),
                            )
                            .child(
                                Icon::new(LucideIconName::ChevronRight)
                                    .size(ui_px(14.))
                                    .text_color(muted),
                            ),
                    ),
            )
            .when_some(self.account_notice.clone(), |card, msg| {
                card.child(div().text_size(ui_px(10.)).text_color(muted).child(msg))
            })
        };

        if compact {
            return v_flex()
                .gap(ui_px(8.))
                .child(
                    settings_segmented_shell(is_dark)
                        .w_full()
                        .flex_wrap()
                        .children(engine_list.into_iter().enumerate().map(|(ix, k)| {
                            let active = !grok_active && k == kind;
                            let tip = self.exact_engine_hover_summary(k);
                            let lbl = engine_label(k);
                            settings_segment((prefix, ix), active, lbl, is_dark, fg, muted)
                                .text_size(ui_px(11.))
                                .px_2()
                                .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.account_tab = k;
                                    this.account_tab_grok = false;
                                    this.account_notice = None;
                                    cx.notify();
                                }))
                                .child(engine_icon(k))
                                .child(lbl)
                        }))
                        .child(
                            settings_segment((prefix, 99usize), grok_active, "Grok", is_dark, fg, muted)
                                .text_size(ui_px(11.))
                                .px_2()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.account_tab_grok = true;
                                    this.account_notice = None;
                                    cx.notify();
                                }))
                                .child(crate::usage_ring::provider_mark_by_slug("xai", grok_accent, 14.))
                                .child("Grok"),
                        ),
                )
                .child(detail_col)
                .into_any_element();
        }

        // Option B: Scalable vertical rail (left) + detail pane (right)
        let rail = v_flex()
            .w(ui_px(164.))
            .flex_shrink_0()
            .p_1()
            .gap_0p5()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .map(|g| settings_section(g, surface, pal.hairline))
            .children(engine_list.into_iter().enumerate().map(|(ix, k)| {
                let active = !grok_active && k == kind;
                let tip = self.exact_engine_hover_summary(k);
                let lbl = engine_label(k);
                let connected = self.account_telemetry[kind_slot(k)]
                    .as_ref()
                    .is_some_and(|t| t.logged_in);
                let dot_col = if connected {
                    theme_pal.ok
                } else {
                    theme_pal.warn
                };
                h_flex()
                    .id((prefix, ix))
                    .w_full()
                    .px_2p5()
                    .py(ui_px(7.))
                    .rounded(crate::theme::radius::control())
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .when(active, |d| d.bg(seg_active_bg))
                    .when(!active, |d| d.hover(move |s| s.bg(seg_hover_bg)))
                    .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.account_tab = k;
                        this.account_tab_grok = false;
                        this.account_notice = None;
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .child(engine_icon(k))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(if active {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .text_color(if active { fg } else { muted })
                                    .child(lbl),
                            ),
                    )
                    .child(status_dot(dot_col))
            }))
            .child({
                let grok_lbl = if self.simple_mode { "Grok" } else { "Grok CLI" };
                let grok_dot = if grok_connected { theme_pal.ok } else { theme_pal.warn };
                let grok_tip = crate::i18n::t(
                    "Grok CLI · xAI (SuperGrok / XAI_API_KEY)",
                    "Grok CLI · xAI (SuperGrok / XAI_API_KEY)",
                );
                h_flex()
                    .id((prefix, 99usize))
                    .w_full()
                    .px_2p5()
                    .py(ui_px(7.))
                    .rounded(crate::theme::radius::control())
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .when(grok_active, |d| d.bg(seg_active_bg))
                    .when(!grok_active, |d| d.hover(move |s| s.bg(seg_hover_bg)))
                    .tooltip(move |w, cx| make_wrapped_tooltip(grok_tip.into(), w, cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.account_tab_grok = true;
                        this.account_notice = None;
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .child(crate::usage_ring::provider_mark_by_slug("xai", grok_accent, 14.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(if grok_active {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .text_color(if grok_active { fg } else { muted })
                                    .child(grok_lbl),
                            ),
                    )
                    .child(status_dot(grok_dot))
            });

        h_flex()
            .w_full()
            .items_start()
            .gap_3()
            .child(rail)
            .child(detail_col)
            .into_any_element()
    }

    pub(in crate::app) fn render_engine_login_assistant(
        &self,
        prefix: &'static str,
        kind: AgentKind,
        status: accounts::EngineLoginStatus,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !status.phase.is_active() {
            return None;
        }
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let is_exchanging = status.phase == accounts::EngineLoginPhase::ExchangingCode;

        let title = match status.phase {
            accounts::EngineLoginPhase::Starting => crate::i18n::t(
                "Starting sign-in…",
                "Iniciando sesión…",
            ),
            accounts::EngineLoginPhase::WaitingForBrowser => crate::i18n::t(
                "Waiting for browser sign-in…",
                "Esperando inicio de sesión en el navegador…",
            ),
            accounts::EngineLoginPhase::WaitingForCode => crate::i18n::t(
                "Enter device code in your browser",
                "Introduce el código de dispositivo en tu navegador",
            ),
            accounts::EngineLoginPhase::ExchangingCode => crate::i18n::t(
                "Completing sign-in…",
                "Completando inicio de sesión…",
            ),
            _ => "",
        };
        let show_codex_device_fallback =
            kind == AgentKind::CodexCli && status.device_code.is_none();

        Some(
            v_flex()
                .w_full()
                .p_2p5()
                .gap_2()
                .rounded(crate::theme::radius::surface())
                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .map(|group| settings_section(group, pal.pill_bg, pal.hairline))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(status_dot(if is_exchanging {
                                    theme_pal.ok
                                } else {
                                    theme_pal.warn
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .truncate()
                                        .child(title),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .flex_wrap()
                                .when(show_codex_device_fallback, |row| {
                                    row.child(
                                        Button::new((prefix, 4950usize))
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::QrCode)
                                            .label(crate::i18n::t(
                                                "Device code",
                                                "Código dispositivo",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.login_current_account_device_auth(
                                                    AgentKind::CodexCli,
                                                    cx,
                                                );
                                            })),
                                    )
                                })
                                .when_some(status.auth_url.clone(), |row, url| {
                                    row.child(
                                        Button::new((prefix, 4951usize))
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::ExternalLink)
                                            .label(crate::i18n::t(
                                                "Open browser",
                                                "Abrir navegador",
                                            ))
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                cx.open_url(&url);
                                            })),
                                    )
                                })
                                .child(
                                    Button::new((prefix, 4952usize))
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .label(crate::i18n::t("Cancel", "Cancelar"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.cancel_current_account_login(kind, cx);
                                        })),
                                ),
                        ),
                )
                .when_some(status.message.clone(), |col, msg| {
                    col.child(
                        div()
                            .text_size(ui_px(11.))
                            .text_color(muted)
                            .whitespace_normal()
                            .child(msg),
                    )
                })
                .when_some(status.device_code.clone(), |col, code| {
                    col.child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .child(crate::i18n::t("Device code:", "Código:")),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .px_2p5()
                                    .py(ui_px(2.))
                                    .rounded(crate::theme::radius::control())
                                    .bg(surface)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(
                                        div()
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(fg)
                                            .child(code.clone()),
                                    )
                                    .child(
                                        Clipboard::new((prefix, 4960usize))
                                            .value(code)
                                            .tooltip(crate::i18n::t(
                                                "Copy device code",
                                                "Copiar código de dispositivo",
                                            )),
                                    ),
                            ),
                    )
                })
                .when_some(status.error.clone(), |col, err| {
                    col.child(
                        div()
                            .text_size(ui_px(11.))
                            .text_color(gpui::rgb_to_hsla(theme_pal.err))
                            .whitespace_normal()
                            .child(err),
                    )
                })
                .into_any_element(),
        )
    }

    pub(in crate::app) fn render_agy_login_assistant(
        &self,
        prefix: &'static str,
        allow_input: bool,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let phase = self.agy_login_status.phase;
        if !phase.is_active() {
            return None;
        }
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let auth_url = self.agy_login_status.auth_url.clone();
        let err_msg = self.agy_login_status.error.clone();
        let is_exchanging = phase == accounts::AgyLoginPhase::ExchangingCode;
        let is_code = phase == accounts::AgyLoginPhase::WaitingForCode;

        let title = match phase {
            accounts::AgyLoginPhase::WaitingForBrowser => crate::i18n::t(
                "Waiting for Google sign-in…",
                "Esperando inicio de sesión con Google…",
            ),
            accounts::AgyLoginPhase::WaitingForCode => crate::i18n::t(
                "Google code (auto-detected when copied)",
                "Código de Google (se detecta solo al copiarlo)",
            ),
            accounts::AgyLoginPhase::ExchangingCode => crate::i18n::t(
                "Connecting Google account…",
                "Conectando cuenta de Google…",
            ),
            _ => "",
        };
        let subtitle = match phase {
            accounts::AgyLoginPhase::WaitingForBrowser => crate::i18n::t(
                "Choose your Google account in the browser; Cockpit will connect it automatically.",
                "Elige tu cuenta de Google en el navegador; Cockpit la conectará automáticamente.",
            ),
            accounts::AgyLoginPhase::WaitingForCode => crate::i18n::t(
                "1. Sign in to Google  ·  2. Click \"Copy\" on the code (or paste it below and click \"Paste & connect\").",
                "1. Inicia sesión en Google  ·  2. Pulsa «Copiar» en el código (o pégalo abajo y pulsa «Pegar y conectar»).",
            ),
            accounts::AgyLoginPhase::ExchangingCode => crate::i18n::t(
                "Verifying code with Google… this only takes a few seconds.",
                "Verificando código con Google… esto tarda solo unos segundos.",
            ),
            _ => "",
        };

        Some(
            v_flex()
                .w_full()
                .p_2p5()
                .gap_2()
                .rounded(crate::theme::radius::surface())
                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .map(|group| settings_section(group, pal.pill_bg, pal.hairline))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(status_dot(if is_exchanging {
                                    theme_pal.ok
                                } else {
                                    theme_pal.warn
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .truncate()
                                        .child(title),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .when(phase == accounts::AgyLoginPhase::WaitingForBrowser, |row| {
                                    row.child(
                                        Button::new((prefix, 4900usize))
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Got a code?", "¿Te dio un código?"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                accounts::request_agy_code_entry();
                                                this.agy_login_status = accounts::agy_login_status();
                                                cx.notify();
                                            })),
                                    )
                                })
                                .when_some(auth_url, |row, url| {
                                    row.child(
                                        Button::new((prefix, 4901usize))
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::ExternalLink)
                                            .label(crate::i18n::t("Open browser", "Abrir navegador"))
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                cx.open_url(&url);
                                            })),
                                    )
                                })
                                .child(
                                    Button::new((prefix, 4902usize))
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .label(crate::i18n::t("Cancel", "Cancelar"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.cancel_agy_auth_login(cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(ui_px(11.))
                        .text_color(muted)
                        .whitespace_normal()
                        .child(subtitle),
                )
                .when_some(err_msg, |col, err| {
                    col.child(
                        div()
                            .text_size(ui_px(11.))
                            .text_color(gpui::rgb_to_hsla(theme_pal.err))
                            .whitespace_normal()
                            .child(err),
                    )
                })
                .when(is_code && allow_input, |col| {
                    col.child(
                        h_flex()
                            .w_full()
                            .gap_1p5()
                            .items_center()
                            .child(div().flex_1().min_w_0().child(Input::new(&self.agy_code_input)))
                            .child(
                                Button::new((prefix, 4903usize))
                                    .xsmall()
                                    .primary()
                                    .icon(LucideIconName::Check)
                                    .label(crate::i18n::t("Paste & connect", "Pegar y conectar"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_agy_auth_code(true, window, cx);
                                    })),
                            ),
                    )
                })
                .into_any_element(),
        )
    }

    // =========================================================================
    // Rendering: Right Panel (Floating Monochrome Cards: Menu, Accounts, Diff, Media, Subagents)
    // =========================================================================
    pub(in crate::app) fn render_right_panel(
        &self,
        top_pad: f32,
        is_fullscreen: bool,
        is_overlay: bool,
        bounds_tracker: Option<preview_panel::LiveGlassBounds>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme_pal = crate::theme::current_palette();
        let mode = self.right_panel_mode();
        let compact = matches!(mode, state::RightPanelMode::Menu | state::RightPanelMode::Usage);
        let showing_browser = mode == state::RightPanelMode::Preview;
        // Keep the floating right card translucent in Frosted Glass mode (matching sidebar &
        // macOS) while `with_browser_backdrop` leaves the rounded WebView2 viewport 100% clear.
        // In compact overlay mode, use an elevated popover surface + shadow matching the left
        // overlay sidebar so chat text underneath never bleeds through.
        let solid_fallback = (is_fullscreen && !cfg!(target_os = "windows"))
            || (!self.window_active && !cfg!(target_os = "windows"));
        let card_bg: gpui::Background = if is_overlay {
            theme_pal.glass_surface(theme_pal.popover, 0.94).into()
        } else if solid_fallback {
            theme_pal.card.into()
        } else {
            theme_pal.glass_panel_bg()
        };
        let card_border = if is_overlay || solid_fallback {
            theme_pal.glass_border()
        } else {
            theme_pal.glass_panel_border()
        };
        let inner = match mode {
            state::RightPanelMode::Menu => self.render_right_panel_menu(cx).into_any_element(),
            state::RightPanelMode::Subagent => {
                if let Some(session) = self.active_subagent_session() {
                    self.render_subagent_panel(session, cx).into_any_element()
                } else {
                    self.render_account_panel(cx).into_any_element()
                }
            }
            state::RightPanelMode::Terminal => self.render_terminal_panel(cx).into_any_element(),
            state::RightPanelMode::Preview => self.render_preview_panel(cx).into_any_element(),
            state::RightPanelMode::Explorer => {
                self.render_roblox_explorer_panel(cx).into_any_element()
            }
            state::RightPanelMode::Diff => self.render_changes_panel(cx).into_any_element(),
            state::RightPanelMode::Media => self.render_media_panel(cx).into_any_element(),
            state::RightPanelMode::Usage => self.render_account_panel(cx).into_any_element(),
        };

        let inner_el = if self.right_panel_tab_seq > 0 && !showing_browser && !compact {
            div()
                .size_full()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .child(inner)
                .with_spring(
                    ("right-panel-tab-swap", self.right_panel_tab_seq),
                    gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                    |el, t| {
                        let k = t.clamp(0.0, 1.0);
                        el.opacity(0.35 + 0.65 * k).mt(ui_px(10.0 * (1.0 - k)))
                    },
                )
                .into_any_element()
        } else {
            inner
        };

        let native_glass = !is_overlay
            && !is_fullscreen
            && self.window_active
            && theme_pal.glass
            && !theme_pal.high_contrast
            && crate::macos_glass::has_native_glass_view();
        let simulated_glass =
            !is_overlay && !native_glass && !solid_fallback && theme_pal.glass && !theme_pal.high_contrast;
        let is_dark = cx.theme().is_dark();
        let panel_r = crate::theme::radius::PANEL;
        let panel_radius = ui_px(panel_r);
        let panel_inner = crate::theme::radius::panel_inner();
        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .when(top_pad > 0.0, |col| {
                col.child(
                    div()
                        .w_full()
                        .h(ui_px(top_pad))
                        .flex_shrink_0()
                        .when(top_pad > 8.0, |drag| {
                            drag.window_control_area(gpui::WindowControlArea::Drag)
                        }),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .when(compact, |wrap| wrap.flex().flex_col())
                    .pr(ui_px(8.))
                    .pb(ui_px(8.))
                    .pl(ui_px(4.))
                    .child(
                        v_flex()
                            .relative()
                            .w_full()
                            .map(|card| if compact { card.max_h(gpui::relative(1.0)) } else { card.h_full() })
                            .min_w_0()
                            .min_h_0()
                            .rounded(panel_radius)
                            .when(!cfg!(target_os = "windows") && (native_glass || solid_fallback), |card| {
                                card.rounded_smoothing_ios()
                            })
                            .map(|card| {
                                self.with_browser_backdrop(card, card_bg, panel_r)
                            })
                            .when(!native_glass, |card| {
                                card.border_1().border_color(card_border)
                            })
                            .when(is_overlay, |card| {
                                card.shadow(floating_card_shadow(is_dark, true))
                            })
                            .when(simulated_glass && !cfg!(target_os = "windows"), |card| {
                                card.shadow(floating_card_shadow(is_dark, false))
                            })
                            .overflow_hidden()
                            .when_some(bounds_tracker, |card, slot| {
                                card.child(preview_panel::track_glass_bounds(slot))
                            })
                            .when(simulated_glass && !showing_browser, |card| {
                                card.child(crate::theme::controls::liquid_glass_specular_sheen(
                                    is_dark,
                                    panel_inner,
                                ))
                            })
                            .child(inner_el),
                    ),
            )
            .into_any_element()
    }

    pub(in crate::app) fn open_image_in_right_panel(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.set_right_panel_mode(state::RightPanelMode::Media);
        self.media_view = Some(path);
        self.right_panel_open = true;
        self.right_panel_tab_seq = self.right_panel_tab_seq.wrapping_add(1);
        self.native_browser.hide_all();
        if let Some(tid) = self.active_thread {
            self.ensure_thread_images_indexed_async(tid, cx);
        }
        cx.notify();
    }

}
