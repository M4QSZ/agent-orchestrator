//! Interfaz y acciones de Sesión Cockpit opcional (Supabase Auth multi-proveedor)
//! y Privacidad / Telemetría Transparente (opt-in estricto con vista previa JSON exacta).

use crate::readability::ui_px;
use orchestrator_runtime::{
    cloud_session::{self, CloudDevice, OAuthProvider, SignUpOutcome, SupabaseConfig},
    remote_client,
    telemetry::sharing as tel_share,
};

use super::*;

impl AgentCockpitApp {
    /// Etiquetas anónimas de funciones usadas (sin nombres de repos, rutas ni PII).
    pub(in crate::app) fn collect_active_feature_tags(&self) -> Vec<String> {
        let mut tags = Vec::new();
        tags.push(if self.simple_mode {
            "modo_simple".into()
        } else {
            "modo_programador".into()
        });
        if self.auto_mode {
            tags.push("modo_auto".into());
        }
        if orchestrator_runtime::relay_bridge::public_relay_origin().is_some() {
            tags.push("relay_4g".into());
        }
        if self.remote.is_some() {
            tags.push("acceso_remoto".into());
        }
        if !self.peers.peers.is_empty() {
            tags.push("multi_equipo".into());
        }
        if self.cloud_session.is_some() {
            tags.push("sesion_cockpit".into());
        }
        if self.roblox_explorer.is_roblox_workspace || self.right_panel_roblox_open {
            tags.push("roblox_explorer".into());
        }
        if self.isolate_next_chat_worktree {
            tags.push("worktrees".into());
        }
        tags.push(format!("tema:{}", self.theme_preset.id()));
        tags
    }

    pub(in crate::app) fn refresh_privacy_json_preview(&mut self) {
        let features = self.collect_active_feature_tags();
        self.privacy_json_preview = tel_share::preview_json(&self.privacy_config, &features);
    }

    pub(in crate::app) fn toggle_share_crash_reports(&mut self, cx: &mut Context<Self>) {
        let mut cfg = self.privacy_config.clone();
        cfg.share_crash_reports = !cfg.share_crash_reports;
        if !cfg.share_crash_reports {
            cfg.suite_crash_since = 0;
        }
        cfg.consent_reviewed = true;
        if let Err(err) = tel_share::save_privacy_config(&cfg) {
            self.privacy_notice = Some(err);
            cx.notify();
            return;
        }
        self.privacy_config = cfg;
        self.refresh_privacy_json_preview();
        self.privacy_notice = Some(if self.privacy_config.share_crash_reports {
            crate::i18n::t(
                "Anonymous crash & CLI failure reports enabled.",
                "Reportes anónimos de crashes y fallos CLI activados.",
            )
            .into()
        } else {
            crate::i18n::t(
                "Crash reports disabled.",
                "Reportes de crashes desactivados.",
            )
            .into()
        });
        cx.notify();
    }

    pub(in crate::app) fn toggle_share_usage_metrics(&mut self, cx: &mut Context<Self>) {
        self.privacy_config.share_usage_metrics = !self.privacy_config.share_usage_metrics;
        self.privacy_config.consent_reviewed = true;
        let _ = tel_share::save_privacy_config(&self.privacy_config);
        self.refresh_privacy_json_preview();
        self.privacy_notice = Some(if self.privacy_config.share_usage_metrics {
            crate::i18n::t(
                "Anonymous usage, performance & token metrics enabled.",
                "Métricas anónimas de uso, rendimiento y tokens activadas.",
            )
            .into()
        } else {
            crate::i18n::t(
                "Anonymous usage metrics disabled.",
                "Métricas anónimas de uso desactivadas.",
            )
            .into()
        });
        cx.notify();
    }

