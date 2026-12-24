//! Sección de comparativa real de modelos, matriz de subagentes y ejecución de benchmarks.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_usage_bench_section(
        &self,
        _is_dark: bool,
        card_bg: gpui::Hsla,
        track_bg: gpui::Hsla,
        border: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let _ = (card_bg, track_bg, border);
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let surface = modal_surface_bg(is_dark);
        let tile_bg = modal_tile_bg(is_dark);
        let lang = self.ui_language;
                let sub_matrix = router::recommend_subagent_matrix(
                    &self.account_telemetry,
                    &self.benchmarks,
                    &self.discovered_models,
                );
                let mut bench_rows: Vec<router::ModelBenchmarkEntry> =
                    self.benchmarks.entries.values()
                        .filter(|entry| entry.measured_runs > 0)
                        .cloned()
                        .collect();
                bench_rows.sort_by(|a, b| {
                    b.is_empirical
                        .cmp(&a.is_empirical)
                        .then_with(|| {
                            b.pass_rate_pct()
                                .partial_cmp(&a.pass_rate_pct())
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .then_with(|| {
                            let la = if a.avg_latency_ms == 0 { u64::MAX } else { a.avg_latency_ms };
                            let lb = if b.avg_latency_ms == 0 { u64::MAX } else { b.avg_latency_ms };
                            la.cmp(&lb)
                        })
                });
                let bench_notice = self.bench_notice.clone().unwrap_or_else(|| {
                    crate::i18n::tr(
                        lang,
                        "Real results update automatically with each chat and when running the live comparison.",
                        "Los resultados reales se actualizan automáticamente en cada chat y al ejecutar la comparativa en vivo.",
                    )
                    .into()
                });

                v_flex()
                    .w_full()
                    .p_3p5()
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(modal_section_label(crate::i18n::tr(lang, "BENCHMARKS & ROUTER", "BENCHMARKS Y ROUTER"), muted))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(Icon::new(LucideIconName::Sparkles).size(ui_px(13.)).text_color(muted))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(crate::i18n::tr(lang, "Real Comparison & Recommendations", "Comparativa Real y recomendaciones")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .child(bench_notice),
                                    ),
                            )
                            .child(
                                Button::new("run-live-bench-btn")
                                    .xsmall()
                                    .primary()
                                    .icon(LucideIconName::Zap)
                                    .label(if self.bench_running {
                                        crate::i18n::tr(lang, "Testing models…", "Probando modelos…")
                                    } else {
                                        crate::i18n::tr(lang, "Run live comparison", "Ejecutar comparativa real")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.run_benchmark_async(cx);
                                    })),
                            ),
                    )
                    .child(
                        v_flex()
                            .w_full()
                            .gap_1p5()
                            .child(modal_section_label(crate::i18n::tr(lang, "RECOMMENDED SUBAGENTS BY TASK", "SUBAGENTES RECOMENDADOS POR TAREA"), muted))
                            .children(sub_matrix.into_iter().enumerate().map(|(ix, rec)| {
                                let rec_kind = match rec.engine {
                                    "claude" => AgentKind::ClaudeCode,
                                    "codex" => AgentKind::CodexCli,
                                    "agy" => AgentKind::Antigravity,
                                    _ => AgentKind::OpenCode,
                                };
                                let rec_hint = format!("{} {}", rec.model, rec.label);
                                let rec_brand = if theme_pal.monochrome {
                                    theme_pal.primary
                                } else {
                                    crate::usage_ring::brand_accent_for_model(
                                        rec_kind,
                                        &rec_hint,
                                        is_dark,
                                    )
                                };
                                h_flex()
                                    .id(("sub-rec", ix))
                                    .w_full()
                                    .px_2p5()
                                    .py_2()
                                    .rounded(crate::theme::radius::control())
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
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
                                                    .child(rec.role),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.5))
                                                    .text_color(muted)
                                                    .child(rec.why),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .flex_shrink_0()
                                            .px_2p5()
                                            .py(ui_px(3.))
                                            .gap_1p5()
                                            .items_center()
                                            .rounded_full()
                                            .bg(pal.pill_active_bg)
                                            .border_1()
                                            .border_color(pal.hairline)
                                            .child(crate::usage_ring::provider_mark_for_model(
                                                rec_kind,
                                                &rec_hint,
                                                rec_brand,
                                                12.5,
                                            ))
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.5))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(fg)
                                                    .child(format!("{} · {}", rec.engine.to_uppercase(), rec.label)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.))
                                                    .text_color(muted)
                                                    .child(router::quota_label(rec.engine_remaining_pct)),
                                            ),
                                    )
                            })),
                    )
                    .when(!self.bench_outcomes.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_1()
                                .child(modal_section_label(crate::i18n::tr(lang, "LATEST LIVE COMPARISON", "ÚLTIMA COMPARATIVA EN VIVO"), muted))
                                .children(self.bench_outcomes.iter().enumerate().map(|(ix, o)| {
                                    h_flex()
                                        .id(("bench-last", ix))
                                        .w_full()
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
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_1p5()
                                                .child(status_dot(if o.passed { theme_pal.ok } else { theme_pal.err }))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_xs()
                                                        .text_color(fg)
                                                        .child(format!(
                                                            "{} · {} ({})",
                                                            o.engine,
                                                            o.label,
                                                            if o.passed { "PASS" } else { "FAIL" }
                                                        )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(if o.passed { theme_pal.ok } else { theme_pal.err })
                                                .child(format!(
                                                    "{}ms · {} tok · {:.0}%",
                                                    o.latency_ms, o.total_tokens, o.score_pct
                                                )),
                                        )
                                })),
                        )
                    })
                    .when(!bench_rows.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_1()
                                .child(modal_section_label(crate::i18n::tr(lang, "EMPIRICAL HISTORY BY MODEL", "HISTORIAL EMPÍRICO POR MODELO"), muted))
                                .children(bench_rows.into_iter().take(12).enumerate().map(|(ix, b)| {
                                    h_flex()
                                        .id(("bench-hist", ix))
                                        .w_full()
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
                                                .child(format!(
                                                    "{} · {} [{}]",
                                                    kind_short(b.kind),
                                                    b.label,
                                                    b.cost_tier.tag()
                                                )),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(format!(
                                                    "{}/{} ok · {} ms · {} tok",
                                                    b.pass_runs,
                                                    b.measured_runs,
                                                    b.avg_latency_ms,
                                                    b.avg_tokens
                                                )),
                                        )
                                })),
                        )
                    })
    }
}
