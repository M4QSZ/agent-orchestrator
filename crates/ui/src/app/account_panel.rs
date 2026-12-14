//! Panel lateral de cuentas conectadas, estado de sesión y cuotas rápidas.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_account_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let kind = self.account_tab;
        let slot = kind_slot(kind);
        let telemetry = self.account_telemetry[slot].clone().unwrap_or_default();
        let thread = self.active_thread_ref();
        let u = thread.map(|t| t.usage.clone()).unwrap_or_default();
        let chat_total = thread.map_or(0, ChatThread::reported_total);
        let latest = thread.and_then(|thread| thread.turns.iter().rev().find(|turn| !turn.is_user));
        let (input, output) = latest.map_or((0, 0), |turn| (turn.usage.input, turn.usage.output));
        let reported = input.saturating_add(output).max(1);
        let draft = self.prompt_input.read(cx).value().to_string();
        let estimate = router::estimate_prompt(&draft, self.attachments.iter().any(|attachment| attachment.is_image));
        let (_all_tokens, all_cost, has_cost) = self.threads.iter().fold(
            (0, 0., false),
            |(tokens, cost, has_cost), thread| {
                (tokens + thread.reported_total(), cost + thread.usage.cost, has_cost || thread.usage.has_cost)
            },
        );

        let (chat_api_usd, chat_by_model) = thread
            .map(thread_api_cost_breakdown)
            .unwrap_or_else(|| (0.0, Vec::new()));
        let (all_tokens, all_api_usd) = self.threads.iter().fold((0u64, 0.0f64), |(tok, usd), t| {
            let (t_usd, _) = thread_api_cost_breakdown(t);
            (tok + t.reported_total(), usd + t_usd)
        });
        let _ = (all_cost, has_cost);

        let pal = crate::theme::current_palette();
        let rp_card_bg = pal.glass_card_bg();
        let rp_card_border = pal.glass_border();
        let panel_close = || {
            Button::new("rp-account-close")
                .xsmall()
                .rounded_full()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t("Close right panel", "Cerrar panel derecho"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.right_panel_open = false;
                    cx.notify();
                }))
        };
        let win_ctrl_pad = self.right_panel_win_ctrl_pad();

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                h_flex()
                    .h(ui_px(36.))
                    .flex_shrink_0()
                    .px_3()
                    .when(win_ctrl_pad > 0.0, |row| row.pr(ui_px(win_ctrl_pad)))
                    .when(cfg!(target_os = "windows"), |row| row.child(panel_close()))
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .when(cfg!(target_os = "windows"), |title| title.min_w_0().overflow_hidden())
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(LucideIconName::User).size(ui_px(13.5)).text_color(muted))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(crate::i18n::t("Account · Tokens · BYOK", "Cuenta · Tokens · BYOK")),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_0p5()
                            .child(
                                Button::new("rp-open-native-browser")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::Monitor)
                                    .tooltip(crate::i18n::t("Open built-in browser", "Abrir navegador interno"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_preview_panel(cx);
                                    })),
                            )
                            .child(
                                Button::new("rp-refresh-all")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .tooltip(crate::i18n::t("Refresh accounts and quotas", "Actualizar cuentas y cuotas"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_all_accounts_telemetry_force(cx);
                                    })),
                            )
                            .when(!cfg!(target_os = "windows"), |row| row.child(panel_close()))
                            .map(Self::drawer_actions),
                    ),
            )
            .child(
                div()
                    .id("right-panel-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_2p5()
                    .child(
                        v_flex()
                            .gap_2p5()
                            // --- CARD 2: TOKENS & API EQUIVALENT COST ---
                            // --- CARD 1: TOKENS & API VALUE (redesigned clean KPI layout — #31) ---
                            .child(
                                v_flex()
                                    .p_3p5()
                                    .gap_3()
                                    .rounded(crate::theme::radius::surface())
                                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                    .border_1()
                                    .border_color(rp_card_border)
                                    .bg(rp_card_bg)
                                    // Header + API Value pill
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(muted)
                                                    .child(crate::i18n::t("Tokens & API Value", "Tokens y Valor API")),
                                            )
                                            .when(chat_api_usd > 0.0005, |r| {
                                                r.child(
                                                    div()
                                                        .px_2p5()
                                                        .py(ui_px(2.5))
                                                        .rounded_full()
                                                        .bg(crate::theme::rgba_with_alpha(pal.ok_hex, if is_dark { 0.16 } else { 0.13 }))
                                                        .border_1()
                                                        .border_color(crate::theme::rgba_with_alpha(pal.ok_hex, 0.34))
                                                        .text_size(ui_px(11.))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(pal.ok)
                                                        .child(format!("~${chat_api_usd:.2}")),
                                                )
                                            }),
                                    )
                                    // Hero KPI
                                    .child(
                                        h_flex()
                                            .items_baseline()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_size(crate::theme::type_scale::hero())
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .child(fmt_tokens(chat_total)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(muted)
                                                    .child(crate::i18n::t("tokens · this chat", "tokens · este chat")),
                                            ),
                                    )
                                    // Compact 2x2 KPI tile grid
                                    .child({
                                        let tile = |label: &'static str, val: String, dot_col: gpui::Rgba| {
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .px_2p5()
                                                .py_2()
                                                .gap_0p5()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .child(div().size(ui_px(6.)).rounded_full().bg(dot_col))
                                                        .child(div().text_size(ui_px(10.5)).text_color(muted).truncate().child(label)),
                                                )
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .child(val),
                                                )
                                        };
                                        v_flex()
                                            .w_full()
                                            .gap_1p5()
                                            .child(
                                                h_flex()
                                                    .w_full()
                                                    .gap_1p5()
                                                    .child(tile(crate::i18n::t("Input", "Entrada"), fmt_tokens(u.input), pal.primary))
                                                    .child(tile(crate::i18n::t("Output", "Salida"), fmt_tokens(u.output), pal.ok)),
                                            )
                                            .child(
                                                h_flex()
                                                    .w_full()
                                                    .gap_1p5()
                                                    .child(tile(crate::i18n::t("Cache", "Caché"), fmt_tokens(u.cache), pal.sel))
                                                    .when(u.thinking > 0, |r| {
                                                        r.child(tile(crate::i18n::t("Reasoning", "Razonamiento"), fmt_tokens(u.thinking), pal.warn))
                                                    }),
                                            )
                                    })
                                    // Last turn pill bar (100% rounded_full)
                                    .when(latest.is_some(), |card| {
                                        card.child(
                                            v_flex()
                                                .w_full()
                                                .p_2p5()
                                                .gap_1p5()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .child(
                                                    h_flex()
                                                        .w_full()
                                                        .justify_between()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .text_size(ui_px(11.))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .child(crate::i18n::t("Last turn", "Último turno")),
                                                        )
                                                        .when(input > 0 || output > 0, |r| {
                                                            r.child(
                                                                div()
                                                                    .text_size(ui_px(11.))
                                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                                    .text_color(muted)
                                                                    .child(format!("{} / {}", fmt_tokens(input), fmt_tokens(output))),
                                                            )
                                                        }),
                                                )
                                                .when(input > 0 || output > 0, |box_el| {
                                                    let in_frac = (input as f32 / reported as f32).clamp(0.06, 0.94);
                                                    let out_frac = (1.0 - in_frac).max(0.06);
                                                    box_el.child(
                                                        h_flex()
                                                            .w_full()
                                                            .h(ui_px(8.))
                                                            .gap(ui_px(2.))
                                                            .rounded_full()
                                                            .overflow_hidden()
                                                            .bg(pal.row_hover)
                                                            .child(div().h_full().w(gpui::relative(in_frac)).rounded_full().bg(pal.primary))
                                                            .child(div().h_full().w(gpui::relative(out_frac)).rounded_full().bg(pal.ok)),
                                                    )
                                                })
                                                .when(input == 0 && output == 0, |box_el| {
                                                    box_el.child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(muted)
                                                            .child(crate::i18n::t("The engine hasn't reported tokens yet.", "El motor aún no informó tokens.")),
                                                    )
                                                }),
                                        )
                                    })
                                    // Model breakdown list
                                    .when(!chat_by_model.is_empty(), |card| {
                                        card.child(
                                            v_flex()
                                                .w_full()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .text_size(ui_px(11.))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(muted)
                                                        .child(crate::i18n::t("By model (session)", "Por modelo (sesión)")),
                                                )
                                                .children(chat_by_model.into_iter().take(5).enumerate().map(|(mi, (m, tok, usd, is_free))| {
                                                    let dot_col = match mi % 4 {
                                                        0 => pal.primary,
                                                        1 => pal.sel,
                                                        2 => pal.ok,
                                                        _ => pal.warn,
                                                    };
                                                    h_flex()
                                                        .w_full()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap_2()
                                                        .px_2p5()
                                                        .py_1p5()
                                                        .rounded_full()
                                                        .bg(pal.pill_bg)
                                                        .child(
                                                            h_flex()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .items_center()
                                                                .gap_1p5()
                                                                .child(div().size(ui_px(7.)).rounded_full().flex_shrink_0().bg(dot_col))
                                                                .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).truncate().child(m)),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_shrink_0()
                                                                .text_size(ui_px(11.))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(muted)
                                                                .child(if is_free {
                                                                    format!("{} · $0", fmt_tokens(tok))
                                                                } else {
                                                                    format!("{} · ~${usd:.2}", fmt_tokens(tok))
                                                                }),
                                                        )
                                                })),
                                        )
                                    })
                                    // Session total pill footer
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .justify_between()
                                            .px_3()
                                            .py_1p5()
                                            .rounded_full()
                                            .bg(pal.accent_tint)
                                            .border_1()
                                            .border_color(pal.accent_border)
                                            .child(
                                                div()
                                                    .text_size(ui_px(11.))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .child(crate::i18n::t("Session total", "Total sesión")),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(11.5))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(pal.primary)
                                                    .child(format!("{} · ~${all_api_usd:.2}", fmt_tokens(all_tokens))),
                                            ),
                                    ),
                            )
                            .when(estimate.score > 0, |column| {
                                column.child(v_flex().p_2p5().gap_1().rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios()).border_1().border_color(rp_card_border).bg(rp_card_bg)
                                    .child(metric_row(crate::i18n::t("Estimated complexity", "Complejidad estimada"), format!("{}/100", estimate.score), muted))
                                    .child(div().h(ui_px(6.)).rounded_full().overflow_hidden().bg(cx.theme().muted)
                                        .child(div().h_full().w(gpui::relative(f32::from(estimate.score) / 100.)).bg(cx.theme().primary)))
                                    .child(div().text_xs().text_color(muted).child(estimate.reason)))
                            })
                            .child(
                                v_flex()
                                    .p_2p5()
                                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                    .border_1()
                                    .border_color(rp_card_border)
                                    .bg(rp_card_bg)
                                    .child(self.render_account_switcher_body("rp-acc", true, cx)),
                            )
                            // --- CARD 3: PLAN QUOTA / REMAINING BARS ---
                            .child(
                                v_flex()
                                    .p_2p5()
                                    .gap_2()
                                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                    .border_1()
                                    .border_color(rp_card_border)
                                    .bg(rp_card_bg)
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .child(crate::i18n::t("Plan Quota", "Cuota del Plan")),
                                            )
                                            .when_some(telemetry.plan_label.clone(), |r, plan| {
                                                r.child(
                                                    div()
                                                        .px_2()
                                                        .py(ui_px(1.5))
                                                        .rounded_full()
                                                        .bg(pal.pill_bg)
                                                        .text_size(ui_px(9.5))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(muted)
                                                        .child(plan),
                                                )
                                            }),
                                    )
                                    .when(telemetry.windows.is_empty(), |col| {
                                        col.child(div().text_xs().text_color(muted).child(crate::i18n::t("No quota data", "Cuota sin datos")))
                                    })
                                    .children(render_quota_bars(
                                        "account-quota",
                                        &telemetry.windows,
                                        cx.theme().muted,
                                        muted,
                                    ))
                                    .when_some(thread.and_then(|t| t.quota.clone()), |col, q| {
                                        col.child(
                                            div()
                                                .p_1p5()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .text_size(ui_px(11.))
                                                .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                    format!("Live limit: {q}")
                                                } else {
                                                    format!("Límite vivo: {q}")
                                                }),
                                        )
                                    })
                                    .when_some(telemetry.note.clone(), |col, note| {
                                        col.child(div().text_size(ui_px(10.)).text_color(muted).child(note))
                                    }),
                            )
                            .when_some(self.github_user.clone(), |col, gh| {
                                col.child(
                                    v_flex()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                        .border_1()
                                        .border_color(rp_card_border)
                                        .bg(rp_card_bg)
                                        .child(metric_row("GitHub CLI", format!("@{gh}"), muted)),
                                )
                            }),
                    ),
            )
    }
}
