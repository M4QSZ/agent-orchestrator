// cockpit-size: Las pestañas GPUI comparten selección temporal y datos de sesión con sus paneles de detalle.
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
                    .justify_end()
                    .child(
                        Button::new("quotas-modal-refresh")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::RefreshCw)
                            .tooltip(crate::i18n::tr(lang, "Refresh", "Actualizar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_all_accounts_telemetry_force(cx);
                            })),
                    ),
            )
            .child(self.render_live_quota_cards(&engine_tips, is_dark, track_bg, muted, cx))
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

        v_flex()
            .gap_4()
            // --- BARRA DE SECCIONES (Sesión | Ahorro y Tendencias) ---
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(
                        settings_segmented_shell(is_dark)
                            .flex_1()
                            .p(px(3.))
                            .children(
                                UsageModalTab::ALL.into_iter().enumerate().map(|(ix, tab)| {
                                    let sel = active_tab == tab;
                                    let lbl = tab.label(lang);
                                    settings_segment(
                                        ("usage-modal-tab", ix),
                                        sel,
                                        lbl,
                                        is_dark,
                                        fg,
                                        muted,
                                    )
                                    .flex_1()
                                    .h(ui_px(30.))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.usage_tab = tab;
                                        cx.notify();
                                    }))
                                    .child(lbl)
                                }),
                            ),
                    )
                    .child(
                        Button::new("usage-modal-refresh")
                            .xsmall()
                            .ghost()
                            .rounded_full()
                            .icon(LucideIconName::RefreshCw)
                            .tooltip(crate::i18n::tr(lang, "Refresh", "Actualizar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_all_accounts_telemetry_force(cx);
                            })),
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
                    format!("{global_free_turns} free turns · {} tools", global_tel.total_tool_calls)
                } else {
                    format!("{global_free_turns} turnos $0 · {} tools", global_tel.total_tool_calls)
                };
                let bar_track = theme_pal.row_active;
                let plan_ratio = if global_api_usd > 0.0 {
                    (40.0 / global_api_usd).clamp(0.02, 1.0) as f32
                } else {
                    0.0
                };
                let saved_ratio = (1.0 - plan_ratio).clamp(0.0, 1.0);

                col.child(
                    v_flex()
                        .p_4()
                        .gap_3p5()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .map(|group| settings_section(group, surface, pal.hairline))
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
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
                                                .truncate()
                                                .child(peers_subtitle),
                                        ),
                                )
                                .when(global_roi > 0.0, |hdr| {
                                    hdr.child(menu_pill_badge(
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
                                .w_full()
                                .grid()
                                .grid_cols(3)
                                .gap_2p5()
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .p_3()
                                        .gap_1()
                                        .rounded(crate::theme::radius::control())
                                        .map(|metric| settings_section(metric, tile_bg, pal.hairline))
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "API value",
                                                    "Valor API",
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(format!("${global_api_usd:.2}")),
                                        )
                                        .child(div().text_size(ui_px(10.)).text_color(muted).truncate().child(
                                            format!(
                                                "{} tok · {}t",
                                                fmt_tokens(global_tokens),
                                                global_turns
                                            ),
                                        )),
                                )
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .p_3()
                                        .gap_1()
                                        .rounded(crate::theme::radius::control())
                                        .map(|metric| settings_section(metric, tile_bg, pal.hairline))
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "KV-Cache saved",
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
                                                .truncate()
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "90–95% cache discount",
                                                    "Descuento 90–95%",
                                                )),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .p_3()
                                        .gap_1()
                                        .rounded(crate::theme::radius::control())
                                        .map(|metric| settings_section(metric, tile_bg, pal.hairline))
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "Net savings",
                                                    "Ahorro neto",
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(gpui::rgb_to_hsla(green_col))
                                                .child(format!("+${global_net_saved_usd:.2}")),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .truncate()
                                                .child(net_footer),
                                        ),
                                ),
                        )
                        .when(global_api_usd > 0.0, |card| {
                            card.child(
                                v_flex()
                                    .w_full()
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .h(ui_px(7.))
                                            .rounded_full()
                                            .overflow_hidden()
                                            .bg(bar_track)
                                            .gap(px(2.))
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(gpui::relative(plan_ratio))
                                                    .bg(amber_col),
                                            )
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(gpui::relative(saved_ratio))
                                                    .bg(green_col),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .justify_between()
                                            .text_size(ui_px(10.5))
                                            .text_color(muted)
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(status_dot(amber_col))
                                                    .child(crate::i18n::tr(
                                                        lang,
                                                        "Plans baseline ($40/mo)",
                                                        "Base planes ($40/mes)",
                                                    )),
                                            )
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(status_dot(green_col))
                                                    .child(format!(
                                                        "{} {:.0}%",
                                                        crate::i18n::tr(lang, "Saved", "Ahorrado"),
                                                        saved_ratio * 100.0
                                                    )),
                                            ),
                                    ),
                            )
                        }),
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
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .pt_1()
                        .child(
                            Button::new("usage-modal-sanitize")
                                .xsmall()
                                .ghost()
                                .label(crate::i18n::tr(
                                    lang,
                                    "Recalculate usage history",
                                    "Recalcular historial de uso",
                                ))
                                .tooltip(crate::i18n::tr(
                                    lang,
                                    "Recalculate usage_stats.json from local event history",
                                    "Recalcula usage_stats.json desde el historial local de eventos",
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
                )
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
        let cache_lbl = format!(
            "{:.0}% {}",
            breakdown.cache_hit_pct,
            crate::i18n::tr(lang, "cache", "caché")
        );

        let in_col = if theme_pal.monochrome {
            theme_pal.primary
        } else if is_dark {
            rgb(0x38bdf8)
        } else {
            rgb(0x0284c7)
        };
        let out_col = theme_pal.warn;
        let cache_col = theme_pal.ok;
        let think_col = theme_pal.primary;
        let total_tok_f = breakdown.total_tokens.max(1) as f32;
        let in_share = (breakdown.input_tokens as f32 / total_tok_f).clamp(0.0, 1.0);
        let out_share = (breakdown.output_tokens as f32 / total_tok_f).clamp(0.0, 1.0);
        let cache_share = (breakdown.cache_tokens as f32 / total_tok_f).clamp(0.0, 1.0);
        let think_share = (breakdown.thinking_tokens as f32 / total_tok_f).clamp(0.0, 1.0);

        let stat_legend = |dot_col: gpui::Rgba, lbl: &'static str, val: String| {
            h_flex()
                .items_center()
                .gap_1p5()
                .child(status_dot(dot_col))
                .child(div().text_size(ui_px(11.)).text_color(muted).child(lbl))
                .child(
                    div()
                        .text_size(ui_px(11.))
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
                        settings_segmented_shell(is_dark).p(px(2.)).children(
                            scopes.into_iter().enumerate().map(|(ix, (s, label))| {
                                let active = scope == s;
                                settings_segment(
                                    ("usage-breakdown-scope", ix),
                                    active,
                                    label,
                                    is_dark,
                                    fg,
                                    muted,
                                )
                                .h(ui_px(22.))
                                .px(ui_px(9.))
                                .text_size(ui_px(11.))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.usage_breakdown_scope = s;
                                    cx.notify();
                                }))
                                .child(label)
                            }),
                        ),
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
                    .map(|group| settings_section(group, surface, pal.hairline))
                    // Hero tokens + ~$API + cache hit % + strip In/Out/Cache
                    .child(
                        v_flex()
                            .w_full()
                            .p_2p5()
                            .gap_2()
                            .rounded(crate::theme::radius::control())
                            .map(|metric| settings_section(metric, tile_bg, pal.hairline))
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
                                        div()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .child(format!("{api_badge_label} · {cache_lbl}")),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .h(ui_px(7.))
                                    .rounded_full()
                                    .overflow_hidden()
                                    .bg(bar_track)
                                    .gap(px(1.))
                                    .when(breakdown.input_tokens > 0, |bar| {
                                        bar.child(div().h_full().w(gpui::relative(in_share)).bg(in_col))
                                    })
                                    .when(breakdown.output_tokens > 0, |bar| {
                                        bar.child(div().h_full().w(gpui::relative(out_share)).bg(out_col))
                                    })
                                    .when(breakdown.cache_tokens > 0, |bar| {
                                        bar.child(div().h_full().w(gpui::relative(cache_share)).bg(cache_col))
                                    })
                                    .when(breakdown.thinking_tokens > 0, |bar| {
                                        bar.child(div().h_full().w(gpui::relative(think_share)).bg(think_col))
                                    }),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_4()
                                    .flex_wrap()
                                    .child(stat_legend(
                                        in_col,
                                        crate::i18n::tr(lang, "In", "Entrada"),
                                        fmt_tokens(breakdown.input_tokens),
                                    ))
                                    .child(stat_legend(
                                        out_col,
                                        crate::i18n::tr(lang, "Out", "Salida"),
                                        fmt_tokens(breakdown.output_tokens),
                                    ))
                                    .child(stat_legend(
                                        cache_col,
                                        crate::i18n::tr(lang, "Cache", "Caché"),
                                        fmt_tokens(breakdown.cache_tokens),
                                    ))
                                    .when(breakdown.thinking_tokens > 0, |strip| {
                                        strip.child(stat_legend(
                                            think_col,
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
                                .map(|metric| settings_section(metric, tile_bg, pal.hairline))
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
                                            .map(|metric| settings_section(metric, tile_bg, pal.hairline))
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
                                                            .child(
                                                                div()
                                                                    .text_size(ui_px(10.5))
                                                                    .text_color(muted)
                                                                    .child(if row.is_free {
                                                                        "$0".to_string()
                                                                    } else {
                                                                        format!("~${:.2}", row.api_usd)
                                                                    }),
                                                            ),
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
                            .map(|group| settings_section(group, surface, pal.hairline))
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
