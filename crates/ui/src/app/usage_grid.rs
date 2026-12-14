//! Grilla 2x2 de cuotas por motor, barras de progreso y métricas de disco/sesión.

use crate::readability::ui_px;
use super::*;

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
        .rounded(crate::theme::radius::compact())
        .px_1p5()
        .py(ui_px(2.5))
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
    windows
        .iter()
        .enumerate()
        .map(|(wix, w)| {
            let pct = w.used_percent.clamp(0.0, 100.0);
            let rem = (100.0 - pct).clamp(0.0, 100.0);
            let bar_color = crate::usage_ring::remaining_color(rem);
            let wtip = format!(
                "{}: {:.1}% usado ({:.1}% disponible){}",
                w.label,
                pct,
                rem,
                w.reset_label
                    .as_deref()
                    .map(|r| format!("\nReinicia: {r}"))
                    .unwrap_or_default()
            );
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
    let prefix = format!("{} · ", kind_short(kind));
    let mut rows: Vec<(String, String, String)> = tel
        .models_usage
        .iter()
        .map(|m| {
            let tot = m.input_tokens + m.output_tokens
                + if kind == AgentKind::CodexCli { 0 } else { m.cache_tokens };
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
                "Disponible".into()
            };
            let tip = if tot > 0 || m.turns > 0 {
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
        let sess_tip = format!(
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
        );
        if let Some(found) = rows.iter_mut().find(|r| {
            r.0.eq_ignore_ascii_case(m)
                || r.0.eq_ignore_ascii_case(&norm)
                || r.0.contains(&norm)
                || norm.contains(&r.0)
        }) {
            if found.1 == "Disponible" {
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

#[allow(clippy::too_many_arguments)]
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
    let claude_rows = collect_disk_and_session_rows(
        AgentKind::ClaudeCode,
        claude_t,
        session_models,
        "Logs .claude",
    );

    let codex_rows = collect_disk_and_session_rows(
        AgentKind::CodexCli,
        codex_t,
        session_models,
        "Sesiones .codex",
    );
    let agy_rows = collect_disk_and_session_rows(
        AgentKind::Antigravity,
        agy_t,
        session_models,
        "CLI agy",
    );
    let oc_rows = collect_disk_and_session_rows(
        AgentKind::OpenCode,
        oc_t,
        session_models,
        "OpenCode 7d",
    );

    let _ = (card_bg, border);
    let pal = floating_palette(is_dark);
    let surface = modal_surface_bg(is_dark);

    let make_card = |slot_ix: usize,
                     kind: AgentKind,
                     title: &'static str,
                     tel: &accounts::AccountTelemetry,
                     fallback_badge: &str,
                     rows: Vec<(String, String, String)>,
                     win_prefix: &'static str,
                     row_prefix: &'static str| {
        let tip = engine_tips[slot_ix].clone();
        let has_rows = !rows.is_empty();
        v_flex()
            .id((id_prefix, slot_ix + 10))
            .w_full()
            .min_w_0()
            .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
            .p_3p5()
            .gap_2p5()
            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(surface)
            .border_1()
            .border_color(pal.hairline)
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
                            .child(crate::usage_ring::provider_mark(kind, kind_accent(kind, is_dark), 14.))
                            .when(kind == AgentKind::OpenCode && !tel.windows.is_empty(), |header| {
                                header.child(gpui::svg().path("providers/copilot.svg").size(ui_px(13.))
                                    .flex_shrink_0().text_color(muted))
                            })
                            .child(div().flex_1().min_w_0().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).truncate().child(title)),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py(ui_px(1.5))
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .text_size(ui_px(9.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(
                                tel.plan_label
                                    .clone()
                                    .unwrap_or_else(|| fallback_badge.to_string()),
                            ),
                    ),
            )
            .child(div().w_full().h(px(1.)).bg(pal.hairline))
            .when(tel.windows.is_empty(), |card| {
                card.child(div().text_size(ui_px(11.)).text_color(muted).child(
                    if tel.logged_in {
                        "Conectado · sin ventana activa"
                    } else {
                        "Sin datos de cuota"
                    },
                ))
            })
            .children(render_quota_bars(win_prefix, &tel.windows, track_bg, muted))
            .when(has_rows, |card| {
                card.child(
                    v_flex()
                        .pt_1p5()
                        .mt_0p5()
                        .gap_0p5()
                        .border_t_1()
                        .border_color(pal.hairline)
                        .children(
                            rows.into_iter()
                                .take(row_limit)
                                .enumerate()
                                .map(|(ix, (m, val, rtip))| metric_row_tip((row_prefix, ix), &m, val, rtip, muted)),
                        ),
                )
            })
            .when(show_notes && tel.windows.is_empty() && !has_rows, |c| {
                c.when_some(tel.note.clone(), |cc, note| {
                    cc.child(div().text_size(ui_px(10.)).text_color(muted).child(note))
                })
            })
    };

    let (p0, p1, p2, p3, w0, w1, w2, w3) = if id_prefix == "pop" {
        (
            "pop-cl",
            "pop-cx",
            "pop-ag",
            "pop-oc",
            "pop-w-cl",
            "pop-w-cx",
            "pop-w-ag",
            "pop-w-oc",
        )
    } else {
        (
            "full-cl",
            "full-cx",
            "full-ag",
            "full-oc",
            "full-w-cl",
            "full-w-cx",
            "full-w-ag",
            "full-w-oc",
        )
    };

    // Masonry / Pinterest 2-column layout: balances card heights dynamically so short cards
    // never leave empty vertical voids beside tall cards.
    let estimate_h = |tel: &accounts::AccountTelemetry, row_count: usize| -> usize {
        let base = 64usize;
        let wins = if tel.windows.is_empty() { 26 } else { tel.windows.len() * 34 };
        let rows_h = row_count.min(row_limit) * 24 + if row_count > 0 { 16 } else { 0 };
        base + wins + rows_h
    };
    let cards: Vec<(usize, gpui::AnyElement)> = vec![
        (
            estimate_h(claude_t, claude_rows.len()),
            make_card(
                0,
                AgentKind::ClaudeCode,
                "Claude Code",
                claude_t,
                "Sin sesión",
                claude_rows,
                w0,
                p0,
            )
            .into_any_element(),
        ),
        (
            estimate_h(codex_t, codex_rows.len()),
            make_card(
                1,
                AgentKind::CodexCli,
                "Codex CLI",
                codex_t,
                "Sin datos",
                codex_rows,
                w1,
                p1,
            )
            .into_any_element(),
        ),
        (
            estimate_h(agy_t, agy_rows.len()),
            make_card(
                2,
                AgentKind::Antigravity,
                "Gemini · Antigravity",
                agy_t,
                "Cuota sin verificar",
                agy_rows,
                w2,
                p2,
            )
            .into_any_element(),
        ),
        (
            estimate_h(oc_t, oc_rows.len()),
            make_card(
                3,
                AgentKind::OpenCode,
                "OpenCode · Copilot",
                oc_t,
                "OpenCode Free",
                oc_rows,
                w3,
                p3,
            )
            .into_any_element(),
        ),
    ];

    let mut left_col: Vec<gpui::AnyElement> = Vec::with_capacity(2);
    let mut right_col: Vec<gpui::AnyElement> = Vec::with_capacity(2);
    let mut left_h = 0usize;
    let mut right_h = 0usize;
    for (h, card) in cards {
        if left_h <= right_h {
            left_col.push(card);
            left_h += h;
        } else {
            right_col.push(card);
            right_h += h;
        }
    }

    h_flex()
        .w_full()
        .items_start()
        .gap_2p5()
        .child(v_flex().flex_1().min_w_0().gap_2p5().children(left_col))
        .child(v_flex().flex_1().min_w_0().gap_2p5().children(right_col))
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

