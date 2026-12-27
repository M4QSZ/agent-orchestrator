use super::*;

impl AgentCockpitApp {
    pub(super) fn render_pair_qr(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let is_dark = cx.theme().is_dark();
        let theme_pal = crate::theme::current_palette();
        let pairing = self
            .remote_pairing
            .as_ref()
            .filter(|(_, _, until)| *until > std::time::Instant::now());
        let expired = self.remote_pairing.is_some() && pairing.is_none();
        let relay_origin = orchestrator_runtime::relay_bridge::public_relay_origin();
        let relay_live = orchestrator_runtime::relay_bridge::is_tunnel_running();

        let probe_res = self.relay_probe_result.clone();
        let ok_color = gpui::rgb_to_hsla(theme_pal.ok);
        let err_color = gpui::rgb_to_hsla(theme_pal.err);

        match &self.pair_check {
            PairCheck::Checking => h_flex()
                .py_3()
                .items_center()
                .gap_2()
                .child(crate::usage_ring::orbital_arc(
                    "pair-check-arc",
                    13.,
                    cx.theme().primary,
                    is_dark,
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::t("Generating QR code…", "Generando código QR…")),
                )
                .into_any_element(),
            PairCheck::Problem { reason } => v_flex()
                .id("pair-problem")
                .gap_2()
                .py_2()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            Icon::new(LucideIconName::TriangleAlert)
                                .small()
                                .text_color(theme_pal.warn),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(reason.clone()),
                        ),
                )
                .child(
                    h_flex().gap_1p5().child(
                        Button::new("pair-recheck")
                            .xsmall()
                            .outline()
                            .icon(LucideIconName::RefreshCw)
                            .label(crate::i18n::t("Retry", "Reintentar"))
                            .on_click(cx.listener(|this, _, _, cx| this.check_pairing(cx))),
                    ),
                )
                .into_any_element(),
            PairCheck::Idle => h_flex()
                .py_2()
                .justify_between()
                .items_center()
                .gap_2()
                .child(Icon::new(LucideIconName::QrCode).small().text_color(muted))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(crate::i18n::t("QR code", "Código QR")),
                        )
                        .child(div().text_xs().text_color(muted).child(crate::i18n::t(
                            "Scan with Cockpit on your phone or another PC.",
                            "Escanéalo desde Cockpit en tu teléfono u otro PC.",
                        ))),
                )
                .child(
                    Button::new("pair-start-qr")
                        .xsmall()
                        .secondary()
                        .label(crate::i18n::t("Show QR", "Mostrar QR"))
                        .on_click(cx.listener(|this, _, _, cx| this.check_pairing(cx))),
                )
                .into_any_element(),
            PairCheck::ReadyLan | PairCheck::Ready => {
                if let Some((otp, qr, until)) = pairing {
                    let remaining = until.saturating_duration_since(std::time::Instant::now()).as_secs();
                    let net_dot = if relay_origin.is_some() && relay_live {
                        theme_pal.ok
                    } else if relay_origin.is_some() {
                        theme_pal.warn
                    } else {
                        theme_pal.ok
                    };
                    let net_label = if relay_origin.is_some() && relay_live {
                        crate::i18n::t("Wi-Fi + 4G ready", "Wi-Fi + 4G listo")
                    } else if relay_origin.is_some() {
                        crate::i18n::t("Wi-Fi ready · 4G connecting…", "Wi-Fi listo · 4G conectando…")
                    } else {
                        crate::i18n::t("Local Wi-Fi ready", "Wi-Fi local listo")
                    };

                    h_flex()
                        .w_full()
                        .gap_4()
                        .py_2()
                        .items_center()
                        .flex_wrap()
                        .when_some(qr.clone(), |row, qr| row.child(crate::pairing::render(qr)))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w(ui_px(260.))
                                .gap_2()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .justify_between()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(crate::i18n::t(
                                                    "Scan with Cockpit on your phone",
                                                    "Escanea con Cockpit en tu teléfono",
                                                )),
                                        )
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(status_dot(net_dot))
                                                .child(div().text_size(ui_px(10.5)).text_color(muted).child(net_label)),
                                        ),
                                )
                                .child(div().text_xs().text_color(muted).child(crate::i18n::t(
                                    "Open Devices › Scan QR or enter this code:",
                                    "Abre Equipos › Escanear QR o introduce este código:",
                                )))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            div()
                                                .text_xl()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .font_family(crate::theme::MONO_FONT)
                                                .text_color(fg)
                                                .child(orchestrator_runtime::remote_server::format_otp(otp)),
                                        )
                                        .child(div().text_xs().text_color(muted).child(format!("{remaining} s")))
                                        .child(
                                            Button::new("pair-regen-inline")
                                                .xsmall()
                                                .ghost()
                                                .icon(LucideIconName::RefreshCw)
                                                .tooltip(crate::i18n::t("Generate new code", "Generar nuevo código"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.generate_remote_pairing(cx);
                                                })),
                                        ),
                                )
                                .child(self.render_qr_actions(relay_origin, cx))
                                .when_some(probe_res, |col, (ok, detail)| {
                                    col.child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(if ok { ok_color } else { err_color })
                                            .whitespace_normal()
                                            .child(detail),
                                    )
                                }),
                        )
                        .into_any_element()
                } else if expired {
                    h_flex()
                        .py_2()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(crate::i18n::t("QR code expired.", "El código QR caducó.")),
                        )
                        .child(
                            Button::new("pair-new-qr")
                                .xsmall()
                                .primary()
                                .icon(LucideIconName::QrCode)
                                .label(crate::i18n::t("New QR", "Nuevo QR"))
                                .on_click(cx.listener(|this, _, _, cx| this.generate_remote_pairing(cx))),
                        )
                        .into_any_element()
                } else {
                    div().into_any_element()
                }
            }
        }
    }
}
