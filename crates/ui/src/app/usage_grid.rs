// cockpit-size: Las filas y cabeceras dependen de las mismas métricas de columnas y del orden de proveedores.
//! Grilla determinista de cuotas por motor, barras de progreso y métricas de disco/sesión.

use crate::readability::ui_px;
use super::*;

/// Orden fijo y determinista de los 4 motores en el panel de Cuotas en vivo.
/// Las tarjetas nunca reordenan ni saltan izquierda/derecha al llegar telemetría.
pub(in crate::app) const QUOTA_ENGINE_ORDER: [AgentKind; 4] = [
    AgentKind::ClaudeCode,
    AgentKind::CodexCli,
    AgentKind::Antigravity,
    AgentKind::OpenCode,
];

/// Etiqueta oficial de cada tarjeta de motor en orden fijo.
pub(in crate::app) const fn quota_engine_title(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::ClaudeCode => "Claude Code",
        AgentKind::CodexCli => "Codex CLI",
        AgentKind::Antigravity => "Gemini · Antigravity",
        AgentKind::OpenCode => "OpenCode · Copilot",
    }
}

/// Filas fijas 2×2 para `render_usage_2x2_grid` (sin Masonry dinámico).
pub(in crate::app) const fn fixed_2x2_engine_rows() -> [[AgentKind; 2]; 2] {
    [
        [QUOTA_ENGINE_ORDER[0], QUOTA_ENGINE_ORDER[1]],
        [QUOTA_ENGINE_ORDER[2], QUOTA_ENGINE_ORDER[3]],
    ]
}

fn quota_engine_fallback_badge(kind: AgentKind, lang: crate::i18n::UiLanguage) -> &'static str {
    match kind {
        AgentKind::ClaudeCode => crate::i18n::tr(lang, "Signed out", "Sin sesión"),
        AgentKind::CodexCli => crate::i18n::tr(lang, "No data", "Sin datos"),
        AgentKind::Antigravity => crate::i18n::tr(lang, "Quota unverified", "Cuota sin verificar"),
        AgentKind::OpenCode => "OpenCode Free",
    }
}

fn quota_engine_src_tag(kind: AgentKind, lang: crate::i18n::UiLanguage) -> &'static str {
    match kind {
        AgentKind::ClaudeCode => crate::i18n::tr(lang, ".claude logs", "Logs .claude"),
        AgentKind::CodexCli => crate::i18n::tr(lang, ".codex sessions", "Sesiones .codex"),
        AgentKind::Antigravity => crate::i18n::tr(lang, "agy CLI", "CLI agy"),
        AgentKind::OpenCode => "OpenCode 7d",
    }
}

pub(in crate::app) fn metric_row(label: &str, value: String, muted: gpui::Hsla) -> impl IntoElement + use<> {
    h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(muted)
                .truncate()
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_shrink_0()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(value),
        )
}

