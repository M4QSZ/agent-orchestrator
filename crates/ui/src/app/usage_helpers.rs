//! Cálculo de tooltips de cuotas, burbuja de uso y ranking de valor por modelo.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn find_model_disk_stat(
        &self,
        kind: AgentKind,
        model_id: &str,
        model_label: &str,
    ) -> Option<&accounts::ModelTokenStat> {
        let tel = self.account_telemetry[kind_slot(kind)].as_ref()?;
        let id_low = model_id.trim().to_ascii_lowercase();
        let lbl_base = model_label
            .split(" (")
            .next()
            .unwrap_or(model_label)
            .trim()
            .to_ascii_lowercase();
        tel.models_usage.iter().find(|m| {
            let m_low = m.model.trim().to_ascii_lowercase();
            (!id_low.is_empty() && m_low == id_low)
                || m_low == model_label.trim().to_ascii_lowercase()
                || (!lbl_base.is_empty() && m_low == lbl_base)
                || (kind == AgentKind::Antigravity
                    && !id_low.is_empty()
                    && (m_low == id_low || id_low.starts_with(&m_low)))
        })
    }

    pub(in crate::app) fn exact_model_usage_hover(&self, model: &ActiveModel) -> String {
        let mut s = model_hover_tooltip(model.kind, &model.id, &model.label);
        let (tier_lbl, _, _) = model_tier_badge(model.kind, &model.id, model.is_free_hint, true);
        let tel = self.account_telemetry[kind_slot(model.kind)]
            .clone()
            .unwrap_or_default();
        s.push_str(&format!("\n\n— Uso y cuota ({} · {tier_lbl}) —", kind_short(model.kind)));
        let acct = match (&tel.plan_label, &tel.email) {
            (Some(p), Some(e)) => format!("{p} ({e})"),
            (Some(p), None) => p.clone(),
            (None, Some(e)) => format!("{} ({e})", tel.account_label),
            (None, None) => {
                if tel.account_label.is_empty() {
                    "Sin comprobar".into()
                } else {
                    tel.account_label.clone()
                }
            }
        };
        s.push_str(&format!("\n• Cuenta: {acct}"));

        let windows: Vec<_> = match model.kind {
            AgentKind::ClaudeCode => {
                accounts::claude_quota_windows_for_model(&tel.windows, &model.id).collect()
            }
            AgentKind::Antigravity => {
                accounts::agy_quota_windows_for_model(&tel.windows, &model.id).collect()
            }
            AgentKind::OpenCode if !model.id.starts_with("github-copilot/") => Vec::new(),
            _ => tel.windows.iter().collect(),
        };
        if windows.is_empty() {
            let quota_note = match model.kind {
                AgentKind::ClaudeCode => "Sin ventana OAuth reciente (pulsa Actualizar)",
                AgentKind::Antigravity => "Cuota de esta ruta sin confirmar",
                AgentKind::OpenCode if model.id.starts_with("opencode-go/") => {
                    "OpenCode Go inactivo (requiere suscripción Go)"
                }
                AgentKind::OpenCode if model.id.starts_with("groq/") => {
                    "Groq Free (~7K tok/min; usa modelo corto)"
                }
                AgentKind::OpenCode if model.id.starts_with("github-copilot/") => {
                    "Copilot Free: 200 chat + 2000 comp./mes (0x)"
                }
                AgentKind::OpenCode => "OpenCode Free / API según proveedor conectado",
                AgentKind::CodexCli => "Sin ventana registrada aún (ejecuta 1 turno en Codex)",
            };
            s.push_str(&format!("\n• Cuota %: {quota_note}"));
        } else {
            for w in windows {
                let rem = (100.0 - w.used_percent).clamp(0.0, 100.0);
                let reset = w
                    .reset_label
                    .as_deref()
                    .map(|r| format!(" · reinicia {r}"))
                    .unwrap_or_default();
                s.push_str(&format!(
                    "\n• {}: {:.1}% usado · {:.1}% libre{reset}",
                    w.label, w.used_percent, rem
                ));
            }
        }

        let disk = self.find_model_disk_stat(model.kind, &model.id, &model.label);
        let sess_key = format!("{} · {}", kind_short(model.kind), model.label);
        let sess = self.usage_per_model.get(&sess_key);

        let mut showed_any = false;
        if let Some(d) = disk
            && (d.input_tokens + d.output_tokens + d.cache_tokens > 0 || d.turns > 0)
        {
            showed_any = true;
            let cost = d
                .cost_usd
                .filter(|&c| c > 0.0)
                .map(|c| format!(" · ${c:.4}"))
                .unwrap_or_default();
            let src_name = match model.kind {
                AgentKind::ClaudeCode => "Logs .claude",
                AgentKind::CodexCli => "Sesiones .codex",
                AgentKind::OpenCode => "OpenCode 7d",
                AgentKind::Antigravity => "Antigravity",
            };
            s.push_str(&format!(
                "\n• {src_name}: {} in · {} out · {} caché ({}t{cost})",
                fmt_tokens(d.input_tokens),
                fmt_tokens(d.output_tokens),
                fmt_tokens(d.cache_tokens),
                d.turns
            ));
        }
        if let Some(u) = sess
            && (u.total() > 0 || u.turns > 0)
        {
            showed_any = true;
            let cost = if u.has_cost {
                format!(" · ${:.4}", u.cost)
            } else {
                String::new()
            };
            s.push_str(&format!(
                "\n• Cockpit acumulado: {} in · {} out · {} caché ({}t{cost})",
                fmt_tokens(u.input),
                fmt_tokens(u.output),
                fmt_tokens(u.cache),
                u.turns
            ));
        }
        if !showed_any {
            s.push_str("\n• Tokens registrados en este modelo: 0");
        }
        s
    }

    pub(in crate::app) fn exact_engine_hover_summary(&self, kind: AgentKind) -> String {
        let tel = self.account_telemetry[kind_slot(kind)]
            .clone()
            .unwrap_or_default();
        let prefix = format!("{} · ", kind_short(kind));
        let mut lines = Vec::new();
        let acct = match (&tel.plan_label, &tel.email) {
            (Some(p), Some(e)) => format!("{p} · {e}"),
            (Some(p), None) => p.clone(),
            (None, Some(e)) => format!("{} · {e}", tel.account_label),
            (None, None) => {
                if tel.account_label.is_empty() {
                    "Sin sesión comprobada".into()
                } else {
                    tel.account_label.clone()
                }
            }
        };
        lines.push(format!("{} — {acct}", kind.display_name()));
        if !tel.providers.is_empty() {
            lines.push(format!(
                "• APIs: {}",
                tel.providers
                    .iter()
                    .map(|p| pretty_provider_name(p))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if tel.windows.is_empty() {
            lines.push(match kind {
                AgentKind::ClaudeCode => "• Cuota %: Sin lectura OAuth (pulsa Actualizar)".into(),
                AgentKind::Antigravity => "• Cuota por grupo sin confirmar".into(),
                AgentKind::OpenCode => "• Cuota %: Free/API según proveedor conectado".into(),
                AgentKind::CodexCli => "• Cuota %: Sin lectura reciente en ~/.codex".into(),
            });
        } else {
            for w in &tel.windows {
                let rem = (100.0 - w.used_percent).clamp(0.0, 100.0);
                let rst = w
                    .reset_label
                    .as_deref()
                    .map(|r| format!(" · reinicia {r}"))
                    .unwrap_or_default();
                lines.push(format!(
                    "• {}: {:.1}% usado ({:.1}% libre{rst})",
                    w.label, w.used_percent, rem
                ));
            }
        }
        let disk_used: Vec<&accounts::ModelTokenStat> = tel
            .models_usage
            .iter()
            .filter(|m| m.input_tokens + m.output_tokens + m.cache_tokens > 0 || m.turns > 0)
            .collect();
        if !disk_used.is_empty() {
            for m in disk_used.into_iter().take(4) {
                let cost = m
                    .cost_usd
                    .filter(|&c| c > 0.0)
                    .map(|c| format!(" · ${c:.4}"))
                    .unwrap_or_default();
                lines.push(format!(
                    "  → {}: {} in · {} out · {} caché ({}t{cost})",
                    compact_model_row_name(&m.model),
                    fmt_tokens(m.input_tokens),
                    fmt_tokens(m.output_tokens),
                    fmt_tokens(m.cache_tokens),
                    m.turns
                ));
            }
        }
        let mut sess_rows: Vec<(&str, &UsageTotals)> = self
            .usage_per_model
            .iter()
            .filter_map(|(k, v)| k.strip_prefix(&prefix).map(|m| (m, v)))
            .collect();
        sess_rows.sort_by(|a, b| b.1.total().cmp(&a.1.total()));
        for (m, u) in sess_rows.into_iter().take(4) {
            lines.push(format!(
                "  → Cockpit [{m}]: {} in · {} out · {} caché ({}t)",
                fmt_tokens(u.input),
                fmt_tokens(u.output),
                fmt_tokens(u.cache),
                u.turns
            ));
        }
        if let Some(n) = &tel.note
            && (n.contains("Console Managed Key") || n.contains("bal"))
        {
            lines.push(format!("• Aviso: {n}"));
        }
        lines.join("\n")
    }

    #[allow(dead_code)]
    pub(in crate::app) fn exact_all_engines_hover_summary(&self) -> String {
        let mut lines = vec!["Resumen real de usos (clic para abrir):".to_string()];
        for k in [
            AgentKind::ClaudeCode,
            AgentKind::CodexCli,
            AgentKind::Antigravity,
            AgentKind::OpenCode,
        ] {
            let tel = self.account_telemetry[kind_slot(k)].clone().unwrap_or_default();
            let prefix = format!("{} · ", kind_short(k));
            let plan = tel.plan_label.as_deref().unwrap_or(&tel.account_label);
            let win_summary = if !tel.windows.is_empty() {
                tel.windows
                    .iter()
                    .take(2)
                    .map(|w| {
                        let rem = (100.0 - w.used_percent).clamp(0.0, 100.0);
                        format!("{} {:.0}% libre", w.label, rem)
                    })
                    .collect::<Vec<_>>()
                    .join(" · ")
            } else {
                let tok_sum: u64 = tel
                    .models_usage
                    .iter()
                    .map(|m| m.input_tokens + m.output_tokens + m.cache_tokens)
                    .sum::<u64>()
                    + self
                        .usage_per_model
                        .iter()
                        .filter(|(mk, _)| mk.starts_with(&prefix))
                        .map(|(_, u)| u.total())
                        .sum::<u64>();
                if tok_sum > 0 {
                    format!("{} tokens", fmt_tokens(tok_sum))
                } else {
                    "0 tokens aún".into()
                }
            };
            lines.push(format!("• {} ({plan}): {win_summary}", kind_short(k)));
        }
        lines.join("\n")
    }

    pub(in crate::app) fn collect_usage_tips(&self) -> [String; 4] {
        [
            self.exact_engine_hover_summary(AgentKind::ClaudeCode),
            self.exact_engine_hover_summary(AgentKind::CodexCli),
            self.exact_engine_hover_summary(AgentKind::Antigravity),
            self.exact_engine_hover_summary(AgentKind::OpenCode),
        ]
    }

    pub(in crate::app) fn model_remaining_pct(
        telemetry: &[Option<accounts::AccountTelemetry>; 4],
        kind: AgentKind,
        model_id: &str,
    ) -> Option<f32> {
        let t = telemetry[kind_slot(kind)].as_ref()?;
        match kind {
            AgentKind::Antigravity => accounts::agy_quota_remaining_for_model(&t.windows, model_id),
            AgentKind::ClaudeCode => accounts::claude_quota_windows_for_model(&t.windows, model_id)
                .map(|w| (100. - w.used_percent).clamp(0., 100.))
                .reduce(f32::min),
            AgentKind::OpenCode => {
                if model_id.starts_with("github-copilot/") {
                    t.windows
                        .iter()
                        .map(|w| (100. - w.used_percent).clamp(0., 100.))
                        .reduce(f32::min)
                } else {
                    None
                }
            }
            AgentKind::CodexCli => t
                .windows
                .iter()
                .map(|w| (100. - w.used_percent).clamp(0., 100.))
                .reduce(f32::min),
        }
    }

    pub(in crate::app) fn model_quota_ring_values(
        telemetry: &[Option<accounts::AccountTelemetry>; 4],
        kind: AgentKind,
        model_id: &str,
    ) -> (Option<f32>, Option<f32>) {
        let Some(t) = telemetry[kind_slot(kind)].as_ref() else {
            return (None, None);
        };
        let windows: Vec<&accounts::PlanQuotaWindow> = match kind {
            AgentKind::Antigravity => accounts::agy_quota_windows_for_model(&t.windows, model_id).collect(),
            AgentKind::ClaudeCode => accounts::claude_quota_windows_for_model(&t.windows, model_id).collect(),
            AgentKind::OpenCode => {
                if model_id.starts_with("github-copilot/") {
                    t.windows.iter().collect()
                } else {
                    Vec::new()
                }
            }
            AgentKind::CodexCli => t.windows.iter().collect(),
        };
        classify_quota_ring_windows(&windows)
    }

    /// Indicador concéntrico de cuota en la tarjeta de perfil del pie lateral:
    /// anillo exterior = 5h / diaria, anillo interior = semanal (solo semanal si no hay diaria).
    pub(in crate::app) fn render_footer_quota_rings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let (active_kind, active_model_id) = if self.automatic_model() {
            let draft_txt = self.prompt_input.read(cx).value().to_string();
            let has_imgs = self.attachments.iter().any(|a| a.is_image);
            if let Some(dec) = self.live_routing_preview(&draft_txt, has_imgs) {
                (dec.kind, dec.model_id)
            } else {
                let cur = self.current_model();
                (cur.kind, cur.id)
            }
        } else {
            let cur = self.current_model();
            (cur.kind, cur.id)
        };
        let (daily_5h, weekly) =
            Self::model_quota_ring_values(&self.account_telemetry, active_kind, &active_model_id);
        let pal = floating_palette(is_dark);
        let row_hover = pal.row_hover;
        let hover_telemetry = self.account_telemetry.clone();
        let hover_model_id = active_model_id.clone();

        cockpit_button::keyboard_button(
            div().id("sidebar-footer-quota-rings"),
            crate::i18n::t("Live Quotas", "Cuotas en vivo").to_string(),
        )
        .flex_shrink_0()
        .size(ui_px(26.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(row_hover))
        .tooltip(move |w, cx| {
            crate::usage_ring::tooltip(
                hover_telemetry.clone(),
                Some(active_kind),
                Some(hover_model_id.clone()),
                w,
                cx,
            )
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            if this.active_modal == Some(ActiveModal::Quotas) {
                this.active_modal = None;
                this.modal_standalone = false;
            } else {
                this.modal_standalone = true;
                this.active_modal = Some(ActiveModal::Quotas);
                this.refresh_all_accounts_telemetry(cx);
            }
            cx.notify();
        }))
        .child(crate::usage_ring::cockpit_liquid_quota(
            "sidebar-footer-liquid-quota",
            daily_5h,
            weekly,
            20.,
        ))
    }

    pub(in crate::app) fn render_model_value_ranking(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use router::TaskClass;

        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let selected = self.model_value_task;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let tile_bg = modal_tile_bg(is_dark);
        let row_hover = pal.row_hover;

        v_flex()
            .p_3p5()
            .gap_2p5()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .border_1()
            .border_color(pal.hairline)
            .bg(surface)
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(modal_section_label("RANKING MODO AUTO", muted))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(crate::i18n::t("Cost and benefit by task", "Costo-beneficio por tarea")),
                            ),
                    )
                    .child(
                        Button::new("toggle-model-value-ranking")
                            .xsmall()
                            .outline()
                            .label(if selected.is_some() { "Ocultar modelos" } else { "Ver todos los modelos" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model_value_task = if this.model_value_task.is_some() {
                                    None
                                } else {
                                    Some(TaskClass::CodingMedium)
                                };
                                cx.notify();
                            })),
                    ),
            )
            .when_some(selected, |panel, task| {
                let budgets = router::compute_engine_budgets(
                    &self.account_telemetry,
                    self.current_engine_cooldowns(),
                );
                let ranks = router::rank_model_values(
                    task,
                    &self.routing_candidates(),
                    &budgets,
                    &self.benchmarks,
                );
                panel
                    .child(
                        h_flex()
                            .p(ui_px(2.))
                            .gap(ui_px(2.))
                            .flex_wrap()
                            .rounded(crate::theme::radius::control())
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .children(
                                [
                                    (TaskClass::Simple, "Lectura y resumen"),
                                    (TaskClass::CodingMedium, "Código y pruebas"),
                                    (TaskClass::DeepArchitecture, "Arquitectura"),
                                    (TaskClass::VisionOrMegaContext, "Visión y contexto"),
                                ]
                                .into_iter()
                                .enumerate()
                                .map(|(index, (choice, label))| {
                                    let active = task == choice;
                                    div()
                                        .id(("model-value-task", index))
                                        .px_2p5()
                                        .py(ui_px(3.5))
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
                                            this.model_value_task = Some(choice);
                                            cx.notify();
                                        }))
                                        .child(label)
                                }),
                            ),
                    )
                    .child(
                        div().text_size(ui_px(11.)).text_color(muted).child(format!(
                            "{} modelos · Orden del Modo Auto · Las rutas sin puntuación requieren verificación o disponibilidad.",
                            ranks.len()
                        )),
                    )
                    .child(
                        v_flex().id("model-value-rows").max_h(ui_px(320.)).overflow_y_scroll().gap_1p5()
                            .children(ranks.into_iter().map(|row| {
                                let identity = format!("{} · {}", kind_short(row.kind), row.model_id);
                                let evidence = if row.measured_runs == 0 {
                                    "Sin corridas locales".to_owned()
                                } else {
                                    format!("{} de {} corridas exitosas", row.pass_runs, row.measured_runs)
                                };
                                let tier = row.score.map_or_else(
                                    || row.tier.tag().to_owned(),
                                    |score| format!("{} · {score:.0} pts", row.tier.tag()),
                                );
                                h_flex()
                                    .flex_shrink_0()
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
                                        v_flex().flex_1().min_w_0()
                                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(fg).child(row.label))
                                            .child(div().text_size(ui_px(10.)).text_color(muted).child(identity))
                                            .child(div().text_size(ui_px(10.)).text_color(muted).child(format!("{evidence} · {}", row.note))),
                                    )
                                    .child(
                                        v_flex().flex_shrink_0().items_end().gap_0p5()
                                            .child({
                                                let (t_fg, t_bg) = tier_badge_colors(row.tier.tag(), is_dark);
                                                div()
                                                    .px_2()
                                                    .py(ui_px(1.5))
                                                    .rounded_full()
                                                    .bg(t_bg)
                                                    .text_size(ui_px(10.))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(t_fg)
                                                    .child(tier)
                                            })
                                            .child(div().text_size(ui_px(10.)).text_color(muted).child(row.cost_tier.tag())),
                                    )
                            })),
                    )
            })
    }

}

