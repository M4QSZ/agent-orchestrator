mod login;
use super::*;

impl AgentCockpitApp {
    /// Tarjeta de Sesión Cockpit opcional (Google, GitHub, Discord, Apple, Email OTP y contraseña).
    pub(in crate::app) fn render_cloud_session_card(&self, compact_equipos: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let is_dark = pal.is_dark;
        let row_hover = pal.row_hover;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let my_node_id = orchestrator_runtime::p2p_iroh::load_or_create_identity().node_id;
        let now_utc = chrono::Utc::now().timestamp();
        let configured = self.cloud_config.is_configured();
        let server_tip: SharedString = if self.cloud_config.url.trim().is_empty() {
            crate::i18n::t("Server settings", "Configuración del servidor").into()
        } else {
            format!(
                "{}: {}",
                crate::i18n::t("Server", "Servidor"),
                self.cloud_config.url.trim()
            )
            .into()
        };

        let show_inline_auth = self.cloud_session.is_none();

        // Sesión activa: lista de dispositivos vinculados con conexión 1 clic sin QR
        let active = self.cloud_session.clone().map(|sess| {
            let count = sess.devices.len();
            let provider = if sess.provider.is_empty() { "email" } else { &sess.provider };
            let rows = sess
                .devices
                .into_iter()
                .enumerate()
                .map(|(ix, dev)| {
                    let is_self = dev.node_id == my_node_id;
                    let can_pair = !is_self && dev.has_live_auto_otp(now_utc) && dev.preferred_origin().is_some();
                    let online = dev.online || is_self;
                    let sub = if is_self {
                        format!("{} · {}", dev.platform, crate::i18n::t("This device", "Este equipo"))
                    } else if dev.online {
                        format!("{} · {}", dev.platform, crate::i18n::t("Online", "En línea"))
                    } else {
                        format!("{} · {}", dev.platform, crate::i18n::t("Not recently seen", "Sin conexión reciente"))
                    };
                    let dev_for_click = dev.clone();
                    h_flex()
                        .py_2()
                        .gap_3()
                        .items_center()
                        .child(Icon::new(LucideIconName::Monitor).small().text_color(muted))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .truncate()
                                        .child(dev.device_name),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .size(ui_px(7.))
                                                .rounded_full()
                                                .when(online, |dot| dot.bg(pal.ok))
                                                .when(!online, |dot| dot.bg(muted)),
                                        )
                                        .child(div().flex_1().min_w_0().text_xs().text_color(muted).truncate().child(sub)),
                                ),
                        )
                        .when(can_pair, |row| {
                            let has_4g = !dev_for_click.relay_origin.trim().is_empty();
                            let dev_for_4g = dev_for_click.clone();
                            row.child(
                                h_flex()
                                    .gap_1()
                                    .when(has_4g, |r| {
                                        r.child(
                                            Button::new(("cloud-pair-4g", ix))
                                                .xsmall()
                                                .ghost()
                                                .label("4G")
                                                .tooltip(crate::i18n::t(
                                                    "Connect directly via 4G Relay to test/use outside Wi-Fi",
                                                    "Conectar directamente por Relay 4G para probar/usar fuera de Wi-Fi",
                                                ))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.connect_cloud_device(dev_for_4g.clone(), true, cx);
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new(("cloud-pair-dev", ix))
                                            .xsmall()
                                            .secondary()
                                            .label(crate::i18n::t("Connect without QR", "Conectar sin QR"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.connect_cloud_device(dev_for_click.clone(), false, cx);
                                            })),
                                    ),
                            )
                        })
                });
            let session_tip: SharedString = format!(
                "{} · {provider}",
                crate::i18n::t("Active session", "Sesión activa")
            )
            .into();
            let sync_label = if self.cloud_busy {
                crate::i18n::t("Syncing…", "Sincronizando…")
            } else {
                crate::i18n::t("Sync", "Sincronizar")
            };
            let linked_label: SharedString = format!(
                "{} ({count})",
                crate::i18n::t("Linked devices", "Equipos vinculados")
            )
            .into();
            let linked_row = if !compact_equipos {
                h_flex()
                    .id("profile-linked-devices")
                    .map(|b| cockpit_button::keyboard_button(b, linked_label.clone()))
                    .w_full()
                    .py(ui_px(8.))
                    .px_2()
                    .rounded(crate::theme::radius::control())
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.modal_standalone = false;
                        this.open_equipos(remote_view::EquiposTab::Add, cx);
                    }))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2p5()
                            .child(Icon::new(LucideIconName::Monitor).small().text_color(muted))
                            .child(
                                div()
                                    .text_size(ui_px(13.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(linked_label),
                            ),
                    )
                    .child(
                        Icon::new(LucideIconName::ChevronRight)
                            .small()
                            .text_color(muted),
                    )
                    .into_any_element()
            } else {
                h_flex()
                    .w_full()
                    .items_center()
                    .py_2()
                    .gap_2p5()
                    .child(Icon::new(LucideIconName::Monitor).small().text_color(muted))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(linked_label),
                    )
                    .into_any_element()
            };
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .w_full()
                        .py(ui_px(8.))
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            h_flex()
                                .id("cloud-session-info")
                                .flex_1()
                                .min_w(ui_px(130.))
                                .items_center()
                                .gap_2()
                                .tooltip(move |w, cx| {
                                    make_wrapped_tooltip(session_tip.to_string(), w, cx)
                                })
                                .child(status_dot(pal.ok))
                                .child(
                                    div()
                                        .text_size(ui_px(13.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .truncate()
                                        .child(sess.email),
                                ),
                        )
                        .child(
                            settings_soft_button("cloud-sync-devices", sync_label, is_dark, fg)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sync_cloud_devices_now(cx);
                                })),
                        ),
                )
                .child(linked_row)
                .when(compact_equipos, |list| list.children(rows))
                .child(
                    h_flex()
                        .when(!compact_equipos, |row| {
                            row.mt_2().pt_3().border_t_1().border_color(pal.hairline)
                        })
                        .child(
                            settings_danger_button(
                                "cloud-sign-out",
                                crate::i18n::t("Sign out", "Cerrar sesión"),
                                is_dark,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sign_out_cloud_session(cx);
                            })),
                        ),
                )
        });
        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(crate::i18n::t("Session and sync", "Sesión y sincronización")),
                    )
                    .when(!compact_equipos, |row| {
                        row.child(if configured {
                            Button::new("cloud-toggle-sb-cfg")
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::Settings)
                                .tooltip(server_tip)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cloud_show_config = !this.cloud_show_config;
                                    cx.notify();
                                }))
                                .into_any_element()
                        } else {
                            settings_soft_button(
                                "cloud-toggle-sb-cfg",
                                crate::i18n::t("Configure Supabase", "Configurar Supabase"),
                                is_dark,
                                fg,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cloud_show_config = !this.cloud_show_config;
                                cx.notify();
                            }))
                            .into_any_element()
                        })
                    }),
            )
            .when_some(active, |col, session| col.child(session))
            .when(show_inline_auth && !compact_equipos && configured, |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .py_2()
                        .gap_3()
                        .child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child(crate::i18n::t("Sync across devices", "Sincroniza tus equipos")),
                        )
                        .child(
                            settings_soft_button(
                                "profile-sign-in",
                                if self.profile_login_expanded {
                                    crate::i18n::t("Hide options", "Ocultar opciones")
                                } else {
                                    crate::i18n::t("Sign in", "Iniciar sesión")
                                },
                                is_dark,
                                fg,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.profile_login_expanded = !this.profile_login_expanded;
                                cx.notify();
                            })),
                        ),
                )
            })
            .when(show_inline_auth && (compact_equipos || self.profile_login_expanded), |col| {
                col.child(div().text_xs().text_color(muted).whitespace_normal().child(crate::i18n::t(
                    "Use the same email on both devices to connect over Wi-Fi or 4G without a QR code. Chats and code stay local.",
                    "Usa el mismo correo en ambos equipos para conectar por Wi-Fi o 4G sin QR. No subimos chats ni código.",
                )))
                .child(self.render_session_login(compact_equipos, cx))
            })
            // Configuración del proyecto Supabase (URL + Publishable Key)
            .when(!compact_equipos && self.cloud_show_config, |col| {
                col.child(
                    v_flex()
                        .gap_1p5()
                        .pt_2()
                        .child(
                            div()
                                .text_size(ui_px(11.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(fg)
                                .child(crate::i18n::t(
                                    "Supabase project (URL + public Publishable Key only · guide in supabase/SETUP.md)",
                                    "Proyecto Supabase (solo URL + Publishable Key pública · guía en supabase/SETUP.md)",
                                )),
                        )
                        .child(Input::new(&self.cloud_sb_url_input))
                        .child(Input::new(&self.cloud_sb_key_input))
                        .child(
                            h_flex().justify_end().child(
                                Button::new("cloud-save-sb-cfg")
                                    .xsmall()
                                    .primary()
                                    .label(crate::i18n::t("Save server", "Guardar servidor"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_supabase_server_from_inputs(cx);
                                    })),
                            ),
                        ),
                )
            })
            .when_some(self.cloud_notice.clone(), |col, msg| {
                col.child(div().text_xs().text_color(fg).whitespace_normal().child(msg))
            })
            .into_any_element()
    }
}
