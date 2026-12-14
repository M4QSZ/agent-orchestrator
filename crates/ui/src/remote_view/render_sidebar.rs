//! Sección «EQUIPOS» en el pie de la barra lateral izquierda.

use crate::readability::ui_px;
use super::super::*;
use super::{EquiposTab, element_key, status_dot};

impl AgentCockpitApp {
    /// Renderiza el bloque inferior de la barra lateral con el equipo local y los remotos guardados.
    #[allow(dead_code)]
    pub(in crate::app) fn render_sidebar_equipos(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let viewing = match (&self.active_modal, &self.peers.tab) {
            (Some(ActiveModal::RemotePairing), EquiposTab::Peer(id)) => Some(id.clone()),
            _ => None,
        };
        let accent = cx.theme().accent;
        let hover_bg = cx.theme().muted;
        let row = move |id: gpui::SharedString,
                        active: bool,
                        dot: gpui::Rgba,
                        label: String,
                        hint: String| {
            h_flex()
                .id(id)
                .w_full()
                .gap_2()
                .items_center()
                .px_2()
                .py_1()
                .rounded(crate::theme::radius::compact())
                .cursor_pointer()
                .when(active, |d| d.bg(accent))
                .when(!active, |d| d.hover(move |s| s.bg(hover_bg)))
                .child(div().w(ui_px(7.)).h(ui_px(7.)).flex_shrink_0().rounded_full().bg(dot))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .truncate()
                        .child(label),
                )
                .child(div().flex_shrink_0().text_size(ui_px(10.)).text_color(muted).child(hint))
        };
        let remote_on = self.remote.is_some();
        v_flex()
            .w_full()
            .gap_0p5()
            .child(
                h_flex()
                    .px_1()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(ui_px(10.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(muted)
                            .child(crate::i18n::t("DEVICES", "EQUIPOS")),
                    )
                    .child(
                        Button::new("sidebar-peer-add")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::Plus)
                            .tooltip(crate::i18n::t("Add another device with Cockpit", "Añadir otro equipo con Cockpit"))
                            .on_click(cx.listener(|this, _, _, cx| this.open_equipos(EquiposTab::Add, cx))),
                    ),
            )
            .child(
                row(
                    "sidebar-eq-local".into(),
                    viewing.is_none(),
                    rgb(0x22c55e),
                    crate::i18n::t("This device", "Este equipo").into(),
                    if remote_on {
                        crate::i18n::t("QR · remote active", "QR · remoto activo").into()
                    } else {
                        "QR".into()
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_equipos(EquiposTab::Local, cx))),
            )
            .children(self.peers.peers.iter().map(|peer| {
                let id = peer.id.clone();
                let live = self.peers.live.get(&peer.id);
                let online = live.and_then(|l| l.online);
                let running = live
                    .and_then(|l| l.state.as_ref())
                    .map(|s| s.threads.iter().filter(|t| t.running).count())
                    .unwrap_or(0);
                let hint = match online {
                    Some(true) if running > 0 => {
                        if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!("{running} active")
                        } else {
                            format!("{running} activo{}", if running == 1 { "" } else { "s" })
                        }
                    }
                    Some(true) => crate::i18n::t("online", "en línea").into(),
                    Some(false) => crate::i18n::t("offline", "sin conexión").into(),
                    None => "…".into(),
                };
                row(
                    element_key("sidebar-eq-peer", &peer.id),
                    viewing.as_deref() == Some(peer.id.as_str()),
                    status_dot(online),
                    peer.label.clone(),
                    hint,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_equipos(EquiposTab::Peer(id.clone()), cx)
                }))
            }))
    }
}