/// Clasifica las ventanas de cuota de un proveedor en `(diaria_5h_libre, semanal_libre)`:
/// - Exterior (`daily_5h`): ventanas `<= 24h` (5h / diaria / sesión).
/// - Interior (`weekly`): ventanas `> 24h` (7d / semanal / mensual) o ventana única sin duración.
pub(in crate::app) fn classify_quota_ring_windows(
    windows: &[&accounts::PlanQuotaWindow],
) -> (Option<f32>, Option<f32>) {
    let mut daily_5h: Option<f32> = None;
    let mut weekly: Option<f32> = None;
    let mut untagged: Option<f32> = None;

    for w in windows {
        let rem = (100.0 - w.used_percent).clamp(0.0, 100.0);
        let low = w.label.to_ascii_lowercase();
        let is_short = match w.window_minutes {
            Some(m) if m > 0 => m <= 1_440,
            _ => {
                (low.contains("5h")
                    || low.contains("5 hora")
                    || low.contains("five hour")
                    || low.contains("5-hour")
                    || low.contains("diari")
                    || low.contains("daily")
                    || low.contains("24h")
                    || low.contains("1d")
                    || low.contains("session"))
                    && !low.contains("7d")
                    && !low.contains("7 día")
                    && !low.contains("7 dia")
                    && !low.contains("week")
                    && !low.contains("seman")
                    && !low.contains("month")
                    && !low.contains("mes")
            }
        };
        let is_long = match w.window_minutes {
            Some(m) => m > 1_440,
            None => {
                low.contains("7d")
                    || low.contains("7 día")
                    || low.contains("7 dia")
                    || low.contains("week")
                    || low.contains("seman")
                    || low.contains("month")
                    || low.contains("mes")
                    || low.contains("30d")
            }
        };

        if is_short {
            daily_5h = Some(daily_5h.map_or(rem, |cur| cur.min(rem)));
        } else if is_long {
            weekly = Some(weekly.map_or(rem, |cur| cur.min(rem)));
        } else {
            untagged = Some(untagged.map_or(rem, |cur| cur.min(rem)));
        }
    }

    if weekly.is_none() && untagged.is_some() {
        weekly = untagged;
    }
    (daily_5h, weekly)
}

