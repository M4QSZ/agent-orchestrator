use super::*;

impl AgentCockpitApp {
    pub(super) fn render_pair_devices(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let is_dark = cx.theme().is_dark();
        let theme_pal = crate::theme::current_palette();
        v_flex()
            .gap_3()
            .when_some(
                self.remote
                    .as_ref()
                    .map(|r| r.pending_peer_links())
                    .filter(|list| !list.is_empty()),
                |column, links| {
                    column.child(
                        v_flex()
                            .gap_2()
                            .child(modal_section_label(
                                crate::i18n::t("Link request", "Solicitud de enlace"),
                                muted,
                            ))
                            .children(links.into_iter().enumerate().map(|(ix, link)| {
                                let secret_accept = link.secret.clone();
                                let secret_reject = link.secret.clone();
                                let peer_host = link.peer_host.clone();
                                let peer_url = link.peer_url.clone();
                                let requested_by = link.requested_by.clone();
                                let accepted = link.accepted;
                                let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .flex_wrap()
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).child(
                                                if is_en {
                                                    format!("Connect with {peer_host}?")
                                                } else {
                                                    format!("¿Conectar con {peer_host}?")
                                                },
                                            ))
                                            .child(div().text_size(ui_px(11.)).text_color(muted).child(if accepted {
                                                if is_en {
                                                    format!("Accepted · waiting on {peer_host}")
                                                } else {
                                                    format!("Aceptado · esperando en {peer_host}")
                                                }
                                            } else if is_en {
                                                format!("Proposed by {requested_by} · {peer_url}")
                                            } else {
                                                format!("Propuesto por {requested_by} · {peer_url}")
                                            })),
                                    )
                                    .when(!accepted, |row| {
                                        row.child(
                                            Button::new(("peer-link-accept", ix))
                                                .xsmall()
                                                .primary()
                                                .label(crate::i18n::t("Accept", "Aceptar"))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let Some(remote) = this.remote.clone() else {
                                                        return;
                                                    };
                                                    let secret = secret_accept.clone();
                                                    let my_origin = this
                                                        .pair_origin
                                                        .clone()
                                                        .or_else(orchestrator_runtime::remote_server::local_lan_origin)
                                                        .unwrap_or_default();
                                                    let my_host =
                                                        orchestrator_runtime::remote_client::this_device_label();
                                                    this.remote_notice = Some(
                                                        crate::i18n::t("Connecting devices…", "Conectando equipos…")
                                                            .into(),
                                                    );
                                                    cx.notify();
                                                    let weak = cx.entity().downgrade();
                                                    cx.spawn(async move |_, cx| {
                                                        let res = cx
                                                            .background_executor()
                                                            .spawn(async move {
                                                                remote.accept_peer_link(&secret, my_origin, my_host)
                                                            })
                                                            .await;
                                                        let _ = weak.update(cx, |this, cx| {
                                                            match res {
                                                                Ok(msg) => {
                                                                    this.peers.peers =
                                                                        orchestrator_runtime::remote_client::load_peers(
                                                                        );
                                                                    this.remote_notice = Some(msg);
                                                                }
                                                                Err(err) => {
                                                                    this.remote_notice = Some(err);
                                                                }
                                                            }
                                                            cx.notify();
                                                        });
                                                    })
                                                    .detach();
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new(("peer-link-reject", ix))
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Reject", "Rechazar"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(remote) = this.remote.as_ref() {
                                                    remote.reject_peer_link(&secret_reject);
                                                }
                                                cx.notify();
                                            })),
                                    )
                            })),
                    )
                },
            )
            .when_some(
                self.remote
                    .as_ref()
                    .map(|remote| remote.devices())
                    .filter(|list| !list.is_empty()),
                |column, devices| {
                    column.child(
                        v_flex()
                            .gap_1p5()
                            .child(div().text_base().font_weight(gpui::FontWeight::SEMIBOLD).child(format!(
                                "{} ({})",
                                crate::i18n::t("Paired devices", "Equipos vinculados"),
                                devices.len()
                            )))
                            .children(devices.into_iter().enumerate().map(|(ix, device)| {
                                let kind = if device.desktop {
                                    "PC"
                                } else {
                                    crate::i18n::t("Mobile", "Móvil")
                                };
                                let access = if device.trusted {
                                    crate::i18n::t("trusted", "confianza")
                                } else {
                                    crate::i18n::t("read-only", "solo lectura")
                                };
                                let until = chrono::DateTime::from_timestamp(device.expires_at, 0)
                                    .map(|d| d.format("%d/%m").to_string())
                                    .unwrap_or_default();
                                let dev_id = device.id;
                                let next_trusted = !device.trusted;
                                h_flex()
                                    .py_2()
                                    .gap_3()
                                    .items_center()
                                    .flex_wrap()
                                    .child(
                                        Icon::new(if device.desktop {
                                            LucideIconName::Monitor
                                        } else {
                                            LucideIconName::QrCode
                                        })
                                        .small()
                                        .text_color(muted),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w(ui_px(130.))
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(fg)
                                                    .truncate()
                                                    .child(device.label),
                                            )
                                            .child(settings_status_text(
                                                format!("{kind} · {access} · {until}"),
                                                if device.trusted {
                                                    theme_pal.ok
                                                } else {
                                                    theme_pal.warn
                                                },
                                                muted,
                                            )),
                                    )
                                    .child(
                                        settings_soft_button(
                                            ("device-trust-toggle", ix),
                                            if device.trusted {
                                                crate::i18n::t("Remove trust", "Quitar confianza")
                                            } else {
                                                crate::i18n::t("Trust", "Confiar")
                                            },
                                            is_dark,
                                            fg,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(remote) = this.remote.as_ref() {
                                                match remote.set_device_trusted(dev_id, next_trusted) {
                                                    Ok(()) => {
                                                        this.remote_notice = Some(if next_trusted {
                                                            crate::i18n::t("Trust enabled.", "Confianza activada.")
                                                                .into()
                                                        } else {
                                                            crate::i18n::t(
                                                                "Trust removed (read-only).",
                                                                "Confianza quitada (solo lectura).",
                                                            )
                                                            .into()
                                                        });
                                                    }
                                                    Err(e) => this.remote_notice = Some(e),
                                                }
                                            }
                                            cx.notify();
                                        })),
                                    )
                                    .child(
                                        settings_danger_button(
                                            ("device-remove", ix),
                                            crate::i18n::t("Remove", "Eliminar"),
                                            is_dark,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(remote) = this.remote.as_ref() {
                                                this.remote_notice = Some(match remote.remove_device(dev_id) {
                                                    Ok(()) => {
                                                        crate::i18n::t("Device removed.", "Equipo eliminado.")
                                                            .into()
                                                    }
                                                    Err(e) => e,
                                                });
                                            }
                                            cx.notify();
                                        })),
                                    )
                            })),
                    )
                },
            )
    }
}
