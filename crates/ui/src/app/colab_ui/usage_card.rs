// cockpit-size: El árbol GPUI de la tarjeta reutiliza el mismo estado de cuota y los manejadores de sesión de Colab.
use super::*;

impl AgentCockpitApp {
    /// Tarjeta nativa de Google Colab GPU dentro de `Usos` (logo oficial, métricas, controles y guía clara).
    pub(in crate::app) fn render_colab_usage_card(
        &self,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let tile_bg = modal_tile_bg(is_dark);
        let row_hover = pal.row_hover;

        let snap = &self.colab_status;
        let live = snap.has_live_gpu();
        let accent_bg = if is_dark {
            rgba(0xF9AB0018)
        } else {
            rgba(0xF9AB0022)
        };
        let accent_border = if live {
            if is_dark {
                rgba(0xF9AB0066)
            } else {
                rgba(0xE8710A77)
            }
        } else {
            pal.hairline
        };
        let status_col = if live {
            theme_pal.warn
        } else if snap.zero_burn_verified {
            theme_pal.ok
        } else {
            rgb(0x94a3b8)
        };
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let status_label = if live {
            format!(
                "{} · {} · {:.2} CU/hr",
                snap.state.phase.label_es(),
                snap.active_gpu_label(),
                snap.usage.cu_per_hour
            )
        } else {
            crate::i18n::t("Off · 0.00 CU/hr", "Apagada · 0.00 CU/hr").into()
        };
        let session_text = snap
            .sessions
            .first()
            .map(|s| s.id.clone())
            .or_else(|| snap.state.session_id.clone())
            .unwrap_or_else(|| crate::i18n::t("None", "Ninguna").into());
        let remaining_cu_text = snap
            .usage
            .remaining_cu
            .map(|cu| format!("{cu:.1} CU"))
            .unwrap_or_else(|| "—".into());
        let idle_text = if let Some(rem) = snap.idle_remaining_secs {
            if is_en {
                format!("In {}", format_remaining_countdown(rem))
            } else {
                format!("En {}", format_remaining_countdown(rem))
            }
        } else {
            format!("{} min", snap.state.idle_timeout_mins)
        };
        let cli_badge = if snap.cli_available {
            if is_en {
                format!("CLI ready ({})", snap.cli_mode)
            } else {
                format!("CLI listo ({})", snap.cli_mode)
            }
        } else {
            crate::i18n::t("Install colab CLI", "Instalar colab CLI").into()
        };
        let show_guide = self.colab_guide_open || (!snap.cli_available && !live);
        let current_idle = snap.state.idle_timeout_mins;
        let selected_size = snap.state.preferred_llm_size;
        let selected_tier = snap.state.preferred_glm53_tier;
        let eligible_summary = snap.usage.eligible_gpus_summary();
        let resolved_plan = selected_size.resolve_for(
            &snap.usage.eligible_gpus,
            &snap.usage.ineligible_gpus,
            snap.usage.remaining_cu,
            selected_tier,
            None,
            None,
        );
        let (start_label, start_tooltip, start_enabled) = match &resolved_plan {
            Ok(plan) => {
                let model_tag = match plan.effective_size {
                    ColabLlmSize::Small | ColabLlmSize::Auto => "7B",
                    ColabLlmSize::Medium => "14B",
                    ColabLlmSize::Large => "32B",
                    ColabLlmSize::Ultra => "GLM-5.3",
                };
                (
                    if is_en {
                        format!("Start ({} · {})", plan.gpu.short_label(), model_tag)
                    } else {
                        format!("Iniciar ({} · {})", plan.gpu.short_label(), model_tag)
                    },
                    if is_en {
                        format!(
                            "Provisions Colab {} ({}, {}K ctx), opens local tunnel 127.0.0.1:{}, and registers it in the model picker",
                            plan.gpu.label(),
                            plan.display_label,
                            plan.ctx / 1024,
                            snap.state.local_port
                        )
                    } else {
                        format!(
                            "Provisiona Colab {} ({}, {}K ctx), abre túnel local 127.0.0.1:{} y lo registra en el selector",
                            plan.gpu.label(),
                            plan.display_label,
                            plan.ctx / 1024,
                            snap.state.local_port
                        )
                    },
                    true,
                )
            }
            Err(reason) => (
                if is_en {
                    format!("Unavailable ({})", selected_size.short_label())
                } else {
                    format!("No disponible ({})", selected_size.short_label())
                },
                reason.clone(),
                false,
            ),
        };
        let show_ultra_tiers = matches!(selected_size, ColabLlmSize::Ultra)
            || resolved_plan
                .as_ref()
                .is_ok_and(|p| p.effective_size == ColabLlmSize::Ultra);
        let install_cmd = colab_install_copy_cmd().to_string();

        v_flex()
            .w_full()
            .p_3p5()
            .gap_2p5()
            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(surface)
            .border_1()
            .border_color(accent_border)
            // ── Cabecera con logo Google Colab + estado + botones 1-clic ──
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                div()
                                    .size(ui_px(34.))
                                    .rounded(crate::theme::radius::control())
                                    .bg(accent_bg)
                                    .border_1()
                                    .border_color(rgba(0xF9AB0044))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink_0()
                                    .child(colab_brand_icon(22.0, is_dark)),
                            )
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .flex_wrap()
                                            .child(
                                                div()
                                                    .text_size(ui_px(13.))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child("Google Colab GPU"),
                                            )
                                            .child(
                                                h_flex()
                                                    .px_1p5()
                                                    .py(ui_px(1.5))
                                                    .gap_1()
                                                    .items_center()
                                                    .rounded_full()
                                                    .bg(tile_bg)
                                                    .border_1()
                                                    .border_color(pal.hairline)
                                                    .child(status_dot(status_col))
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(10.))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(fg)
                                                            .child(status_label),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py(ui_px(1.5))
                                                    .rounded_full()
                                                    .bg(accent_bg)
                                                    .text_size(ui_px(9.5))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(if is_dark {
                                                        rgb(0xFBBF24)
                                                    } else {
                                                        rgb(0xB45309)
                                                    })
                                                    .child(crate::i18n::t("0 GB on your PC", "0 GB en tu PC")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .child(crate::i18n::t(
                                                "Cloud GPU adaptive to your account (free T4, Pro L4/A100, or Pro+ G4) for LLM, 3D (.glb), and ephemeral Audio.",
                                                "GPU en la nube adaptable a tu cuenta (T4 gratis, L4/A100 Pro o G4 Pro+) para LLM, 3D (.glb) y Audio efímero.",
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .flex_wrap()
                            .child(
                                Button::new("colab-card-guide-toggle")
                                    .xsmall()
                                    .ghost()
                                    .label(if show_guide {
                                        crate::i18n::t("Hide guide", "Ocultar guía")
                                    } else {
                                        crate::i18n::t("How does it work?", "¿Cómo funciona?")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.colab_guide_open = !this.colab_guide_open;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("colab-card-refresh")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(crate::i18n::t("Refresh", "Actualizar"))
                                    .disabled(self.colab_busy)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_colab_status_async(cx);
                                    })),
                            )
                            .when(!live, |row| {
                                row.child(
                                    Button::new("colab-card-start-llm")
                                        .xsmall()
                                        .primary()
                                        .label(start_label.clone())
                                        .disabled(self.colab_busy || !start_enabled)
                                        .tooltip(start_tooltip.clone())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.start_colab_llm_async(
                                                selected_size,
                                                selected_tier,
                                                None,
                                                None,
                                                false,
                                                cx,
                                            );
                                        })),
                                )
                            })
                            .child(
                                Button::new("colab-card-stop-all")
                                    .xsmall()
                                    .outline()
                                    .label(crate::i18n::t("Stop (0.00/hr)", "Detener (0.00/hr)"))
                                    .disabled(self.colab_busy)
                                    .tooltip(crate::i18n::t(
                                        "Stops the Cockpit session and checks Colab usage",
                                        "Detiene la sesión de Cockpit y consulta el consumo de Colab",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_colab_async(None, false, cx);
                                    })),
                            ),
                    ),
            )
            // ── Fila de telemetría rápida + selector de Auto-stop ──
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(colab_metric_chip(crate::i18n::t("SESSION", "SESIÓN"), &session_text, tile_bg, pal.hairline, fg, muted))
                    .child(colab_metric_chip(
                        "GPU",
                        &snap.active_gpu_label(),
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(colab_metric_chip(
                        crate::i18n::t("ELIGIBLE", "HABILITADAS"),
                        &eligible_summary,
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(colab_metric_chip(
                        crate::i18n::t("BURN", "CONSUMO"),
                        &format!("{:.2} CU/hr", snap.usage.cu_per_hour),
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(colab_metric_chip(
                        "BALANCE",
                        &remaining_cu_text,
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(colab_metric_chip(
                        "AUTO-STOP",
                        &idle_text,
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(
                        h_flex()
                            .ml_auto()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .child(crate::i18n::t("Idle:", "Inactividad:")),
                            )
                            .children([15u32, 20u32, 30u32].into_iter().map(|mins| {
                                let selected = current_idle == mins;
                                div()
                                    .id(("colab-idle-preset", mins as usize))
                                    .px_1p5()
                                    .py(ui_px(2.))
                                    .rounded(crate::theme::radius::compact())
                                    .cursor_pointer()
                                    .text_size(ui_px(10.))
                                    .border_1()
                                    .border_color(if selected {
                                        pal.row_active_border
                                    } else {
                                        pal.hairline
                                    })
                                    .when(selected, |d| {
                                        d.bg(pal.pill_active_bg)
                                            .text_color(fg)
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                    })
                                    .when(!selected, |d| {
                                        d.bg(tile_bg)
                                            .text_color(muted)
                                            .hover(move |s| s.bg(row_hover).text_color(fg))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_colab_idle_timeout(mins, cx);
                                    }))
                                    .child(format!("{mins}m"))
                            })),
                    ),
            )
            // ── Selector de tamaño LLM adaptativo (Auto / T4 / L4 / A100 / G4) ──
            .child(
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .flex_wrap()
                    .items_center()
                    .child(
                        div()
                            .text_size(ui_px(10.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(crate::i18n::t("LLM Size:", "Tamaño LLM:")),
                    )
                    .children(ColabLlmSize::SELECTABLE.iter().copied().enumerate().map(
                        |(ix, size)| {
                            let is_selected = selected_size == size;
                            let supported = size.is_supported_by(
                                &snap.usage.eligible_gpus,
                                &snap.usage.ineligible_gpus,
                            );
                            let tip = if supported {
                                size.detail_label().to_string()
                            } else if is_en {
                                format!(
                                    "{} · Not enabled on your account (available: {})",
                                    size.detail_label(),
                                    eligible_summary
                                )
                            } else {
                                format!(
                                    "{} · No habilitado en tu cuenta (disponible: {})",
                                    size.detail_label(),
                                    eligible_summary
                                )
                            };
                            div()
                                .id(("colab-size-preset", ix))
                                .px_2()
                                .py(ui_px(2.5))
                                .rounded(crate::theme::radius::compact())
                                .cursor_pointer()
                                .text_size(ui_px(10.))
                                .border_1()
                                .border_color(if is_selected {
                                    pal.row_active_border
                                } else {
                                    pal.hairline
                                })
                                .when(is_selected, |d| {
                                    d.bg(pal.pill_active_bg)
                                        .text_color(fg)
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                })
                                .when(!is_selected && supported, |d| {
                                    d.bg(tile_bg)
                                        .text_color(muted)
                                        .hover(move |s| s.bg(row_hover).text_color(fg))
                                })
                                .when(!is_selected && !supported, |d| {
                                    d.bg(tile_bg).text_color(muted).opacity(0.45)
                                })
                                .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_colab_llm_preference(size, None, cx);
                                }))
                                .child(size.short_label())
                        },
                    ))
                    .when(show_ultra_tiers, |row| {
                        row.child(
                            h_flex()
                                .ml_auto()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .text_color(muted)
                                        .child("GLM-5.3:"),
                                )
                                .children(
                                    [Glm53Tier::T251, Glm53Tier::T305, Glm53Tier::T405]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(ix, tier)| {
                                            let active = selected_tier == tier;
                                            div()
                                                .id(("colab-ultra-tier", ix))
                                                .px_1p5()
                                                .py(ui_px(2.))
                                                .rounded(crate::theme::radius::compact())
                                                .cursor_pointer()
                                                .text_size(ui_px(10.))
                                                .border_1()
                                                .border_color(if active {
                                                    pal.row_active_border
                                                } else {
                                                    pal.hairline
                                                })
                                                .when(active, |d| {
                                                    d.bg(pal.pill_active_bg)
                                                        .text_color(fg)
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                })
                                                .when(!active, |d| {
                                                    d.bg(tile_bg)
                                                        .text_color(muted)
                                                        .hover(move |s| {
                                                            s.bg(row_hover).text_color(fg)
                                                        })
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.set_colab_llm_preference(
                                                        selected_size,
                                                        Some(tier),
                                                        cx,
                                                    );
                                                }))
                                                .child(tier.code())
                                        }),
                                ),
                        )
                    }),
            )
            // ── Aviso vivo limpio (solo acciones activas de esta sesión; nunca errores crudos persistidos) ──
            .when_some(self.colab_notice.clone(), |col, raw_notice| {
                let low = raw_notice.to_ascii_lowercase();
                let clean_notice = if low.contains("http 503")
                    || low.contains("colab new")
                    || low.contains("while allocating")
                {
                    crate::i18n::t(
                        "Google Colab GPU is temporarily unavailable. Try again in a moment or pick another GPU size.",
                        "La GPU de Google Colab no está disponible en este momento. Intenta de nuevo en unos minutos o elige otro tamaño.",
                    )
                    .to_string()
                } else {
                    raw_notice
                };
                col.child(
                    h_flex()
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .gap_2()
                        .items_center()
                        .justify_between()
                        .rounded(crate::theme::radius::control())
                        .bg(tile_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(ui_px(11.))
                                .text_color(fg)
                                .child(clean_notice),
                        )
                        .child(
                            div()
                                .id("colab-notice-dismiss")
                                .flex_shrink_0()
                                .size(ui_px(18.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(row_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.colab_notice = None;
                                    cx.notify();
                                }))
                                .child(Icon::new(LucideIconName::Close).size(ui_px(10.)).text_color(muted)),
                        ),
                )
            })
            // ── Guía explicativa clara ("¿Cómo funciona?") ──
            .when(show_guide, |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .p_2p5()
                        .gap_2()
                        .rounded(crate::theme::radius::control())
                        .bg(tile_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .flex_wrap()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(crate::i18n::t(
                                            "How does Google Colab GPU work in Cockpit?",
                                            "¿Cómo funciona Google Colab GPU en Cockpit?",
                                        )),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py(ui_px(1.5))
                                                .rounded_full()
                                                .bg(surface)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .text_size(ui_px(9.5))
                                                .text_color(if snap.cli_available {
                                                    theme_pal.ok
                                                } else {
                                                    theme_pal.warn
                                                })
                                                .child(cli_badge),
                                        )
                                        .child(
                                            Button::new("colab-copy-install-cmd")
                                                .xsmall()
                                                .outline()
                                                .icon(LucideIconName::Copy)
                                                .label(crate::i18n::t("Copy CLI setup", "Copiar setup CLI"))
                                                .tooltip(crate::i18n::t(
                                                    "Copies the command to install and authenticate google-colab-cli",
                                                    "Copia el comando para instalar y autenticar google-colab-cli",
                                                ))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.write_to_clipboard(
                                                        gpui::ClipboardItem::new_string(
                                                            install_cmd.clone(),
                                                        ),
                                                    );
                                                    this.colab_notice = Some(
                                                        crate::i18n::t(
                                                            "Install command for `google-colab-cli` copied to clipboard.",
                                                            "Comando de instalación de `google-colab-cli` copiado al portapapeles.",
                                                        )
                                                        .into(),
                                                    );
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("colab-open-web")
                                                .xsmall()
                                                .ghost()
                                                .icon(LucideIconName::ExternalLink)
                                                .label(crate::i18n::t("Open Colab", "Abrir Colab"))
                                                .on_click(cx.listener(|_, _, _, _| {
                                                    let _ = orchestrator_runtime::browser_open::open_url(
                                                        "https://colab.research.google.com/",
                                                    );
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .flex_wrap()
                                .child(colab_profile_explain_tile(
                                    crate::i18n::t(
                                        "1. Adaptive LLM (Free T4 → G4 96GB)",
                                        "1. LLM Adaptativo (T4 Gratis → G4 96GB)",
                                    ),
                                    crate::i18n::t(
                                        "In Auto mode, detects your Colab plan: Light 7B on T4 (Free/Pro), Medium 14B on L4, Large 32B on A100/H100, or Ultra GLM-5.3 on G4. Weights in /content (0 GB on PC), tunnel only on 127.0.0.1:18100.",
                                        "En Auto detecta tu plan de Colab: Ligero 7B en T4 (Gratis/Pro), Medio 14B en L4, Grande 32B en A100/H100 o Ultra GLM-5.3 en G4. Pesos en /content (0 GB en PC), solo túnel 127.0.0.1:18100.",
                                    ),
                                    "/colab start auto",
                                    surface,
                                    pal.hairline,
                                    fg,
                                    muted,
                                ))
                                .child(colab_profile_explain_tile(
                                    crate::i18n::t(
                                        "2. Ephemeral 3D (Hunyuan3D-2 / TRELLIS)",
                                        "2. 3D Efímero (Hunyuan3D-2 / TRELLIS)",
                                    ),
                                    crate::i18n::t(
                                        "Generates .glb from image or prompt adapting GPU to your account (L4/A100/G4 or T4), downloads to project, applies optional Roblox polish, and shuts down the VM automatically.",
                                        "Genera .glb desde imagen o prompt adaptando GPU según tu cuenta (L4/A100/G4 o T4), descarga al proyecto, aplica polish Roblox opcional y apaga la VM sola.",
                                    ),
                                    "/colab run 3d hero.png out.glb",
                                    surface,
                                    pal.hairline,
                                    fg,
                                    muted,
                                ))
                                .child(colab_profile_explain_tile(
                                    crate::i18n::t(
                                        "3. Ephemeral Audio (SFX / Music / TTS / Stems)",
                                        "3. Audio Efímero (SFX / Música / TTS / Stems)",
                                    ),
                                    crate::i18n::t(
                                        "Runs AudioGen, Stable Audio, ACE-Step, Chatterbox, F5-TTS, or Demucs on T4/L4 (works on free accounts), downloads .wav/.ogg, and shuts down the VM automatically.",
                                        "Corre AudioGen, Stable Audio, ACE-Step, Chatterbox, F5-TTS o Demucs en T4/L4 (apto para cuenta gratis), descarga .wav/.ogg y apaga la VM sola.",
                                    ),
                                    "/colab run audio sfx laser_zap",
                                    surface,
                                    pal.hairline,
                                    fg,
                                    muted,
                                )),
                        )
                        .child(
                            div()
                                .text_size(ui_px(10.5))
                                .text_color(muted)
                                .child(if is_en {
                                    format!(
                                        "Safety & savings: auto-stop after {} min idle · SSH tunnel 127.0.0.1 only (never ngrok) · 0 GB on your disk or Google Drive. Setup: {}",
                                        current_idle, snap.cli_install_hint
                                    )
                                } else {
                                    format!(
                                        "Seguridad y ahorro: auto-stop a los {} min sin requests · solo túnel SSH 127.0.0.1 (nunca ngrok) · 0 GB en tu disco ni Google Drive. Setup: {}",
                                        current_idle, snap.cli_install_hint
                                    )
                                }),
                        ),
                )
            })
    }
}

fn colab_metric_chip(
    title: &str,
    value: &str,
    bg: gpui::Rgba,
    border: gpui::Rgba,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
) -> impl IntoElement {
    v_flex()
        .px_2p5()
        .py_1p5()
        .rounded(crate::theme::radius::control())
        .bg(bg)
        .border_1()
        .border_color(border)
        .gap(ui_px(1.))
        .child(
            div()
                .text_size(ui_px(9.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(muted)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(ui_px(11.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(value.to_string()),
        )
}

fn colab_profile_explain_tile(
    title: &str,
    body: &str,
    cmd: &str,
    bg: gpui::Rgba,
    border: gpui::Rgba,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w(ui_px(190.))
        .p_2()
        .gap_1()
        .rounded(crate::theme::radius::control())
        .bg(bg)
        .border_1()
        .border_color(border)
        .child(
            div()
                .text_size(ui_px(11.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(ui_px(10.5))
                .text_color(muted)
                .child(body.to_string()),
        )
        .child(
            div()
                .text_size(ui_px(10.))
                .font_family(crate::theme::MONO_FONT)
                .text_color(fg)
                .child(cmd.to_string()),
        )
}