#[cfg(test)]
mod quota_ring_tests {
    use super::classify_quota_ring_windows;
    use orchestrator_runtime::accounts::PlanQuotaWindow;

    fn win(label: &str, used_percent: f32, window_minutes: Option<u32>) -> PlanQuotaWindow {
        PlanQuotaWindow {
            label: label.to_string(),
            used_percent,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes,
        }
    }

    #[test]
    fn classifies_daily_5h_outer_and_weekly_inner_or_weekly_only() {
        let w5 = win("Five Hour Limit", 30.0, Some(300));
        let w7 = win("Weekly Limit", 60.0, Some(10_080));
        assert_eq!(classify_quota_ring_windows(&[&w5, &w7]), (Some(70.0), Some(40.0)));

        // Weekly only (no 5h/daily): outer daily slot must be None so only single weekly ring shows.
        assert_eq!(classify_quota_ring_windows(&[&w7]), (None, Some(40.0)));

        // Label fallback when window_minutes is None.
        let w5_lbl = win("Ventana 5h", 15.0, None);
        let w7_lbl = win("Límite semanal 7d", 45.0, None);
        assert_eq!(
            classify_quota_ring_windows(&[&w5_lbl, &w7_lbl]),
            (Some(85.0), Some(55.0))
        );

        // Untagged single model-group quota maps to weekly-only single ring.
        let group = win("Gemini 4 Neon", 20.0, None);
        assert_eq!(classify_quota_ring_windows(&[&group]), (None, Some(80.0)));
    }
}

