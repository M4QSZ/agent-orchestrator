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
        let is_dark = cx.theme().is_dark();
        let float_pal = floating_palette(is_dark);
        let tile_bg = modal_tile_bg(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;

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

        let route_row = |id: &'static str,
                         title: &'static str,
                         desc: &'static str,
                         enabled: bool,
                         on_toggle: std::rc::Rc<dyn Fn(&mut Self, &mut Context<Self>)>| {
            settings_row(
                title,
                Some(desc.into()),
                settings_switch(id, enabled, title, is_dark)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_toggle(this, cx);
                    }))
                    .into_any_element(),
                fg,
                muted,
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
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, tile_bg, float_pal.hairline))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(settings_status_text(status_title, status_color, fg))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(if can_disconnect {
                                        settings_danger_button(
                                            "vpn-modal-disconnect",
                                            crate::i18n::tr(lang, "Turn Off", "Apagar VPN"),
                                            is_dark,
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.handle_vpn_action(
                                                VpnBadgeAction::Disconnect,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .into_any_element()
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
                                            .into_any_element()
                                    })
                                    .child(
                                        settings_soft_button(
                                            "vpn-modal-refresh",
                                            crate::i18n::tr(lang, "Refresh", "Actualizar"),
                                            is_dark,
                                            fg,
                                        )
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
                            .gap_1p5()
                            .pt_1()
                            .child(
                                settings_soft_button(
                                    "vpn-modal-import",
                                    crate::i18n::tr(lang, "Import .conf", "Importar .conf"),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.handle_vpn_action(
                                        VpnBadgeAction::ImportConf,
                                        window,
                                        cx,
                                    );
                                })),
                            )
                            .child(
                                settings_soft_button(
                                    "vpn-modal-scan",
                                    crate::i18n::tr(
                                        lang,
                                        "Scan Downloads",
                                        "Buscar en Descargas",
                                    ),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.handle_vpn_action(
                                        VpnBadgeAction::ScanDownloads,
                                        window,
                                        cx,
                                    );
                                })),
                            )
                            .child(
                                settings_soft_button(
                                    "vpn-modal-download",
                                    crate::i18n::tr(
                                        lang,
                                        "Get free .conf",
                                        "Descargar .conf gratis",
                                    ),
                                    is_dark,
                                    fg,
                                )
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
                                    settings_soft_button(
                                        "vpn-modal-desktop",
                                        crate::i18n::tr(
                                            lang,
                                            "Open Proton App",
                                            "Abrir app Proton",
                                        ),
                                        is_dark,
                                        fg,
                                    )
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
                    .gap_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, tile_bg, float_pal.hairline))
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .pb_1()
                            .child(modal_section_label(
                                format!(
                                    "{} ({active_count}/5)",
                                    crate::i18n::tr(
                                        lang,
                                        "VPN ROUTING PER CLI",
                                        "ENRUTAMIENTO VPN POR CLI",
                                    )
                                ),
                                muted,
                            ))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        settings_soft_button(
                                            "vpn-route-all",
                                            crate::i18n::tr(lang, "All", "Todos"),
                                            is_dark,
                                            fg,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.update_vpn_routing(
                                                VpnRoutingConfig::all_enabled(),
                                                cx,
                                            );
                                        })),
                                    )
                                    .child(
                                        settings_soft_button(
                                            "vpn-route-none",
                                            crate::i18n::tr(lang, "None", "Ninguno"),
                                            is_dark,
                                            fg,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.update_vpn_routing(
                                                VpnRoutingConfig::all_disabled(),
                                                cx,
                                            );
                                        })),
                                    ),
                            ),
                    )
                    .child(route_row(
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
                    .child(route_row(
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
                    .child(route_row(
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
                    .child(route_row(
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
                    .child(route_row(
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
                v_flex()
                    .w_full()
                    .px_3()
                    .py_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, tile_bg, float_pal.hairline))
                    .child(settings_row(
                        crate::i18n::tr(lang, "VPN Guard Policy", "Política de guardia VPN"),
                        Some(
                            crate::i18n::tr(
                                lang,
                                "Controls what happens if a selected CLI runs while VPN is off.",
                                "Define qué ocurre si un CLI seleccionado corre con el VPN apagado.",
                            )
                            .into(),
                        ),
                        settings_soft_button(
                            "vpn-modal-policy",
                            self.vpn_policy.label(),
                            is_dark,
                            fg,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.handle_vpn_action(VpnBadgeAction::CyclePolicy, window, cx);
                        }))
                        .into_any_element(),
                        fg,
                        muted,
                    )),
            )
    }
}
