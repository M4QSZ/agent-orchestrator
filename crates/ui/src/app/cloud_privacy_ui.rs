//! Interfaz y acciones de Sesión Cockpit opcional (Supabase Auth multi-proveedor)
//! y Privacidad / Telemetría Transparente (opt-in estricto con vista previa JSON exacta).

use crate::readability::ui_px;
use orchestrator_runtime::{
    cloud_session::{self, CloudDevice, OAuthProvider, SignUpOutcome, SupabaseConfig},
    remote_client,
    telemetry::sharing as tel_share,
};

use super::*;

mod auth;
mod session_card;
mod telemetry;

impl AgentCockpitApp {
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
}

impl AgentCockpitApp {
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
}
