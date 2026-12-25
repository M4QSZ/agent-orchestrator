//! Modal de estadísticas globales, ahorro de tokens, cuotas en vivo, desglose por modelo y benchmarks.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    /// Vista exclusiva de cuotas en vivo por proveedor (abierta desde el círculo de cuotas o menú).
    pub(in crate::app) fn render_quotas_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let track_bg = cx.theme().background;
        let lang = self.ui_language;
        let engine_tips = self.collect_usage_tips();

        v_flex()
            .w_full()
            .gap_3()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Real-time 5h / 7d limits per connected provider",
                                "Límites 5h / 7d en tiempo real por proveedor conectado",
                            )),
                    )
                    .child(
                        Button::new("quotas-modal-refresh")
                            .xsmall()
                            .primary()
                            .icon(LucideIconName::RefreshCw)
                            .label(crate::i18n::tr(lang, "Refresh", "Actualizar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_all_accounts_telemetry_force(cx);
                            })),
                    ),
            )
            .child(self.render_live_quota_cards(&engine_tips, is_dark, track_bg, muted, cx))
            .child(
                h_flex()
                    .w_full()
                    .justify_end()
                    .pt_1()
                    .child(
                        Button::new("quotas-modal-open-usage")
                            .xsmall()
                            .ghost()
                            .label(crate::i18n::tr(
                                lang,
                                "View usage & stats →",
                                "Ver uso y estadísticas →",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.modal_standalone = false;
                                this.active_modal = Some(ActiveModal::Usage);
                                this.refresh_all_accounts_telemetry(cx);
                                cx.notify();
                            })),
                    ),
            )
    }

    /// Vista dedicada solo a Google Colab GPU (abierta desde `+` en el chat, pill de cabecera o `/colab`).
    pub(in crate::app) fn render_colab_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        v_flex()
            .w_full()
            .child(self.render_colab_usage_card(is_dark, cx))
    }

    pub(in crate::app) fn render_usage_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let tile_bg = modal_tile_bg(is_dark);
        let card_bg = cx.theme().sidebar;
        let border = cx.theme().border;
        let lang = self.ui_language;

        let codex_prefix = format!("{} · ", kind_short(AgentKind::CodexCli));
        let persisted_total: u64 = self
            .usage_per_model
            .iter()
            .map(|(model, usage)| {
                if model.starts_with(&codex_prefix) {
                    usage.total_for(AgentKind::CodexCli)
                } else {
                    usage.total()
                }
            })
            .sum();
        let persisted_cost: f64 = self.usage_per_model.values().map(|u| u.cost).sum();
        let now_ts = chrono::Utc::now().timestamp();
        let cache_key = (
            self.usage_period,
            self.usage_events.len(),
            persisted_total,
            self.telemetry_events.len(),
            self.eval_cases.len(),
            now_ts / 30,
        );
        thread_local! {
            static USAGE_MODAL_CACHE: std::cell::RefCell<Option<(
                (accounts::UsagePeriod, usize, u64, usize, usize, i64),
                HashMap<String, accounts::PersistedModelUsage>,
                accounts::UsagePeriodSummary,
                accounts::UsagePeriodSummary,
                orchestrator_runtime::telemetry::TelemetrySummary,
            )>> = const { std::cell::RefCell::new(None) };
        }
        let (persisted_usage_snap, period_summary, global_local, global_tel) =
            USAGE_MODAL_CACHE.with(|cell| {
                let mut slot = cell.borrow_mut();
                if let Some((k, snap, p, g, t)) = slot.as_ref()
                    && *k == cache_key
                {
                    return (snap.clone(), p.clone(), g.clone(), t.clone());
                }
                let persisted_usage_snap: HashMap<String, accounts::PersistedModelUsage> = self
                    .usage_per_model
                    .iter()
                    .map(|(k, t)| {
                        (
                            k.clone(),
                            accounts::PersistedModelUsage {
                                input: t.input,
                                output: t.output,
                                cache: t.cache,
                                thinking: t.thinking,
                                cost: t.cost,
                                has_cost: t.has_cost,
                                turns: t.turns,
                            },
                        )
                    })
                    .collect();
                let p = accounts::summarize_usage_period(
                    &self.usage_events,
                    &persisted_usage_snap,
                    self.usage_period,
                    now_ts,
                    40.0, // Claude Pro ($20) + Codex Plus ($20) baseline
                );
                let g = accounts::summarize_usage_period(
                    &self.usage_events,
                    &persisted_usage_snap,
                    accounts::UsagePeriod::All,
                    now_ts,
                    40.0,
                );
                let t = orchestrator_runtime::telemetry::summarize(
                    &self.telemetry_events,
                    &self.eval_cases,
                    None,
                );
                *slot = Some((
                    cache_key,
                    persisted_usage_snap.clone(),
                    p.clone(),
                    g.clone(),
                    t.clone(),
                ));
                (persisted_usage_snap, p, g, t)
            });

        let peer_tokens: u64 = self.peer_stats.iter().map(|p| p.total_tokens).sum();
        let peer_turns: u32 = self.peer_stats.iter().map(|p| p.turns).sum();
        let peer_api: f64 = self.peer_stats.iter().map(|p| p.api_equivalent_usd).sum();
        let peer_cache_saved: f64 = self.peer_stats.iter().map(|p| p.cache_saved_usd).sum();
        let peer_free: u32 = self.peer_stats.iter().map(|p| p.free_turns).sum();
        let global_tokens = global_local.total_tokens + peer_tokens;
        let global_turns = global_local.turns + peer_turns;
        let global_api_usd = global_local.api_equivalent_usd + peer_api;
        let global_cache_saved_usd = global_local.cache_saved_usd + peer_cache_saved;
        let global_free_turns = global_local.free_turns + peer_free;
        let global_net_saved_usd = (global_api_usd - 40.0).max(0.0);
        let global_roi = if global_api_usd > 0.0 {
            global_api_usd / 40.0
        } else {
            0.0
        };
        let device_count = 1 + self.peer_stats.len();
        let green_col = theme_pal.ok;
        let amber_col = theme_pal.warn;
        let sky_col = if theme_pal.monochrome {
            theme_pal.primary
        } else if is_dark {
            rgb(0x38bdf8)
        } else {
            rgb(0x0369a1)
        };
        let active_tab = self.usage_tab;
        let row_hover = pal.row_hover;

        v_flex()
            .gap_3p5()
            // --- BARRA DE SECCIONES (Sesión | Ahorro y Tendencias) ---
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        h_flex()
                            .p(ui_px(3.))
                            .gap(ui_px(2.))
                            .rounded_full()
                            .bg(surface)
                            .border_1()
                            .border_color(pal.hairline)
                            .children(UsageModalTab::ALL.into_iter().enumerate().map(|(ix, tab)| {
                                let sel = active_tab == tab;
                                div()
                                    .id(("usage-modal-tab", ix))
                                    .px_3()
                                    .py(ui_px(4.))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(ui_px(11.5))
                                    .font_weight(if sel {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .when(sel, |d| {
                                        d.bg(pal.row_active)
                                            .border_1()
                                            .border_color(pal.row_active_border)
                                            .text_color(fg)
                                    })
                                    .when(!sel, |d| {
                                        d.border_1()
                                            .border_color(rgba(0x00000000))
                                            .text_color(muted)
                                            .hover(move |s| s.bg(row_hover).text_color(fg))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.usage_tab = tab;
                                        cx.notify();
                                    }))
                                    .child(tab.label(lang))
                            })),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("usage-modal-open-quotas")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Zap)
                                    .label(crate::i18n::tr(lang, "Live quotas", "Cuotas en vivo"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = Some(ActiveModal::Quotas);
                                        this.refresh_all_accounts_telemetry(cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("usage-modal-refresh")
                                    .xsmall()
                                    .primary()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(crate::i18n::tr(lang, "Refresh", "Actualizar"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_all_accounts_telemetry_force(cx);
                                    })),
                            ),
                    ),
            )
            // --- PESTAÑA 1: SESIÓN (DESGLOSE POR MODELO SIN MEZCLAR CUOTAS NI COLAB) ---
            .when(active_tab == UsageModalTab::Quotas, |col| {
                col.child(self.render_session_breakdown_panel(
                    &period_summary,
                    is_dark,
                    muted,
                    cx,
                ))
            })
            // --- PESTAÑA 2: AHORRO Y TENDENCIAS (RESUMEN GLOBAL + TENDENCIAS POR PERÍODO) ---
            .when(active_tab == UsageModalTab::Savings, |col| {
                let global_hdr = if lang == crate::i18n::UiLanguage::En {
                    format!(
                        "GLOBAL SUMMARY · {device_count} DEVICE{}",
                        if device_count == 1 { "" } else { "S" }
                    )
                } else {
                    format!(
                        "RESUMEN GLOBAL · {device_count} EQUIPO{}",
                        if device_count == 1 { "" } else { "S" }
                    )
                };
                let peers_subtitle = if self.peer_stats.is_empty() {
                    if persisted_total > 0 {
                        if lang == crate::i18n::UiLanguage::En {
                            format!(
                                "Local history: {} tok · ${:.4} direct · refresh to include paired devices",
                                fmt_tokens(persisted_total),
                                persisted_cost
                            )
                        } else {
                            format!(
                                "Histórico local: {} tok · ${:.4} directo · actualiza para sumar equipos conectados",
                                fmt_tokens(persisted_total),
                                persisted_cost
                            )
                        }
                    } else {
                        crate::i18n::tr(
                            lang,
                            "All-time local history · refresh to include paired devices in Devices",
                            "Histórico total de esta PC · actualiza para sumar equipos conectados en Equipos",
                        )
                        .to_string()
                    }
                } else {
                    let peers_lbl: Vec<String> = self
                        .peer_stats
                        .iter()
                        .map(|p| format!("{} (${:.2})", p.host, p.api_equivalent_usd))
                        .collect();
                    if lang == crate::i18n::UiLanguage::En {
                        format!(
                            "This device (${:.2}) + {}",
                            global_local.api_equivalent_usd,
                            peers_lbl.join(" + ")
                        )
                    } else {
                        format!(
                            "Este equipo (${:.2}) + {}",
                            global_local.api_equivalent_usd,
                            peers_lbl.join(" + ")
                        )
                    }
                };
                let net_footer = if lang == crate::i18n::UiLanguage::En {
                    format!(
                        "{global_free_turns}t $0 · {} tools · {} failovers · {} saved",
                        global_tel.total_tool_calls,
                        global_tel.quota_failovers,
                        fmt_tokens(global_tel.total_tokens_saved)
                    )
                } else {
                    format!(
                        "{global_free_turns}t $0 · {} tools · {} failovers · {} ahorrados",
                        global_tel.total_tool_calls,
                        global_tel.quota_failovers,
                        fmt_tokens(global_tel.total_tokens_saved)
                    )
                };

                col.child(
                    v_flex()
                        .p_3p5()
                        .gap_3()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .child(
                            h_flex()
                                .justify_between()
                                .items_start()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w(ui_px(240.))
                                        .gap_0p5()
                                        .child(modal_section_label(global_hdr, muted))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "Total measured savings",
                                                    "Ahorro real acumulado",
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(11.))
                                                .text_color(muted)
                                                .child(peers_subtitle),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .gap_1p5()
                                        .items_center()
                                        .child(
                                            Button::new("usage-modal-observatory")
                                                .xsmall()
                                                .outline()
                                                .icon(LucideIconName::ExternalLink)
                                                .label(crate::i18n::tr(
                                                    lang,
                                                    "Observatory",
                                                    "Observatorio",
                                                ))
                                                .tooltip(crate::i18n::tr(
                                                    lang,
                                                    "Rebuild and open the comparison report (docs/cockpit-observatory.html)",
                                                    "Regenera y abre el Observatorio comparativo real (docs/cockpit-observatory.html)",
                                                ))
                                                .on_click(cx.listener(|this, _, _, _| {
                                                    let repo = orchestrator_runtime::bridges::detect_cockpit_repo_root()
                                                        .unwrap_or_else(|| this.working_dir.clone());
                                                    std::thread::spawn(move || {
                                                        let script = repo.join("scripts").join("build_observatory.py");
                                                        let html = repo.join("docs").join("cockpit-observatory.html");
                                                        if script.is_file() {
                                                            run_hidden_python(&script, &repo);
                                                        }
                                                        if html.is_file() {
                                                            open_path_in_system(&html);
                                                        }
                                                    });
                                                })),
                                        )
                                        .child(
                                            Button::new("usage-modal-sanitize")
                                                .xsmall()
                                                .outline()
                                                .label(crate::i18n::tr(lang, "Clean", "Depurar"))
                                                .tooltip(crate::i18n::tr(
                                                    lang,
                                                    "Recalculate usage_stats.json after subtracting historical AGY/Codex cumulative counts",
                                                    "Recalcula usage_stats.json restando contadores acumulados históricos de AGY/Codex",
                                                ))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    let cur_lang = this.ui_language;
                                                    this.account_notice = Some(
                                                        crate::i18n::tr(
                                                            cur_lang,
                                                            "Recalculating usage history…",
                                                            "Recalculando historial de uso…",
                                                        )
                                                        .into(),
                                                    );
                                                    cx.notify();
                                                    cx.spawn(async move |weak, cx| {
                                                        let res = cx
                                                            .background_executor()
                                                            .spawn(async move {
                                                                accounts::sanitize_legacy_usage_stats_from_events()
                                                                    .ok()
                                                                    .map(|(n, _, _)| (n, accounts::load_usage_stats()))
                                                            })
                                                            .await;
                                                        let _ = weak.update(cx, |this, cx| {
                                                            if let Some((n, loaded)) = res {
                                                                this.usage_per_model = loaded
                                                                    .into_iter()
                                                                    .map(|(k, u)| (
                                                                        k,
                                                                        UsageTotals {
                                                                            input: u.input,
                                                                            output: u.output,
                                                                            cache: u.cache,
                                                                            thinking: u.thinking,
                                                                            cost: u.cost,
                                                                            has_cost: u.has_cost,
                                                                            turns: u.turns,
                                                                        },
                                                                    ))
                                                                    .collect();
                                                                this.account_notice = Some(
                                                                    crate::i18n::format_text!(
                                                                        "History cleared. Recalculated results for {n} models.",
                                                                        "Historial depurado ({n} modelos recalculados)."
                                                                    ),
                                                                );
                                                            }
                                                            cx.notify();
                                                        });
                                                    })
                                                    .detach();
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_2p5()
                                .flex_wrap()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w(ui_px(160.))
                                        .p_2p5()
                                        .gap_0p5()
                                        .rounded(crate::theme::radius::control())
                                        .bg(tile_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "Global API value",
                                                    "Valor API global",
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(format!("${global_api_usd:.2}")),
                                        )
                                        .child(div().text_size(ui_px(10.)).text_color(muted).child(
                                            format!(
                                                "{} tok · {}t",
                                                fmt_tokens(global_tokens),
                                                global_turns
                                            ),
                                        )),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w(ui_px(160.))
                                        .p_2p5()
                                        .gap_0p5()
                                        .rounded(crate::theme::radius::control())
                                        .bg(tile_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "KV-cache savings",
                                                    "Ahorro KV-Cache",
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(format!("+${global_cache_saved_usd:.2}")),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "90% to 95% cache discount",
                                                    "Descuento 90–95% caché",
                                                )),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w(ui_px(180.))
                                        .p_2p5()
                                        .gap_0p5()
                                        .rounded(crate::theme::radius::control())
                                        .bg(tile_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "Global net savings",
                                                    "Ahorro neto global",
                                                )),
                                        )
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .text_lg()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(fg)
                                                        .child(format!(
                                                            "+${global_net_saved_usd:.2}"
                                                        )),
                                                )
                                                .when(global_roi > 0.0, |row| {
                                                    row.child(menu_pill_badge(
                                                        format!("{global_roi:.1}x ROI"),
                                                        true,
                                                        true,
                                                        is_dark,
                                                        fg,
                                                        muted,
                                                    ))
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(net_footer),
                                        ),
                                ),
                        ),
                )
                .child(self.render_usage_stats_section(
                    &period_summary,
                    persisted_total,
                    persisted_cost,
                    &persisted_usage_snap,
                    is_dark,
                    card_bg,
                    border,
                    muted,
                    green_col,
                    amber_col,
                    sky_col,
                    cx,
                ))
            })
    }

    /// Columna derecha de `Cuotas y Sesión`: desglose de consumo por modelo con
    /// selector de alcance (`Este chat | Sesión | Período`), hero de tokens/costo/caché
    /// y filas ordenadas con logo de proveedor y barra proporcional.
    fn render_session_breakdown_panel(
        &self,
        period_summary: &accounts::UsagePeriodSummary,
        is_dark: bool,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let surface = modal_surface_bg(is_dark);
        let tile_bg = modal_tile_bg(is_dark);
        let row_hover = pal.row_hover;
        let bar_track = theme_pal.row_active;
        let lang = self.ui_language;
        let scope = self.usage_breakdown_scope;

        let breakdown: ModelBreakdownSummary = match scope {
            BreakdownScope::ActiveChat => self
                .active_thread_ref()
                .map(aggregate_thread_model_breakdown)
                .unwrap_or_default(),
            BreakdownScope::CurrentSession => aggregate_session_model_breakdown(
                &self.usage_events,
                self.session_started_utc,
                &self.threads,
            ),
            BreakdownScope::Period => aggregate_period_model_breakdown(period_summary),
        };

        let scopes = [
            (
                BreakdownScope::ActiveChat,
                crate::i18n::tr(lang, "This chat", "Este chat"),
            ),
            (
                BreakdownScope::CurrentSession,
                crate::i18n::tr(lang, "Session", "Sesión"),
            ),
            (
                BreakdownScope::Period,
                crate::i18n::tr(lang, "Period", "Período"),
            ),
        ];

        let empty_text = match scope {
            BreakdownScope::ActiveChat => crate::i18n::tr(
                lang,
                "No token usage recorded in this chat yet.",
                "Sin consumo registrado en este chat todavía.",
            ),
            BreakdownScope::CurrentSession => crate::i18n::tr(
                lang,
                "No turns recorded since Cockpit started.",
                "Sin turnos registrados desde que abriste Cockpit.",
            ),
            BreakdownScope::Period => crate::i18n::tr(
                lang,
                "No usage recorded in the selected period.",
                "Sin consumo registrado en el período seleccionado.",
            ),
        };

        let api_badge_label = if breakdown.total_tokens > 0 && breakdown.api_usd < 0.005 {
            "$0".to_string()
        } else {
            format!("~${:.2} API", breakdown.api_usd)
        };
        let api_is_free = breakdown.total_tokens > 0 && breakdown.api_usd < 0.005;
        let cache_lbl = format!(
            "{:.0}% {}",
            breakdown.cache_hit_pct,
            crate::i18n::tr(lang, "cache", "caché")
        );

        let stat_cell = |lbl: &'static str, val: String| {
            h_flex()
                .flex_1()
                .min_w(ui_px(76.))
                .items_center()
                .justify_between()
                .gap_1()
                .px_2()
                .py(ui_px(3.))
                .rounded(crate::theme::radius::compact())
                .bg(pal.pill_bg)
                .child(div().text_size(ui_px(10.)).text_color(muted).child(lbl))
                .child(
                    div()
                        .text_size(ui_px(10.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(val),
                )
        };

        v_flex()
            .flex_1()
            .min_w(ui_px(280.))
            .gap_2p5()
            // Cabecera + selector de alcance
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "BREAKDOWN BY MODEL", "DESGLOSE POR MODELO"),
                        muted,
                    ))
                    .child(
                        h_flex()
                            .p(ui_px(2.))
                            .gap(ui_px(2.))
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .children(scopes.into_iter().enumerate().map(|(ix, (s, label))| {
                                let active = scope == s;
                                div()
                                    .id(("usage-breakdown-scope", ix))
                                    .px_2()
                                    .py(ui_px(2.5))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(ui_px(10.5))
                                    .when(active, |d| {
                                        d.bg(pal.pill_active_bg)
                                            .text_color(fg)
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                    })
                                    .when(!active, |d| {
                                        d.text_color(muted)
                                            .hover(move |st| st.bg(row_hover).text_color(fg))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.usage_breakdown_scope = s;
                                        cx.notify();
                                    }))
                                    .child(label)
                            })),
                    ),
            )
            // Contenedor principal del desglose
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(surface)
                    .border_1()
                    .border_color(pal.hairline)
                    // Hero tokens + ~$API + cache hit % + strip In/Out/Cache
                    .child(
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
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .items_baseline()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(format!(
                                                        "{} tok",
                                                        fmt_tokens(breakdown.total_tokens)
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.5))
                                                    .text_color(muted)
                                                    .child(format!("{}t", breakdown.turns)),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1()
                                            .child(menu_pill_badge(
                                                api_badge_label,
                                                api_is_free || breakdown.api_usd > 0.0,
                                                api_is_free,
                                                is_dark,
                                                fg,
                                                muted,
                                            ))
                                            .child(menu_pill_badge(
                                                cache_lbl,
                                                breakdown.cache_hit_pct >= 50.0,
                                                breakdown.cache_hit_pct >= 50.0,
                                                is_dark,
                                                fg,
                                                muted,
                                            )),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_1p5()
                                    .flex_wrap()
                                    .child(stat_cell(
                                        crate::i18n::tr(lang, "In", "Entrada"),
                                        fmt_tokens(breakdown.input_tokens),
                                    ))
                                    .child(stat_cell(
                                        crate::i18n::tr(lang, "Out", "Salida"),
                                        fmt_tokens(breakdown.output_tokens),
                                    ))
                                    .child(stat_cell(
                                        crate::i18n::tr(lang, "Cache", "Caché"),
                                        fmt_tokens(breakdown.cache_tokens),
                                    ))
                                    .when(breakdown.thinking_tokens > 0, |strip| {
                                        strip.child(stat_cell(
                                            crate::i18n::tr(lang, "Think", "Razon."),
                                            fmt_tokens(breakdown.thinking_tokens),
                                        ))
                                    }),
                            ),
                    )
                    // Lista de modelos ordenados o estado vacío
                    .when(breakdown.rows.is_empty(), |card| {
                        card.child(
                            div()
                                .w_full()
                                .px_2p5()
                                .py_3()
                                .rounded(crate::theme::radius::control())
                                .bg(tile_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                .text_size(ui_px(11.))
                                .text_color(muted)
                                .child(empty_text),
                        )
                    })
                    .when(!breakdown.rows.is_empty(), |card| {
                        card.child(
                            v_flex()
                                .w_full()
                                .gap_1p5()
                                .children(breakdown.rows.iter().take(12).enumerate().map(
                                    |(ix, row)| {
                                        let bar_col = if theme_pal.monochrome {
                                            theme_pal.primary
                                        } else if let Some(kind) = row.kind {
                                            kind_accent(kind, is_dark)
                                        } else {
                                            theme_pal.primary
                                        };
                                        let row_tip = if lang == crate::i18n::UiLanguage::En {
                                            format!(
                                                "{}\n• Input: {} · Output: {} · Cache: {}{}\n• Turns: {} · Share: {:.1}%\n• Est. API value: ~${:.3}{}",
                                                row.model_key,
                                                fmt_tokens(row.input),
                                                fmt_tokens(row.output),
                                                fmt_tokens(row.cache),
                                                if row.thinking > 0 {
                                                    format!(" · Thinking: {}", fmt_tokens(row.thinking))
                                                } else {
                                                    String::new()
                                                },
                                                row.turns,
                                                row.share_pct,
                                                row.api_usd,
                                                if row.is_free { " ($0 tier)" } else { "" },
                                            )
                                        } else {
                                            format!(
                                                "{}\n• Entrada: {} · Salida: {} · Caché: {}{}\n• Turnos: {} · Cuota: {:.1}%\n• Valor API est.: ~${:.3}{}",
                                                row.model_key,
                                                fmt_tokens(row.input),
                                                fmt_tokens(row.output),
                                                fmt_tokens(row.cache),
                                                if row.thinking > 0 {
                                                    format!(" · Razon.: {}", fmt_tokens(row.thinking))
                                                } else {
                                                    String::new()
                                                },
                                                row.turns,
                                                row.share_pct,
                                                row.api_usd,
                                                if row.is_free { " (nivel $0)" } else { "" },
                                            )
                                        };
                                        let detail_line = format!(
                                            "{} {} · {} {} · {} {} · {}t",
                                            fmt_tokens(row.input),
                                            crate::i18n::tr(lang, "in", "ent"),
                                            fmt_tokens(row.output),
                                            crate::i18n::tr(lang, "out", "sal"),
                                            fmt_tokens(row.cache),
                                            crate::i18n::tr(lang, "cache", "caché"),
                                            row.turns,
                                        );
                                        v_flex()
                                            .id(("usage-breakdown-row", ix))
                                            .w_full()
                                            .px_2p5()
                                            .py_2()
                                            .gap_1p5()
                                            .rounded(crate::theme::radius::control())
                                            .bg(tile_bg)
                                            .border_1()
                                            .border_color(pal.hairline)
                                            .tooltip(move |w, cx| {
                                                make_wrapped_tooltip(row_tip.clone(), w, cx)
                                            })
                                            .child(
                                                h_flex()
                                                    .w_full()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .child(match row.kind {
                                                                Some(kind) => {
                                                                    crate::usage_ring::provider_mark(
                                                                        kind, bar_col, 13.,
                                                                    )
                                                                }
                                                                None => {
                                                                    status_dot(theme_pal.primary)
                                                                        .into_any_element()
                                                                }
                                                            })
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .truncate()
                                                                    .text_xs()
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(fg)
                                                                    .child(compact_model_row_name(
                                                                        &row.model_label,
                                                                    )),
                                                            ),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .flex_shrink_0()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .child(
                                                                div()
                                                                    .text_size(ui_px(11.))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(fg)
                                                                    .child(fmt_tokens(
                                                                        row.total_tokens,
                                                                    )),
                                                            )
                                                            .child(if row.is_free {
                                                                menu_pill_badge(
                                                                    "$0", true, true, is_dark, fg,
                                                                    muted,
                                                                )
                                                                .into_any_element()
                                                            } else {
                                                                menu_pill_badge(
                                                                    format!("~${:.2}", row.api_usd),
                                                                    false,
                                                                    false,
                                                                    is_dark,
                                                                    fg,
                                                                    muted,
                                                                )
                                                                .into_any_element()
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .h(ui_px(4.))
                                                    .rounded_full()
                                                    .overflow_hidden()
                                                    .bg(bar_track)
                                                    .child(
                                                        div()
                                                            .h_full()
                                                            .w(gpui::relative(
                                                                (row.share_pct / 100.0)
                                                                    .clamp(0.0, 1.0),
                                                            ))
                                                            .rounded_full()
                                                            .bg(bar_col),
                                                    ),
                                            )
                                            .child(
                                                h_flex()
                                                    .w_full()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .text_size(ui_px(10.))
                                                    .text_color(muted)
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .child(detail_line),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .child(format!(
                                                                "{:.0}%",
                                                                row.share_pct
                                                            )),
                                                    ),
                                            )
                                    },
                                )),
                        )
                    }),
            )
    }

    pub(in crate::app) fn render_benchmarks_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let lang = self.ui_language;
        let active_tab = self.benchmarks_modal_tab;

        v_flex()
            .gap_3p5()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        h_flex()
                            .p(ui_px(3.))
                            .gap(ui_px(2.))
                            .rounded_full()
                            .bg(surface)
                            .border_1()
                            .border_color(pal.hairline)
                            .children(BenchmarksModalTab::ALL.into_iter().enumerate().map(
                                |(ix, tab)| {
                                    let sel = active_tab == tab;
                                    div()
                                        .id(("bench-modal-tab", ix))
                                        .px_3()
                                        .py(ui_px(4.))
                                        .rounded_full()
                                        .cursor_pointer()
                                        .text_size(ui_px(11.5))
                                        .font_weight(if sel {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::MEDIUM
                                        })
                                        .when(sel, |d| {
                                            d.bg(pal.row_active)
                                                .border_1()
                                                .border_color(pal.row_active_border)
                                                .text_color(fg)
                                        })
                                        .when(!sel, |d| {
                                            d.border_1()
                                                .border_color(rgba(0x00000000))
                                                .text_color(muted)
                                                .hover(move |s| s.bg(row_hover).text_color(fg))
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.benchmarks_modal_tab = tab;
                                            cx.notify();
                                        }))
                                        .child(tab.label(lang))
                                },
                            )),
                    )
                    .child(
                        Button::new("bench-modal-open-usage")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::Zap)
                            .label(crate::i18n::tr(
                                lang,
                                "Usage and limits",
                                "Usos y límites",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_modal = Some(ActiveModal::Usage);
                                cx.notify();
                            })),
                    ),
            )
            .when(active_tab == BenchmarksModalTab::RankingRouter, |col| {
                col.child(self.render_model_value_ranking(cx))
            })
            .when(active_tab == BenchmarksModalTab::Subagents, |col| {
                col.child(self.render_bench_subagents_tab(cx))
            })
            .when(active_tab == BenchmarksModalTab::LiveAndAb, |col| {
                col.child(self.render_bench_live_and_ab_tab(cx))
            })
    }
}