#[cfg(test)]
mod breakdown_tests {
    use super::super::state::RightPanelMode;
    use super::*;

    fn mk_turn(
        id: usize,
        is_user: bool,
        kind: AgentKind,
        model_label: &str,
        input: u64,
        output: u64,
        cache: u64,
        thinking: u64,
        cost: f64,
        has_cost: bool,
    ) -> ChatTurn {
        ChatTurn {
            id,
            is_user,
            user_text: String::new(),
            attachments: Vec::new(),
            kind,
            model_label: model_label.to_string(),
            working_dir: PathBuf::from("."),
            status: AgentStatus::Completed,
            status_reason: None,
            thinking_text: String::new(),
            show_thinking: false,
            analyzed_files: Vec::new(),
            show_analyzed: false,
            modified_files: Vec::new(),
            show_diffs: false,
            markdown_text: String::new(),
            frozen_markdown: None,
            markdown_state: None,
            ansi_parser: None,
            ansi_lines: Vec::new(),
            show_raw: false,
            tools: Vec::new(),
            process_logs: Vec::new(),
            show_tools: false,
            usage: UsageTotals {
                input,
                output,
                cache,
                thinking,
                cost,
                has_cost,
                turns: if is_user { 0 } else { 1 },
            },
            error_text: None,
            cached_image_paths: Vec::new(),
            task_plan: None,
            show_tasks: false,
            compacted_note: None,
            starred: false,
        }
    }

