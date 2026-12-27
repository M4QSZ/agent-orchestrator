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
}

impl AgentCockpitApp {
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
