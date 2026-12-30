// cockpit-size: La vista estadística comparte la agregación por periodo con las gráficas y etiquetas de cada fila.
//! Sección de tendencias por período, eficiencia, telemetría de calidad y gasto por proyecto/modelo.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_usage_stats_section(
        &self,
        period_summary: &accounts::UsagePeriodSummary,
        persisted_total: u64,
        persisted_cost: f64,
        persisted_usage_snap: &HashMap<String, accounts::PersistedModelUsage>,
        is_dark: bool,
        card_bg: gpui::Hsla,
        border: gpui::Hsla,
        muted: gpui::Hsla,
        green_col: gpui::Rgba,
        amber_col: gpui::Rgba,
        sky_col: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let _ = (
            persisted_total,
            persisted_cost,
            persisted_usage_snap,
            card_bg,
            border,
            green_col,
            amber_col,
            sky_col,
        );
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let surface = modal_surface_bg(is_dark);
        let tile_bg = modal_tile_bg(is_dark);
        let red_col = theme_pal.err;
        let lang = self.ui_language;
        let is_en = lang == crate::i18n::UiLanguage::En;

        let bug_total = self.bug_logs.len();
        let bugs_per_100 = if period_summary.turns > 0 {
            (bug_total as f32 / period_summary.turns as f32) * 100.0
        } else {
            0.0
        };
        let p50_txt = if period_summary.p50_latency_ms > 0 {
            format!("{:.1}s", period_summary.p50_latency_ms as f64 / 1000.0)
        } else {
            "—".into()
        };
        let p95_txt = if period_summary.p95_latency_ms > 0 {
            format!("{:.1}s", period_summary.p95_latency_ms as f64 / 1000.0)
        } else {
            "—".into()
        };
        let tel_summary = {
            let now_bucket = chrono::Utc::now().timestamp() / 30;
            let key = (
                self.telemetry_events.len(),
                self.eval_cases.len(),
                self.usage_period,
                now_bucket,
            );
            thread_local! {
                static TEL_SUMMARY_CACHE: std::cell::RefCell<
                    Option<(
                        (usize, usize, accounts::UsagePeriod, i64),
                        orchestrator_runtime::telemetry::TelemetrySummary,
                    )>,
                > = const { std::cell::RefCell::new(None) };
            }
            TEL_SUMMARY_CACHE.with(|cell| {
                if let Some((cached_key, cached)) = cell.borrow().as_ref()
                    && *cached_key == key
                {
                    return cached.clone();
                }
                let built = orchestrator_runtime::telemetry::summarize(
                    &self.telemetry_events,
                    &self.eval_cases,
                    self.usage_period.cutoff_utc(now_bucket * 30),
                );
                *cell.borrow_mut() = Some((key, built.clone()));
                built
            })
        };
        let diff_acc_txt = tel_summary
            .diff_acceptance_pct
            .map(|p| {
                format!(
                    "{p:.0}% ({}/{})",
                    tel_summary.diff_accepted,
                    tel_summary.diff_accepted + tel_summary.diff_rejected
                )
            })
            .unwrap_or_else(|| "—".into());
        let ttft_txt = tel_summary
            .avg_ttft_ms
            .map(|ms| {
                if ms >= 1000 {
                    format!("{:.1}s", ms as f64 / 1000.0)
                } else {
                    format!("{ms}ms")
                }
            })
            .unwrap_or_else(|| "—".into());

        let period_label = |p: accounts::UsagePeriod| -> &'static str {
            match p {
                accounts::UsagePeriod::Hour => crate::i18n::tr(lang, "1h", "1h"),
                accounts::UsagePeriod::Day => crate::i18n::tr(lang, "24h", "24h"),
                accounts::UsagePeriod::Month => crate::i18n::tr(lang, "30d", "30d"),
                accounts::UsagePeriod::Year => crate::i18n::tr(lang, "1y", "1a"),
                accounts::UsagePeriod::All => crate::i18n::tr(lang, "All", "Todo"),
            }
        };

        let export_report = if is_en {
            format!(
                "### Cockpit · Statistics ({})\n- API equiv. value: **${:.2}** ({} tok · {} turns)\n- Prorated plans: **${:.2}** · Net savings: **+${:.2}** ({:.1}x ROI)\n- Cost/accepted task: **${:.3}** · Pass@1: **{:.0}%** · Accepted diffs: **{}**\n- KV Cache: **{:.0}%** · $0 turns: **{}** · p50/p95 latency: **{} / {}** · Avg TTFT: **{}**\n- Tool failures: **{:.0}%** ({}/{}) · Burn anomalies: **{}** · Evals: **{}** · Silent: **{}** · Crashes: **{}** · /goal: **{}** · Bugs: **{}** ({:.1}/100t)",
                period_label(self.usage_period),
                period_summary.api_equivalent_usd,
                fmt_tokens(period_summary.total_tokens),
                period_summary.turns,
                period_summary.prorated_sub_usd,
                period_summary.saved_usd,
                period_summary.roi_multiplier,
                period_summary.cost_per_accepted_usd,
                period_summary.pass_at_1_pct,
                diff_acc_txt,
                period_summary.cache_hit_pct,
                period_summary.free_turns,
                p50_txt,
                p95_txt,
                ttft_txt,
                tel_summary.tool_failure_pct,
                tel_summary.failed_tool_calls,
                tel_summary.total_tool_calls,
                tel_summary.burn_anomalies,
                tel_summary.eval_cases_count,
                tel_summary.silent_failures,
                tel_summary.session_crashes,
                tel_summary.long_run_events,
                bug_total,
                bugs_per_100,
            )
        } else {
            format!(
                "### Cockpit · Estadísticas ({})\n- Valor equiv. API: **${:.2}** ({} tok · {} turnos)\n- Planes prorrateados: **${:.2}** · Ahorro neto: **+${:.2}** ({:.1}x ROI)\n- Costo/tarea aceptada: **${:.3}** · Pass@1: **{:.0}%** · Diffs aceptados: **{}**\n- Caché KV: **{:.0}%** · Turnos $0: **{}** · Latencia p50/p95: **{} / {}** · TTFT medio: **{}**\n- Fallos de tools: **{:.0}%** ({}/{}) · Anomalías quema: **{}** · Evals: **{}** · Silenciosos: **{}** · Crashes: **{}** · /goal: **{}** · Bugs: **{}** ({:.1}/100t)",
                self.usage_period.label_es(),
                period_summary.api_equivalent_usd,
                fmt_tokens(period_summary.total_tokens),
                period_summary.turns,
                period_summary.prorated_sub_usd,
                period_summary.saved_usd,
                period_summary.roi_multiplier,
                period_summary.cost_per_accepted_usd,
                period_summary.pass_at_1_pct,
                diff_acc_txt,
                period_summary.cache_hit_pct,
                period_summary.free_turns,
                p50_txt,
                p95_txt,
                ttft_txt,
                tel_summary.tool_failure_pct,
                tel_summary.failed_tool_calls,
                tel_summary.total_tool_calls,
                tel_summary.burn_anomalies,
                tel_summary.eval_cases_count,
                tel_summary.silent_failures,
                tel_summary.session_crashes,
                tel_summary.long_run_events,
                bug_total,
                bugs_per_100,
            )
        };

        let bar_track = theme_pal.row_active;
        let cache_ratio = (period_summary.cache_hit_pct / 100.0).clamp(0.0, 1.0) as f32;
        let tool_ok_pct = if tel_summary.total_tool_calls > 0 {
            (100.0 - tel_summary.tool_failure_pct).clamp(0.0, 100.0)
        } else {
            100.0
        };
        let tool_ok_ratio = (tool_ok_pct / 100.0) as f32;
        let period_saved_ratio = if period_summary.api_equivalent_usd > 0.0 {
            (period_summary.saved_usd / period_summary.api_equivalent_usd).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let max_proj_cost = period_summary
            .by_project
            .iter()
            .take(5)
            .map(|p| p.api_cost_usd)
            .fold(0.0_f64, f64::max)
            .max(0.001);
        let max_model_cost = period_summary
            .by_model
            .iter()
            .take(8)
            .map(|m| m.api_cost_usd)
            .fold(0.0_f64, f64::max)
            .max(0.001);

        let progress_bar = |ratio: f32, fill: gpui::Rgba| {
            div()
                .w_full()
                .h(ui_px(5.))
                .rounded_full()
                .overflow_hidden()
                .bg(bar_track)
                .child(div().h_full().w(gpui::relative(ratio.clamp(0.0, 1.0))).rounded_full().bg(fill))
        };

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
                    .flex_wrap()
                    .gap_2()
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(modal_section_label(
                                crate::i18n::tr(lang, "PERIOD TRENDS", "TENDENCIAS DEL PERÍODO"),
                                muted,
                            ))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Efficiency & breakdown",
                                        "Eficiencia y desglose",
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                settings_segmented_shell(is_dark).p(px(2.)).children(
                                    [
                                        accounts::UsagePeriod::Hour,
                                        accounts::UsagePeriod::Day,
                                        accounts::UsagePeriod::Month,
                                        accounts::UsagePeriod::Year,
                                        accounts::UsagePeriod::All,
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(ix, p)| {
                                        let active = self.usage_period == p;
                                        let lbl = period_label(p);
                                        settings_segment(
                                            ("usage-period-btn", ix),
                                            active,
                                            lbl,
                                            is_dark,
                                            fg,
                                            muted,
                                        )
                                        .h(ui_px(24.))
                                        .px(ui_px(10.))
                                        .text_size(ui_px(11.))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.usage_period = p;
                                            cx.notify();
                                        }))
                                        .child(lbl)
                                    }),
                                ),
                            )
                            .child(
                                Clipboard::new("copy-cockpit-stats-report")
                                    .xsmall()
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Copy Markdown report",
                                        "Copiar reporte en Markdown",
                                    ))
                                    .value(export_report),
                            ),
                    ),
            )
            // Row 1: 3 clean visual KPI cards with progress bars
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
                            .gap_1p5()
                            .rounded(crate::theme::radius::control())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .text_color(muted)
                                            .truncate()
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Period savings",
                                                "Ahorro del período",
                                            )),
                                    )
                                    .when(period_summary.roi_multiplier >= 1.0, |r| {
                                        r.child(
                                            div()
                                                .text_size(ui_px(10.))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(gpui::rgb_to_hsla(theme_pal.ok))
                                                .child(format!("{:.0}x", period_summary.roi_multiplier)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(format!("+${:.2}", period_summary.saved_usd)),
                            )
                            .child(progress_bar(period_saved_ratio, theme_pal.ok))
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .truncate()
                                    .child(format!(
                                        "API ${:.2} · {} ${:.2}",
                                        period_summary.api_equivalent_usd,
                                        crate::i18n::tr(lang, "Plans", "Planes"),
                                        period_summary.prorated_sub_usd,
                                    )),
                            ),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .p_3()
                            .gap_1p5()
                            .rounded(crate::theme::radius::control())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .truncate()
                                    .child(crate::i18n::tr(lang, "KV Cache hit", "Caché KV")),
                            )
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if period_summary.cache_drop_alert {
                                        gpui::rgb_to_hsla(red_col)
                                    } else {
                                        fg
                                    })
                                    .child(format!("{:.0}%", period_summary.cache_hit_pct)),
                            )
                            .child(progress_bar(
                                cache_ratio,
                                if period_summary.cache_drop_alert {
                                    red_col
                                } else {
                                    theme_pal.ok
                                },
                            ))
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .truncate()
                                    .child(format!(
                                        "+${:.2} {}",
                                        period_summary.cache_saved_usd,
                                        crate::i18n::tr(lang, "saved", "ahorrados"),
                                    )),
                            ),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .p_3()
                            .gap_1p5()
                            .rounded(crate::theme::radius::control())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .truncate()
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Tools health",
                                        "Salud de tools",
                                    )),
                            )
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if tel_summary.tool_failure_pct > 15.0 {
                                        gpui::rgb_to_hsla(red_col)
                                    } else {
                                        fg
                                    })
                                    .child(format!("{tool_ok_pct:.0}%")),
                            )
                            .child(progress_bar(
                                tool_ok_ratio,
                                if tel_summary.tool_failure_pct > 15.0 {
                                    red_col
                                } else {
                                    theme_pal.ok
                                },
                            ))
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .truncate()
                                    .child(format!(
                                        "{}/{} {}",
                                        tel_summary.failed_tool_calls,
                                        tel_summary.total_tool_calls,
                                        crate::i18n::tr(lang, "errors", "fallos"),
                                    )),
                            ),
                    ),
            )
            // Row 2: Compact secondary metrics strip
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(3)
                    .gap_2p5()
                    .child(
                        v_flex()
                            .min_w_0()
                            .px_3()
                            .py_2()
                            .gap_0p5()
                            .rounded(crate::theme::radius::control())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .child(crate::i18n::tr(lang, "Latency · TTFT", "Latencia · TTFT")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .truncate()
                                    .child(format!("p50 {p50_txt} · {ttft_txt}")),
                            ),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .px_3()
                            .py_2()
                            .gap_0p5()
                            .rounded(crate::theme::radius::control())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .child(crate::i18n::tr(lang, "Cost / task", "Costo / tarea")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .truncate()
                                    .child(format!(
                                        "${:.2} · {}t $0",
                                        period_summary.cost_per_accepted_usd,
                                        period_summary.free_turns,
                                    )),
                            ),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .px_3()
                            .py_2()
                            .gap_0p5()
                            .rounded(crate::theme::radius::control())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .child(crate::i18n::tr(lang, "Diffs · Bugs", "Diffs · Bugs")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .truncate()
                                    .child(format!("{diff_acc_txt} · {bug_total} bugs")),
                            ),
                    ),
            )
            // Visual horizontal bar chart: Spend by Project
            .when(!period_summary.by_project.is_empty(), |col| {
                col.child(
                    v_flex()
                        .gap_1p5()
                        .child(modal_section_label(
                            crate::i18n::tr(lang, "SPEND BY PROJECT", "GASTO POR PROYECTO"),
                            muted,
                        ))
                        .children(period_summary.by_project.iter().take(5).map(|p| {
                            let ratio = (p.api_cost_usd / max_proj_cost).clamp(0.03, 1.0) as f32;
                            v_flex()
                                .px_3()
                                .py_2()
                                .gap_1p5()
                                .rounded(crate::theme::radius::control())
                                .bg(tile_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(fg)
                                                .truncate()
                                                .child(p.project.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(format!(
                                                    "{} tok · {}t",
                                                    fmt_tokens(p.tokens),
                                                    p.turns
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(format!("~${:.2}", p.api_cost_usd)),
                                        ),
                                )
                                .child(progress_bar(ratio, theme_pal.primary))
                        })),
                )
            })
            // Visual horizontal bar chart: Spend by Model
            .when(!period_summary.by_model.is_empty(), |col| {
                col.child(
                    v_flex()
                        .gap_1p5()
                        .child(modal_section_label(
                            crate::i18n::tr(lang, "SPEND BY MODEL", "GASTO POR MODELO"),
                            muted,
                        ))
                        .children(period_summary.by_model.iter().take(8).map(|r| {
                            let (row_kind, _) = parse_model_key(&r.model_key);
                            let ratio = (r.api_cost_usd / max_model_cost).clamp(0.03, 1.0) as f32;
                            let bar_col = if theme_pal.monochrome {
                                theme_pal.primary
                            } else if let Some(kind) = row_kind {
                                kind_accent(kind, is_dark)
                            } else {
                                theme_pal.primary
                            };
                            v_flex()
                                .px_3()
                                .py_2()
                                .gap_1p5()
                                .rounded(crate::theme::radius::control())
                                .bg(tile_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_1p5()
                                                .when_some(row_kind, |row_el, kind| {
                                                    row_el.child(crate::usage_ring::provider_mark(
                                                        kind, bar_col, 12.5,
                                                    ))
                                                })
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(fg)
                                                        .truncate()
                                                        .child(r.model_key.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(format!(
                                                    "{} tok · {}t",
                                                    fmt_tokens(r.tokens),
                                                    r.turns
                                                )),
                                        )
                                        .child(if r.is_free {
                                            div()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(format!("$0 · ${:.2}", r.api_cost_usd))
                                                .into_any_element()
                                        } else {
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(format!("~${:.2}", r.api_cost_usd))
                                                .into_any_element()
                                        }),
                                )
                                .child(progress_bar(ratio, bar_col))
                        })),
                )
            })
    }
}
