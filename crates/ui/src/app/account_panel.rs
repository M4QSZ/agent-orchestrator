//! Token usage and live system performance for the right drawer.
mod model_row;
mod performance;
mod summary;
mod tiles;

use super::*;
use crate::readability::ui_px;

impl AgentCockpitApp {
    pub(in crate::app) fn render_account_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let lang = self.ui_language;
        let is_en = lang == crate::i18n::UiLanguage::En;
        let pal = crate::theme::current_palette();

        let thread = self.active_thread_ref();
        let is_session_scope = self.right_panel_breakdown_scope == BreakdownScope::CurrentSession;
        let breakdown = if is_session_scope {
            aggregate_session_model_breakdown(
                &self.usage_events,
                self.session_started_utc,
                self.pending_usage.values(),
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
                                    .size(ui_px(13.))
                                    .text_color(muted),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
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
                    .p_2()
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                v_flex()
                                    .p_2p5()
                                    .gap_2()
                                    .rounded(crate::theme::radius::surface())
                                    .when(!cfg!(target_os = "windows"), |d| {
                                        d.rounded_smoothing_ios()
                                    })
                                    .bg(pal.glass_panel_card_bg())
                                    .child(summary::render(&breakdown, lang, is_session_scope, cx))
                                    .child(tiles::render(&breakdown, lang, cx))
                                    .when(breakdown.cache_tokens > 0, |card| {
                                        card.child(performance::meter(
                                            crate::i18n::tr(lang, "Cache reuse", "Reutilización de caché"),
                                            breakdown.cache_hit_pct,
                                            String::new(),
                                            true,
                                            cx,
                                        ))
                                    })
                                    .when_some(latest, |card, turn| {
                                        let card = card.when(turn.usage.total_for(turn.kind) > 0, |card| {
                                            card.child(
                                                h_flex()
                                                    .flex_wrap()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .text_size(ui_px(10.5))
                                                    .font_weight(gpui::FontWeight::NORMAL)
                                                    .text_color(muted)
                                                    .child(crate::i18n::tr(lang, "Last turn", "Último turno"))
                                                    .child(format!("↑ {}  ↓ {}", fmt_tokens(turn.usage.input), fmt_tokens(turn.usage.output))),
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
                                                cx,
                                            ))
                                        })
                                    })
                                    // Full per-model breakdown list (not capped at 5)
                                    .when(breakdown.rows.is_empty(), |card| {
                                        card.child(
                                            div()
                                                .px_2()
                                                .py_1p5()
                                                .rounded(crate::theme::radius::control())
                                                .bg(pal.pill_bg)
                                                .text_size(ui_px(11.))
                                                .font_weight(gpui::FontWeight::NORMAL)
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
                                                .gap_1()
                                                .children(breakdown.rows.iter().enumerate().map(
                                                    |(mi, row)| model_row::render(mi, row, is_en, cx),
                                                )),
                                        )
                                    }),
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
                                            .rounded_full()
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
                                            .rounded_full()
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
