//! Sección de estadísticas por período, costo API equivalente, bugs y ahorro de caché.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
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
        let _ = (persisted_total, persisted_cost, persisted_usage_snap, card_bg, border, sky_col);
                let pal = floating_palette(is_dark);
                let theme_pal = crate::theme::current_palette();
                let fg = cx.theme().foreground;
                let surface = modal_surface_bg(is_dark);
                let tile_bg = modal_tile_bg(is_dark);
                let row_hover = pal.row_hover;
                let red_col = theme_pal.err;
                let _ = (green_col, amber_col);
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
                let tel_summary = orchestrator_runtime::telemetry::summarize(
                    &self.telemetry_events,
                    &self.eval_cases,
                    self.usage_period.cutoff_utc(chrono::Utc::now().timestamp()),
                );
                let diff_acc_txt = tel_summary
                    .diff_acceptance_pct
                    .map(|p| format!("{p:.0}% ({}/{})", tel_summary.diff_accepted, tel_summary.diff_accepted + tel_summary.diff_rejected))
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
                let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
                let period_label = |p: accounts::UsagePeriod| -> &'static str {
                    match p {
                        accounts::UsagePeriod::Hour => crate::i18n::t("1h", "1h"),
                        accounts::UsagePeriod::Day => crate::i18n::t("24h", "24h"),
                        accounts::UsagePeriod::Month => crate::i18n::t("30d", "30d"),
                        accounts::UsagePeriod::Year => crate::i18n::t("1y", "1a"),
                        accounts::UsagePeriod::All => crate::i18n::t("All", "Todo"),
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
                v_flex()
                    .p_3p5()
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .child(modal_section_label(crate::i18n::t("PERFORMANCE & COST", "RENDIMIENTO Y COSTO"), muted))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::t("Cockpit vs API / 1 engine", "Cockpit vs API / 1 motor")),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .p(ui_px(2.))
                                            .gap(ui_px(2.))
                                            .rounded(crate::theme::radius::control())
                                            .bg(pal.pill_bg)
                                            .border_1()
                                            .border_color(pal.hairline)
                                            .children(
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
                                                    div()
                                                        .id(("usage-period-btn", ix))
                                                        .px_2()
                                                        .py(ui_px(3.))
                                                        .rounded(crate::theme::radius::compact())
                                                        .cursor_pointer()
                                                        .text_size(ui_px(11.))
                                                        .when(active, |d| {
                                                            d.bg(pal.pill_active_bg)
                                                                .text_color(fg)
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        })
                                                        .when(!active, |d| {
                                                            d.text_color(muted)
                                                                .hover(move |s| s.bg(row_hover).text_color(fg))
                                                        })
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.usage_period = p;
                                                            cx.notify();
                                                        }))
                                                        .child(period_label(p))
                                                }),
                                            ),
                                    )
                                    .child(
                                        Clipboard::new("copy-cockpit-stats-report")
                                            .xsmall()
                                            .tooltip(crate::i18n::t("Copy comparison report in Markdown", "Copiar reporte comparativo en Markdown"))
                                            .value(export_report),
                                    ),
                            ),
                    )
                    // Row 1: Financial & Efficiency KPIs
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(140.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("API-equivalent value", "Valor a precio API")))
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(format!("${:.2}", period_summary.api_equivalent_usd)),
                                    )
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(format!(
                                        "{} tok · {}t",
                                        fmt_tokens(period_summary.total_tokens),
                                        period_summary.turns
                                    ))),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(140.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("Your plans (prorated)", "Tus planes (prorrateado)")))
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(format!("${:.2}", period_summary.prorated_sub_usd)),
                                    )
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("Pro $20 + Plus $20/mo", "Pro $20 + Plus $20/mes"))),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(150.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("Net savings + ROI", "Ahorro neto + ROI")))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(format!("+${:.2}", period_summary.saved_usd)),
                                            )
                                            .child(menu_pill_badge(
                                                format!("{:.1}x", period_summary.roi_multiplier),
                                                period_summary.roi_multiplier >= 1.0,
                                                true,
                                                is_dark,
                                                fg,
                                                muted,
                                            )),
                                    )
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(if is_en {
                                        format!(
                                            "{} $0 turns · vs Ultra +${:.2}",
                                            period_summary.free_turns,
                                            (self.usage_period.prorated_plan_cost(200.0) - period_summary.prorated_sub_usd).max(0.0)
                                        )
                                    } else {
                                        format!(
                                            "{} turnos $0 · vs Ultra +${:.2}",
                                            period_summary.free_turns,
                                            (self.usage_period.prorated_plan_cost(200.0) - period_summary.prorated_sub_usd).max(0.0)
                                        )
                                    })),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(140.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("Cost / accepted task", "Costo / tarea aceptada")))
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(format!("${:.3}", period_summary.cost_per_accepted_usd)),
                                    )
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(format!(
                                        "Pass@1 {:.0}% · {} /undo",
                                        period_summary.pass_at_1_pct, period_summary.undone_turns
                                    ))),
                            ),
                    )
                    // Row 2: Quality, Bugs, Cache & Latency KPIs
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(150.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("KV Cache Hit Rate", "Aciertos de caché KV")))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(status_dot(if period_summary.cache_drop_alert { red_col } else { theme_pal.ok }))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(if period_summary.cache_drop_alert { gpui::rgb_to_hsla(red_col) } else { fg })
                                                    .child(format!(
                                                        "{:.0}% · +${:.2}{}",
                                                        period_summary.cache_hit_pct,
                                                        period_summary.cache_saved_usd,
                                                        if period_summary.cache_drop_alert {
                                                            crate::i18n::t(" · Drop", " · Caída")
                                                        } else {
                                                            ""
                                                        }
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(150.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("p50 / p95 latency · TTFT", "Latencia p50 / p95 · TTFT")))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(format!("{p50_txt} / {p95_txt} · {ttft_txt}")),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(150.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("Recorded bugs", "Bugs registrados")))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(status_dot(if bug_total > 0 { theme_pal.warn } else { theme_pal.ok }))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(format!("{bug_total} ({bugs_per_100:.1}/100t)")),
                                            ),
                                    ),
                            ),
                    )
                    // Row 3: Deep Product Telemetry (Diff Acceptance, Tool Failures, Anomalies, Evals)
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(140.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("Diff acceptance", "Aceptación de diffs")))
                                    .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg).child(diff_acc_txt)),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(140.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("Tool/MCP failures", "Fallos de tools/MCP")))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(status_dot(if tel_summary.tool_failure_pct > 15.0 { red_col } else { theme_pal.ok }))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(if tel_summary.tool_failure_pct > 15.0 { gpui::rgb_to_hsla(red_col) } else { fg })
                                                    .child(format!("{:.0}% ({}/{})", tel_summary.tool_failure_pct, tel_summary.failed_tool_calls, tel_summary.total_tool_calls)),
                                            ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(ui_px(140.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("Anomalies / Evals", "Anomalías / Evals")))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(status_dot(if tel_summary.burn_anomalies > 0 { theme_pal.warn } else { theme_pal.ok }))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(if is_en {
                                                        format!("{} burn · {} evals", tel_summary.burn_anomalies, tel_summary.eval_cases_count)
                                                    } else {
                                                        format!("{} quema · {} evals", tel_summary.burn_anomalies, tel_summary.eval_cases_count)
                                                    }),
                                            ),
                                    ),
                            ),
                    )
                    .when(!tel_summary.product_insights.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .p_2p5()
                                .gap_1()
                                .rounded(crate::theme::radius::control())
                                .bg(tile_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                .child(modal_section_label(crate::i18n::t("TELEMETRY TO IMPROVE COCKPIT", "TELEMETRÍA PARA MEJORAR COCKPIT"), muted))
                                .children(tel_summary.product_insights.into_iter().map(|ins| {
                                    div().text_size(ui_px(11.)).text_color(muted).whitespace_normal().child(format!("• {ins}"))
                                })),
                        )
                    })
                    .when(!period_summary.by_project.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .gap_1()
                                .child(modal_section_label(crate::i18n::t("SPEND BY PROJECT", "GASTO POR PROYECTO"), muted))
                                .children(period_summary.by_project.iter().take(4).map(|p| {
                                    h_flex()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(crate::theme::radius::control())
                                        .bg(tile_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .child(div().flex_1().min_w_0().text_xs().text_color(fg).truncate().child(p.project.clone()))
                                        .child(div().text_size(ui_px(10.5)).text_color(muted).child(format!("{} tok · {}t", fmt_tokens(p.tokens), p.turns)))
                                        .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg).child(format!("~${:.2} API", p.api_cost_usd)))
                                })),
                        )
                    })
                    .when(!period_summary.by_model.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .gap_1()
                                .child(modal_section_label(crate::i18n::t("SPEND BY MODEL", "GASTO POR MODELO"), muted))
                                .children(period_summary.by_model.iter().take(8).map(|r| {
                                    h_flex()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(crate::theme::radius::control())
                                        .bg(tile_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_xs()
                                                .text_color(fg)
                                                .truncate()
                                                .child(r.model_key.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(format!("{} tok · {}t", fmt_tokens(r.tokens), r.turns)),
                                        )
                                        .child(if r.is_free {
                                            menu_pill_badge(
                                                format!("$0 · val ${:.2}", r.api_cost_usd),
                                                true,
                                                true,
                                                is_dark,
                                                fg,
                                                muted,
                                            )
                                            .into_any_element()
                                        } else {
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(format!("~${:.2} API", r.api_cost_usd))
                                                .into_any_element()
                                        })
                                })),
                        )
                    })
                    .child(
                        v_flex()
                            .p_2p5()
                            .gap_1()
                            .rounded(crate::theme::radius::control())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(modal_section_label(crate::i18n::t("METRICS YOU CAN IMPROVE", "QUÉ MÉTRICAS PUEDES MEJORAR"), muted))
                            .children(period_summary.improvement_tips.iter().map(|tip| {
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .whitespace_normal()
                                    .child(format!("• {tip}"))
                            })),
                    )
    }
}
