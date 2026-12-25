//! Emparejamiento remoto por Wi-Fi/LAN o Relay 4G y vista modal de conexión.

use crate::readability::ui_px;
use super::*;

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
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let pairing = self
            .remote_pairing
            .as_ref()
            .filter(|(_, _, until)| *until > std::time::Instant::now());
        let expired = self.remote_pairing.is_some() && pairing.is_none();
        let warn_bg = crate::theme::rgba_with_alpha(theme_pal.warn_hex, if is_dark { 0.12 } else { 0.10 });
        let warn_border = crate::theme::rgba_with_alpha(theme_pal.warn_hex, if is_dark { 0.30 } else { 0.25 });
        let relay_cfg = orchestrator_runtime::relay_bridge::load_config();
        let relay_origin = orchestrator_runtime::relay_bridge::public_relay_origin();
        let relay_live = orchestrator_runtime::relay_bridge::is_tunnel_running();
        let force_4g = self.remote_qr_force_4g;
        let trusted = self.remote_trusted_code;
        let probe_res = self.relay_probe_result.clone();
        let ok_color = gpui::rgb_to_hsla(theme_pal.ok);
        let err_color = gpui::rgb_to_hsla(theme_pal.err);
        let needs_fw = matches!(self.pair_check, PairCheck::ReadyLan)
            && cfg!(target_os = "windows")
            && !orchestrator_runtime::remote_server::lan_firewall_rule_exists();
        let cloud_signed_in = self.cloud_session.is_some();

        v_flex()
            .gap_3()
            // ── 1. QR + Código de 8 dígitos INMEDIATO ARRIBA DEL TODO ──
            .child(match &self.pair_check {
                PairCheck::Checking => h_flex()
                    .p_4()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .items_center()
                    .gap_2()
                    .child(crate::usage_ring::orbital_arc(
                        "pair-check-arc",
                        13.,
                        cx.theme().primary,
                        is_dark,
                    ))
                    .child(div().text_xs().text_color(muted).child(crate::i18n::t("Generating QR code…", "Generando código QR…")))
                    .into_any_element(),
                PairCheck::Problem { reason } => v_flex()
                    .id("pair-problem")
                    .gap_2()
                    .p_3()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(warn_border)
                    .bg(warn_bg)
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(LucideIconName::TriangleAlert).small())
                            .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).child(reason.clone())),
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
                    .p_4()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(div().text_xs().text_color(muted).child(crate::i18n::t("Pair your phone or another PC in 1 scan.", "Empareja tu teléfono u otra PC en 1 escaneo.")))
                    .child(
                        Button::new("pair-start-qr")
                            .xsmall()
                            .primary()
                            .icon(LucideIconName::QrCode)
                            .label(crate::i18n::t("Generate QR", "Generar QR"))
                            .on_click(cx.listener(|this, _, _, cx| this.check_pairing(cx))),
                    )
                    .into_any_element(),
                PairCheck::ReadyLan | PairCheck::Ready => {
                    if let Some((otp, qr, until)) = pairing {
                        let remaining = until
                            .saturating_duration_since(std::time::Instant::now())
                            .as_secs();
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
                        let copy_url = relay_origin.clone().or_else(|| self.pair_origin.clone());

                        h_flex()
                            .w_full()
                            .gap_4()
                            .p_3p5()
                            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(pal.hairline)
                            .bg(surface)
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
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(crate::i18n::t("Scan with Cockpit on your phone", "Escanea con Cockpit en tu teléfono")),
                                            )
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .px_2()
                                                    .py(ui_px(2.5))
                                                    .rounded_full()
                                                    .bg(pal.pill_bg)
                                                    .border_1()
                                                    .border_color(pal.hairline)
                                                    .child(status_dot(net_dot))
                                                    .child(div().text_size(ui_px(10.5)).text_color(fg).child(net_label)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .child(crate::i18n::t(
                                                "Open Devices › Scan QR or enter this code:",
                                                "Abre Equipos › Escanear QR o introduce este código:",
                                            )),
                                    )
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
                                            .child(menu_pill_badge(
                                                format!("{remaining} s"),
                                                false,
                                                false,
                                                is_dark,
                                                fg,
                                                muted,
                                            ))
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
                                    .child(
                                        h_flex()
                                            .gap_1p5()
                                            .flex_wrap()
                                            .items_center()
                                            .pt_1()
                                            .when(relay_origin.is_some(), |r| {
                                                r.child(
                                                    Button::new("relay-probe-4g")
                                                        .xsmall()
                                                        .outline()
                                                        .icon(LucideIconName::RefreshCw)
                                                        .loading(self.relay_probe_busy)
                                                        .label(if self.relay_probe_busy {
                                                            crate::i18n::t("Testing…", "Probando…")
                                                        } else {
                                                            crate::i18n::t("Test 4G", "Probar 4G")
                                                        })
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.probe_relay_4g(cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("relay-qr-mode-toggle")
                                                        .xsmall()
                                                        .when(force_4g, |b| b.secondary())
                                                        .when(!force_4g, |b| b.ghost())
                                                        .label(if force_4g {
                                                            crate::i18n::t("QR: 4G Only", "QR: Solo 4G")
                                                        } else {
                                                            "QR: Wi-Fi + 4G"
                                                        })
                                                        .tooltip(crate::i18n::t(
                                                            "Toggles between dual QR (Wi-Fi + 4G) and direct 4G link",
                                                            "Alterna entre QR dual (Wi-Fi + 4G) y enlace 4G directo",
                                                        ))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.remote_qr_force_4g = !this.remote_qr_force_4g;
                                                            this.generate_remote_pairing(cx);
                                                        })),
                                                )
                                            })
                                            .when(relay_origin.is_none(), |r| {
                                                r.child(
                                                    Button::new("relay-enable-4g")
                                                        .xsmall()
                                                        .outline()
                                                        .icon(LucideIconName::Plug)
                                                        .label(crate::i18n::t("Enable 4G", "Activar 4G"))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.toggle_relay_4g(true, cx);
                                                        })),
                                                )
                                            })
                                            .when_some(copy_url, |r, url| {
                                                r.child(
                                                    Button::new("relay-copy-url")
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Copy)
                                                        .label(crate::i18n::t("Copy link", "Copiar enlace"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(url.clone()));
                                                            this.remote_notice = Some(
                                                                crate::i18n::t(
                                                                    "Link copied to clipboard.",
                                                                    "Enlace copiado al portapapeles.",
                                                                )
                                                                .into(),
                                                            );
                                                            cx.notify();
                                                        })),
                                                )
                                            })
                                            .child(
                                                Button::new("pair-trusted-toggle")
                                                    .xsmall()
                                                    .when(trusted, |b| b.secondary())
                                                    .when(!trusted, |b| b.ghost())
                                                    .icon(if trusted {
                                                        LucideIconName::ShieldAlert
                                                    } else {
                                                        LucideIconName::ShieldCheck
                                                    })
                                                    .label(if trusted {
                                                        crate::i18n::t("Trusted: Yes", "Confianza: Sí")
                                                    } else {
                                                        crate::i18n::t("Read-only", "Solo lectura")
                                                    })
                                                    .tooltip(if trusted {
                                                        crate::i18n::t(
                                                            "This code allows editing files or full access on trusted devices",
                                                            "Este código permite editar archivos o acceso completo en equipos de confianza",
                                                        )
                                                    } else {
                                                        crate::i18n::t(
                                                            "This code pairs as read-only (click to allow trust)",
                                                            "Este código empareja en solo lectura (clic para permitir confianza)",
                                                        )
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.remote_trusted_code = !this.remote_trusted_code;
                                                        if this
                                                            .remote_pairing
                                                            .as_ref()
                                                            .is_some_and(|(_, _, u)| *u > std::time::Instant::now())
                                                        {
                                                            this.generate_remote_pairing(cx);
                                                        }
                                                        cx.notify();
                                                    })),
                                            )
                                            .when(needs_fw, |r| {
                                                r.child(
                                                    Button::new("pair-open-firewall")
                                                        .xsmall()
                                                        .primary()
                                                        .icon(LucideIconName::ShieldCheck)
                                                        .label(crate::i18n::t("Allow Wi-Fi (Firewall)", "Permitir Wi-Fi (Firewall)"))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            let _ = orchestrator_runtime::remote_server::open_lan_firewall_elevated();
                                                            this.check_pairing(cx);
                                                        })),
                                                )
                                            }),
                                    )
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
                            .p_3p5()
                            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(pal.hairline)
                            .bg(surface)
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().text_color(muted).child(crate::i18n::t("QR code expired.", "El código QR caducó.")))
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
            })
            .when_some(
                self.remote
                    .as_ref()
                    .map(|r| r.pending_peer_links())
                    .filter(|list| !list.is_empty()),
                |column, links| {
                    column.child(
                        v_flex()
                            .gap_2()
                            .p_3()
                            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(pal.border)
                            .bg(surface)
                            .child(modal_section_label(crate::i18n::t("LINK REQUEST", "SOLICITUD DE ENLACE"), muted))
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
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .child(if is_en {
                                                        format!("Connect with {peer_host}?")
                                                    } else {
                                                        format!("¿Conectar con {peer_host}?")
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(11.))
                                                    .text_color(muted)
                                                    .child(if accepted {
                                                        if is_en {
                                                            format!("Accepted · waiting on {peer_host}")
                                                        } else {
                                                            format!("Aceptado · esperando en {peer_host}")
                                                        }
                                                    } else if is_en {
                                                        format!("Proposed by {requested_by} · {peer_url}")
                                                    } else {
                                                        format!("Propuesto por {requested_by} · {peer_url}")
                                                    }),
                                            ),
                                    )
                                    .when(!accepted, |row| {
                                        row.child(
                                            Button::new(("peer-link-accept", ix))
                                                .xsmall()
                                                .primary()
                                                .label(crate::i18n::t("Accept", "Aceptar"))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let Some(remote) = this.remote.clone() else { return; };
                                                    let secret = secret_accept.clone();
                                                    let my_origin = this
                                                        .pair_origin
                                                        .clone()
                                                        .or_else(orchestrator_runtime::remote_server::local_lan_origin)
                                                        .unwrap_or_default();
                                                    let my_host = orchestrator_runtime::remote_client::this_device_label();
                                                    this.remote_notice = Some(crate::i18n::t("Connecting devices…", "Conectando equipos…").into());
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
                                                                    this.peers.peers = orchestrator_runtime::remote_client::load_peers();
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
                            .child(modal_section_label(
                                if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                    format!("PAIRED DEVICES ({})", devices.len())
                                } else {
                                    format!("DISPOSITIVOS EMPAREJADOS ({})", devices.len())
                                },
                                muted,
                            ))
                            .children(devices.into_iter().enumerate().map(|(ix, device)| {
                                let kind = if device.desktop { "PC" } else { crate::i18n::t("Mobile", "Móvil") };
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
                                    .px_3()
                                    .py_2()
                                    .rounded(crate::theme::radius::control())
                                    .bg(surface)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .gap_2()
                                    .items_center()
                                    .text_xs()
                                    .child(
                                        Icon::new(if device.desktop {
                                            LucideIconName::Monitor
                                        } else {
                                            LucideIconName::QrCode
                                        })
                                        .xsmall()
                                        .text_color(muted),
                                    )
                                    .child(div().font_weight(gpui::FontWeight::MEDIUM).text_color(fg).child(device.label))
                                    .child(div().flex_1().text_color(muted).child(format!("{kind} · {access} · {until}")))
                                    .child(
                                        Button::new(("device-trust-toggle", ix))
                                            .xsmall()
                                            .ghost()
                                            .label(if device.trusted {
                                                crate::i18n::t("Remove trust", "Quitar confianza")
                                            } else {
                                                crate::i18n::t("Trust", "Confiar")
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(remote) = this.remote.as_ref() {
                                                    match remote.set_device_trusted(dev_id, next_trusted) {
                                                        Ok(()) => {
                                                            this.remote_notice = Some(if next_trusted {
                                                                crate::i18n::t("Trust enabled.", "Confianza activada.").into()
                                                            } else {
                                                                crate::i18n::t("Trust removed (read-only).", "Confianza quitada (solo lectura).").into()
                                                            });
                                                        }
                                                        Err(e) => this.remote_notice = Some(e),
                                                    }
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new(("device-remove", ix))
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Remove", "Eliminar"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(remote) = this.remote.as_ref() {
                                                    this.remote_notice = Some(match remote.remove_device(dev_id) {
                                                        Ok(()) => crate::i18n::t("Device removed.", "Equipo eliminado.").into(),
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
            .when_some(self.remote_notice.clone(), |column, notice| {
                column.child(
                    div()
                        .px_3()
                        .py_1p5()
                        .rounded(crate::theme::radius::control())
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .text_xs()
                        .text_color(fg)
                        .child(notice),
                )
            })
            // ── 2. Opcionales plegables (cero ruido visual hasta que los abras) ──
            .child(
                v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .id("eq-toggle-cloud-login")
                            .px_3()
                            .py_2()
                            .rounded(crate::theme::radius::control())
                            .bg(surface)
                            .border_1()
                            .border_color(pal.hairline)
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
                                            .child(Icon::new(LucideIconName::LogIn).size(ui_px(13.)).text_color(muted))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(fg)
                                                    .child(if cloud_signed_in {
                                                        crate::i18n::t("Cockpit Session (connected)", "Sesión Cockpit (conectada)")
                                                    } else {
                                                        crate::i18n::t(
                                                            "QR-free Cockpit Session (Google or email · optional)",
                                                            "Sesión Cockpit sin QR (Google o correo · opcional)",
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
                            .px_3()
                            .py_2()
                            .rounded(crate::theme::radius::control())
                            .bg(surface)
                            .border_1()
                            .border_color(pal.hairline)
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
                                            .child(Icon::new(LucideIconName::Settings).size(ui_px(13.)).text_color(muted))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(muted)
                                                    .child(crate::i18n::t("Advanced network (4G Relay, revoke)", "Red avanzada (Relay 4G, revocar)")),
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
                                .p_3()
                                .gap_2()
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
                                .when_some(self.pair_origin.clone(), |c, origin| {
                                    c.child(div().text_size(ui_px(11.)).font_family(crate::theme::MONO_FONT).text_color(muted).child(format!("Wi-Fi: {origin}")))
                                })
                                .when_some(relay_origin.clone(), |c, r_url| {
                                    c.child(div().text_size(ui_px(11.)).font_family(crate::theme::MONO_FONT).text_color(muted).child(format!("4G: {r_url}/")))
                                })
                                .when(relay_origin.is_none() && !relay_cfg.relay_url.trim().is_empty(), |c| {
                                    c.child(div().text_size(ui_px(11.)).text_color(muted).child(
                                        if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                            format!("Saved worker: {}", relay_cfg.relay_url)
                                        } else {
                                            format!("Worker guardado: {}", relay_cfg.relay_url)
                                        },
                                    ))
                                })
                                .child(Input::new(&self.remote_address))
                                .child(
                                    h_flex()
                                        .gap_1p5()
                                        .flex_wrap()
                                        .child(
                                            Button::new("generate-pairing")
                                                .xsmall()
                                                .outline()
                                                .label(crate::i18n::t("Save & regenerate QR", "Guardar y regenerar QR"))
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
                                                    .label(crate::i18n::t("Revoke devices", "Revocar dispositivos"))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.manage_remote("revocar", cx);
                                                    })),
                                            )
                                        }),
                                ),
                        )
                    }),
            )
    }

}
