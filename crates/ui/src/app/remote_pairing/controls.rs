use super::*;

impl AgentCockpitApp {
    pub(super) fn render_qr_actions(&self, relay_origin: Option<String>, cx: &mut Context<Self>) -> impl IntoElement {
        let force_4g = self.remote_qr_force_4g;
        let trusted = self.remote_trusted_code;
        let needs_fw = matches!(self.pair_check, PairCheck::ReadyLan)
            && cfg!(target_os = "windows")
            && !orchestrator_runtime::remote_server::lan_firewall_rule_exists();
        let copy_url = relay_origin.clone().or_else(|| self.pair_origin.clone());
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
                                crate::i18n::t("Link copied to clipboard.", "Enlace copiado al portapapeles.").into(),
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
            })
    }
}
