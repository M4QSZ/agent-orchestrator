use super::*;

impl AgentCockpitApp {
    pub(super) fn render_session_login(
        &self,
        compact_equipos: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mode_otp = self.cloud_auth_mode == 0;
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
                            .label(crate::i18n::t(
                                "Continue with Google",
                                "Continuar con Google",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.start_cloud_oauth(OAuthProvider::Google, cx);
                            })),
                    )
                    .when(
                        !compact_equipos && !self.cloud_config.is_default_server(),
                        |r| {
                            r.child(
                                Button::new("cloud-oauth-github")
                                    .xsmall()
                                    .ghost()
                                    .disabled(self.cloud_busy)
                                    .label("GitHub")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_cloud_oauth(OAuthProvider::GitHub, cx);
                                    })),
                            )
                            .child(
                                Button::new("cloud-oauth-discord")
                                    .xsmall()
                                    .ghost()
                                    .disabled(self.cloud_busy)
                                    .label("Discord")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_cloud_oauth(OAuthProvider::Discord, cx);
                                    })),
                            )
                            .child(
                                Button::new("cloud-oauth-apple")
                                    .xsmall()
                                    .ghost()
                                    .disabled(self.cloud_busy)
                                    .label("Apple")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_cloud_oauth(OAuthProvider::Apple, cx);
                                    })),
                            )
                        },
                    ),
            )
            .child(
                h_flex()
                    .gap_1p5()
                    .pt_1()
                    .flex_wrap()
                    .child(
                        Button::new("cloud-mode-otp")
                            .xsmall()
                            .when(mode_otp, |b| b.primary())
                            .when(!mode_otp, |b| b.ghost())
                            .label(crate::i18n::t(
                                "Email code (Easy)",
                                "Código al correo (Fácil)",
                            ))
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
                                .ghost()
                                .disabled(self.cloud_busy)
                                .label(if self.cloud_otp_sent {
                                    crate::i18n::t("Resend code", "Reenviar código")
                                } else {
                                    crate::i18n::t(
                                        "Send code (passwordless)",
                                        "Enviar código (sin clave)",
                                    )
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
                                    .ghost()
                                    .disabled(self.cloud_busy)
                                    .label(crate::i18n::t("Create account", "Crear cuenta"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.sign_up_cloud_password(window, cx);
                                    })),
                            ),
                    )
            })
    }
}
