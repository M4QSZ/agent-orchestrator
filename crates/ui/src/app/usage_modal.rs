//! Modal de estadísticas globales, ahorro de tokens, cuotas y comparativa de modelos.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_usage_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let tile_bg = modal_tile_bg(is_dark);
        let card_bg = cx.theme().sidebar;
        let track_bg = cx.theme().background;
        let border = cx.theme().border;
        let claude_t = self.account_telemetry[0].clone().unwrap_or_default();
        let codex_t = self.account_telemetry[1].clone().unwrap_or_default();
        let agy_t = self.account_telemetry[2].clone().unwrap_or_default();
        let oc_t = self.account_telemetry[3].clone().unwrap_or_default();
        let engine_tips = self.collect_usage_tips();

        let codex_prefix = format!("{} · ", kind_short(AgentKind::CodexCli));
        let persisted_total: u64 = self.usage_per_model.iter().map(|(model, usage)| {
            if model.starts_with(&codex_prefix) { usage.total_for(AgentKind::CodexCli) }
            else { usage.total() }
        }).sum();
        let persisted_cost: f64 = self.usage_per_model.values().map(|u| u.cost).sum();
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
        let now_ts = chrono::Utc::now().timestamp();
        let period_summary = accounts::summarize_usage_period(
            &self.usage_events,
            &persisted_usage_snap,
            self.usage_period,
            now_ts,
            40.0, // Claude Pro ($20) + Codex Plus ($20) baseline
        );
        let global_local = accounts::summarize_usage_period(
            &self.usage_events,
            &persisted_usage_snap,
            accounts::UsagePeriod::All,
            now_ts,
            40.0,
        );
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
        let global_roi = if global_api_usd > 0.0 { global_api_usd / 40.0 } else { 0.0 };
        let global_tel = orchestrator_runtime::telemetry::summarize(
            &self.telemetry_events,
            &self.eval_cases,
            None,
        );
        let device_count = 1 + self.peer_stats.len();
        let green_col = theme_pal.ok;
        let amber_col = theme_pal.warn;
        let sky_col = if is_dark { rgb(0x38bdf8) } else { rgb(0x0369a1) };

        v_flex()
            .gap_3p5()
            // --- RESUMEN GLOBAL ACUMULADO (PC + LAPTOP · AHORRO REAL TOTAL) ---
            .child(
                v_flex()
                    .p_3p5()
                    .gap_3()
                    .rounded(px(12.))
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
                                    .min_w(px(240.))
                                    .gap_0p5()
                                    .child(modal_section_label(
                                        format!(
                                            "RESUMEN GLOBAL · {device_count} EQUIPO{}",
                                            if device_count == 1 { "" } else { "S" }
                                        ),
                                        muted,
                                    ))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child("Ahorro Real Acumulado"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(muted)
                                            .child(if self.peer_stats.is_empty() {
                                                if persisted_total > 0 {
                                                    format!(
                                                        "Histórico local: {} tok · ${:.4} directo · actualiza para sumar equipos conectados",
                                                        fmt_tokens(persisted_total),
                                                        persisted_cost
                                                    )
                                                } else {
                                                    "Histórico total de esta PC · actualiza para sumar equipos conectados en Equipos".into()
                                                }
                                            } else {
                                                let peers_lbl: Vec<String> = self
                                                    .peer_stats
                                                    .iter()
                                                    .map(|p| format!("{} (${:.2})", p.host, p.api_equivalent_usd))
                                                    .collect();
                                                format!("Este equipo (${:.2}) + {}", global_local.api_equivalent_usd, peers_lbl.join(" + "))
                                            }),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .items_center()
                                    .flex_wrap()
                                    .child(
                                        Button::new("usage-modal-open-benchmarks")
                                            .xsmall()
                                            .outline()
                                            .icon(LucideIconName::Sparkles)
                                            .label("Benchmarks")
                                            .tooltip("Abrir apartado dedicado de Benchmarks, ranking de valor y comparativa real")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.active_modal = Some(ActiveModal::Benchmarks);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("usage-modal-observatory")
                                            .xsmall()
                                            .outline()
                                            .icon(LucideIconName::ExternalLink)
                                            .label("Observatorio")
                                            .tooltip("Regenera y abre el Observatorio comparativo real (docs/cockpit-observatory.html)")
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
                                            .ghost()
                                            .label("Depurar")
                                            .tooltip("Recalcula usage_stats.json restando contadores acumulados históricos de AGY/Codex")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Ok((n, _, _)) = accounts::sanitize_legacy_usage_stats_from_events() {
                                                    this.usage_per_model = accounts::load_usage_stats()
                                                        .into_iter()
                                                        .map(|(k, u)| (k, UsageTotals {
                                                            input: u.input,
                                                            output: u.output,
                                                            cache: u.cache,
                                                            thinking: u.thinking,
                                                            cost: u.cost,
                                                            has_cost: u.has_cost,
                                                            turns: u.turns,
                                                        }))
                                                        .collect();
                                                    this.account_notice = Some(format!("Historial depurado ({n} modelos recalculados)."));
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("usage-modal-refresh")
                                            .xsmall()
                                            .primary()
                                            .icon(LucideIconName::RefreshCw)
                                            .label("Actualizar cuotas")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.refresh_all_accounts_telemetry_force(cx);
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
                                    .min_w(px(160.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(px(10.))
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(px(10.5)).text_color(muted).child("Valor API Global"))
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(format!("${global_api_usd:.2}")),
                                    )
                                    .child(div().text_size(px(10.)).text_color(muted).child(format!(
                                        "{} tok · {}t",
                                        fmt_tokens(global_tokens),
                                        global_turns
                                    ))),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(px(160.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(px(10.))
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(px(10.5)).text_color(muted).child("Ahorro KV-Cache"))
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(format!("+${global_cache_saved_usd:.2}")),
                                    )
                                    .child(div().text_size(px(10.)).text_color(muted).child("Descuento 90–95% caché")),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(px(180.))
                                    .p_2p5()
                                    .gap_0p5()
                                    .rounded(px(10.))
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(div().text_size(px(10.5)).text_color(muted).child("Ahorro Neto Global"))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(format!("+${global_net_saved_usd:.2}")),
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
                                    .child(div().text_size(px(10.)).text_color(muted).child(format!(
                                        "{global_free_turns}t $0 · {} tools · {} failovers · {} ahorrados",
                                        global_tel.total_tool_calls,
                                        global_tel.quota_failovers,
                                        fmt_tokens(global_tel.total_tokens_saved)
                                    ))),
                            ),
                    )
                    .child({
                        let checks = [
                            accounts::preflight_engine_health(AgentKind::ClaudeCode, self.account_telemetry[0].as_ref()),
                            accounts::preflight_engine_health(AgentKind::CodexCli, self.account_telemetry[1].as_ref()),
                            accounts::preflight_engine_health(AgentKind::Antigravity, self.account_telemetry[2].as_ref()),
                            accounts::preflight_engine_health(AgentKind::OpenCode, self.account_telemetry[3].as_ref()),
                        ];
                        h_flex()
                            .pt_2()
                            .border_t_1()
                            .border_color(pal.hairline)
                            .items_center()
                            .gap_1p5()
                            .flex_wrap()
                            .child(modal_section_label("SALUD PRE-FLIGHT", muted))
                            .children(checks.into_iter().map(|pf| {
                                let dot = if pf.healthy { theme_pal.ok } else { theme_pal.err };
                                let label = if pf.healthy {
                                    pf.kind_label.to_string()
                                } else {
                                    format!("{}: {}", pf.kind_label, pf.reason.unwrap_or_else(|| "Revisar".into()))
                                };
                                h_flex()
                                    .px_2()
                                    .py(px(2.5))
                                    .gap_1p5()
                                    .items_center()
                                    .rounded_full()
                                    .bg(tile_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .child(status_dot(dot))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(if pf.healthy { fg } else { gpui::rgb_to_hsla(theme_pal.err) })
                                            .child(label),
                                    )
                            }))
                    }),
            )
            // --- CUOTAS EN VIVO POR MOTOR (MISMO ESTILO QUE TOOLTIP CUOTA DISPONIBLE) ---
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(modal_section_label("CUOTA DISPONIBLE POR MOTOR", muted))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(muted)
                                    .child("Claude 5h/7d · Codex .codex · Antigravity · OpenCode + Copilot"),
                            ),
                    )
                    .child(render_usage_2x2_grid(
                        "full",
                        &claude_t,
                        &codex_t,
                        &agy_t,
                        &oc_t,
                        &self.usage_per_model,
                        &engine_tips,
                        8,
                        true,
                        is_dark,
                        card_bg,
                        track_bg,
                        border,
                        muted,
                    )),
            )
            // --- ESTADÍSTICAS Y COSTO API CONDENSADO (Benchmarks ahora tiene su apartado dedicado) ---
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
    }

    pub(in crate::app) fn render_benchmarks_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let card_bg = cx.theme().sidebar;
        let track_bg = cx.theme().background;
        let border = cx.theme().border;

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
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("Ranking de valor por tarea, matriz de subagentes y pruebas reales de velocidad y precisión."),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                Button::new("bench-modal-open-usage")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Zap)
                                    .label("Usos y límites")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = Some(ActiveModal::Usage);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("bench-modal-open-ab")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::Sparkles)
                                    .label("Comparativa A/B ciega")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = Some(ActiveModal::BlindCompare);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(self.render_model_value_ranking(cx))
            .child(self.render_usage_bench_section(
                is_dark,
                card_bg,
                track_bg,
                border,
                muted,
                cx,
            ))
            .when_some(self.bench_notice.clone(), |col, note| {
                col.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded(px(10.))
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .text_xs()
                        .text_color(fg)
                        .child(note),
                )
            })
    }

}
