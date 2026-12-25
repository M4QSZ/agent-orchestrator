//! Plan & Ed25519 License Key (`ckpt2`) activation card inside Profile modal.

use orchestrator_runtime::license::{self, LicenseTier};

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn activate_license_from_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.license_busy {
            return;
        }
        let raw = self.license_key_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.license_notice = Some(
                crate::i18n::tr(
                    self.ui_language,
                    "Paste a valid `ckpt2...` license key.",
                    "Pega una clave de licencia `ckpt2...` válida.",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        self.license_busy = true;
        self.license_notice = Some(
            crate::i18n::tr(self.ui_language, "Verifying license…", "Verificando licencia…").into(),
        );
        self.license_key_input
            .update(cx, |i, cx| i.set_value("", window, cx));
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { license::activate_license(&raw, None) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.license_busy = false;
                match res {
                    Ok(saved) => {
                        let tier_name = saved.effective_tier().display_name();
                        let vm = saved.voice_minutes_remaining;
                        let relay_ready = saved.can_use_managed_relay();
                        this.license_state = saved;
                        if relay_ready {
                            let mut rcfg = orchestrator_runtime::relay_bridge::load_config();
                            if rcfg.managed_disabled {
                                rcfg.managed_disabled = false;
                                let _ = orchestrator_runtime::relay_bridge::save_config(&rcfg);
                            }
                            if this.remote.is_none()
                                && let Ok(remote) = orchestrator_runtime::remote_server::Remote::start()
                            {
                                this.remote = Some(remote);
                                this.ensure_remote_action_wakeup(cx);
                                let _ = workspace_state::atomic_write_bytes(
                                    &skills::app_data_dir().join("remote_enabled"),
                                    b"1",
                                );
                            }
                            orchestrator_runtime::relay_bridge::start_tunnel_if_configured(
                                orchestrator_runtime::remote_server::PORT,
                            );
                        }
                        this.license_notice = Some(if relay_ready {
                            format!("{tier_name} activo · Relay 4G listo · {vm} min voz.")
                        } else {
                            format!("{tier_name} activo · {vm} min voz.")
                        });
                    }
                    Err(e) => {
                        this.license_notice = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn refresh_license_status(&mut self, cx: &mut Context<Self>) {
        if self.license_busy || !self.license_state.has_token() {
            return;
        }
        let billing_url = license::resolve_billing_url(Some(&self.license_state.billing_url));
        if billing_url.is_empty() {
            self.license_notice = Some(
                crate::i18n::tr(
                    self.ui_language,
                    "Offline key verified locally (no billing server URL configured).",
                    "Clave verificada localmente (sin URL de servidor de facturación configurada).",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        let cur = self.license_state.clone();
        self.license_busy = true;
        self.license_notice = Some(
            crate::i18n::tr(self.ui_language, "Syncing balance…", "Sincronizando saldo…").into(),
        );
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let updated = license::verify_license_online(&cur, &billing_url)?;
                    let _ = license::save_license(&updated);
                    Ok::<_, String>(updated)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.license_busy = false;
                match res {
                    Ok(saved) => {
                        let vm = saved.voice_minutes_remaining;
                        let cap = saved.daily_voice_cap;
                        let used = saved.daily_voice_used;
                        let relay_ready = saved.can_use_managed_relay();
                        this.license_state = saved;
                        if relay_ready {
                            orchestrator_runtime::relay_bridge::start_tunnel_if_configured(
                                orchestrator_runtime::remote_server::PORT,
                            );
                        } else if orchestrator_runtime::relay_bridge::load_config().relay_url.trim().is_empty() {
                            orchestrator_runtime::relay_bridge::stop_tunnel();
                        }
                        this.license_notice = Some(if cap > 0 {
                            format!("Saldo actualizado: {vm} min voz ({used}/{cap} hoy).")
                        } else {
                            format!("Saldo actualizado: {vm} min voz.")
                        });
                    }
                    Err(e) => this.license_notice = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn remove_saved_license(&mut self, cx: &mut Context<Self>) {
        match license::clear_license() {
            Ok(cleared) => {
                self.license_state = cleared;
                if orchestrator_runtime::relay_bridge::resolve_active_relay().is_none() {
                    orchestrator_runtime::relay_bridge::stop_tunnel();
                }
                self.license_notice = Some(
                    crate::i18n::tr(
                        self.ui_language,
                        "License removed. Back on Local + BYOK ($0).",
                        "Licencia eliminada. Activo en Local + BYOK ($0).",
                    )
                    .into(),
                );
            }
            Err(e) => self.license_notice = Some(e),
        }
        cx.notify();
    }

    pub(in crate::app) fn render_license_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let lang = self.ui_language;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tier = self.license_state.effective_tier();
        let has_key = self.license_state.has_token();
        let badge_label = tier.display_name();
        let paid = tier != LicenseTier::Free;

        let summary = if has_key {
            let exp_str = if self.license_state.expires_at > 0 {
                chrono::DateTime::from_timestamp(self.license_state.expires_at, 0)
                    .map(|dt| dt.format("%Y-%m-%d").to_string())
                    .unwrap_or_default()
            } else {
                crate::i18n::tr(lang, "No expiry", "Sin vencimiento").to_string()
            };
            let relay_tag = if self.license_state.can_use_managed_relay() {
                crate::i18n::tr(lang, "4G Relay ON", "Relay 4G ON")
            } else {
                crate::i18n::tr(lang, "Wi-Fi/BYOK", "Wi-Fi/BYOK")
            };
            let daily_tag = if self.license_state.daily_voice_cap > 0 {
                format!(
                    " ({}/{} {})",
                    self.license_state.daily_voice_used,
                    self.license_state.daily_voice_cap,
                    crate::i18n::tr(lang, "24h", "24h"),
                )
            } else {
                String::new()
            };
            format!(
                "{} · {relay_tag} · {} min {}{daily_tag} · {}",
                license::mask_license_token(&self.license_state.token),
                self.license_state.voice_minutes_remaining,
                crate::i18n::tr(lang, "voice", "voz"),
                exp_str,
            )
        } else {
            crate::i18n::tr(
                lang,
                "Free forever with your own CLIs & BYOK keys. Paste a `ckpt2` key to unlock 1-click Managed 4G Relay & Managed Live Voice.",
                "Gratis para siempre con tus propios CLIs y claves BYOK. Pega una clave `ckpt2` para activar Relay 4G en 1 clic y Voz en Vivo gestionada.",
            )
            .to_string()
        };

        v_flex()
            .w_full()
            .gap_2()
            .p_3()
            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(pal.border)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(crate::i18n::tr(lang, "Plan & License Key", "Plan y clave de licencia")),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("lic-open-plans")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::ExternalLink)
                                    .label(if paid {
                                        crate::i18n::tr(lang, "Top up", "Recargar")
                                    } else {
                                        crate::i18n::tr(lang, "Get key", "Obtener clave")
                                    })
                                    .on_click(cx.listener(|_, _, _, _| {
                                        let _ = orchestrator_runtime::browser_open::open_url(
                                            license::PLANS_WEB_URL,
                                        );
                                    })),
                            )
                            .child(menu_pill_badge(
                                badge_label,
                                paid,
                                true,
                                pal.is_dark,
                                fg,
                                muted,
                            )),
                    ),
            )
            .child(
                div()
                    .text_size(crate::readability::ui_px(11.))
                    .text_color(muted)
                    .whitespace_normal()
                    .child(summary),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.license_key_input).small().mask_toggle()),
                    )
                    .child(
                        Button::new("lic-activate-btn")
                            .xsmall()
                            .primary()
                            .disabled(self.license_busy)
                            .label(crate::i18n::tr(lang, "Activate", "Activar"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.activate_license_from_input(window, cx);
                            })),
                    )
                    .when(has_key, |row| {
                        row.child(
                            Button::new("lic-sync-btn")
                                .xsmall()
                                .ghost()
                                .disabled(self.license_busy)
                                .label(crate::i18n::tr(lang, "Sync", "Sync"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_license_status(cx);
                                })),
                        )
                        .child(
                            Button::new("lic-clear-btn")
                                .xsmall()
                                .ghost()
                                .disabled(self.license_busy)
                                .label(crate::i18n::tr(lang, "Remove", "Quitar"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.remove_saved_license(cx);
                                })),
                        )
                    }),
            )
            .when_some(self.license_notice.clone(), |col, note| {
                col.child(
                    div()
                        .text_size(crate::readability::ui_px(10.5))
                        .text_color(gpui::Hsla { alpha: 0.85, ..fg })
                        .whitespace_normal()
                        .child(note),
                )
            })
    }
}
