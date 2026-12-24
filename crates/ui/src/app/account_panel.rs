//! Panel lateral de sesión activa, desglose por modelo y cuotas en vivo.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_account_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let track_bg = cx.theme().muted;
        let lang = self.ui_language;
        let is_en = lang == crate::i18n::UiLanguage::En;
        let pal = crate::theme::current_palette();
        let rp_card_bg = pal.glass_panel_card_bg();
        let rp_card_border = pal.glass_border();
        let row_hover = pal.row_hover;

        let thread = self.active_thread_ref();
        let is_session_scope =
            self.right_panel_breakdown_scope == BreakdownScope::CurrentSession;
        let breakdown = if is_session_scope {
            aggregate_session_model_breakdown(
                &self.usage_events,
                self.session_started_utc,
                &self.threads,
            )
        } else {
            thread
                .map(aggregate_thread_model_breakdown)
                .unwrap_or_default()
        };

        let latest = (!is_session_scope)
            .then(|| {
                thread.and_then(|t| t.turns.iter().rev().find(|turn| !turn.is_user))
            })
            .flatten();
        let (last_input, last_output) =
            latest.map_or((0, 0), |turn| (turn.usage.input, turn.usage.output));
        let last_reported = last_input.saturating_add(last_output).max(1);

        let panel_close = || {
            Button::new("rp-account-close")
                .xsmall()
                .rounded_full()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::tr(
                    lang,
                    "Back to panels menu",
                    "Volver a paneles y herramientas",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_right_panel_mode(state::RightPanelMode::Menu);
                    this.right_panel_tab_seq = this.right_panel_tab_seq.wrapping_add(1);
                    cx.notify();
                }))
        };
        let win_ctrl_pad = self.right_panel_win_ctrl_pad();

        let scope_subtitle = if is_session_scope {
            crate::i18n::tr(lang, "tokens · this session", "tokens · esta sesión")
        } else {
            crate::i18n::tr(lang, "tokens · this chat", "tokens · este chat")
        };
        let footer_label = if is_session_scope {
            crate::i18n::tr(lang, "Session total", "Total de la sesión")
        } else {
            crate::i18n::tr(lang, "Chat total", "Total del chat")
        };

        let api_pill_bg = if pal.monochrome {
            pal.pill_active_bg
        } else {
            crate::theme::rgba_with_alpha(pal.ok_hex, if is_dark { 0.16 } else { 0.13 })
        };
        let api_pill_border = if pal.monochrome {
            pal.border
        } else {
            crate::theme::rgba_with_alpha(pal.ok_hex, 0.34)
        };
        let api_pill_fg = if pal.monochrome {
            fg
        } else {
            gpui::rgb_to_hsla(pal.ok)
        };

        // Visible engines for Card 2 (all connected or with active quota windows)
        let all_engines: [(AgentKind, &'static str); 4] = [
            (AgentKind::ClaudeCode, "rp-q-cl"),
            (AgentKind::CodexCli, "rp-q-cx"),
            (AgentKind::Antigravity, "rp-q-ag"),
            (AgentKind::OpenCode, "rp-q-oc"),
        ];
        let visible_engines: Vec<(usize, AgentKind, &'static str, accounts::AccountTelemetry)> =
            all_engines
                .into_iter()
                .filter_map(|(k, win_prefix)| {
                    let slot = kind_slot(k);
                    let tel = self.account_telemetry[slot].clone().unwrap_or_default();
                    let visible = tel.logged_in
                        || !tel.windows.is_empty()
                        || tel.auth_state.as_ref().is_some_and(|s| {
                            matches!(
                                s,
                                accounts::AuthState::Connected
                                    | accounts::AuthState::TokenNeedsRefresh { .. }
                                    | accounts::AuthState::ProbeError {
                                        transient: true,
                                        ..
                                    }
                            )
                        });
                    visible.then_some((slot, k, win_prefix, tel))
                })
                .collect();
        let connected_count = visible_engines.len();
        let active_thread_quota = thread.and_then(|t| t.quota.clone());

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
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .min_w_0()
                            .overflow_hidden()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Icon::new(LucideIconName::Zap)
                                    .size(ui_px(13.5))
                                    .text_color(muted),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Session & Quotas",
                                        "Sesión y Cuotas",
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_0p5()
                            .child(
                                Button::new("rp-refresh-all")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Refresh accounts and quotas",
                                        "Actualizar cuentas y cuotas",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_all_accounts_telemetry_force(cx);
                                    })),
                            )
                            .child(panel_close())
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
                            // --- CARD 1 (PRIMARY): SESSION BREAKDOWN BY MODEL ---
                            .child(
                                v_flex()
                                    .p_3p5()
                                    .gap_3()
                                    .rounded(crate::theme::radius::surface())
                                    .when(!cfg!(target_os = "windows"), |d| {
                                        d.rounded_smoothing_ios()
                                    })
                                    .border_1()
                                    .border_color(rp_card_border)
                                    .bg(rp_card_bg)
                                    // Header + Scope toggle (This chat | Session)
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .justify_between()
                                            .items_center()
                                            .flex_wrap()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(muted)
                                                    .child(crate::i18n::tr(
                                                        lang,
                                                        "Breakdown by model",
                                                        "Desglose por modelo",
                                                    )),
                                            )
                                            .child(
                                                h_flex()
                                                    .p(ui_px(2.))
                                                    .gap(ui_px(2.))
                                                    .rounded_full()
                                                    .bg(pal.pill_bg)
                                                    .border_1()
                                                    .border_color(pal.hairline)
                                                    .children(
                                                        [
                                                            (
                                                                BreakdownScope::ActiveChat,
                                                                crate::i18n::tr(
                                                                    lang,
                                                                    "This chat",
                                                                    "Este chat",
                                                                ),
                                                            ),
                                                            (
                                                                BreakdownScope::CurrentSession,
                                                                crate::i18n::tr(
                                                                    lang,
                                                                    "Session",
                                                                    "Sesión",
                                                                ),
                                                            ),
                                                        ]
                                                        .into_iter()
                                                        .enumerate()
                                                        .map(|(ix, (scope, lbl))| {
                                                            let sel = if is_session_scope {
                                                                scope
                                                                    == BreakdownScope::CurrentSession
                                                            } else {
                                                                scope == BreakdownScope::ActiveChat
                                                            };
                                                            div()
                                                                .id(("rp-scope-pill", ix))
                                                                .px_2()
                                                                .py(ui_px(2.))
                                                                .rounded_full()
                                                                .cursor_pointer()
                                                                .text_size(ui_px(10.5))
                                                                .font_weight(if sel {
                                                                    gpui::FontWeight::SEMIBOLD
                                                                } else {
                                                                    gpui::FontWeight::MEDIUM
                                                                })
                                                                .when(sel, |d| {
                                                                    d.bg(pal.row_active)
                                                                        .border_1()
                                                                        .border_color(
                                                                            pal.row_active_border,
                                                                        )
                                                                        .text_color(fg)
                                                                })
                                                                .when(!sel, |d| {
                                                                    d.border_1()
                                                                        .border_color(rgba(
                                                                            0x00000000,
                                                                        ))
                                                                        .text_color(muted)
                                                                        .hover(move |s| {
                                                                            s.bg(row_hover)
                                                                                .text_color(fg)
                                                                        })
                                                                })
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        this.right_panel_breakdown_scope = scope;
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child(lbl)
                                                        }),
                                                    ),
                                            ),
                                    )
                                    // Hero total tokens + ~$API badge
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .min_w_0()
                                                    .items_baseline()
                                                    .gap_1p5()
                                                    .flex_wrap()
                                                    .child(
                                                        div()
                                                            .text_size(
                                                                crate::theme::type_scale::hero(),
                                                            )
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(fg)
                                                            .child(fmt_tokens(
                                                                breakdown.total_tokens,
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(muted)
                                                            .child(if breakdown.turns > 0 {
                                                                format!(
                                                                    "{scope_subtitle} · {}t",
                                                                    breakdown.turns
                                                                )
                                                            } else {
                                                                scope_subtitle.to_string()
                                                            }),
                                                    ),
                                            )
                                            .when(breakdown.api_usd > 0.0005, |r| {
                                                r.child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_2p5()
                                                        .py(ui_px(2.5))
                                                        .rounded_full()
                                                        .bg(api_pill_bg)
                                                        .border_1()
                                                        .border_color(api_pill_border)
                                                        .text_size(ui_px(11.))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(api_pill_fg)
                                                        .child(format!(
                                                            "~${:.2}",
                                                            breakdown.api_usd
                                                        )),
                                                )
                                            }),
                                    )
                                    // Compact In / Out / Cache tiles (+ Reasoning when > 0)
                                    .child({
                                        let tile = |label: String,
                                                    val: String,
                                                    dot_col: gpui::Rgba| {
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
                                                        .child(
                                                            div()
                                                                .size(ui_px(6.))
                                                                .flex_shrink_0()
                                                                .rounded_full()
                                                                .bg(dot_col),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(ui_px(10.5))
                                                                .text_color(muted)
                                                                .truncate()
                                                                .child(label),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(fg)
                                                        .child(val),
                                                )
                                        };
                                        let cache_lbl = if breakdown.cache_hit_pct >= 1.0 {
                                            format!(
                                                "{} ({:.0}%)",
                                                crate::i18n::tr(lang, "Cache", "Caché"),
                                                breakdown.cache_hit_pct
                                            )
                                        } else {
                                            crate::i18n::tr(lang, "Cache", "Caché").to_string()
                                        };
                                        if breakdown.thinking_tokens > 0 {
                                            v_flex()
                                                .w_full()
                                                .gap_1p5()
                                                .child(
                                                    h_flex()
                                                        .w_full()
                                                        .gap_1p5()
                                                        .child(tile(
                                                            crate::i18n::tr(
                                                                lang, "Input", "Entrada",
                                                            )
                                                            .to_string(),
                                                            fmt_tokens(breakdown.input_tokens),
                                                            pal.primary,
                                                        ))
                                                        .child(tile(
                                                            crate::i18n::tr(
                                                                lang, "Output", "Salida",
                                                            )
                                                            .to_string(),
                                                            fmt_tokens(breakdown.output_tokens),
                                                            pal.ok,
                                                        )),
                                                )
                                                .child(
                                                    h_flex()
                                                        .w_full()
                                                        .gap_1p5()
                                                        .child(tile(
                                                            cache_lbl,
                                                            fmt_tokens(breakdown.cache_tokens),
                                                            pal.sel,
                                                        ))
                                                        .child(tile(
                                                            crate::i18n::tr(
                                                                lang,
                                                                "Reasoning",
                                                                "Razonamiento",
                                                            )
                                                            .to_string(),
                                                            fmt_tokens(breakdown.thinking_tokens),
                                                            pal.warn,
                                                        )),
                                                )
                                        } else {
                                            v_flex().w_full().gap_1p5().child(
                                                h_flex()
                                                    .w_full()
                                                    .gap_1p5()
                                                    .child(tile(
                                                        crate::i18n::tr(lang, "Input", "Entrada")
                                                            .to_string(),
                                                        fmt_tokens(breakdown.input_tokens),
                                                        pal.primary,
                                                    ))
                                                    .child(tile(
                                                        crate::i18n::tr(lang, "Output", "Salida")
                                                            .to_string(),
                                                        fmt_tokens(breakdown.output_tokens),
                                                        pal.ok,
                                                    ))
                                                    .child(tile(
                                                        cache_lbl,
                                                        fmt_tokens(breakdown.cache_tokens),
                                                        pal.sel,
                                                    )),
                                            )
                                        }
                                    })
                                    // Last-turn ratio bar (only in ActiveChat scope)
                                    .when(latest.is_some(), |card| {
                                        card.child(
                                            v_flex()
                                                .w_full()
                                                .p_2p5()
                                                .gap_1p5()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .child(
                                                    h_flex()
                                                        .w_full()
                                                        .justify_between()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .text_size(ui_px(11.))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(fg)
                                                                .child(crate::i18n::tr(
                                                                    lang,
                                                                    "Last turn",
                                                                    "Último turno",
                                                                )),
                                                        )
                                                        .when(
                                                            last_input > 0 || last_output > 0,
                                                            |r| {
                                                                r.child(
                                                                    div()
                                                                        .text_size(ui_px(11.))
                                                                        .font_weight(
                                                                            gpui::FontWeight::MEDIUM,
                                                                        )
                                                                        .text_color(muted)
                                                                        .child(format!(
                                                                            "{} / {}",
                                                                            fmt_tokens(last_input),
                                                                            fmt_tokens(last_output)
                                                                        )),
                                                                )
                                                            },
                                                        ),
                                                )
                                                .when(
                                                    last_input > 0 || last_output > 0,
                                                    |box_el| {
                                                        let in_frac = (last_input as f32
                                                            / last_reported as f32)
                                                            .clamp(0.06, 0.94);
                                                        let out_frac = (1.0 - in_frac).max(0.06);
                                                        box_el.child(
                                                            h_flex()
                                                                .w_full()
                                                                .h(ui_px(7.))
                                                                .gap(ui_px(2.))
                                                                .rounded_full()
                                                                .overflow_hidden()
                                                                .bg(pal.row_hover)
                                                                .child(
                                                                    div()
                                                                        .h_full()
                                                                        .w(gpui::relative(in_frac))
                                                                        .rounded_full()
                                                                        .bg(pal.primary),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .h_full()
                                                                        .w(gpui::relative(
                                                                            out_frac,
                                                                        ))
                                                                        .rounded_full()
                                                                        .bg(pal.ok),
                                                                ),
                                                        )
                                                    },
                                                )
                                                .when(
                                                    last_input == 0 && last_output == 0,
                                                    |box_el| {
                                                        box_el.child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(muted)
                                                                .child(crate::i18n::tr(
                                                                    lang,
                                                                    "The engine hasn't reported tokens yet.",
                                                                    "El motor aún no informó tokens.",
                                                                )),
                                                        )
                                                    },
                                                ),
                                        )
                                    })
                                    // Full per-model breakdown list (not capped at 5)
                                    .when(breakdown.rows.is_empty(), |card| {
                                        card.child(
                                            div()
                                                .px_2p5()
                                                .py_2()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .text_xs()
                                                .text_color(muted)
                                                .child(if is_session_scope {
                                                    crate::i18n::tr(
                                                        lang,
                                                        "No token usage recorded in this session yet.",
                                                        "Aún no hay consumo registrado en esta sesión.",
                                                    )
                                                } else {
                                                    crate::i18n::tr(
                                                        lang,
                                                        "No token usage recorded in this chat yet.",
                                                        "Aún no hay consumo registrado en este chat.",
                                                    )
                                                }),
                                        )
                                    })
                                    .when(!breakdown.rows.is_empty(), |card| {
                                        card.child(
                                            v_flex()
                                                .w_full()
                                                .gap_1p5()
                                                .children(breakdown.rows.iter().enumerate().map(
                                                    |(mi, row)| {
                                                        let brand_col = match row.kind {
                                                            Some(k) if !pal.monochrome => {
                                                                crate::usage_ring::brand_accent_for_model(
                                                                    k,
                                                                    &row.model_label,
                                                                    is_dark,
                                                                )
                                                            }
                                                            _ => pal.primary,
                                                        };
                                                        let mark = match row.kind {
                                                            Some(k) => {
                                                                crate::usage_ring::provider_mark_for_model(
                                                                    k,
                                                                    &row.model_label,
                                                                    brand_col,
                                                                    13.,
                                                                )
                                                            }
                                                            None => Icon::new(LucideIconName::Sparkles)
                                                                .size(ui_px(12.))
                                                                .text_color(muted)
                                                                .into_any_element(),
                                                        };
                                                        let bar_frac = (row.share_pct / 100.0)
                                                            .clamp(0.03, 1.0);
                                                        let cost_line = if row.is_free {
                                                            if is_en {
                                                                format!(
                                                                    "$0 free (API equiv ~${:.2})",
                                                                    row.api_usd
                                                                )
                                                            } else {
                                                                format!(
                                                                    "$0 gratis (equiv. API ~${:.2})",
                                                                    row.api_usd
                                                                )
                                                            }
                                                        } else {
                                                            format!("~${:.4} API", row.api_usd)
                                                        };
                                                        let think_part = if row.thinking > 0 {
                                                            if is_en {
                                                                format!(
                                                                    " · {} reasoning",
                                                                    fmt_tokens(row.thinking)
                                                                )
                                                            } else {
                                                                format!(
                                                                    " · {} razonamiento",
                                                                    fmt_tokens(row.thinking)
                                                                )
                                                            }
                                                        } else {
                                                            String::new()
                                                        };
                                                        let row_tip = if is_en {
                                                            format!(
                                                                "{} ({:.1}%)\n• {} in · {} out · {} cache{}\n• {} turn(s) · {}",
                                                                row.model_key,
                                                                row.share_pct,
                                                                fmt_tokens(row.input),
                                                                fmt_tokens(row.output),
                                                                fmt_tokens(row.cache),
                                                                think_part,
                                                                row.turns,
                                                                cost_line,
                                                            )
                                                        } else {
                                                            format!(
                                                                "{} ({:.1}%)\n• {} entrada · {} salida · {} caché{}\n• {} turno(s) · {}",
                                                                row.model_key,
                                                                row.share_pct,
                                                                fmt_tokens(row.input),
                                                                fmt_tokens(row.output),
                                                                fmt_tokens(row.cache),
                                                                think_part,
                                                                row.turns,
                                                                cost_line,
                                                            )
                                                        };
                                                        let shown_name =
                                                            compact_model_row_name(&row.model_label);

                                                        v_flex()
                                                            .id(("rp-model-row", mi))
                                                            .w_full()
                                                            .px_2p5()
                                                            .py_1p5()
                                                            .gap_1()
                                                            .rounded(crate::theme::radius::control())
                                                            .bg(pal.pill_bg)
                                                            .border_1()
                                                            .border_color(pal.hairline)
                                                            .hover(move |s| s.bg(row_hover))
                                                            .tooltip(move |w, cx| {
                                                                make_wrapped_tooltip(
                                                                    row_tip.clone(),
                                                                    w,
                                                                    cx,
                                                                )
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
                                                                            .child(mark)
                                                                            .child(
                                                                                div()
                                                                                    .text_xs()
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::MEDIUM,
                                                                                    )
                                                                                    .text_color(fg)
                                                                                    .truncate()
                                                                                    .child(
                                                                                        shown_name,
                                                                                    ),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        h_flex()
                                                                            .flex_shrink_0()
                                                                            .items_center()
                                                                            .gap_1p5()
                                                                            .child(
                                                                                div()
                                                                                    .text_size(
                                                                                        ui_px(10.5),
                                                                                    )
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::MEDIUM,
                                                                                    )
                                                                                    .text_color(
                                                                                        muted,
                                                                                    )
                                                                                    .child(format!(
                                                                                        "{} · {}t",
                                                                                        fmt_tokens(
                                                                                            row.total_tokens
                                                                                        ),
                                                                                        row.turns
                                                                                    )),
                                                                            )
                                                                            .child(if row.is_free {
                                                                                menu_pill_badge(
                                                                                    "$0",
                                                                                    true,
                                                                                    true,
                                                                                    is_dark,
                                                                                    fg,
                                                                                    muted,
                                                                                )
                                                                                .into_any_element()
                                                                            } else {
                                                                                div()
                                                                                    .text_size(
                                                                                        ui_px(10.5),
                                                                                    )
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::SEMIBOLD,
                                                                                    )
                                                                                    .text_color(fg)
                                                                                    .child(format!(
                                                                                        "~${:.2}",
                                                                                        row.api_usd
                                                                                    ))
                                                                                    .into_any_element(
                                                                                    )
                                                                            }),
                                                                    ),
                                                            )
                                                            .child(
                                                                h_flex()
                                                                    .w_full()
                                                                    .items_center()
                                                                    .gap_2()
                                                                    .child(
                                                                        div()
                                                                            .flex_1()
                                                                            .h(ui_px(3.5))
                                                                            .rounded_full()
                                                                            .overflow_hidden()
                                                                            .bg(pal.row_hover)
                                                                            .child(
                                                                                div()
                                                                                    .h_full()
                                                                                    .w(gpui::relative(
                                                                                        bar_frac,
                                                                                    ))
                                                                                    .rounded_full()
                                                                                    .bg(brand_col),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .flex_shrink_0()
                                                                            .text_size(ui_px(9.5))
                                                                            .text_color(muted)
                                                                            .child(format!(
                                                                                "{:.0}%",
                                                                                row.share_pct
                                                                            )),
                                                                    ),
                                                            )
                                                    },
                                                )),
                                        )
                                    })
                                    // Exact matching scope total pill footer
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
                                                    .text_color(fg)
                                                    .child(footer_label),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(11.5))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(pal.primary)
                                                    .child(format!(
                                                        "{} · ~${:.2}",
                                                        fmt_tokens(breakdown.total_tokens),
                                                        breakdown.api_usd
                                                    )),
                                            ),
                                    ),
                            )
                            // --- CARD 2: COMPACT ALL-ENGINES LIVE QUOTAS ---
                            .child(
                                v_flex()
                                    .p_3()
                                    .gap_2()
                                    .rounded(crate::theme::radius::surface())
                                    .when(!cfg!(target_os = "windows"), |d| {
                                        d.rounded_smoothing_ios()
                                    })
                                    .border_1()
                                    .border_color(rp_card_border)
                                    .bg(rp_card_bg)
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(muted)
                                                    .child(crate::i18n::tr(
                                                        lang,
                                                        "Live Quotas",
                                                        "Cuotas en vivo",
                                                    )),
                                            )
                                            .when(connected_count > 0, |r| {
                                                r.child(menu_pill_badge(
                                                    format!("{connected_count}/4"),
                                                    true,
                                                    false,
                                                    is_dark,
                                                    fg,
                                                    muted,
                                                ))
                                            }),
                                    )
                                    .when(visible_engines.is_empty(), |col| {
                                        col.child(
                                            div()
                                                .px_2p5()
                                                .py_2()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .text_xs()
                                                .text_color(muted)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "No connected AI engines yet.",
                                                    "Aún no hay motores IA conectados.",
                                                )),
                                        )
                                    })
                                    .children(visible_engines.into_iter().map(
                                        |(slot, k, win_prefix, tel)| {
                                            let tip = self.exact_engine_hover_summary(k);
                                            let badge_text = tel.plan_label.clone().or_else(|| {
                                                match tel.auth_state.as_ref() {
                                                    Some(accounts::AuthState::TokenNeedsRefresh {
                                                        ..
                                                    }) => Some(
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Auto-refresh",
                                                            "Auto-renovar",
                                                        )
                                                        .to_string(),
                                                    ),
                                                    Some(accounts::AuthState::ProbeError {
                                                        transient: true,
                                                        proxy_error,
                                                    }) => Some(
                                                        if *proxy_error {
                                                            crate::i18n::tr(
                                                                lang,
                                                                "Waiting VPN…",
                                                                "Esperando VPN…",
                                                            )
                                                        } else {
                                                            crate::i18n::tr(
                                                                lang,
                                                                "Verifying…",
                                                                "Comprobando…",
                                                            )
                                                        }
                                                        .to_string(),
                                                    ),
                                                    _ if tel.logged_in => Some(
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Connected",
                                                            "Conectado",
                                                        )
                                                        .to_string(),
                                                    ),
                                                    _ => None,
                                                }
                                            });
                                            v_flex()
                                                .id(("rp-quota-eng", slot))
                                                .w_full()
                                                .p_2()
                                                .gap_1p5()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .tooltip(move |w, cx| {
                                                    make_wrapped_tooltip(tip.clone(), w, cx)
                                                })
                                                .child(
                                                    h_flex()
                                                        .w_full()
                                                        .justify_between()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(
                                                            h_flex()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .items_center()
                                                                .gap_1p5()
                                                                .child(
                                                                    crate::usage_ring::provider_mark(
                                                                        k,
                                                                        kind_accent(k, is_dark),
                                                                        13.,
                                                                    ),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_xs()
                                                                        .font_weight(
                                                                            gpui::FontWeight::SEMIBOLD,
                                                                        )
                                                                        .text_color(fg)
                                                                        .truncate()
                                                                        .child(k.display_name()),
                                                                ),
                                                        )
                                                        .when_some(badge_text, |row, lbl| {
                                                            row.child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .px_2()
                                                                    .py(ui_px(1.5))
                                                                    .rounded_full()
                                                                    .bg(pal.row_hover)
                                                                    .text_size(ui_px(9.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::MEDIUM,
                                                                    )
                                                                    .text_color(muted)
                                                                    .child(lbl),
                                                            )
                                                        }),
                                                )
                                                .when(tel.windows.is_empty(), |col| {
                                                    col.child(
                                                        div()
                                                            .text_size(ui_px(10.5))
                                                            .text_color(muted)
                                                            .child(
                                                                tel.note.clone().unwrap_or_else(
                                                                    || {
                                                                        crate::i18n::tr(
                                                                            lang,
                                                                            "Connected · no active quota window",
                                                                            "Conectado · sin ventana activa",
                                                                        )
                                                                        .to_string()
                                                                    },
                                                                ),
                                                            ),
                                                    )
                                                })
                                                .children(render_quota_bars(
                                                    win_prefix,
                                                    &tel.windows,
                                                    track_bg,
                                                    muted,
                                                ))
                                        },
                                    ))
                                    .when_some(active_thread_quota, |col, q| {
                                        col.child(
                                            div()
                                                .p_1p5()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .text_size(ui_px(11.))
                                                .text_color(fg)
                                                .child(if is_en {
                                                    format!("Live limit: {q}")
                                                } else {
                                                    format!("Límite vivo: {q}")
                                                }),
                                        )
                                    })
                                    // Footer quick actions: Manage accounts + Full Usage
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .pt_1p5()
                                            .border_t_1()
                                            .border_color(pal.hairline)
                                            .items_center()
                                            .justify_between()
                                            .gap_1p5()
                                            .flex_wrap()
                                            .child(
                                                Button::new("rp-open-accounts")
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(LucideIconName::User)
                                                    .label(crate::i18n::tr(
                                                        lang,
                                                        "Manage accounts",
                                                        "Cuentas IA",
                                                    ))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.modal_standalone = false;
                                                        this.active_modal =
                                                            Some(ActiveModal::Accounts);
                                                        cx.notify();
                                                    })),
                                            )
                                            .child(
                                                Button::new("rp-open-full-usage")
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(LucideIconName::ExternalLink)
                                                    .label(crate::i18n::tr(
                                                        lang,
                                                        "Full Usage",
                                                        "Ver usos completos",
                                                    ))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.modal_standalone = false;
                                                        this.active_modal =
                                                            Some(ActiveModal::Usage);
                                                        this.refresh_all_accounts_telemetry(cx);
                                                        this.refresh_colab_status_async(cx);
                                                        cx.notify();
                                                    })),
                                            ),
                                    ),
                            ),
                    ),
            )
    }
}
