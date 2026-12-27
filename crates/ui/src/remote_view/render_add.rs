//! Renderizado de pestañas del modal «Equipos» y formulario de emparejamiento LAN / Relay.

use crate::readability::ui_px;
use super::super::*;
use super::{EquiposTab, element_key, status_dot};

impl AgentCockpitApp {
    /// Renderiza el contenedor principal con pestañas (`Este equipo`, equipos guardados y `Añadir PC`).
    pub(in crate::app) fn render_equipos(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tab = self.peers.tab.clone();
        let tab_pill = move |id: gpui::SharedString,
                             selected: bool,
                             icon: LucideIconName,
                             label: String,
                             dot: Option<gpui::Rgba>| {
            settings_segment(id, selected, label.clone(), is_dark, fg, muted)
                .child(Icon::new(icon).size(ui_px(12.5)).text_color(if selected { fg } else { muted }))
                .when_some(dot, |row, dot| {
                    row.child(div().size(ui_px(6.)).rounded_full().bg(dot))
                })
                .child(label)
        };
        v_flex()
            .gap_3()
            .child(
                settings_segmented_shell(is_dark)
                    .flex_wrap()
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
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_3()
            .child(
                div()
                    .text_base()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(crate::i18n::t("Link another computer", "Vincular otro equipo")),
            )
            .child(
                div().text_xs().text_color(muted).truncate().child(crate::i18n::t(
                    "Open Devices → This computer on the other PC to get its link and 8-digit code.",
                    "Abre Equipos → Este equipo en el otro PC para ver su enlace y código.",
                )),
            )
            .child(
                v_flex()
                    .gap_2()
                    .py_3()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, surface, pal.hairline))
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
                                settings_soft_button(
                                    "peer-scan-lan",
                                    if self.peers.lan_scanning {
                                        crate::i18n::t("Scanning…", "Buscando…")
                                    } else {
                                        crate::i18n::t("Scan Wi-Fi", "Buscar en Wi-Fi")
                                    },
                                    is_dark,
                                    fg,
                                )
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