    pub(in crate::app) fn send_telemetry_now(&mut self, cx: &mut Context<Self>) {
        if !self.privacy_config.share_crash_reports && !self.privacy_config.share_usage_metrics {
            self.privacy_notice = Some(
                crate::i18n::t(
                    "Enable at least one of the two toggles before sending.",
                    "Activa al menos uno de los dos interruptores antes de enviar.",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        let features = self.collect_active_feature_tags();
        self.privacy_notice = Some(crate::i18n::t("Sending anonymous bundle…", "Enviando paquete anónimo…").into());
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { tel_share::upload_if_due(&features, true) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.privacy_config = tel_share::load_privacy_config();
                this.privacy_notice = Some(match res {
                    Ok(out) if out.skipped_empty => crate::i18n::t(
                        "No new changes since the last upload (0 B sent).",
                        "Sin cambios nuevos desde el último envío (0 B enviados).",
                    )
                    .into(),
                    Ok(out) => {
                        if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!(
                                "Compact upload OK ({} B · daily rollup · {} failure(s), usage: {}).",
                                out.bytes_sent,
                                out.crashes_sent,
                                if out.usage_sent { "yes" } else { "no" }
                            )
                        } else {
                            format!(
                                "Enviado compacto OK ({} B · rollup diario · {} fallo(s), uso: {}).",
                                out.bytes_sent,
                                out.crashes_sent,
                                if out.usage_sent { "sí" } else { "no" }
                            )
                        }
                    }
                    Err(e) => e,
                });
                cx.notify();
            });
        })
        .detach();
    }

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

    fn ensure_remote_and_auto_otp(&mut self, cx: &mut Context<Self>) -> (Option<String>, Option<String>, Option<String>) {
        if self.remote.is_none()
            && let Ok(remote) = orchestrator_runtime::remote_server::Remote::start()
        {
            self.remote = Some(remote);
            self.ensure_remote_action_wakeup(cx);
            let _ = workspace_state::atomic_write_bytes(
                &skills::app_data_dir().join("remote_enabled"),
                b"1",
            );
        }
        let otp = self
            .remote
            .as_ref()
            .map(|r| r.pairing_code_with(true));
        let lan = orchestrator_runtime::remote_server::local_lan_origin();
        let relay = orchestrator_runtime::relay_bridge::public_relay_origin();
        if relay.is_some() {
            orchestrator_runtime::relay_bridge::start_tunnel_if_configured(
                orchestrator_runtime::remote_server::PORT,
            );
        }
        (lan, relay, otp)
    }

    pub(in crate::app) fn sync_cloud_devices_now(&mut self, cx: &mut Context<Self>) {
        if self.cloud_session.is_none() || self.cloud_busy {
            return;
        }
        let (lan, relay, otp) = self.ensure_remote_and_auto_otp(cx);
        self.cloud_busy = true;
        self.last_cloud_announce = Some(std::time::Instant::now());
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    cloud_session::announce_and_sync_devices(
                        lan.as_deref(),
                        relay.as_deref(),
                        otp.as_deref(),
                        120,
                    )
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.cloud_busy = false;
                match res {
                    Ok(devices) => {
                        if let Some(ref mut sess) = this.cloud_session {
                            sess.devices = devices;
                        }
                        this.cloud_notice = Some(
                            crate::i18n::t(
                                "Devices synced. Ready to connect in 1 click without QR.",
                                "Equipos sincronizados. Listos para conectar en 1 clic sin QR.",
                            )
                            .into(),
                        );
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

    /// Conecta en 1 clic sin QR a otro PC que esté conectado a la misma sesión Cockpit.
    /// Si `force_relay` es `true`, empareja y fija el transporte directamente por 4G Relay.
    pub(in crate::app) fn connect_cloud_device(
        &mut self,
        dev: CloudDevice,
        force_relay: bool,
        cx: &mut Context<Self>,
    ) {
        let now = chrono::Utc::now().timestamp();
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        if !dev.has_live_auto_otp(now) {
            self.cloud_notice = Some(if is_en {
                format!(
                    "{} has no active code right now. Click \"Sync\" or check that Cockpit is open on that device.",
                    dev.device_name
                )
            } else {
                format!(
                    "{} no tiene un código activo ahora. Pulsa «Sincronizar» o verifica que Cockpit esté abierto en ese equipo.",
                    dev.device_name
                )
            });
            cx.notify();
            return;
        }
        let lan = dev.lan_origin.trim().to_string();
        let relay = dev.relay_origin.trim().to_string();
        let otp = dev.auto_otp.clone();
        let label = dev.device_name.clone();
        if force_relay && relay.is_empty() {
            self.cloud_notice = Some(if is_en {
                format!("{} does not have 4G Relay active right now.", dev.device_name)
            } else {
                format!("{} no tiene Relay 4G activo ahora.", dev.device_name)
            });
            cx.notify();
            return;
        }
        if lan.is_empty() && relay.is_empty() {
            self.cloud_notice = Some(if is_en {
                format!("{} hasn't published a LAN or 4G Relay address yet.", dev.device_name)
            } else {
                format!("{} todavía no publicó dirección LAN ni Relay 4G.", dev.device_name)
            });
            cx.notify();
            return;
        }
        self.cloud_busy = true;
        self.cloud_notice = Some(if force_relay {
            if is_en {
                format!("Connecting to {} via 4G Relay…", dev.device_name)
            } else {
                format!("Conectando con {} por 4G Relay…", dev.device_name)
            }
        } else if is_en {
            format!("Connecting to {} without QR…", dev.device_name)
        } else {
            format!("Conectando con {} sin QR…", dev.device_name)
        });
        cx.notify();
        let label_bg = label.clone();
        let relay_saved = remote_client::normalize_origin(&relay);
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let paired = if force_relay {
                        remote_client::pair(&relay, &otp, &label_bg)
                    } else {
                        let first = if !lan.is_empty() {
                            remote_client::pair(&lan, &otp, &label_bg)
                        } else {
                            Err("sin LAN".into())
                        };
                        match first {
                            Ok(peer) => Ok(peer),
                            Err(_) if !relay.is_empty() => remote_client::pair(&relay, &otp, &label_bg),
                            Err(e) => Err(e),
                        }
                    };
                    paired.map(|mut peer| {
                        if peer.relay_origin.is_none() {
                            peer.relay_origin = relay_saved;
                        }
                        if force_relay {
                            peer.transport = remote_client::PeerTransport::RelayOnly;
                        }
                        peer
                    })
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.cloud_busy = false;
                match res {
                    Ok(peer) => {
                        let id = peer.id.clone();
                        this.peers.peers.retain(|p| {
                            p.origin != peer.origin
                                && (peer.relay_origin.is_none() || p.relay_origin != peer.relay_origin)
                        });
                        this.peers.peers.push(peer);
                        let _ = remote_client::save_peers(&this.peers.peers);
                        this.cloud_notice = Some(if force_relay {
                            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                format!("Connected to {label} via 4G Relay (E2EE active).")
                            } else {
                                format!("Conectado a {label} por 4G Relay (E2EE activo).")
                            }
                        } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!("Connected to {label} without QR (E2EE active).")
                        } else {
                            format!("Conectado a {label} sin QR (E2EE activo).")
                        });
                        this.open_equipos(remote_view::EquiposTab::Peer(id), cx);
                    }
                    Err(e) => {
                        this.cloud_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!("Could not connect to {label}: {e}")
                        } else {
                            format!("No se pudo conectar a {label}: {e}")
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Tareas silenciosas periódicas: anuncia este equipo si hay sesión Cockpit (cada 90s)
    /// y envía telemetría anónima si el usuario la activó explícitamente (máx cada 12h).
    pub(in crate::app) fn tick_cloud_and_telemetry(&mut self, cx: &mut Context<Self>) {
        if self.cloud_session.is_some()
            && !self.cloud_busy
            && self
                .last_cloud_announce
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(90))
        {
            self.last_cloud_announce = Some(std::time::Instant::now());
            if self.remote.is_none()
                && let Ok(remote) = orchestrator_runtime::remote_server::Remote::start()
            {
                self.remote = Some(remote);
                self.ensure_remote_action_wakeup(cx);
                std::thread::spawn(|| {
                    let _ = workspace_state::atomic_write_bytes(
                        &skills::app_data_dir().join("remote_enabled"),
                        b"1",
                    );
                });
            }
            let otp = self
                .remote
                .as_ref()
                .map(|r| r.pairing_code_with(true));
            cx.spawn(async move |weak, cx| {
                let res = cx
                    .background_executor()
                    .spawn(async move {
                        let lan = orchestrator_runtime::remote_server::local_lan_origin();
                        let relay = orchestrator_runtime::relay_bridge::public_relay_origin();
                        if relay.is_some() {
                            orchestrator_runtime::relay_bridge::start_tunnel_if_configured(
                                orchestrator_runtime::remote_server::PORT,
                            );
                        }
                        cloud_session::announce_and_sync_devices(
                            lan.as_deref(),
                            relay.as_deref(),
                            otp.as_deref(),
                            120,
                        )
                    })
                    .await;
                match res {
                    Ok(devices) => {
                        let _ = weak.update(cx, |this, cx| {
                            if let Some(ref mut sess) = this.cloud_session {
                                sess.devices = devices;
                                cx.notify();
                            }
                        });
                    }
                    Err(e) if cloud_session::is_session_expired_error(&e) => {
                        cloud_session::clear_session_local();
                        let _ = weak.update(cx, |this, cx| {
                            this.cloud_session = None;
                            this.cloud_notice = Some(
                                crate::i18n::t(
                                    "Your Cockpit session expired. Sign in again so your phone can detect this PC.",
                                    "Tu sesión Cockpit caducó. Vuelve a iniciar sesión para que tu móvil detecte esta PC.",
                                )
                                .into(),
                            );
                            cx.notify();
                        });
                    }
                    Err(_) => {}
                }
            })
            .detach();
        }

        if (self.privacy_config.share_crash_reports || self.privacy_config.share_usage_metrics)
            && self.cloud_config.is_configured()
            && self
                .last_telemetry_check
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(900))
        {
            self.last_telemetry_check = Some(std::time::Instant::now());
            let features = self.collect_active_feature_tags();
            cx.spawn(async move |_weak, cx| {
                cx.background_executor()
                    .spawn(async move {
                        let _ = tel_share::upload_if_due(&features, false);
                    })
                    .await;
            })
            .detach();
        }
    }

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

    /// Tarjeta de Privacidad y Telemetría Transparente (usada en Perfil y en Onboarding).
    pub(in crate::app) fn render_privacy_transparency_card(
        &self,
        compact_onboarding: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let crash_on = self.privacy_config.share_crash_reports;
        let usage_on = self.privacy_config.share_usage_metrics;
        let id_prefix = if compact_onboarding { "onboard-priv" } else { "profile-priv" };

        let toggle_row = |id: &'static str,
                          title: &'static str,
                          desc: &'static str,
                          active: bool,
                          on_click: Box<dyn Fn(&mut Self, &gpui::ClickEvent, &mut Window, &mut Context<Self>) + 'static>| {
            h_flex()
                .id(id)
                .w_full()
                .px_2p5()
                .py_2()
                .rounded(crate::theme::radius::control())
                .cursor_pointer()
                .bg(pal.pill_bg)
                .border_1()
                .border_color(if active { pal.row_active_border } else { pal.border })
                .items_center()
                .justify_between()
                .gap_3()
                .on_click(cx.listener(move |this, ev, window, cx| on_click(this, ev, window, cx)))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(fg)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(ui_px(11.))
                                .text_color(muted)
                                .whitespace_normal()
                                .child(desc),
                        ),
                )
                .child(menu_pill_badge(
                    if active { "ON" } else { "OFF" },
                    active,
                    true,
                    pal.is_dark,
                    fg,
                    muted,
                ))
        };

        crate::theme::controls::settings_surface(v_flex().w_full().gap_2p5())
            .child(
                v_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(if compact_onboarding {
                                crate::i18n::t(
                                    "Transparent privacy (100% optional · off by default)",
                                    "Privacidad transparente (100% opcional · apagado por defecto)",
                                )
                            } else {
                                crate::i18n::t(
                                    "Privacy & Transparent Telemetry",
                                    "Privacidad y Telemetría Transparente",
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(ui_px(11.))
                            .text_color(muted)
                            .whitespace_normal()
                            .child(crate::i18n::t(
                                "Choose what to share. Usage is aggregated separately from individual error reports.",
                                "Elige qué compartir. Las métricas de uso se agrupan por separado de los reportes de errores.",
                            )),
                    ),
            )
            .child(toggle_row(
                if compact_onboarding { "onboard-toggle-crash" } else { "profile-toggle-crash" },
                crate::i18n::t(
                    "Anonymous crash & CLI failure reports",
                    "Reportes anónimos de crashes y fallos CLI",
                ),
                crate::i18n::t(
                    "Share failure counts and send each incident to the private Cockpit inbox with app, OS, version, time, component, error code, exit code and line number. No chat text or paths.",
                    "Comparte conteos y envía cada fallo a la bandeja privada de Cockpit con app, sistema, versión, hora, componente, código, salida y línea. Sin texto de chats ni rutas.",
                ),
                crash_on,
                Box::new(|this, _, _, cx| this.toggle_share_crash_reports(cx)),
            ))
            .when(crash_on, |column| column.child(toggle_row(
                if compact_onboarding { "onboard-toggle-suite" } else { "profile-toggle-suite" },
                crate::i18n::t("Other Cockpit Suite crashes", "Cierres de otras apps de Cockpit Suite"),
                crate::i18n::t(
                    "Include new system crash records for Cluster, Kepler, Tess and Obliterate. No files or memory dumps are uploaded.",
                    "Incluye nuevos cierres de Cluster, Kepler, Tess y Obliterate registrados por el sistema. No se envían archivos ni volcados de memoria.",
                ),
                self.privacy_config.suite_crash_since > 0,
                Box::new(|this, _, _, cx| {
                    let mut cfg = this.privacy_config.clone();
                    cfg.suite_crash_since = if cfg.suite_crash_since > 0 { 0 } else { chrono::Utc::now().timestamp() };
                    match tel_share::save_privacy_config(&cfg) {
                        Ok(()) => {
                            this.privacy_config = cfg;
                            this.refresh_privacy_json_preview();
                            this.privacy_notice = None;
                        }
                        Err(err) => this.privacy_notice = Some(err),
                    }
                    cx.notify();
                }),
            )))
            .child(toggle_row(
                if compact_onboarding { "onboard-toggle-usage" } else { "profile-toggle-usage" },
                crate::i18n::t(
                    "Anonymous usage, performance & token metrics",
                    "Métricas anónimas de uso, rendimiento y tokens",
                ),
                crate::i18n::t(
                    "Shares a random ID (never linked to your account), features used, MCP tool health/latency, UI smoothness, and token/savings totals per model to calibrate Auto Mode.",
                    "Comparte ID aleatorio (nunca ligado a tu cuenta), funciones usadas, salud/latencia de herramientas MCP, fluidez UI y totales de tokens/ahorro por modelo para calibrar Modo Auto.",
                ),
                usage_on,
                Box::new(|this, _, _, cx| this.toggle_share_usage_metrics(cx)),
            ))
            .child(
                div()
                    .w_full()
                    .px_2p5()
                    .py_1p5()
                    .rounded(crate::theme::radius::control())
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(pal.border)
                    .text_size(ui_px(10.5))
                    .text_color(muted)
                    .whitespace_normal()
                    .child(crate::i18n::t(
                        "NEVER leaves your PC: prompts, responses, reasoning, code, diffs, local paths, repository names, environment variables, API keys, or your email.",
                        "NUNCA sale de tu PC: prompts, respuestas, pensamiento, código, diffs, rutas locales, nombres de repositorios, variables de entorno, claves API ni tu correo.",
                    )),
            )
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                Button::new((id_prefix, 1usize))
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::FileText)
                                    .label(if self.privacy_show_json {
                                        crate::i18n::t("Hide JSON", "Ocultar JSON")
                                    } else {
                                        crate::i18n::t("View exact JSON", "Ver JSON exacto")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.privacy_show_json = !this.privacy_show_json;
                                        if this.privacy_show_json {
                                            this.refresh_privacy_json_preview();
                                        }
                                        cx.notify();
                                    })),
                            )
                            .when(!compact_onboarding && (crash_on || usage_on), |r| {
                                r.child(
                                    Button::new((id_prefix, 2usize))
                                        .xsmall()
                                        .outline()
                                        .label(crate::i18n::t("Send now", "Enviar ahora"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.send_telemetry_now(cx);
                                        })),
                                )
                            }),
                    )
                    .when_some(self.privacy_notice.clone(), |r, msg| {
                        r.child(div().text_size(ui_px(11.)).text_color(fg).child(msg))
                    }),
            )
            .when(self.privacy_show_json, |col| {
                col.child(
                    div()
                        .w_full()
                        .max_h(ui_px(210.))
                        .overflow_hidden()
                        .p_2p5()
                        .rounded(crate::theme::radius::control())
                        .bg(cx.theme().background)
                        .border_1()
                        .border_color(pal.border)
                        .font_family(crate::theme::MONO_FONT)
                        .text_size(ui_px(10.5))
                        .text_color(fg)
                        .whitespace_normal()
                        .child(if self.privacy_json_preview.is_empty() {
                            "{}".to_string()
                        } else {
                            self.privacy_json_preview.clone()
                        }),
                )
            })
    }
}
