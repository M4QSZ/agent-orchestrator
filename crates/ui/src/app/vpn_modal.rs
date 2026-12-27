// cockpit-size: Las secciones de conexión y rutas dependen de una misma instantánea del estado de la VPN.
//! Modal dedicado de configuración de Proton VPN (encendido/apagado, perfiles y selección por CLI).

use crate::readability::ui_px;
use orchestrator_core::{VpnConnectionState, VpnIsolationMode};
use orchestrator_runtime::proton_vpn::{VpnRoutingConfig, save_vpn_routing_config};

use super::*;

impl AgentCockpitApp {
    fn update_vpn_routing(&mut self, next: VpnRoutingConfig, cx: &mut Context<Self>) {
        if let Err(err) = save_vpn_routing_config(next) {
            self.attach_notice = Some(format!("VPN routing: {err}").into());
        } else {
            self.vpn_routing = next;
        }
        cx.notify();
    }

    pub(in crate::app) fn render_vpn_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let border = pal.border;
        let card_bg = cx.theme().secondary;

        let vpn = &self.vpn_info;
        let is_connected = vpn.state == VpnConnectionState::Connected;
        let is_busy = matches!(
            vpn.state,
            VpnConnectionState::Connecting | VpnConnectionState::Disconnecting
        );
        let is_app_isolated = vpn.isolation_mode.is_app_isolated();
        let can_disconnect = matches!(
            vpn.state,
            VpnConnectionState::Connected | VpnConnectionState::Connecting
        ) && vpn.isolation_mode != VpnIsolationMode::SystemWideOrManual;
        let has_profiles = !vpn.service_status.available_profiles.is_empty();
        let proton_installed = vpn.service_status.proton_app_installed;

        let (status_color, status_title) = match (is_connected, is_app_isolated, vpn.state) {
            (true, true, _) => (
                rgb(0x22c55e),
                crate::i18n::tr(lang, "Connected · App-Only Proxy", "Conectado · Solo Cockpit"),
            ),
            (true, false, _) => (
                rgb(0x22c55e),
                crate::i18n::tr(lang, "Connected · System VPN", "Conectado · VPN del PC"),
            ),
            (_, _, VpnConnectionState::Connecting | VpnConnectionState::Disconnecting) => (
                rgb(0xf59e0b),
                crate::i18n::tr(lang, "Connecting…", "Conectando…"),
            ),
            (_, _, VpnConnectionState::Error) => (
                rgb(0xef4444),
                crate::i18n::tr(lang, "Connection error", "Error de conexión"),
            ),
            _ => (
                rgb(0x6b7280),
                crate::i18n::tr(lang, "Disconnected", "Desconectado"),
            ),
        };

        let detail_line = match (&vpn.server_label, &vpn.tunnel_ip, vpn.latency_ms) {
            (Some(srv), Some(ip), Some(ms)) => format!("{srv} · {ip} · {ms} ms"),
            (Some(srv), Some(ip), None) => format!("{srv} · {ip}"),
            (_, Some(ip), _) => format!("Proton VPN · {ip}"),
            _ => vpn.note.clone().unwrap_or_else(|| {
                if has_profiles {
                    crate::i18n::tr(
                        lang,
                        "WireGuard profile ready. Turn on VPN to route selected CLIs.",
                        "Perfil WireGuard listo. Enciende el VPN para enrutar los CLIs seleccionados.",
                    )
                    .to_string()
                } else {
                    crate::i18n::tr(
                        lang,
                        "Import a free Proton WireGuard (.conf) profile for app-only VPN isolation.",
                        "Importa un perfil WireGuard (.conf) gratis de Proton para VPN aislado solo en Cockpit.",
                    )
                    .to_string()
                }
            }),
        };

        let routing = self.vpn_routing;
        let active_count = routing.enabled_count();

