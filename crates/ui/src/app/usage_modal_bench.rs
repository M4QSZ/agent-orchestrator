//! Sección de comparativa real de modelos, matriz de subagentes y ejecución de benchmarks.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_bench_subagents_tab(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tile_bg = modal_tile_bg(is_dark);
        let lang = self.ui_language;

        let sub_matrix = router::recommend_subagent_matrix(
            &self.account_telemetry,
            &self.benchmarks,
            &self.discovered_models,
        );

        v_flex()
            .w_full()
            .p_3()
            .gap_2()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .map(|group| settings_section(group, tile_bg, pal.hairline))
            .child(modal_section_label(
                crate::i18n::tr(lang, "SUBAGENT ROUTING BY ROLE", "SUBAGENTES POR ROL"),
                muted,
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .whitespace_normal()
                    .child(crate::i18n::tr(
                        lang,
                        "Automatic per-role selection combining live quotas, cost tier, and measured speed.",
                        "Selección automática por rol combinando cuotas en vivo, costo y rendimiento medido.",
                    )),
            )
            .child(
                v_flex().w_full().children(sub_matrix.into_iter().enumerate().map(|(ix, rec)| {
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
                        crate::usage_ring::brand_accent_for_model(rec_kind, &rec_hint, is_dark)
                    };
                    h_flex()
                        .id(("sub-rec", ix))
                        .w_full()
                        .py(ui_px(9.))
                        .when(ix > 0, |r| r.border_t_1().border_color(pal.hairline))
                        .justify_between()
                        .items_center()
                        .gap_3()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(ui_px(13.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(rec.role),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(11.5))
                                        .text_color(muted)
                                        .truncate()
                                        .child(rec.why),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1p5()
                                .px_2p5()
                                .py(ui_px(4.))
                                .rounded_full()
                                .bg(pal.pill_bg)
                                .child(crate::usage_ring::provider_mark_for_model(
                                    rec_kind,
                                    &rec_hint,
                                    rec_brand,
                                    13.,
                                ))
                                .child(
                                    div()
                                        .text_size(ui_px(11.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(rec.label),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .text_color(muted)
                                        .child(router::quota_label(rec.engine_remaining_pct)),
                                ),
                        )
                })),
            )
    }

    pub(in crate::app) fn render_bench_live_and_ab_tab(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tile_bg = modal_tile_bg(is_dark);
        let lang = self.ui_language;

        let mut bench_rows: Vec<router::ModelBenchmarkEntry> = self
            .benchmarks
            .entries
            .values()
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
                "Measured automatically during chats or on demand.",
                "Se mide automáticamente en tus chats o al ejecutar la prueba.",
            )
            .into()
        });

        v_flex()
            .w_full()
            .gap_3p5()
            // Blind A/B + Live Suite actions in one clean card
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "BENCHMARK TOOLS", "HERRAMIENTAS DE COMPARATIVA"),
                        muted,
                    ))
                    .child(settings_row(
                        crate::i18n::tr(lang, "Blind A/B comparison", "Comparativa A/B ciega"),
                        Some(
                            crate::i18n::tr(
                                lang,
                                "Compare two models side by side without revealing their names until you vote.",
                                "Compara dos modelos cara a cara sin revelar sus nombres hasta que votes.",
                            )
                            .into(),
                        ),
                        settings_soft_button(
                            "bench-modal-open-ab",
                            crate::i18n::tr(lang, "Open A/B", "Abrir A/B"),
                            is_dark,
                            fg,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_modal = Some(ActiveModal::BlindCompare);
                            cx.notify();
                        }))
                        .into_any_element(),
                        fg,
                        muted,
                    ))
                    .child(
                        div()
                            .w_full()
                            .border_t_1()
                            .border_color(pal.hairline)
                            .child(settings_row(
                                crate::i18n::tr(lang, "Live benchmark suite", "Comparativa real en vivo"),
                                Some(bench_notice.into()),
                                Button::new("run-live-bench-btn")
                                    .small()
                                    .primary()
                                    .rounded_full()
                                    .loading(self.bench_running)
                                    .disabled(self.bench_running)
                                    .label(if self.bench_running {
                                        crate::i18n::tr(lang, "Testing…", "Probando…")
                                    } else {
                                        crate::i18n::tr(lang, "Run suite", "Ejecutar")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.run_benchmark_async(cx);
                                    }))
                                    .into_any_element(),
                                fg,
                                muted,
                            )),
                    ),
            )
            // Latest live run results
            .when(!self.bench_outcomes.is_empty(), |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .p_3()
                        .gap_1()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .map(|group| settings_section(group, tile_bg, pal.hairline))
                        .child(modal_section_label(
                            crate::i18n::tr(lang, "LATEST RUN", "ÚLTIMA EJECUCIÓN"),
                            muted,
                        ))
                        .children(self.bench_outcomes.iter().enumerate().map(|(ix, o)| {
                            h_flex()
                                .id(("bench-last", ix))
                                .w_full()
                                .py(ui_px(7.))
                                .when(ix > 0, |r| r.border_t_1().border_color(pal.hairline))
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2()
                                        .child(status_dot(if o.passed { theme_pal.ok } else { theme_pal.err }))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(ui_px(12.5))
                                                .text_color(fg)
                                                .child(format!("{} · {}", o.engine, o.label)),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(11.))
                                        .text_color(if o.passed {
                                            gpui::rgb_to_hsla(theme_pal.ok)
                                        } else {
                                            gpui::rgb_to_hsla(theme_pal.err)
                                        })
                                        .child(format!(
                                            "{}ms · {} tok · {:.0}%",
                                            o.latency_ms, o.total_tokens, o.score_pct
                                        )),
                                )
                        })),
                )
            })
            // Empirical history table
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "EMPIRICAL HISTORY", "HISTORIAL EMPÍRICO"),
                        muted,
                    ))
                    .when(bench_rows.is_empty(), |sec| {
                        sec.child(
                            div()
                                .py_4()
                                .text_xs()
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "No empirical runs yet. Use Cockpit normally or click Run suite above.",
                                    "Sin mediciones empíricas todavía. Usa Cockpit normalmente o pulsa Ejecutar arriba.",
                                )),
                        )
                    })
                    .children(bench_rows.into_iter().take(12).enumerate().map(|(ix, b)| {
                        h_flex()
                            .id(("bench-hist", ix))
                            .w_full()
                            .py(ui_px(7.))
                            .when(ix > 0, |r| r.border_t_1().border_color(pal.hairline))
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(12.5))
                                    .text_color(fg)
                                    .child(format!("{} · {}", kind_short(b.kind), b.label)),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .child(format!(
                                                "{:.0}% · {}ms · {}x",
                                                b.pass_rate_pct(),
                                                b.avg_latency_ms,
                                                b.measured_runs
                                            )),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py(px(2.))
                                            .rounded_full()
                                            .bg(pal.pill_bg)
                                            .text_size(ui_px(10.))
                                            .text_color(muted)
                                            .child(b.cost_tier.tag()),
                                    ),
                            )
                    })),
            )
    }
}
