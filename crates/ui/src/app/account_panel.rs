//! Token usage and live system performance for the right drawer.
mod model_row;
mod performance;
mod tiles;

use super::*;
use crate::readability::ui_px;

impl AgentCockpitApp {
    pub(in crate::app) fn render_account_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let lang = self.ui_language;
        let is_en = lang == crate::i18n::UiLanguage::En;
        let pal = crate::theme::current_palette();
        let rp_card_bg = pal.glass_panel_card_bg();
        let rp_card_border = pal.glass_border();
        let row_hover = pal.row_hover;

        let thread = self.active_thread_ref();
        let is_session_scope = self.right_panel_breakdown_scope == BreakdownScope::CurrentSession;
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
            .then(|| thread.and_then(|t| t.turns.iter().rev().find(|turn| !turn.is_user)))
            .flatten();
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

        v_flex()
            .w_full()
            .max_h(gpui::relative(1.0))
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
                                        "Session & performance",
                                        "Sesión y rendimiento",
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_0p5()
                            .child(panel_close())
                            .map(Self::drawer_actions),
                    ),
            )
            .child(
                div()
                    .id("right-panel-scroll")
                    .min_h_0()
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
                                    .child(tiles::render(&breakdown, lang, cx))
                                    .when(breakdown.cache_tokens > 0, |card| {
                                        card.child(performance::meter(
                                            crate::i18n::tr(lang, "Cache reuse", "Reutilización de caché"),
                                            breakdown.cache_hit_pct,
                                            String::new(),
                                            true,
                                        ))
                                    })
                                    .when_some(latest, |card, turn| {
                                        let card = card.when(turn.usage.total_for(turn.kind) > 0, |card| {
                                            card.child(
                                                h_flex()
                                                    .flex_wrap()
                                                    .gap_1()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(crate::i18n::tr(lang, "Last turn", "Último turno"))
                                                    .child(format!("↑ {}   ↓ {}", fmt_tokens(turn.usage.input), fmt_tokens(turn.usage.output))),
                                            )
                                        });
                                        let model = self.current_model();
                                        let used = dispatch_turns::turn_context_tokens_per_step(turn);
                                        card.when_some(model.context_window.filter(|&n| n > 0 && used > 0 && turn.kind == model.kind && turn.model_label == model.label), |card, limit| {
                                            card.child(performance::meter(
                                                crate::i18n::tr(lang, "Context ≈", "Contexto ≈"),
                                                used as f32 * 100.0 / limit as f32,
                                                format!("{} / {}", fmt_tokens(used), fmt_tokens(limit)),
                                                false,
                                            ))
                                        })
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
                                                    |(mi, row)| model_row::render(mi, row, is_en, cx),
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
                            .child(performance::LiveCard)
                            .child(
                                h_flex()
                                    .w_full()
                                    .flex_wrap()
                                    .justify_between()
                                    .child(
                                        Button::new("rp-open-accounts")
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::User)
                                            .label(crate::i18n::tr(lang, "Manage accounts", "Cuentas IA"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.modal_standalone = false;
                                                this.active_modal = Some(ActiveModal::Accounts);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("rp-open-full-usage")
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::ExternalLink)
                                            .label(crate::i18n::tr(lang, "Full Usage", "Ver usos completos"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.modal_standalone = false;
                                                this.active_modal = Some(ActiveModal::Usage);
                                                this.refresh_all_accounts_telemetry(cx);
                                                this.refresh_colab_status_async(cx);
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    ),
            )
    }
}
