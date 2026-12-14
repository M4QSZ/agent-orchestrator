use crate::readability::ui_px;
use gpui::{
    Anchor, Context, InteractiveElement as _, IntoElement, ParentElement, StatefulInteractiveElement as _, Styled, Window, div, prelude::FluentBuilder as _,
    px, rgb,
};
use gpui_kit::assets::IconName as LucideIconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::ButtonVariants as _,
    h_flex,
    popover::Popover,
    v_flex,
};
use crate::app::CockpitButton as Button;
use orchestrator_core::{VpnConnectionState, VpnGuardPolicy, VpnIsolationMode, VpnTunnelInfo};

#[derive(Clone)]
#[allow(dead_code)]
pub enum VpnBadgeAction {
    Connect,
    Disconnect,
    ImportConf,
    ScanDownloads,
    OpenProtonDownloads,
    OpenDesktop,
    Refresh,
    CyclePolicy,
}

/// Sidebar navigation control for the VPN and its connection settings.
#[allow(dead_code)]
pub fn render_vpn_sidebar_button<V: 'static>(
    vpn: &VpnTunnelInfo,
    policy: VpnGuardPolicy,
    on_action: impl Fn(&mut V, VpnBadgeAction, &mut Window, &mut Context<V>) + Clone + 'static,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let is_dark = cx.theme().is_dark();
    let (shield_icon, accent_color, status) = match vpn.state {
        VpnConnectionState::Connected => (
            LucideIconName::ShieldCheck,
            if is_dark {
                rgb(0x4ade80)
            } else {
                rgb(0x15803d)
            },
            crate::i18n::t("Connected", "Conectada"),
        ),
        VpnConnectionState::Connecting | VpnConnectionState::Disconnecting => (
            LucideIconName::ShieldAlert,
            if is_dark {
                rgb(0xfbbf24)
            } else {
                rgb(0xa16207)
            },
            crate::i18n::t("Connecting or disconnecting", "Conectando o desconectando"),
        ),
        VpnConnectionState::Error => (
            LucideIconName::ShieldAlert,
            if is_dark {
                rgb(0xf87171)
            } else {
                rgb(0xb91c1c)
            },
            crate::i18n::t("Connection error", "Error de conexión"),
        ),
        VpnConnectionState::Disconnected => (
            LucideIconName::Shield,
            if is_dark {
                rgb(0x94a3b8)
            } else {
                rgb(0x64748b)
            },
            crate::i18n::t("Disconnected", "Desconectada"),
        ),
        VpnConnectionState::NotInstalled | VpnConnectionState::Unknown => (
            LucideIconName::Shield,
            if is_dark {
                rgb(0x94a3b8)
            } else {
                rgb(0x64748b)
            },
            crate::i18n::t("No connection detected", "Sin conexión detectada"),
        ),
    };

    let is_app_active = matches!(
        vpn.state,
        VpnConnectionState::Connected | VpnConnectionState::Connecting
    ) && vpn.isolation_mode != VpnIsolationMode::SystemWideOrManual;
    let is_connected = vpn.state == VpnConnectionState::Connected;
    let has_profiles = !vpn.service_status.available_profiles.is_empty();
    let proton_installed = vpn.service_status.proton_app_installed;

    let detail_line = match (&vpn.server_label, &vpn.tunnel_ip, vpn.latency_ms) {
        (Some(srv), Some(ip), Some(ms)) => format!("{srv} · {ip} · {ms}ms"),
        (Some(srv), Some(ip), None) => format!("{srv} · {ip}"),
        (_, Some(ip), _) => format!("Proton VPN · {ip}"),
        _ => vpn.note.clone().unwrap_or_else(|| {
            if has_profiles {
                crate::i18n::t(
                    "Built-in WireGuard ready: connects only Cockpit without affecting the rest of the system.",
                    "WireGuard integrado listo: conecta solo Cockpit sin afectar al resto del sistema.",
                )
                .into()
            } else {
                crate::i18n::t(
                    "Download a free Proton WireGuard .conf and import it here for app-only VPN.",
                    "Descarga un .conf gratis de Proton (WireGuard) e impórtalo aquí para VPN SOLO en este editor.",
                )
                .into()
            }
        }),
    };
    let state_title = match (is_connected, vpn.isolation_mode.is_app_isolated()) {
        (true, true) => crate::i18n::t("Proton VPN (App Only)", "Proton VPN (Solo App)").to_string(),
        (true, false) => crate::i18n::t("Proton VPN (Your PC)", "Proton VPN (Tu PC)").to_string(),
        _ => format!("Proton VPN: {}", vpn.state.label()),
    };
    let policy_label = policy.label().to_string();
    let view = cx.entity().clone();

    let theme_pal = crate::theme::current_palette();
    let pop_surface = theme_pal.glass_surface(theme_pal.popover, 0.90);
    let pop_border = theme_pal.glass_border();
    let pop_shadow_primary = gpui::hsla(0., 0., 0., if is_dark { 0.48 } else { 0.12 });
    let pop_shadow_contact = gpui::hsla(0., 0., 0., if is_dark { 0.30 } else { 0.07 });

    Popover::new("vpn-sidebar-popover")
        .anchor(Anchor::BottomLeft)
        .offset(ui_px(6.))
        .p(ui_px(6.))
        .rounded(crate::theme::radius::surface())
        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
        .bg(pop_surface)
        .border_1()
        .border_color(pop_border)
        .shadow(vec![
            gpui::BoxShadow::new(px(0.), px(12.), pop_shadow_primary)
                .blur_radius(px(16.))
                .spread_radius(px(-3.)),
            gpui::BoxShadow::new(px(0.), px(3.), pop_shadow_contact)
                .blur_radius(px(6.))
                .spread_radius(px(-1.)),
        ])
        .trigger(Button::new("vpn-sidebar-trigger").small().rounded_full().ghost()
            .tooltip(format!("VPN · {status}"))
            .child(h_flex().items_center().gap_2()
                .child(Icon::new(LucideIconName::Shield).small())
                .child(div().text_sm().child("VPN"))
                .child(div().size(ui_px(6.)).rounded_full().bg(accent_color))))
        .content(move |_pop, window, pop_cx| {
            let v1 = view.clone();
            let v2 = view.clone();
            let v3 = view.clone();
            let v4 = view.clone();
            let v5 = view.clone();
            let v6 = view.clone();
            let v7 = view.clone();
            let on_main = on_action.clone();
            let on_import = on_action.clone();
            let on_scan = on_action.clone();
            let on_free = on_action.clone();
            let on_desktop = on_action.clone();
            let on_pol = on_action.clone();
            let on_ref = on_action.clone();
            let v_conn = view.clone();
            let on_conn = on_action.clone();
            let muted = pop_cx.theme().muted_foreground;

            let vp = window.viewport_size();
            let pop_w = px(ui_px(320.).as_f32().min((vp.width.as_f32() - ui_px(24.).as_f32().min(vp.width.as_f32() * 0.12)).max(120.)));
            let pop_max_h = px(ui_px(420.).as_f32().min((vp.height.as_f32() - ui_px(84.).as_f32().min(vp.height.as_f32() * 0.24)).max(140.)));

            v_flex()
                .id("vpn-popover-scroll")
                .w(pop_w)
                .max_h(pop_max_h)
                .overflow_y_scroll()
                .p(ui_px(4.))
                .gap_2p5()
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(Icon::new(shield_icon).small().text_color(accent_color))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(state_title.clone()),
                                ),
                        )
                        .child(
                            Button::new("vpn-pop-refresh")
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::RefreshCw)
                                .on_click(pop_cx.listener(move |_, _, window, cx| {
                                    v5.update(cx, |this, cx| {
                                        on_ref(this, VpnBadgeAction::Refresh, window, cx);
                                    });
                                })),
                        ),
                )
                .child(
                    div()
                        .text_size(ui_px(11.))
                        .text_color(muted)
                        .child(detail_line.clone()),
                )
                .child(
                    h_flex()
                        .gap_1p5()
                        .flex_wrap()
                        .when(is_app_active, |row| {
                            row.child(
                                Button::new("vpn-pop-disc")
                                    .xsmall()
                                    .outline()
                                    .label(crate::i18n::t("Disconnect App Only", "Desconectar Solo App"))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v1.update(cx, |this, cx| {
                                            on_main(this, VpnBadgeAction::Disconnect, window, cx);
                                        });
                                        pop.dismiss(window, cx);
                                    })),
                            )
                        })
                        .when(!is_connected && has_profiles, |row| {
                            row.child(
                                Button::new("vpn-pop-conn")
                                    .xsmall()
                                    .primary()
                                    .label(crate::i18n::t("Connect App Only", "Conectar Solo App"))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v_conn.update(cx, |this, cx| {
                                            on_conn(this, VpnBadgeAction::Connect, window, cx);
                                        });
                                        pop.dismiss(window, cx);
                                    })),
                            )
                        })
                        .when(!is_connected && !has_profiles, |row| {
                            row.child(
                                Button::new("vpn-pop-scan")
                                    .xsmall()
                                    .primary()
                                    .label(crate::i18n::t("Find .conf in Downloads", "Buscar .conf en Descargas"))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v6.update(cx, |this, cx| {
                                            on_scan(
                                                this,
                                                VpnBadgeAction::ScanDownloads,
                                                window,
                                                cx,
                                            );
                                        });
                                        pop.dismiss(window, cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new("vpn-pop-import")
                                .xsmall()
                                .outline()
                                .label(crate::i18n::t("Import .conf", "Importar .conf"))
                                .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                    v2.update(cx, |this, cx| {
                                        on_import(this, VpnBadgeAction::ImportConf, window, cx);
                                    });
                                    pop.dismiss(window, cx);
                                })),
                        )
                        .when(!has_profiles, |row| {
                            row.child(
                                Button::new("vpn-pop-free")
                                    .xsmall()
                                    .ghost()
                                    .label(crate::i18n::t("Download free .conf", "Descargar .conf gratis"))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v3.update(cx, |this, cx| {
                                            on_free(
                                                this,
                                                VpnBadgeAction::OpenProtonDownloads,
                                                window,
                                                cx,
                                            );
                                        });
                                        pop.dismiss(window, cx);
                                    })),
                            )
                        })
                        .when(proton_installed && !is_connected, |row| {
                            row.child(
                                Button::new("vpn-pop-desktop")
                                    .xsmall()
                                    .ghost()
                                    .label(crate::i18n::t("Proton Desktop App", "Proton App PC"))
                                    .tooltip(crate::i18n::t(
                                        "Opens the Proton desktop client (use Split Tunneling to isolate it to Cockpit only)",
                                        "Abre el cliente de escritorio de Proton (usa Split Tunneling si quieres aislarlo solo a Cockpit)",
                                    ))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v7.update(cx, |this, cx| {
                                            on_desktop(
                                                this,
                                                VpnBadgeAction::OpenDesktop,
                                                window,
                                                cx,
                                            );
                                        });
                                        pop.dismiss(window, cx);
                                    })),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(pop_cx.theme().border)
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(ui_px(11.))
                                .text_color(muted)
                                .child(crate::i18n::t("Mode", "Modo")),
                        )
                        .child(
                            Button::new("vpn-pop-policy")
                                .xsmall()
                                .ghost()
                                .label(policy_label.clone())
                                .on_click(pop_cx.listener(move |_, _, window, cx| {
                                    v4.update(cx, |this, cx| {
                                        on_pol(this, VpnBadgeAction::CyclePolicy, window, cx);
                                    });
                                })),
                        ),
                )
        })
}