#[allow(dead_code)]
pub(in crate::app) fn metric_row_tip(
    id: (&'static str, usize),
    label: &str,
    value: String,
    tip: String,
    muted: gpui::Hsla,
) -> impl IntoElement + use<> {
    let shown = compact_model_row_name(label);
    let row_hover = crate::theme::current_palette().row_hover;
    h_flex()
        .id(id)
        .w_full()
        .rounded_full()
        .px_2()
        .py(ui_px(3.))
        .hover(move |s| s.bg(row_hover))
        .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
        .justify_between()
        .items_center()
        .gap_2()
        .text_size(ui_px(11.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(muted)
                .truncate()
                .child(shown),
        )
        .child(
            div()
                .flex_shrink_0()
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(value),
        )
}

pub(in crate::app) fn render_quota_bars(
    id_prefix: &'static str,
    windows: &[accounts::PlanQuotaWindow],
    track_bg: gpui::Hsla,
    muted: gpui::Hsla,
) -> Vec<gpui::AnyElement> {
    let _ = track_bg;
    let bar_track = crate::theme::current_palette().row_active;
    let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
    windows
        .iter()
        .enumerate()
        .map(|(wix, w)| {
            let pct = w.used_percent.clamp(0.0, 100.0);
            let rem = (100.0 - pct).clamp(0.0, 100.0);
            let bar_color = crate::usage_ring::remaining_color(rem);
            let wtip = if is_en {
                format!(
                    "{}: {:.1}% used ({:.1}% available){}",
                    w.label,
                    pct,
                    rem,
                    w.reset_label
                        .as_deref()
                        .map(|r| format!("\nResets: {r}"))
                        .unwrap_or_default()
                )
            } else {
                format!(
                    "{}: {:.1}% usado ({:.1}% disponible){}",
                    w.label,
                    pct,
                    rem,
                    w.reset_label
                        .as_deref()
                        .map(|r| format!("\nReinicia: {r}"))
                        .unwrap_or_default()
                )
            };
            v_flex()
                .id((id_prefix, wix))
                .w_full()
                .tooltip(move |w, cx| make_wrapped_tooltip(wtip.clone(), w, cx))
                .gap(ui_px(4.))
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .gap_1p5()
                        .text_size(ui_px(11.))
                        .child(crate::usage_ring::mini_ring(Some(rem), 12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(crate::usage_ring::quota_label(&w.label)),
                        )
                        .when_some(w.reset_label.clone(), |line, reset| {
                            line.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .child(reset),
                            )
                        })
                        .child(
                            div()
                                .w(ui_px(36.))
                                .flex_shrink_0()
                                .text_right()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(bar_color)
                                .child(format!("{rem:.0}%")),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(ui_px(5.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(bar_track)
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(rem / 100.0))
                                .rounded_full()
                                .bg(bar_color),
                        ),
                )
                .into_any_element()
        })
        .collect()
}

pub(in crate::app) fn collect_disk_and_session_rows(
    kind: AgentKind,
    tel: &accounts::AccountTelemetry,
    session_models: &HashMap<String, UsageTotals>,
    src_tag: &str,
) -> Vec<(String, String, String)> {
    let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
    let available_lbl = if is_en { "Available" } else { "Disponible" };
    let prefix = format!("{} · ", kind_short(kind));
    let mut rows: Vec<(String, String, String)> = tel
        .models_usage
        .iter()
        .map(|m| {
            let tot = m.input_tokens
                + m.output_tokens
                + if kind == AgentKind::CodexCli {
                    0
                } else {
                    m.cache_tokens
                };
            let cost_lbl = m
                .cost_usd
                .filter(|&c| c > 0.0)
                .map(|c| format!(" · ${c:.4}"))
                .unwrap_or_default();
            let val = if tot > 0 {
                format!("{} ({}t{cost_lbl})", fmt_tokens(tot), m.turns)
            } else if m.turns > 0 {
                format!("{}t{cost_lbl}", m.turns)
            } else {
                available_lbl.into()
            };
            let tip = if tot > 0 || m.turns > 0 {
                if is_en {
                    format!(
                        "{} ({src_tag})\n• Input: {}\n• Output: {}\n• Cache: {}\n• Turns: {}{}",
                        m.model,
                        fmt_tokens(m.input_tokens),
                        fmt_tokens(m.output_tokens),
                        fmt_tokens(m.cache_tokens),
                        m.turns,
                        m.cost_usd
                            .map(|c| format!("\n• Cost: ${c:.4}"))
                            .unwrap_or_default()
                    )
                } else {
                    format!(
                        "{} ({src_tag})\n• Entrada: {}\n• Salida: {}\n• Caché: {}\n• Turnos: {}{}",
                        m.model,
                        fmt_tokens(m.input_tokens),
                        fmt_tokens(m.output_tokens),
                        fmt_tokens(m.cache_tokens),
                        m.turns,
                        m.cost_usd
                            .map(|c| format!("\n• Costo: ${c:.4}"))
                            .unwrap_or_default()
                    )
                }
            } else if is_en {
                format!("{}\n• Available model (0 tokens recorded yet)", m.model)
            } else {
                format!("{}\n• Modelo disponible (0 tokens registrados aún)", m.model)
            };
            (m.model.clone(), val, tip)
        })
        .collect();

    for (k, v) in session_models {
        let Some(m) = k.strip_prefix(&prefix) else {
            continue;
        };
        let norm = m.to_ascii_lowercase().replace(' ', "-");
        let sess_tip = if is_en {
            format!(
                "{m} (Cockpit total)\n• Input: {}\n• Output: {}\n• Cache: {}\n• Turns: {}{}",
                fmt_tokens(v.input),
                fmt_tokens(v.output),
                fmt_tokens(v.cache),
                v.turns,
                if v.has_cost {
                    format!("\n• Cost: ${:.4}", v.cost)
                } else {
                    String::new()
                }
            )
        } else {
            format!(
                "{m} (Acumulado Cockpit)\n• Entrada: {}\n• Salida: {}\n• Caché: {}\n• Turnos: {}{}",
                fmt_tokens(v.input),
                fmt_tokens(v.output),
                fmt_tokens(v.cache),
                v.turns,
                if v.has_cost {
                    format!("\n• Costo: ${:.4}", v.cost)
                } else {
                    String::new()
                }
            )
        };
        if let Some(found) = rows.iter_mut().find(|r| {
            r.0.eq_ignore_ascii_case(m)
                || r.0.eq_ignore_ascii_case(&norm)
                || r.0.contains(&norm)
                || norm.contains(&r.0)
        }) {
            if found.1 == available_lbl {
                found.1 = format!("{} ({}t)", fmt_tokens(v.total_for(kind)), v.turns);
                found.2 = sess_tip;
            } else {
                found.2.push_str(&format!("\n\n{sess_tip}"));
            }
        } else {
            rows.push((
                m.to_string(),
                format!("{} ({}t)", fmt_tokens(v.total_for(kind)), v.turns),
                sess_tip,
            ));
        }
    }
    rows
}

/// Resume el historial local de disco/sesión de un motor en una sola línea sutil
/// más un bloque para el tooltip, evitando inflar la altura de las tarjetas de cuota.
pub(in crate::app) fn summarize_engine_history(
    kind: AgentKind,
    tel: &accounts::AccountTelemetry,
    session_models: &HashMap<String, UsageTotals>,
    lang: crate::i18n::UiLanguage,
) -> (Option<String>, String) {
    let src_tag = quota_engine_src_tag(kind, lang);
    let rows = collect_disk_and_session_rows(kind, tel, session_models, src_tag);
    let prefix = format!("{} · ", kind_short(kind));

    let mut active_models = 0usize;
    let mut total_tok = 0u64;
    let mut total_turns = 0u32;
    let mut seen_names: Vec<String> = Vec::new();

    for m in &tel.models_usage {
        let tok = m.input_tokens
            + m.output_tokens
            + if kind == AgentKind::CodexCli {
                0
            } else {
                m.cache_tokens
            };
        if tok > 0 || m.turns > 0 {
            active_models += 1;
            total_tok = total_tok.saturating_add(tok);
            total_turns = total_turns.saturating_add(m.turns);
            seen_names.push(m.model.to_ascii_lowercase());
        }
    }
    for (k, v) in session_models {
        let Some(m) = k.strip_prefix(&prefix) else {
            continue;
        };
        let tok = v.total_for(kind);
        if tok == 0 && v.turns == 0 {
            continue;
        }
        let norm = m.to_ascii_lowercase().replace(' ', "-");
        let already_counted = seen_names
            .iter()
            .any(|s| s == &m.to_ascii_lowercase() || s == &norm || s.contains(&norm) || norm.contains(s.as_str()));
        if !already_counted {
            active_models += 1;
            total_tok = total_tok.saturating_add(tok);
            total_turns = total_turns.saturating_add(v.turns);
        }
    }

    let summary = if active_models > 0 && (total_tok > 0 || total_turns > 0) {
        let models_word = if lang == crate::i18n::UiLanguage::En {
            if active_models == 1 { "model" } else { "models" }
        } else if active_models == 1 {
            "modelo"
        } else {
            "modelos"
        };
        let label = crate::i18n::tr(lang, "History", "Histórico");
        Some(format!(
            "{label}: {active_models} {models_word} · {} tok · {total_turns}t",
            fmt_tokens(total_tok)
        ))
    } else {
        None
    };

    let mut tip_extra = String::new();
    if !rows.is_empty() {
        let hdr = crate::i18n::tr(lang, "Local history", "Historial local");
        tip_extra.push_str(&format!("\n\n— {hdr} ({src_tag}) —"));
        for (name, val, _) in rows.iter().take(6) {
            tip_extra.push_str(&format!("\n• {}: {val}", compact_model_row_name(name)));
        }
        if rows.len() > 6 {
            let more = rows.len() - 6;
            tip_extra.push_str(&format!(
                "\n• +{} {}",
                more,
                crate::i18n::tr(lang, "more models", "modelos más")
            ));
        }
    }

    (summary, tip_extra)
}

impl AgentCockpitApp {
    /// Renderiza las 4 tarjetas de cuotas en vivo en orden fijo y determinista
    /// (`Claude Code`, `Codex CLI`, `Gemini · Antigravity`, `OpenCode · Copilot`)
    /// para la columna izquierda de `Cuotas y Sesión`.
    pub(in crate::app) fn render_live_quota_cards(
        &self,
        engine_tips: &[String; 4],
        is_dark: bool,
        track_bg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let lang = self.ui_language;
        let win_prefixes = ["live-w-cl", "live-w-cx", "live-w-ag", "live-w-oc"];

        let cards: Vec<gpui::AnyElement> = QUOTA_ENGINE_ORDER
            .into_iter()
            .enumerate()
            .map(|(slot_ix, kind)| {
                let tel_opt = self.account_telemetry[slot_ix].as_ref();
                let tel = tel_opt.cloned().unwrap_or_default();
                let pf = accounts::preflight_engine_health(kind, tel_opt);
                let transient_auth = matches!(
                    tel.auth_state,
                    Some(
                        accounts::AuthState::TokenNeedsRefresh { .. }
                            | accounts::AuthState::ProbeError { transient: true, .. }
                    )
                );
                let session_expired =
                    matches!(tel.auth_state, Some(accounts::AuthState::SessionExpired));
                let needs_connect = session_expired
                    || (matches!(tel.auth_state, Some(accounts::AuthState::SignedOut))
                        && kind != AgentKind::OpenCode)
                    || (tel_opt.is_some()
                        && !tel.logged_in
                        && !transient_auth
                        && kind != AgentKind::OpenCode);

                let (history_line, history_tip) =
                    summarize_engine_history(kind, &tel, &self.usage_per_model, lang);
                let mut tip = engine_tips[slot_ix].clone();
                if !history_tip.is_empty() {
                    tip.push_str(&history_tip);
                }

                let mark_col = if theme_pal.monochrome {
                    theme_pal.primary
                } else {
                    kind_accent(kind, is_dark)
                };
                let pill_dot = if !needs_connect && pf.healthy {
                    theme_pal.ok
                } else {
                    theme_pal.warn
                };
                let badge_text = if needs_connect {
                    if session_expired {
                        crate::i18n::tr(lang, "Reconnect", "Reconectar").to_string()
                    } else {
                        crate::i18n::tr(lang, "Connect", "Conectar").to_string()
                    }
                } else {
                    tel.plan_label
                        .clone()
                        .unwrap_or_else(|| quota_engine_fallback_badge(kind, lang).to_string())
                };

                v_flex()
                    .id(("live-quota-card", slot_ix))
                    .w_full()
                    .min_w_0()
                    .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, surface, pal.hairline))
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
                                    .gap_1p5()
                                    .items_center()
                                    .child(crate::usage_ring::provider_mark(kind, mark_col, 14.))
                                    .when(
                                        kind == AgentKind::OpenCode && !tel.windows.is_empty(),
                                        |header| {
                                            header.child(
                                                gpui::svg()
                                                    .path("providers/copilot.svg")
                                                    .size(ui_px(13.))
                                                    .flex_shrink_0()
                                                    .text_color(muted),
                                            )
                                        },
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .truncate()
                                            .child(quota_engine_title(kind)),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .id(("live-quota-pill", slot_ix))
                                    .flex_shrink_0()
                                    .px_2()
                                    .py(ui_px(2.))
                                    .gap_1()
                                    .items_center()
                                    .rounded_full()
                                    .bg(pal.pill_bg)
                                    .border_1()
                                    .border_color(if theme_pal.high_contrast && needs_connect {
                                        theme_pal.warn
                                    } else {
                                        pal.hairline
                                    })
                                    .when(needs_connect, |el| {
                                        el.cursor_pointer()
                                            .hover(move |s| s.bg(row_hover))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.account_tab = kind;
                                                this.active_modal = Some(ActiveModal::Accounts);
                                                cx.notify();
                                            }))
                                    })
                                    .child(status_dot(pill_dot))
                                    .child(
                                        div()
                                            .text_size(ui_px(9.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(if needs_connect { fg } else { muted })
                                            .child(badge_text),
                                    ),
                            ),
                    )
                    .child(div().w_full().h(px(1.)).bg(pal.hairline))
                    .when(tel.windows.is_empty(), |card| {
                        let empty_msg = if tel.logged_in {
                            crate::i18n::tr(
                                lang,
                                "Connected · no active window",
                                "Conectado · sin ventana activa",
                            )
                        } else {
                            crate::i18n::tr(lang, "No quota data", "Sin datos de cuota")
                        };
                        card.child(
                            v_flex()
                                .gap_0p5()
                                .child(div().text_size(ui_px(11.)).text_color(muted).child(empty_msg))
                                .when_some(tel.note.clone(), |inner, note| {
                                    inner.child(
                                        div()
                                            .text_size(ui_px(10.))
                                            .text_color(muted)
                                            .truncate()
                                            .child(note),
                                    )
                                }),
                        )
                    })
                    .children(render_quota_bars(
                        win_prefixes[slot_ix],
                        &tel.windows,
                        track_bg,
                        muted,
                    ))
                    .when_some(history_line, |card, summary| {
                        card.child(
                            div()
                                .pt_1()
                                .border_t_1()
                                .border_color(pal.hairline)
                                .text_size(ui_px(10.))
                                .text_color(muted)
                                .truncate()
                                .child(summary),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .children(cards)
            .into_any_element()
    }
}

#[allow(dead_code, clippy::too_many_arguments)]
pub(in crate::app) fn render_usage_2x2_grid(
    id_prefix: &'static str,
    claude_t: &accounts::AccountTelemetry,
    codex_t: &accounts::AccountTelemetry,
    agy_t: &accounts::AccountTelemetry,
    oc_t: &accounts::AccountTelemetry,
    session_models: &HashMap<String, UsageTotals>,
    engine_tips: &[String; 4],
    row_limit: usize,
    show_notes: bool,
    is_dark: bool,
    card_bg: gpui::Hsla,
    track_bg: gpui::Hsla,
    border: gpui::Hsla,
    muted: gpui::Hsla,
) -> gpui::AnyElement {
    let _ = (card_bg, border, row_limit);
    let lang = crate::i18n::current();
    let pal = floating_palette(is_dark);
    let theme_pal = crate::theme::current_palette();
    let surface = modal_surface_bg(is_dark);
    let tels = [claude_t, codex_t, agy_t, oc_t];

    let win_prefixes = if id_prefix == "pop" {
        ["pop-w-cl", "pop-w-cx", "pop-w-ag", "pop-w-oc"]
    } else {
        ["full-w-cl", "full-w-cx", "full-w-ag", "full-w-oc"]
    };

    let make_card = |kind: AgentKind| {
        let slot_ix = kind_slot(kind);
        let tel = tels[slot_ix];
        let (history_line, history_tip) =
            summarize_engine_history(kind, tel, session_models, lang);
        let mut tip = engine_tips[slot_ix].clone();
        if !history_tip.is_empty() {
            tip.push_str(&history_tip);
        }
        let mark_col = if theme_pal.monochrome {
            theme_pal.primary
        } else {
            kind_accent(kind, is_dark)
        };
        let pf = accounts::preflight_engine_health(kind, Some(tel));
        let pill_dot = if pf.healthy {
            theme_pal.ok
        } else {
            theme_pal.warn
        };
        v_flex()
            .id((id_prefix, slot_ix + 10))
            .flex_1()
            .min_w_0()
            .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
            .p_3()
            .gap_2()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .map(|group| settings_section(group, surface, pal.hairline))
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
                            .gap_1p5()
                            .items_center()
                            .child(crate::usage_ring::provider_mark(kind, mark_col, 14.))
                            .when(
                                kind == AgentKind::OpenCode && !tel.windows.is_empty(),
                                |header| {
                                    header.child(
                                        gpui::svg()
                                            .path("providers/copilot.svg")
                                            .size(ui_px(13.))
                                            .flex_shrink_0()
                                            .text_color(muted),
                                    )
                                },
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(quota_engine_title(kind)),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .px_2()
                            .py(ui_px(1.5))
                            .gap_1()
                            .items_center()
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .child(status_dot(pill_dot))
                            .child(
                                div()
                                    .text_size(ui_px(9.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(tel.plan_label.clone().unwrap_or_else(|| {
                                        quota_engine_fallback_badge(kind, lang).to_string()
                                    })),
                            ),
                    ),
            )
            .child(div().w_full().h(px(1.)).bg(pal.hairline))
            .when(tel.windows.is_empty(), |card| {
                card.child(div().text_size(ui_px(11.)).text_color(muted).child(
                    if tel.logged_in {
                        crate::i18n::tr(
                            lang,
                            "Connected · no active window",
                            "Conectado · sin ventana activa",
                        )
                    } else {
                        crate::i18n::tr(lang, "No quota data", "Sin datos de cuota")
                    },
                ))
            })
            .children(render_quota_bars(
                win_prefixes[slot_ix],
                &tel.windows,
                track_bg,
                muted,
            ))
            .when_some(history_line, |card, summary| {
                card.child(
                    div()
                        .pt_1()
                        .border_t_1()
                        .border_color(pal.hairline)
                        .text_size(ui_px(10.))
                        .text_color(muted)
                        .truncate()
                        .child(summary),
                )
            })
            .when(show_notes && tel.windows.is_empty(), |c| {
                c.when_some(tel.note.clone(), |cc, note| {
                    cc.child(div().text_size(ui_px(10.)).text_color(muted).child(note))
                })
            })
            .into_any_element()
    };

    // Deterministic fixed-order 2×2 grid: Row 0 = [Claude, Codex], Row 1 = [Antigravity, OpenCode].
    let rows = fixed_2x2_engine_rows();
    v_flex()
        .w_full()
        .gap_2p5()
        .children(rows.into_iter().map(|[left_kind, right_kind]| {
            h_flex()
                .w_full()
                .items_start()
                .gap_2p5()
                .child(make_card(left_kind))
                .child(make_card(right_kind))
        }))
        .into_any_element()
}

pub(in crate::app) fn kind_slot(kind: AgentKind) -> usize {
    match kind {
        AgentKind::ClaudeCode => 0,
        AgentKind::CodexCli => 1,
        AgentKind::Antigravity => 2,
        AgentKind::OpenCode => 3,
    }
}

pub(in crate::app) fn pretty_provider_name(id: &str) -> String {
    match id.trim().to_ascii_lowercase().as_str() {
        "opencode-go" => "OpenCode Go".into(),
        "github-copilot" => "GitHub Copilot".into(),
        "groq" => "Groq".into(),
        "openrouter" => "OpenRouter".into(),
        "google" => "Google / Gemini Chat API".into(),
        "ofox" => "Ofox".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_engine_order_is_deterministic_four_engines() {
        assert_eq!(
            QUOTA_ENGINE_ORDER,
            [
                AgentKind::ClaudeCode,
                AgentKind::CodexCli,
                AgentKind::Antigravity,
                AgentKind::OpenCode,
            ]
        );
        for (idx, kind) in QUOTA_ENGINE_ORDER.into_iter().enumerate() {
            assert_eq!(kind_slot(kind), idx);
        }
        assert_eq!(
            QUOTA_ENGINE_ORDER.map(quota_engine_title),
            [
                "Claude Code",
                "Codex CLI",
                "Gemini · Antigravity",
                "OpenCode · Copilot",
            ]
        );
    }

    #[test]
    fn fixed_2x2_grid_rows_match_deterministic_order() {
        let rows = fixed_2x2_engine_rows();
        assert_eq!(rows[0], [AgentKind::ClaudeCode, AgentKind::CodexCli]);
        assert_eq!(rows[1], [AgentKind::Antigravity, AgentKind::OpenCode]);
        let flat: Vec<AgentKind> = rows.into_iter().flatten().collect();
        assert_eq!(flat.as_slice(), &QUOTA_ENGINE_ORDER);
    }

    #[test]
    fn summarize_engine_history_stays_compact_and_localized() {
        let empty = accounts::AccountTelemetry::default();
        let (none_line, empty_tip) = summarize_engine_history(
            AgentKind::ClaudeCode,
            &empty,
            &HashMap::new(),
            crate::i18n::UiLanguage::En,
        );
        assert!(none_line.is_none());
        assert!(empty_tip.is_empty());

        let mut tel = accounts::AccountTelemetry::default();
        tel.models_usage.push(accounts::ModelTokenStat {
            model: "claude-sonnet-4-6".into(),
            input_tokens: 12_000,
            output_tokens: 3_000,
            cache_tokens: 5_000,
            turns: 4,
            cost_usd: Some(0.12),
        });
        let (en_line, en_tip) = summarize_engine_history(
            AgentKind::ClaudeCode,
            &tel,
            &HashMap::new(),
            crate::i18n::UiLanguage::En,
        );
        let (es_line, es_tip) = summarize_engine_history(
            AgentKind::ClaudeCode,
            &tel,
            &HashMap::new(),
            crate::i18n::UiLanguage::Es,
        );
        assert!(en_line.as_deref().unwrap_or("").starts_with("History: 1 model"));
        assert!(es_line.as_deref().unwrap_or("").starts_with("Histórico: 1 modelo"));
        assert!(en_tip.contains("Local history"));
        assert!(es_tip.contains("Historial local"));
    }
}
