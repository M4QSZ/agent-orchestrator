use gpui::{
    Anchor, Context, IntoElement, ParentElement, Styled, Window, div, prelude::FluentBuilder as _,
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
            "Conectada",
        ),
        VpnConnectionState::Connecting | VpnConnectionState::Disconnecting => (
            LucideIconName::ShieldAlert,
            if is_dark {
                rgb(0xfbbf24)
            } else {
                rgb(0xa16207)
            },
            "Conectando o desconectando",
        ),
        VpnConnectionState::Error => (
            LucideIconName::ShieldAlert,
            if is_dark {
                rgb(0xf87171)
            } else {
                rgb(0xb91c1c)
            },
            "Error de conexión",
        ),
        VpnConnectionState::Disconnected => (
            LucideIconName::Shield,
            if is_dark {
                rgb(0x94a3b8)
            } else {
                rgb(0x64748b)
            },
            "Desconectada",
        ),
        VpnConnectionState::NotInstalled | VpnConnectionState::Unknown => (
            LucideIconName::Shield,
            if is_dark {
                rgb(0x94a3b8)
            } else {
                rgb(0x64748b)
            },
            "Sin conexión detectada",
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
                "WireGuard integrado listo: conecta solo Cockpit sin afectar al resto del sistema.".into()
            } else {
                "Descarga un .conf gratis de Proton (WireGuard) e impórtalo aquí para VPN SOLO en este editor.".into()
            }
        }),
    };
    let state_title = match (is_connected, vpn.isolation_mode.is_app_isolated()) {
        (true, true) => "Proton VPN (Solo App)".to_string(),
        (true, false) => "Proton VPN (Tu PC)".to_string(),
        _ => format!("Proton VPN: {}", vpn.state.label()),
    };
    let policy_label = policy.label().to_string();
    let view = cx.entity().clone();

    let pop_surface = if is_dark { rgb(0x16181c) } else { rgb(0xffffff) };
    let pop_border = if is_dark { gpui::rgba(0xffffff1e) } else { gpui::rgba(0x00000018) };
    let pop_shadow_primary = gpui::hsla(0., 0., 0., if is_dark { 0.56 } else { 0.14 });
    let pop_shadow_contact = gpui::hsla(0., 0., 0., if is_dark { 0.36 } else { 0.08 });

    Popover::new("vpn-sidebar-popover")
        .anchor(Anchor::BottomLeft)
        .offset(px(6.))
        .p(px(10.))
        .rounded(px(14.))
        .bg(pop_surface)
        .border_1()
        .border_color(pop_border)
        .shadow(vec![
            gpui::BoxShadow::new(px(0.), px(14.), pop_shadow_primary)
                .blur_radius(px(16.))
                .spread_radius(px(-2.)),
            gpui::BoxShadow::new(px(0.), px(4.), pop_shadow_contact)
                .blur_radius(px(6.))
                .spread_radius(px(-1.)),
        ])
        .trigger(Button::new("vpn-sidebar-trigger").small().ghost()
            .tooltip(format!("VPN · {status}"))
            .child(h_flex().items_center().gap_2()
                .child(Icon::new(LucideIconName::Shield).small())
                .child(div().text_sm().child("VPN"))
                .child(div().size(px(6.)).rounded_full().bg(accent_color))))
        .content(move |_pop, _window, pop_cx| {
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

            v_flex()
                .w(px(350.))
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
                        .text_size(px(11.))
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
                                    .label("Desconectar Solo App")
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
                                    .label("Conectar Solo App")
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
                                    .label("Buscar .conf en Descargas")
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
                                .label("Importar .conf")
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
                                    .label("Descargar .conf gratis")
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
                                    .label("Proton App PC")
                                    .tooltip("Abre el cliente de escritorio de Proton (usa Split Tunneling si quieres aislarlo solo a Cockpit)")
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
                                .text_size(px(11.))
                                .text_color(muted)
                                .child("Modo"),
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
