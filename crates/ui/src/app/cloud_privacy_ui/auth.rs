use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn save_supabase_server_from_inputs(&mut self, cx: &mut Context<Self>) {
        let cfg = SupabaseConfig {
            url: self.cloud_sb_url_input.read(cx).value().trim().to_string(),
            publishable_key: self.cloud_sb_key_input.read(cx).value().trim().to_string(),
        };
        match cloud_session::save_supabase_config(&cfg) {
            Ok(saved) => {
                if saved.is_configured() {
                    self.cloud_config = saved;
                    self.cloud_show_config = false;
                    self.cloud_notice = Some(
                        crate::i18n::t(
                            "Custom Supabase server saved.",
                            "Servidor Supabase personalizado guardado.",
                        )
                        .into(),
                    );
                } else {
                    self.cloud_config = cloud_session::load_supabase_config();
                    self.cloud_show_config = false;
                    self.cloud_notice = Some(
                        crate::i18n::t(
                            "Restored built-in Cockpit Cloud server (1-click Google sign-in ready).",
                            "Restaurado el servidor Cockpit Cloud integrado (inicio con Google en 1 clic listo).",
                        )
                        .into(),
                    );
                }
            }
            Err(e) => {
                self.cloud_notice = Some(e);
            }
        }
        cx.notify();
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn start_cloud_oauth(&mut self, provider: OAuthProvider, cx: &mut Context<Self>) {
        if self.cloud_busy {
            return;
        }
        if !self.cloud_config.is_configured() {
            self.cloud_show_config = true;
            self.cloud_notice = Some(
                crate::i18n::t(
                    "First paste your Supabase URL and Publishable Key (see supabase/SETUP.md).",
                    "Primero pega tu URL y Publishable Key de Supabase (ver supabase/SETUP.md).",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        self.cloud_busy = true;
        self.cloud_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
            format!("Opening {} in your browser to sign in…", provider.label())
        } else {
            format!("Abriendo {} en tu navegador para iniciar sesión…", provider.label())
        });
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { cloud_session::oauth_sign_in_blocking(provider) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.cloud_busy = false;
                match res {
                    Ok(sess) => {
                        if this.user_profile.account_email.trim().is_empty() && !sess.email.is_empty() {
                            this.user_profile.account_email = sess.email.clone();
                            let _ = orchestrator_runtime::user_profile::save_user_profile(&this.user_profile);
                        }
                        this.cloud_session = Some(sess);
                        this.cloud_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!("Signed in with {}. Syncing devices…", provider.label())
                        } else {
                            format!("Sesión iniciada con {}. Sincronizando equipos…", provider.label())
                        });
                        this.sync_cloud_devices_now(cx);
                    }
                    Err(e) => {
                        if cloud_session::is_session_expired_error(&e) {
                            cloud_session::clear_session_local();
                            this.cloud_session = None;
                            this.cloud_notice = Some(
                                crate::i18n::t(
                                    "Your Cockpit session expired. Sign in again so your phone can detect this PC.",
                                    "Tu sesión Cockpit caducó. Vuelve a iniciar sesión para que tu móvil detecte esta PC.",
                                )
                                .into(),
                            );
                        } else {
                            this.cloud_notice = Some(e);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn send_cloud_email_otp(&mut self, cx: &mut Context<Self>) {
        if self.cloud_busy {
            return;
        }
        if !self.cloud_config.is_configured() {
            self.cloud_show_config = true;
            self.cloud_notice = Some(
                crate::i18n::t(
                    "First configure your Supabase project below.",
                    "Primero configura tu proyecto Supabase abajo.",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        let email = self.cloud_email_input.read(cx).value().trim().to_string();
        self.cloud_busy = true;
        self.cloud_notice = Some(
            crate::i18n::t(
                "Sending 6-digit code to your email…",
                "Enviando código de 6 dígitos a tu correo…",
            )
            .into(),
        );
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { cloud_session::send_email_otp(&email) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.cloud_busy = false;
                match res {
                    Ok(()) => {
                        this.cloud_otp_sent = true;
                        this.cloud_notice = Some(
                            crate::i18n::t(
                                "Code sent. Check your email and enter it below.",
                                "Código enviado. Revisa tu correo y escríbelo abajo.",
                            )
                            .into(),
                        );
                    }
                    Err(e) => this.cloud_notice = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn verify_cloud_email_otp(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cloud_busy {
            return;
        }
        let email = self.cloud_email_input.read(cx).value().trim().to_string();
        let code = self.cloud_otp_input.read(cx).value().trim().to_string();
        self.cloud_otp_input.update(cx, |i, cx| i.set_value("", window, cx));
        self.cloud_busy = true;
        self.cloud_notice = Some(crate::i18n::t("Verifying code…", "Verificando código…").into());
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { cloud_session::verify_email_otp(&email, &code) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.cloud_busy = false;
                match res {
                    Ok(sess) => {
                        this.cloud_otp_sent = false;
                        this.cloud_session = Some(sess);
                        this.cloud_notice = Some(
                            crate::i18n::t(
                                "Signed in. Syncing your devices…",
                                "Sesión iniciada. Sincronizando tus equipos…",
                            )
                            .into(),
                        );
                        this.sync_cloud_devices_now(cx);
                    }
                    Err(e) => this.cloud_notice = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn sign_in_cloud_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cloud_busy {
            return;
        }
        if !self.cloud_config.is_configured() {
            self.cloud_show_config = true;
            self.cloud_notice = Some(
                crate::i18n::t(
                    "First configure your Supabase project below.",
                    "Primero configura tu proyecto Supabase abajo.",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        let email = self.cloud_email_input.read(cx).value().trim().to_string();
        let pass = self.cloud_password_input.read(cx).value().to_string();
        self.cloud_password_input.update(cx, |i, cx| i.set_value("", window, cx));
        self.cloud_busy = true;
        self.cloud_notice = Some(crate::i18n::t("Signing in…", "Iniciando sesión…").into());
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { cloud_session::sign_in_password(&email, &pass) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.cloud_busy = false;
                match res {
                    Ok(sess) => {
                        this.cloud_session = Some(sess);
                        this.cloud_notice = Some(
                            crate::i18n::t(
                                "Signed in. Syncing devices…",
                                "Sesión iniciada. Sincronizando equipos…",
                            )
                            .into(),
                        );
                        this.sync_cloud_devices_now(cx);
                    }
                    Err(e) => this.cloud_notice = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn sign_up_cloud_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cloud_busy {
            return;
        }
        if !self.cloud_config.is_configured() {
            self.cloud_show_config = true;
            self.cloud_notice = Some(
                crate::i18n::t(
                    "First configure your Supabase project below.",
                    "Primero configura tu proyecto Supabase abajo.",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        let email = self.cloud_email_input.read(cx).value().trim().to_string();
        let pass = self.cloud_password_input.read(cx).value().to_string();
        self.cloud_password_input.update(cx, |i, cx| i.set_value("", window, cx));
        self.cloud_busy = true;
        self.cloud_notice = Some(crate::i18n::t("Creating Cockpit account…", "Creando cuenta Cockpit…").into());
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { cloud_session::sign_up_password(&email, &pass) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.cloud_busy = false;
                match res {
                    Ok(SignUpOutcome::SignedIn(sess)) => {
                        this.cloud_session = Some(sess);
                        this.cloud_notice = Some(
                            crate::i18n::t(
                                "Account created and signed in. Syncing devices…",
                                "Cuenta creada y sesión activa. Sincronizando equipos…",
                            )
                            .into(),
                        );
                        this.sync_cloud_devices_now(cx);
                    }
                    Ok(SignUpOutcome::NeedsEmailConfirmation(em)) => {
                        this.cloud_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!("Account created for {em}. Confirm the welcome email and click Sign in.")
                        } else {
                            format!("Cuenta creada para {em}. Confirma el correo de bienvenida y pulsa Iniciar sesión.")
                        });
                    }
                    Err(e) => this.cloud_notice = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn sign_out_cloud_session(&mut self, cx: &mut Context<Self>) {
        self.cloud_session = None;
        self.cloud_otp_sent = false;
        self.cloud_notice = Some(
            crate::i18n::t(
                "Cockpit session signed out. Local mode and QR remain active.",
                "Sesión Cockpit cerrada. Modo local y QR siguen activos.",
            )
            .into(),
        );
        cx.notify();
        cx.spawn(async move |_weak, cx| {
            cx.background_executor()
                .spawn(async move {
                    let _ = cloud_session::sign_out();
                })
                .await;
        })
        .detach();
    }
}
