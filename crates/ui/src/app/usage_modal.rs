//! Modal de estadísticas globales, ahorro de tokens, cuotas y comparativa de modelos.

use crate::readability::ui_px;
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
        let (persisted_usage_snap, period_summary, global_local, global_tel) = USAGE_MODAL_CACHE.with(|cell| {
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
            *slot = Some((cache_key, persisted_usage_snap.clone(), p.clone(), g.clone(), t.clone()));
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
        let global_roi = if global_api_usd > 0.0 { global_api_usd / 40.0 } else { 0.0 };
        let device_count = 1 + self.peer_stats.len();
        let green_col = theme_pal.ok;
        let amber_col = theme_pal.warn;
        let sky_col = if is_dark { rgb(0x38bdf8) } else { rgb(0x0369a1) };
        let lang = self.ui_language;
        let active_session_stats = self.active_thread_ref().and_then(|t| {
            let total: u64 = t.turns.iter().map(|turn| turn.usage.total_for(turn.kind)).sum();
            let input: u64 = t.turns.iter().map(|turn| turn.usage.input).sum();
            let output: u64 = t.turns.iter().map(|turn| turn.usage.output).sum();
            let cache: u64 = t.turns.iter().map(|turn| turn.usage.cache).sum();
            let (api_usd, _) = thread_api_cost_breakdown(t);
            let turns_n = t.turns.iter().filter(|turn| !turn.is_user).count();
            (total > 0).then_some((total, input, output, cache, api_usd, turns_n))
        });

        let active_tab = self.usage_tab;
        let tabs = [
            (UsageModalTab::Quotas, crate::i18n::tr(lang, "Quotas", "Cuotas")),
            (UsageModalTab::Savings, crate::i18n::tr(lang, "Savings", "Ahorro")),
            (UsageModalTab::Performance, crate::i18n::tr(lang, "Performance", "Rendimiento")),
        ];
        let row_hover = pal.row_hover;

        v_flex()
            .gap_3p5()
            // --- BARRA DE SECCIONES LIMPIA (Cuotas | Ahorro | Rendimiento) + Acciones clave ---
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
                            .children(tabs.into_iter().enumerate().map(|(ix, (tab, label))| {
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
                                    .child(label)
                            })),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .child(
                                Button::new("usage-modal-open-benchmarks")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Sparkles)
                                    .label(crate::i18n::t("Benchmarks", "Pruebas de rendimiento"))
                                    .tooltip(crate::i18n::t("Open benchmarks, value rankings and measured results", "Abrir apartado dedicado de Benchmarks, ranking de valor y comparativa real"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = Some(ActiveModal::Benchmarks);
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
                                        this.refresh_colab_status_async(cx);
                                    })),
                            ),
                    ),
            )
            // --- SECCIÓN 1: CUOTAS EN VIVO + SESIÓN ACTUAL + SALUD PRE-FLIGHT ---
            .when(active_tab == UsageModalTab::Quotas, |col| {
                let checks = [
                    accounts::preflight_engine_health(AgentKind::ClaudeCode, self.account_telemetry[0].as_ref()),
                    accounts::preflight_engine_health(AgentKind::CodexCli, self.account_telemetry[1].as_ref()),
                    accounts::preflight_engine_health(AgentKind::Antigravity, self.account_telemetry[2].as_ref()),
                    accounts::preflight_engine_health(AgentKind::OpenCode, self.account_telemetry[3].as_ref()),
                ];
                col.when_some(active_session_stats, |inner, (s_tot, s_in, s_out, s_cache, s_usd, s_turns)| {
                    inner.child(
                        h_flex()
                            .w_full()
                            .px_3()
                            .py_2()
                            .rounded(crate::theme::radius::control())
                            .bg(surface)
                            .border_1()
                            .border_color(pal.hairline)
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(status_dot(theme_pal.ok))
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(lang, "Current session", "Sesión actual")),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(format!("{} tok", fmt_tokens(s_tot))),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .child(format!(
                                        "{} in · {} out · {} cache · {}t{}",
                                        fmt_tokens(s_in),
                                        fmt_tokens(s_out),
                                        fmt_tokens(s_cache),
                                        s_turns,
                                        if s_usd > 0.005 { format!(" · ~${s_usd:.2} API") } else { String::new() }
                                    )),
                            ),
                    )
                })
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .child(modal_section_label("CUOTA DISPONIBLE POR MOTOR", muted))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .flex_wrap()
                                        .children(checks.into_iter().enumerate().map(|(ix, pf)| {
                                            let dot = if pf.healthy { theme_pal.ok } else { theme_pal.warn };
                                            let label = if pf.healthy {
                                                pf.kind_label.to_string()
                                            } else {
                                                format!(
                                                    "{} · {}",
                                                    pf.kind_label,
                                                    crate::i18n::tr(lang, "Connect", "Conectar")
                                                )
                                            };
                                            h_flex()
                                                .id(("pf-health-pill", ix))
                                                .px_2()
                                                .py(ui_px(2.5))
                                                .gap_1p5()
                                                .items_center()
                                                .rounded_full()
                                                .bg(tile_bg)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .when(!pf.healthy, |el| {
                                                    el.cursor_pointer()
                                                        .hover(move |s| s.bg(row_hover))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.active_modal = Some(ActiveModal::Accounts);
                                                            cx.notify();
                                                        }))
                                                })
                                                .child(status_dot(dot))
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(if pf.healthy { fg } else { muted })
                                                        .child(label),
                                                )
                                        })),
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
                            5,
                            true,
                            is_dark,
                            card_bg,
                            track_bg,
                            border,
                            muted,
                        )),
                )
                .child(self.render_colab_usage_card(is_dark, cx))
            })
            // --- SECCIÓN 2: AHORRO REAL ACUMULADO (MULTI-EQUIPO + KV-CACHE + ROI) ---
            .when(active_tab == UsageModalTab::Savings, |col| {
                col.child(
                    v_flex()
                        .p_3p5()
                        .gap_3()
                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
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
                                                .child(crate::i18n::t("Total measured savings", "Ahorro Real Acumulado")),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(11.))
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
                                        .child(
                                            Button::new("usage-modal-observatory")
                                                .xsmall()
                                                .outline()
                                                .icon(LucideIconName::ExternalLink)
                                                .label(crate::i18n::t("Observatory", "Observatorio"))
                                                .tooltip(crate::i18n::t("Rebuild and open the comparison report (docs/cockpit-observatory.html)", "Regenera y abre el Observatorio comparativo real (docs/cockpit-observatory.html)"))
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
                                                .tooltip(crate::i18n::t("Recalculate usage_stats.json after subtracting historical AGY/Codex cumulative counts", "Recalcula usage_stats.json restando contadores acumulados históricos de AGY/Codex"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.account_notice = Some(crate::i18n::t("Recalculating usage history…", "Recalculando historial de uso…").into());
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
                                                                this.account_notice = Some(crate::i18n::format_text!("History cleared. Recalculated results for {n} models.", "Historial depurado ({n} modelos recalculados)."));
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
                                        .child(div().text_size(ui_px(10.5)).text_color(muted).child(crate::i18n::t("Total API value", "Valor API Global")))
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(format!("${global_api_usd:.2}")),
                                        )
                                        .child(div().text_size(ui_px(10.)).text_color(muted).child(format!(
                                            "{} tok · {}t",
                                            fmt_tokens(global_tokens),
                                            global_turns
                                        ))),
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
                                        .child(div().text_size(ui_px(10.5)).text_color(muted).child(crate::i18n::t("KV cache savings", "Ahorro KV-Cache")))
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(format!("+${global_cache_saved_usd:.2}")),
                                        )
                                        .child(div().text_size(ui_px(10.)).text_color(muted).child(crate::i18n::t("90% to 95% cache discount", "Descuento 90–95% caché"))),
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
                                        .child(div().text_size(ui_px(10.5)).text_color(muted).child(crate::i18n::t("Total net savings", "Ahorro Neto Global")))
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
                                        .child(div().text_size(ui_px(10.)).text_color(muted).child(format!(
                                            "{global_free_turns}t $0 · {} tools · {} failovers · {} ahorrados",
                                            global_tel.total_tool_calls,
                                            global_tel.quota_failovers,
                                            fmt_tokens(global_tel.total_tokens_saved)
                                        ))),
                                ),
                        ),
                )
            })
            // --- SECCIÓN 3: RENDIMIENTO, LATENCIAS Y DESGLOSE POR PERÍODO ---
            .when(active_tab == UsageModalTab::Performance, |col| {
                let parallel = orchestrator_runtime::resource_guard::parallel_chats();
                let title = crate::i18n::tr(lang, "Parallel chat processes", "Procesos paralelos entre chats");
                col.child(
                    h_flex().w_full().flex_wrap().items_center().gap_2().p_3()
                        .rounded(crate::theme::radius::surface()).border_1().border_color(border)
                        .child(v_flex().flex_1().min_w(ui_px(148.)).gap_1()
                            .child(div().text_sm().child(title))
                            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(crate::i18n::tr(lang,
                                "Run queued commands from two chats at once when resources allow. Each chat keeps its order. Turning this off lets active jobs finish.",
                                "Ejecuta comandos de dos chats a la vez si hay recursos. Cada chat mantiene su orden. Al desactivar la opción, los procesos activos siguen hasta terminar."
                            ))))
                        .child(Button::new("parallel-chat-queue").small().tab_stop(true)
                            .rounded_full().accessibility_label(title).toggled(parallel)
                            .label(if parallel {crate::i18n::tr(lang,"On","Activado")} else {crate::i18n::tr(lang,"Off","Desactivado")})
                            .on_click(cx.listener(move|this,_,_,cx|{
                                if orchestrator_runtime::resource_guard::set_parallel_chats(!parallel).is_err(){
                                    this.prompt_opt_notice=Some(crate::i18n::t("Could not save. Try again.","No se pudo guardar. Inténtalo de nuevo.").into());
                                }
                                cx.notify();
                            })))
                ).child(self.render_usage_stats_section(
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
                            .child(crate::i18n::t("Value by task, subagent comparisons and measured speed and accuracy.", "Ranking de valor por tarea, matriz de subagentes y pruebas reales de velocidad y precisión.")),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                Button::new("bench-modal-open-usage")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Zap)
                                    .label(crate::i18n::t("Usage and limits", "Usos y límites"))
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
                                    .label(crate::i18n::t("Blind A/B comparison", "Comparativa A/B ciega"))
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
                        .rounded(crate::theme::radius::control())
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