    #[test]
    fn thread_breakdown_skips_codex_cache_double_count_and_sorts() {
        let mut thread = ChatThread::blank(
            ThreadId::new(),
            "Test".into(),
            PathBuf::from("."),
            AgentKind::ClaudeCode,
            "claude-sonnet-5-5".into(),
        );
        thread.turns = vec![
            mk_turn(1, true, AgentKind::ClaudeCode, "opus", 999, 0, 0, 0, 0.0, false),
            // Codex: input=200, output=100, cache=500 -> total_for must be 300 (cache NOT double-counted)
            mk_turn(2, false, AgentKind::CodexCli, "gpt-6.2-sol", 200, 100, 500, 0, 0.05, true),
            // Claude: input=100, output=200, cache=400, thinking=100 -> total_for = 800
            mk_turn(3, false, AgentKind::ClaudeCode, "claude-sonnet-5-5", 100, 200, 400, 100, 0.02, true),
            // OpenCode Free: input=50, output=50 -> total_for = 100
            mk_turn(4, false, AgentKind::OpenCode, "opencode/deepseek-v4.1-flash-free", 50, 50, 0, 0, 0.0, false),
        ];

        let s = aggregate_thread_model_breakdown(&thread);
        assert_eq!(s.rows.len(), 3);
        assert_eq!(s.total_tokens, 800 + 300 + 100);
        assert_eq!(s.input_tokens, 350);
        assert_eq!(s.output_tokens, 350);
        assert_eq!(s.cache_tokens, 900);
        assert_eq!(s.thinking_tokens, 100);
        assert_eq!(s.turns, 3);
        // Sorted descending by total_tokens: Claude (800), Codex (300), OpenCode (100)
        assert_eq!(s.rows[0].kind, Some(AgentKind::ClaudeCode));
        assert_eq!(s.rows[0].total_tokens, 800);
        assert_eq!(s.rows[1].kind, Some(AgentKind::CodexCli));
        assert_eq!(s.rows[1].total_tokens, 300);
        assert_eq!(s.rows[2].kind, Some(AgentKind::OpenCode));
        assert_eq!(s.rows[2].total_tokens, 100);
        assert!(s.rows[2].is_free);
        let pct_sum: f32 = s.rows.iter().map(|r| r.share_pct).sum();
        assert!((pct_sum - 100.0).abs() < 0.05, "share_pct sum was {pct_sum}");
    }

