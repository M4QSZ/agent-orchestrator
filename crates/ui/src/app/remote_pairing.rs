//! Emparejamiento remoto por Wi-Fi/LAN o Relay 4G y vista modal de conexión.

use super::*;
use crate::readability::ui_px;

mod controls;
mod devices;
mod options;
mod qr;

impl AgentCockpitApp {
    pub(in crate::app) fn check_pairing(&mut self, cx: &mut Context<Self>) {
        if self.pair_check == PairCheck::Checking {
            return;
        }
        self.pair_check = PairCheck::Checking;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let (lan_origin, relay_origin) = cx
                .background_executor()
                .spawn(async move {
                    let lan = orchestrator_runtime::remote_server::local_lan_origin();
                    let relay = orchestrator_runtime::relay_bridge::public_relay_origin();
                    (lan, relay)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if let Some(origin) = lan_origin {
                    let origin_changed = this.pair_origin.as_deref() != Some(origin.as_str());
                    this.pair_origin = Some(origin);
                    this.pair_check = PairCheck::ReadyLan;
                    let fresh = !origin_changed
                        && this.remote_pairing.as_ref().is_some_and(|(_, qr, until)| qr.is_some() && *until > std::time::Instant::now());
                    if !fresh {
                        this.generate_remote_pairing(cx);
                    }
                } else if let Some(origin) = relay_origin {
                    let origin_changed = this.pair_origin.as_deref() != Some(origin.as_str());
                    this.pair_origin = Some(origin);
                    this.pair_check = PairCheck::Ready;
                    let fresh = !origin_changed
                        && this.remote_pairing.as_ref().is_some_and(|(_, qr, until)| qr.is_some() && *until > std::time::Instant::now());
                    if !fresh {
                        this.generate_remote_pairing(cx);
                    }
                } else {
                    this.pair_check = PairCheck::Problem {
                        reason: crate::i18n::t(
                            "No local Wi-Fi/LAN network or active 4G Relay detected. Connect to Wi-Fi or configure your 4G Relay in Advanced network.",
                            "No se detectó red Wi-Fi/LAN local ni un Relay 4G activo. Conéctate a Wi-Fi o configura tu Relay 4G en Red avanzada.",
                        )
                        .into(),
                    };
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn generate_remote_pairing(&mut self, cx: &mut Context<Self>) {
        use orchestrator_runtime::remote_server::Remote;

        let address = self.remote_address.read(cx).value().to_string();
        let trimmed_addr = address.trim().trim_end_matches('/');
        if trimmed_addr.starts_with("https://") && !trimmed_addr.contains("/n/") {
            let _ = orchestrator_runtime::relay_bridge::save_config(
                &orchestrator_runtime::relay_bridge::RelayConfig {
                    relay_url: trimmed_addr.to_string(),
                    enabled: true,
                    managed_disabled: false,
                },
            );
            orchestrator_runtime::relay_bridge::start_tunnel_if_configured(
                orchestrator_runtime::remote_server::PORT,
            );
        }
        let manual = crate::pairing::remote_origin(&address);
        if manual.is_none() && !trimmed_addr.is_empty() && self.pair_origin.is_none() {
            if orchestrator_runtime::relay_bridge::public_relay_origin().is_none() {
                self.remote_notice = Some(
                    crate::i18n::t(
                        "Address must be a local Wi-Fi IP (http://192.168.x.x:47823) or your HTTPS Relay (https://...workers.dev).",
                        "La dirección debe ser IP Wi-Fi local (http://192.168.x.x:47823) o tu Relay HTTPS (https://...workers.dev).",
                    )
                    .into(),
                );
                cx.notify();
                return;
            }
        }
        let relay_origin = orchestrator_runtime::relay_bridge::public_relay_origin();
        if relay_origin.is_some() {
            orchestrator_runtime::relay_bridge::start_tunnel_if_configured(
                orchestrator_runtime::remote_server::PORT,
            );
        }
        let origin = if self.remote_qr_force_4g {
            relay_origin
                .clone()
                .or_else(|| self.pair_origin.clone())
                .or(manual)
        } else {
            self.pair_origin
                .clone()
                .or(manual)
                .or_else(|| relay_origin.clone())
        };
        if self.remote.is_none() {
            match Remote::start() {
                Ok(remote) => {
                    self.remote = Some(remote);
                    self.ensure_remote_action_wakeup(cx);
                    let _ = workspace_state::atomic_write_bytes(&skills::app_data_dir().join("remote_enabled"), b"1");
                }
                Err(error) => {
                    self.remote_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                        format!("Could not start remote access: {error}")
                    } else {
                        format!("No se pudo iniciar el acceso remoto: {error}")
                    });
                    cx.notify();
                    return;
                }
            }
        }
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        let otp = remote.pairing_code_with(self.remote_trusted_code);
        let host_label = orchestrator_runtime::remote_client::this_device_label();
        let qr = origin.as_deref().and_then(|origin| {
            crate::pairing::code_for_dual(origin, &otp, relay_origin.as_deref(), Some(&host_label)).ok()
        });
        if let Some(origin) = origin
            && !origin.starts_with("http://")
        {
            let _ = workspace_state::atomic_write_bytes(&skills::app_data_dir().join("remote_address.txt"), origin.as_bytes());
        }
        self.remote_pairing = Some((otp, qr, std::time::Instant::now() + std::time::Duration::from_secs(120)));
        self.remote_notice = None;
        self.tick_remote(cx);
        cx.notify();
    }

    pub(in crate::app) fn probe_relay_4g(&mut self, cx: &mut Context<Self>) {
        if self.relay_probe_busy {
            return;
        }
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
        self.relay_probe_busy = true;
        self.relay_probe_result = None;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::relay_bridge::probe_relay(
                        orchestrator_runtime::remote_server::PORT,
                    )
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.relay_probe_busy = false;
                this.relay_probe_result = Some((res.ok, res.detail));
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn toggle_relay_4g(&mut self, enable: bool, cx: &mut Context<Self>) {
        let mut cfg = orchestrator_runtime::relay_bridge::load_config();
        let typed = self
            .remote_address
            .read(cx)
            .value()
            .trim()
            .trim_end_matches('/')
            .to_string();
        if enable {
            if typed.starts_with("https://") && !typed.contains("/n/") {
                cfg.relay_url = typed;
                cfg.enabled = true;
                cfg.managed_disabled = false;
            } else if self.license_state.can_use_managed_relay() {
                cfg.managed_disabled = false;
                if !cfg.relay_url.trim().is_empty() {
                    cfg.enabled = true;
                }
            } else if !cfg.relay_url.trim().is_empty() {
                cfg.enabled = true;
                cfg.managed_disabled = false;
            } else {
                self.remote_notice = Some(
                    crate::i18n::t(
                        "Activate a Cockpit Cloud/Pro license in Profile for 1-click 4G, or paste your own self-hosted Cloudflare Worker below.",
                        "Activa una licencia Cockpit Cloud/Pro en Perfil para 4G en 1 clic, o pega abajo tu propio Cloudflare Worker self-hosted.",
                    )
                    .into(),
                );
                cx.notify();
                return;
            }
            match orchestrator_runtime::relay_bridge::save_config(&cfg) {
                Ok(()) => {
                    orchestrator_runtime::relay_bridge::start_tunnel_if_configured(
                        orchestrator_runtime::remote_server::PORT,
                    );
                    self.remote_notice = Some(if orchestrator_runtime::relay_bridge::is_using_managed_relay() {
                        crate::i18n::t(
                            "Managed Cloud 4G Relay enabled. Checking WebSocket tunnel…",
                            "Relay 4G Managed Cloud activado. Comprobando túnel WebSocket…",
                        )
                        .into()
                    } else {
                        crate::i18n::t(
                            "4G Relay enabled. Checking tunnel…",
                            "Relay 4G activado. Comprobando túnel…",
                        )
                        .into()
                    });
                    self.generate_remote_pairing(cx);
                    self.probe_relay_4g(cx);
                }
                Err(e) => {
                    self.remote_notice = Some(e);
                }
            }
        } else {
            cfg.enabled = false;
            cfg.managed_disabled = true;
            self.remote_qr_force_4g = false;
            self.relay_probe_result = None;
            let _ = orchestrator_runtime::relay_bridge::save_config(&cfg);
            orchestrator_runtime::relay_bridge::stop_tunnel();
            self.remote_notice = Some(
                crate::i18n::t(
                    "4G Relay disabled (local Wi-Fi only).",
                    "Relay 4G desactivado (solo Wi-Fi local).",
                )
                .into(),
            );
            self.generate_remote_pairing(cx);
        }
        cx.notify();
    }

    pub(in crate::app) fn render_remote_pairing(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = floating_palette(cx.theme().is_dark());
        let muted = cx.theme().muted_foreground;
        v_flex()
            .w_full()
            .gap_4()
            .child(self.render_pair_devices(cx))
            .child(
                v_flex()
                    .gap_2p5()
                    .pt_3()
                    .border_t_1()
                    .border_color(pal.hairline)
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(modal_section_label(
                                crate::i18n::t("PAIR NEW DEVICE", "EMPAREJAR EQUIPO"),
                                muted,
                            ))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(crate::i18n::t(
                                        "Link another device",
                                        "Vincular otro equipo",
                                    )),
                            ),
                    )
                    .child(self.render_pair_qr(cx)),
            )
            .when_some(self.remote_notice.clone(), |column, notice| {
                column.child(
                    div()
                        .py_1()
                        .text_xs()
                        .text_color(muted)
                        .child(notice),
                )
            })
            .child(self.render_pair_options(cx))
    }
}
