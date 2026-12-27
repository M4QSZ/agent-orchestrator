use super::*;

impl AgentCockpitApp {
    pub(super) fn render_pair_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let row_hover = pal.row_hover;
        let relay_cfg = orchestrator_runtime::relay_bridge::load_config();
        let relay_origin = orchestrator_runtime::relay_bridge::public_relay_origin();
        let cloud_signed_in = self.cloud_session.is_some();
        v_flex()
            .gap_1p5()
            .child(
                div()
                    .id("eq-toggle-cloud-login")
                    .py_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.equipos_show_cloud_login = !this.equipos_show_cloud_login;
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(LucideIconName::LogIn)
                                            .size(ui_px(13.))
                                            .text_color(muted),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(if cloud_signed_in {
                                                crate::i18n::t(
                                                    "Cockpit Session (connected)",
                                                    "Sesión Cockpit (conectada)",
                                                )
                                            } else {
                                                crate::i18n::t(
                                                    "Connect without QR · Google or email",
                                                    "Conectar sin QR · Google o correo",
                                                )
                                            }),
                                    ),
                            )
                            .child(
                                Icon::new(if self.equipos_show_cloud_login {
                                    LucideIconName::ChevronDown
                                } else {
                                    LucideIconName::ChevronRight
                                })
                                .size(ui_px(13.))
                                .text_color(muted),
                            ),
                    ),
            )
            .when(self.equipos_show_cloud_login, |col| {
                col.child(self.render_cloud_session_card(true, cx))
            })
            .child(
                div()
                    .id("eq-toggle-advanced")
                    .py_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.equipos_show_advanced = !this.equipos_show_advanced;
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(LucideIconName::Settings)
                                            .size(ui_px(13.))
                                            .text_color(muted),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(muted)
                                            .child(crate::i18n::t(
                                                "Advanced network (4G Relay, revoke)",
                                                "Red avanzada (Relay 4G, revocar)",
                                            )),
                                    ),
                            )
                            .child(
                                Icon::new(if self.equipos_show_advanced {
                                    LucideIconName::ChevronDown
                                } else {
                                    LucideIconName::ChevronRight
                                })
                                .size(ui_px(13.))
                                .text_color(muted),
                            ),
                    ),
            )
            .when(self.equipos_show_advanced, |col| {
                col.child(
                    v_flex()
                        .gap_2()
                        .when_some(self.pair_origin.clone(), |c, origin| {
                            c.child(
                                div()
                                    .text_size(ui_px(11.))
                                    .font_family(crate::theme::MONO_FONT)
                                    .text_color(muted)
                                    .child(format!("Wi-Fi: {origin}")),
                            )
                        })
                        .when_some(relay_origin.clone(), |c, r_url| {
                            c.child(
                                div()
                                    .text_size(ui_px(11.))
                                    .font_family(crate::theme::MONO_FONT)
                                    .text_color(muted)
                                    .child(format!("4G: {r_url}/")),
                            )
                        })
                        .when(
                            relay_origin.is_none() && !relay_cfg.relay_url.trim().is_empty(),
                            |c| {
                                c.child(div().text_size(ui_px(11.)).text_color(muted).child(
                                    if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                        format!("Saved worker: {}", relay_cfg.relay_url)
                                    } else {
                                        format!("Worker guardado: {}", relay_cfg.relay_url)
                                    },
                                ))
                            },
                        )
                        .child(Input::new(&self.remote_address))
                        .child(
                            h_flex()
                                .gap_1p5()
                                .flex_wrap()
                                .child(
                                    Button::new("generate-pairing")
                                        .xsmall()
                                        .outline()
                                        .label(crate::i18n::t(
                                            "Save & regenerate QR",
                                            "Guardar y regenerar QR",
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.pair_origin = None;
                                            this.generate_remote_pairing(cx);
                                        })),
                                )
                                .when(relay_origin.is_some(), |r| {
                                    r.child(
                                        Button::new("relay-disable-4g")
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Disable 4G", "Desactivar 4G"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_relay_4g(false, cx);
                                            })),
                                    )
                                })
                                .when(self.remote.is_some(), |row| {
                                    row.child(
                                        Button::new("revoke-pairing")
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t(
                                                "Revoke devices",
                                                "Revocar dispositivos",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.manage_remote("revocar", cx);
                                            })),
                                    )
                                }),
                        ),
                )
            })
    }
}