    #[test]
    fn session_breakdown_filters_by_timestamp_and_never_mislables_history() {
        let old = accounts::UsageEvent {
            ts_utc: 1_000,
            model_key: "Claude · claude-opus-5-5".into(),
            input: 1000,
            output: 500,
            cache: 0,
            thinking: 0,
            api_cost_usd: 1.0,
            is_free: false,
            project: None,
            latency_ms: 0,
            succeeded: true,
            undone: false,
            steered: false,
            task_category: None,
        };
        let cur = accounts::UsageEvent {
            ts_utc: 2_500,
            model_key: "AGY · gemini-4-neon".into(),
            input: 400,
            output: 100,
            cache: 200,
            thinking: 50,
            api_cost_usd: 0.01,
            is_free: false,
            project: None,
            latency_ms: 0,
            succeeded: true,
            undone: false,
            steered: false,
            task_category: None,
        };
        let s = aggregate_session_model_breakdown(&[old.clone(), cur], 2_000, &[]);
        assert_eq!(s.rows.len(), 1);
        assert_eq!(s.rows[0].kind, Some(AgentKind::Antigravity));
        assert_eq!(s.rows[0].model_label, "gemini-4-neon");
        assert_eq!(s.total_tokens, 750);

        let empty = aggregate_session_model_breakdown(&[old], 2_000, &[]);
        assert!(empty.rows.is_empty());
        assert_eq!(empty.total_tokens, 0);
    }