        let toggle_row = |id: &'static str,
                          title: &'static str,
                          desc: &'static str,
                          enabled: bool,
                          on_toggle: std::rc::Rc<dyn Fn(&mut Self, &mut Context<Self>)>| {
            let toggle_bg = if enabled {
                rgb(0x22c55e)
            } else {
                rgb(0x52525b)
            };
            div()
                .id(id)
                .w_full()
                .px_3()
                .py_2()
                .rounded(crate::theme::radius::control())
                .border_1()
                .border_color(if enabled {
                    rgba(0x22c55e55)
                } else {
                    border
                })
                .bg(card_bg)
                .cursor_pointer()
                .hover(move |s| s.bg(pal.row_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    on_toggle(this, cx);
                }))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(ui_px(2.))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .whitespace_normal()
                                        .child(desc),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px_2()
                                .py(ui_px(2.))
                                .rounded_full()
                                .bg(toggle_bg)
                                .text_size(ui_px(10.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(0xffffff))
                                .child(if enabled { "ON" } else { "OFF" }),
                        ),
                )
        };

        v_flex()
            .w_full()
            .gap_3()
            // ── Card 1: Connection status & power control ──
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(pal.high_contrast, |group| {
                        group.bg(card_bg).border_1().border_color(border)
                    })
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
                                        Icon::new(if is_connected {
                                            LucideIconName::ShieldCheck
                                        } else {
                                            LucideIconName::ShieldOff
                                        })
                                        .size(ui_px(16.))
                                        .text_color(status_color),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(status_title),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(if can_disconnect {
                                        Button::new("vpn-modal-disconnect")
                                            .small()
                                            .danger()
                                            .icon(LucideIconName::ShieldOff)
                                            .label(crate::i18n::tr(lang, "Turn Off", "Apagar VPN"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.handle_vpn_action(
                                                    VpnBadgeAction::Disconnect,
                                                    window,
                                                    cx,
                                                );
                                            }))
                                    } else {
                                        Button::new("vpn-modal-connect")
                                            .small()
                                            .primary()
                                            .icon(LucideIconName::ShieldCheck)
                                            .disabled(is_busy)
                                            .label(crate::i18n::tr(lang, "Turn On VPN", "Encender VPN"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.handle_vpn_action(
                                                    VpnBadgeAction::Connect,
                                                    window,
                                                    cx,
                                                );
                                            }))
                                    })
                                    .child(
                                        Button::new("vpn-modal-refresh")
                                            .small()
                                            .ghost()
                                            .icon(LucideIconName::RefreshCw)
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Refresh VPN status",
                                                "Actualizar estado del VPN",
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.handle_vpn_action(
                                                    VpnBadgeAction::Refresh,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .whitespace_normal()
                            .child(detail_line),
                    )
                    .when_some(vpn.proxy_url.clone(), |col, proxy| {
                        col.child(
                            div()
                                .text_size(ui_px(11.))
                                .font_family(crate::theme::MONO_FONT)
                                .text_color(muted)
                                .child(format!("Proxy local: {proxy}")),
                        )
                    })
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .pt_1()
                            .child(
                                Button::new("vpn-modal-import")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::FolderOpen)
                                    .label(crate::i18n::tr(lang, "Import .conf", "Importar .conf"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.handle_vpn_action(
                                            VpnBadgeAction::ImportConf,
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                Button::new("vpn-modal-scan")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::Search)
                                    .label(crate::i18n::tr(
                                        lang,
                                        "Scan Downloads",
                                        "Buscar en Descargas",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.handle_vpn_action(
                                            VpnBadgeAction::ScanDownloads,
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                Button::new("vpn-modal-download")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Download)
                                    .label(crate::i18n::tr(
                                        lang,
                                        "Get free .conf",
                                        "Descargar .conf gratis",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.handle_vpn_action(
                                            VpnBadgeAction::OpenProtonDownloads,
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                            .when(proton_installed, |row| {
                                row.child(
                                    Button::new("vpn-modal-desktop")
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::ExternalLink)
                                        .label(crate::i18n::tr(
                                            lang,
                                            "Open Proton App",
                                            "Abrir app Proton",
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.handle_vpn_action(
                                                VpnBadgeAction::OpenDesktop,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                            }),
                    ),
            )
            // ── Card 2: Per-CLI & Component Routing ──
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(pal.high_contrast, |group| {
                        group.bg(card_bg).border_1().border_color(border)
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                v_flex()
                                    .gap(ui_px(2.))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(format!(
                                                "{} ({active_count}/5)",
                                                crate::i18n::tr(
                                                    lang,
                                                    "Apply VPN per CLI & Component",
                                                    "Aplicar VPN por CLI y componente",
                                                )
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Choose exactly which engines route through Cockpit's VPN proxy.",
                                                "Elige exactamente qué motores pasan por el proxy VPN de Cockpit.",
                                            )),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("vpn-route-all")
                                            .xsmall()
                                            .outline()
                                            .label(crate::i18n::tr(lang, "All", "Todos"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.update_vpn_routing(
                                                    VpnRoutingConfig::all_enabled(),
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("vpn-route-none")
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::tr(lang, "None", "Ninguno"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.update_vpn_routing(
                                                    VpnRoutingConfig::all_disabled(),
                                                    cx,
                                                );
                                            })),
                                    ),
                            ),
                    )
                    .child(toggle_row(
                        "vpn-route-antigravity",
                        "Google · Antigravity (agy)",
                        crate::i18n::tr(
                            lang,
                            "Route Gemini / Antigravity CLI turns through Proton VPN.",
                            "Enruta turnos de Gemini / Antigravity CLI por Proton VPN.",
                        ),
                        routing.antigravity,
                        std::rc::Rc::new(move |this, cx| {
                            let mut next = this.vpn_routing;
                            next.antigravity = !next.antigravity;
                            this.update_vpn_routing(next, cx);
                        }),
                    ))
                    .child(toggle_row(
                        "vpn-route-codex",
                        "OpenAI · Codex CLI (codex)",
                        crate::i18n::tr(
                            lang,
                            "Route Codex / GPT turns through Proton VPN.",
                            "Enruta turnos de Codex / OpenAI por Proton VPN.",
                        ),
                        routing.codex,
                        std::rc::Rc::new(move |this, cx| {
                            let mut next = this.vpn_routing;
                            next.codex = !next.codex;
                            this.update_vpn_routing(next, cx);
                        }),
                    ))
                    .child(toggle_row(
                        "vpn-route-claude",
                        "Anthropic · Claude Code (claude)",
                        crate::i18n::tr(
                            lang,
                            "Route Claude Code turns through Proton VPN.",
                            "Enruta turnos de Claude Code por Proton VPN.",
                        ),
                        routing.claude,
                        std::rc::Rc::new(move |this, cx| {
                            let mut next = this.vpn_routing;
                            next.claude = !next.claude;
                            this.update_vpn_routing(next, cx);
                        }),
                    ))
                    .child(toggle_row(
                        "vpn-route-opencode",
                        "OpenCode (opencode)",
                        crate::i18n::tr(
                            lang,
                            "Route OpenCode (Zen, Groq, OpenRouter, Copilot) through Proton VPN.",
                            "Enruta OpenCode (Zen, Groq, OpenRouter, Copilot) por Proton VPN.",
                        ),
                        routing.opencode,
                        std::rc::Rc::new(move |this, cx| {
                            let mut next = this.vpn_routing;
                            next.opencode = !next.opencode;
                            this.update_vpn_routing(next, cx);
                        }),
                    ))
                    .child(toggle_row(
                        "vpn-route-colab-apis",
                        crate::i18n::tr(
                            lang,
                            "Google Colab & Direct Provider APIs",
                            "Google Colab y APIs directas",
                        ),
                        crate::i18n::tr(
                            lang,
                            "Route direct provider HTTP calls & Colab requests through Proton VPN.",
                            "Enruta peticiones HTTP directas de proveedores y Colab por Proton VPN.",
                        ),
                        routing.colab_and_apis,
                        std::rc::Rc::new(move |this, cx| {
                            let mut next = this.vpn_routing;
                            next.colab_and_apis = !next.colab_and_apis;
                            this.update_vpn_routing(next, cx);
                        }),
                    )),
            )
            // ── Card 3: Guard Policy ──
            .child(
                h_flex()
                    .w_full()
                    .p_3()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(pal.high_contrast, |group| {
                        group.bg(card_bg).border_1().border_color(border)
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(ui_px(2.))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(crate::i18n::tr(
                                        lang,
                                        "VPN Guard Policy",
                                        "Política de guardia VPN",
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Controls what happens if a selected CLI runs while VPN is off.",
                                        "Define qué ocurre si un CLI seleccionado corre con el VPN apagado.",
                                    )),
                            ),
                    )
                    .child(
                        Button::new("vpn-modal-policy")
                            .xsmall()
                            .outline()
                            .label(self.vpn_policy.label())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.handle_vpn_action(VpnBadgeAction::CyclePolicy, window, cx);
                            })),
                    ),
            )
    }
}
