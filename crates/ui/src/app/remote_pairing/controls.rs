use super::*;

impl AgentCockpitApp {
    pub(super) fn render_qr_actions(&self, relay_origin: Option<String>, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let force_4g = self.remote_qr_force_4g;
        let trusted = self.remote_trusted_code;
        let needs_fw = matches!(self.pair_check, PairCheck::ReadyLan)
            && cfg!(target_os = "windows")
            && !orchestrator_runtime::remote_server::lan_firewall_rule_exists();
        let copy_url = relay_origin.clone().or_else(|| self.pair_origin.clone());
        h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .pt_1p5()
            .when(relay_origin.is_some(), |r| {
                r.child(
                    settings_soft_button(
                        "relay-probe-4g",
                        if self.relay_probe_busy {
                            crate::i18n::t("Testing…", "Probando…")
                        } else {
                            crate::i18n::t("Test 4G", "Probar 4G")
                        },
                        is_dark,
                        fg,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.probe_relay_4g(cx);
                    })),
                )
                .child(
                    settings_soft_button(
                        "relay-qr-mode-toggle",
                        if force_4g {
                            crate::i18n::t("QR: 4G Only", "QR: Solo 4G")
                        } else {
                            "QR: Wi-Fi + 4G"
                        },
                        is_dark,
                        fg,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.remote_qr_force_4g = !this.remote_qr_force_4g;
                        this.generate_remote_pairing(cx);
                    })),
                )
            })
            .when(relay_origin.is_none(), |r| {
                r.child(
                    settings_soft_button(
                        "relay-enable-4g",
                        crate::i18n::t("Enable 4G", "Activar 4G"),
                        is_dark,
                        fg,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_relay_4g(true, cx);
                    })),
                )
            })
            .when_some(copy_url, |r, url| {
                r.child(
                    settings_soft_button(
                        "relay-copy-url",
                        crate::i18n::t("Copy link", "Copiar enlace"),
                        is_dark,
                        fg,
                    )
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
                settings_soft_button(
                    "pair-trusted-toggle",
                    if trusted {
                        crate::i18n::t("Trusted: Yes", "Confianza: Sí")
                    } else {
                        crate::i18n::t("Read-only", "Solo lectura")
                    },
                    is_dark,
                    fg,
                )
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