    #[test]
    fn period_breakdown_uses_per_model_token_splits() {
        let period = accounts::UsagePeriodSummary {
            by_model: vec![
                accounts::UsagePeriodModelRow {
                    model_key: "Codex · gpt-6.2-sol".into(),
                    input: 300,
                    output: 200,
                    cache: 900,
                    thinking: 0,
                    tokens: 500,
                    turns: 2,
                    api_cost_usd: 0.04,
                    is_free: false,
                },
                accounts::UsagePeriodModelRow {
                    model_key: "Claude · claude-sonnet-5-5".into(),
                    input: 100,
                    output: 100,
                    cache: 300,
                    thinking: 0,
                    tokens: 500,
                    turns: 1,
                    api_cost_usd: 0.08,
                    is_free: false,
                },
            ],
            ..Default::default()
        };
        let s = aggregate_period_model_breakdown(&period);
        assert_eq!(s.rows.len(), 2);
        // Tie on total_tokens (500) breaks by api_usd descending -> Claude first.
        assert_eq!(s.rows[0].kind, Some(AgentKind::ClaudeCode));
        assert_eq!(s.rows[1].kind, Some(AgentKind::CodexCli));
        assert_eq!(s.cache_tokens, 1_200);
        assert_eq!(s.input_tokens, 400);
        assert!((s.rows[0].share_pct - 50.0).abs() < 0.01);
        assert!((s.cache_hit_pct - 75.0).abs() < 0.01);
    }

    #[test]
    fn right_panel_mode_syncs_flags_and_priority() {
        for mode in [
            RightPanelMode::Menu,
            RightPanelMode::Usage,
            RightPanelMode::Terminal,
            RightPanelMode::Preview,
            RightPanelMode::Explorer,
            RightPanelMode::Diff,
            RightPanelMode::Media,
        ] {
            let (menu, terminal, preview, roblox, changes, media) = mode.to_flags();
            assert_eq!(
                RightPanelMode::from_flags(menu, false, terminal, preview, roblox, changes, media),
                mode
            );
        }
        // Priority: Menu beats everything, Subagent beats Terminal/Preview/etc.
        assert_eq!(
            RightPanelMode::from_flags(true, true, true, true, true, true, true),
            RightPanelMode::Menu
        );
        assert_eq!(
            RightPanelMode::from_flags(false, true, true, true, true, true, true),
            RightPanelMode::Subagent
        );
        assert_eq!(
            RightPanelMode::from_flags(false, false, false, false, false, false, false),
            RightPanelMode::Usage
        );
    }
}
