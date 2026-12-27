use super::*;

impl AgentCockpitApp {
    /// Tarjeta de Sesión Cockpit opcional (Google, GitHub, Discord, Apple, Email OTP y contraseña).
    pub(in crate::app) fn render_cloud_session_card(
        &self,
        compact_equipos: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let my_node_id = orchestrator_runtime::p2p_iroh::load_or_create_identity().node_id;
        let now_utc = chrono::Utc::now().timestamp();
        let configured = self.cloud_config.is_configured();

        let show_inline_auth = self.cloud_session.is_none();

        crate::theme::controls::settings_surface(v_flex().w_full().gap_2p5())
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::t(
                                                "Cockpit Session (same email on PC & phone)",
                                                "Sesión Cockpit (mismo correo en PC y teléfono)",
                                            )),
                                    )
                                    .child(menu_pill_badge(
                                        if self.cloud_session.is_some() {
                                            crate::i18n::t("Active", "Activa")
                                        } else {
                                            crate::i18n::t("Optional", "Opcional")
                                        },
                                        self.cloud_session.is_some(),
                                        false,
                                        pal.is_dark,
                                        fg,
                                        muted,
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .whitespace_normal()
                                    .child(crate::i18n::t(
                                        "Sign in with the same email on your PC and phone so they find each other over Wi-Fi or 4G (no QR scan; we never upload chats or code).",
                                        "Inicia sesión con el mismo correo en tu PC y teléfono para que se vean solos por Wi-Fi o 4G (sin escanear QR; nunca subimos chats ni código).",
                                    )),
                            ),
                    )
                    .when(!compact_equipos, |row| {
                        row.child(
                            Button::new("cloud-toggle-sb-cfg")
                                .xsmall()
                                .ghost()
                                .label(if configured {
                                    crate::i18n::t("Server", "Servidor")
                                } else {
                                    crate::i18n::t("Configure Supabase", "Configurar Supabase")
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cloud_show_config = !this.cloud_show_config;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            // Sesión activa: lista de dispositivos vinculados con conexión 1 clic sin QR
            .when_some(self.cloud_session.clone(), |col, sess| {
                let other_count = sess.devices.iter().filter(|d| d.node_id != my_node_id).count();
                col.child(
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(fg)
                                        .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                            format!(
                                                "{} · {} ({} other device(s))",
                                                sess.email,
                                                if sess.provider.is_empty() { "email" } else { &sess.provider },
                                                other_count
                                            )
                                        } else {
                                            format!(
                                                "{} · {} ({} equipo(s) más)",
                                                sess.email,
                                                if sess.provider.is_empty() { "email" } else { &sess.provider },
                                                other_count
                                            )
                                        }),
                                )
                                .child(
                                    h_flex()
                                        .gap_1p5()
                                        .child(
                                            Button::new("cloud-sync-devices")
                                                .xsmall()
                                                .outline()
                                                .icon(LucideIconName::RefreshCw)
                                                .loading(self.cloud_busy)
                                                .label(crate::i18n::t("Sync", "Sincronizar"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.sync_cloud_devices_now(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("cloud-sign-out")
                                                .xsmall()
                                                .ghost()
                                                .label(crate::i18n::t("Sign out", "Cerrar sesión"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.sign_out_cloud_session(cx);
                                                })),
                                        ),
                                ),
                        )
                        .children(sess.devices.into_iter().enumerate().map(|(ix, dev)| {
                            let is_self = dev.node_id == my_node_id;
                            let can_pair = !is_self && dev.has_live_auto_otp(now_utc) && dev.preferred_origin().is_some();
                            let dot_color = if dev.online || is_self { rgb(0x22c55e) } else { rgb(0x94a3b8) };
                            let sub = if is_self {
                                format!("{} · {}", dev.platform, crate::i18n::t("This device", "Este equipo"))
                            } else if dev.online {
                                format!("{} · {}", dev.platform, crate::i18n::t("Online", "En línea"))
                            } else {
                                format!("{} · {}", dev.platform, crate::i18n::t("Not recently seen", "Sin conexión reciente"))
                            };
                            let dev_for_click = dev.clone();
                            h_flex()
                                .px_2p5()
                                .py_1p5()
                                .rounded(crate::theme::radius::control())
                                .bg(pal.pill_bg)
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2()
                                        .child(div().size(ui_px(7.)).rounded_full().bg(dot_color))
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(fg)
                                                        .truncate()
                                                        .child(dev.device_name),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.))
                                                        .text_color(muted)
                                                        .truncate()
                                                        .child(sub),
                                                ),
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
                                                        .outline()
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
                                                    .primary()
                                                    .label(crate::i18n::t("Connect without QR", "Conectar sin QR"))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.connect_cloud_device(dev_for_click.clone(), false, cx);
                                                    })),
                                            ),
                                    )
                                })
                                .when(!can_pair && !is_self, |row| {
                                    row.child(menu_pill_badge("Offline", false, false, pal.is_dark, fg, muted))
                                })
                        })),
                )
            })
            // Sin sesión: inicio directo con Google o correo (disponible tanto en Perfil como en Equipos)
            .when(show_inline_auth, |col| {
                let mode_otp = self.cloud_auth_mode == 0;
                col.child(
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex()
                                .gap_1p5()
                                .flex_wrap()
                                .child(
                                    Button::new("cloud-oauth-google")
                                        .xsmall()
                                        .primary()
                                        .icon(LucideIconName::LogIn)
                                        .disabled(self.cloud_busy)
                                        .label(crate::i18n::t("Continue with Google", "Continuar con Google"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.start_cloud_oauth(OAuthProvider::Google, cx);
                                        })),
                                )
                                .when(!compact_equipos && !self.cloud_config.is_default_server(), |r| {
                                    r.child(
                                        Button::new("cloud-oauth-github")
                                            .xsmall()
                                            .outline()
                                            .disabled(self.cloud_busy)
                                            .label("GitHub")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.start_cloud_oauth(OAuthProvider::GitHub, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("cloud-oauth-discord")
                                            .xsmall()
                                            .outline()
                                            .disabled(self.cloud_busy)
                                            .label("Discord")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.start_cloud_oauth(OAuthProvider::Discord, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("cloud-oauth-apple")
                                            .xsmall()
                                            .outline()
                                            .disabled(self.cloud_busy)
                                            .label("Apple")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.start_cloud_oauth(OAuthProvider::Apple, cx);
                                            })),
                                    )
                                }),
                        )
                        .child(
                            h_flex()
                                .gap_1p5()
                                .pt_1()
                                .child(
                                    Button::new("cloud-mode-otp")
                                        .xsmall()
                                        .when(mode_otp, |b| b.primary())
                                        .when(!mode_otp, |b| b.ghost())
                                        .label(crate::i18n::t("Email code (Easy)", "Código al correo (Fácil)"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.cloud_auth_mode = 0;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("cloud-mode-pass")
                                        .xsmall()
                                        .when(!mode_otp, |b| b.primary())
                                        .when(mode_otp, |b| b.ghost())
                                        .label(crate::i18n::t("Email & password", "Correo y contraseña"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.cloud_auth_mode = 1;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(Input::new(&self.cloud_email_input))
                        .when(mode_otp, |c| {
                            c.child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .when(self.cloud_otp_sent, |r| {
                                        r.child(div().flex_1().child(Input::new(&self.cloud_otp_input)))
                                            .child(
                                                Button::new("cloud-verify-otp")
                                                    .xsmall()
                                                    .primary()
                                                    .disabled(self.cloud_busy)
                                                    .label(crate::i18n::t("Verify code", "Verificar código"))
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.verify_cloud_email_otp(window, cx);
                                                    })),
                                            )
                                    })
                                    .child(
                                        Button::new("cloud-send-otp")
                                            .xsmall()
                                            .outline()
                                            .disabled(self.cloud_busy)
                                            .label(if self.cloud_otp_sent {
                                                crate::i18n::t("Resend code", "Reenviar código")
                                            } else {
                                                crate::i18n::t("Send code (passwordless)", "Enviar código (sin clave)")
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.send_cloud_email_otp(cx);
                                            })),
                                    ),
                            )
                        })
                        .when(!mode_otp, |c| {
                            c.child(Input::new(&self.cloud_password_input).mask_toggle())
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(
                                            Button::new("cloud-login-pass")
                                                .xsmall()
                                                .primary()
                                                .disabled(self.cloud_busy)
                                                .label(crate::i18n::t("Sign in", "Iniciar sesión"))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.sign_in_cloud_password(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("cloud-signup-pass")
                                                .xsmall()
                                                .outline()
                                                .disabled(self.cloud_busy)
                                                .label(crate::i18n::t("Create account", "Crear cuenta"))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.sign_up_cloud_password(window, cx);
                                                })),
                                        ),
                                )
                        }),
                )
            })
            // Configuración del proyecto Supabase (URL + Publishable Key)
            .when(!compact_equipos && (!configured || self.cloud_show_config), |col| {
                col.child(
                    v_flex()
                        .gap_1p5()
                        .p_2p5()
                        .rounded(crate::theme::radius::control())
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.border)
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
                            h_flex()
                                .justify_end()
                                .child(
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
                col.child(
                    div()
                        .text_xs()
                        .text_color(fg)
                        .whitespace_normal()
                        .child(msg),
                )
            })
            .into_any_element()
    }
}
