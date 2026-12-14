//! Renderizado de pestañas del modal «Equipos» y formulario de emparejamiento LAN / Relay.

use crate::readability::ui_px;
use super::super::*;
use super::{EquiposTab, element_key, status_dot};

impl AgentCockpitApp {
    /// Renderiza el contenedor principal con pestañas (`Este equipo`, equipos guardados y `Añadir PC`).
    pub(in crate::app) fn render_equipos(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let row_hover = pal.row_hover;
        let tab = self.peers.tab.clone();
        let tab_pill = move |id: gpui::SharedString,
                             selected: bool,
                             icon: LucideIconName,
                             label: String,
                             dot: Option<gpui::Rgba>| {
            div()
                .id(id)
                .px_2p5()
                .py(ui_px(4.))
                .rounded(crate::theme::radius::control())
                .cursor_pointer()
                .text_xs()
                .when(selected, |d| {
                    d.bg(pal.pill_active_bg)
                        .text_color(fg)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                })
                .when(!selected, |d| {
                    d.text_color(muted)
                        .hover(move |s| s.bg(row_hover).text_color(fg))
                })
                .child(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .child(Icon::new(icon).size(ui_px(12.5)).text_color(if selected { fg } else { muted }))
                        .when_some(dot, |row, dot| {
                            row.child(div().size(ui_px(6.)).rounded_full().bg(dot))
                        })
                        .child(label),
                )
        };
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .p(ui_px(2.5))
                    .gap(ui_px(2.))
                    .flex_wrap()
                    .items_center()
                    .rounded(crate::theme::radius::control())
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .child(
                        tab_pill(
                            "eq-tab-local".into(),
                            tab == EquiposTab::Local,
                            LucideIconName::Monitor,
                            "Este equipo".into(),
                            None,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_equipos(EquiposTab::Local, cx))),
                    )
                    .children(self.peers.peers.iter().map(|peer| {
                        let id = peer.id.clone();
                        let online = self.peers.live.get(&peer.id).and_then(|l| l.online);
                        tab_pill(
                            element_key("eq-tab-peer", &peer.id),
                            tab == EquiposTab::Peer(peer.id.clone()),
                            LucideIconName::Monitor,
                            peer.label.clone(),
                            Some(status_dot(online)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_equipos(EquiposTab::Peer(id.clone()), cx)
                        }))
                    }))
                    .child(
                        tab_pill(
                            "eq-tab-add".into(),
                            tab == EquiposTab::Add,
                            LucideIconName::Plus,
                            "Añadir equipo".into(),
                            None,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_equipos(EquiposTab::Add, cx))),
                    ),
            )
            .child(match &tab {
                EquiposTab::Local => self.render_remote_pairing(cx).into_any_element(),
                EquiposTab::Add => self.render_peer_add(cx).into_any_element(),
                EquiposTab::Peer(id) => self.render_peer_view(id, cx).into_any_element(),
            })
    }

    fn render_peer_add(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_3()
            .child(self.render_cloud_session_card(true, cx))
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(crate::i18n::t("Control another computer with Cockpit (local Wi-Fi or 4G relay without extra apps)", "Controlar otro equipo con Cockpit (Wi-Fi local o 4G Relay sin apps externas)")),
            )
            .child(div().text_xs().text_color(muted).whitespace_normal().child(
                crate::i18n::t("1. On the other computer (Windows, Linux or macOS), open Devices › This computer. To set permissions here, enable Trusted computer.\n2. On Wi-Fi, choose a computer below or paste its address (http://192.168.x.x:47823).\n3. On mobile data, paste its 4G link (https://...workers.dev/n/ckpt-...) and the 8-digit code (expires in 120 seconds). Select Pair.", "1. En el otro equipo (Windows, Linux o macOS) abre Equipos › Este equipo. Si quieres elegir permisos desde aquí, activa «Equipo de confianza».\n2. Por Wi-Fi: elige el equipo detectado abajo (o pega su IP http://192.168.x.x:47823).\n3. Por 4G / Datos: pega su enlace 4G (https://...workers.dev/n/ckpt-...) junto con el código de 8 dígitos (caduca en 120 s) y pulsa Emparejar."),
            ))
            .child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(crate::i18n::t("Computers found on your Wi-Fi", "Equipos detectados en tu Wi-Fi")),
                            )
                            .child(
                                Button::new("peer-scan-lan")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(if self.peers.lan_scanning {
                                        "Buscando…"
                                    } else {
                                        "Buscar en Wi-Fi"
                                    })
                                    .loading(self.peers.lan_scanning)
                                    .on_click(cx.listener(|this, _, _, cx| this.scan_lan_peers(cx))),
                            ),
                    )
                    .when(self.peers.lan_found.is_empty() && !self.peers.lan_scanning, |col| {
                        col.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(crate::i18n::t("No other computer running Cockpit has responded on this Wi-Fi network yet.", "Ningún otro equipo con Cockpit respondió aún en esta red Wi-Fi.")),
                        )
                    })
                    .when(!self.peers.lan_found.is_empty(), |col| {
                        col.child(h_flex().gap_1p5().flex_wrap().children(
                            self.peers.lan_found.iter().map(|lan| {
                                let url = lan.url.clone();
                                let clean_label = lan.display_label();
                                let btn_label = format!("{clean_label} ({url})");
                                Button::new(element_key("lan-peer-pick", &url))
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::Monitor)
                                    .label(btn_label)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.peers.origin_input.update(cx, |input, cx| {
                                            input.set_value(url.clone(), window, cx)
                                        });
                                        this.peers.label_input.update(cx, |input, cx| {
                                            input.set_value(clean_label.clone(), window, cx)
                                        });
                                        this.peers.notice = Some(crate::i18n::format_text!(
                                            "Wi-Fi device selected ({clean_label}). Enter the 8-digit code and click Pair.",
                                            "Equipo Wi-Fi seleccionado ({clean_label}). Escribe el código de 8 dígitos y pulsa Emparejar."
                                        ));
                                        cx.notify();
                                    }))
                            }),
                        ))
                    }),
            )
            .child(Input::new(&self.peers.origin_input))
            .child(
                h_flex()
                    .gap_2()
                    .child(div().w(ui_px(220.)).child(Input::new(&self.peers.otp_input)))
                    .child(div().flex_1().child(Input::new(&self.peers.label_input))),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("peer-pair-btn")
                            .small()
                            .primary()
                            .icon(LucideIconName::Plug)
                            .label(crate::i18n::t("Pair", "Emparejar"))
                            .loading(self.peers.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.pair_peer(window, cx))),
                    )
                    .when_some(self.peers.notice.clone(), |row, notice| {
                        row.child(div().text_xs().whitespace_normal().child(notice))
                    }),
            )
            .child(div().text_xs().text_color(muted).whitespace_normal().child(
                crate::i18n::t("The token is stored only on this computer (remote_peers.json in the Cockpit data folder) and expires after 30 days.", "El token se guarda solo en este equipo (remote_peers.json en la carpeta de datos de Cockpit) y caduca a los 30 días."),
            ))
    }
}
