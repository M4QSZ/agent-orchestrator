use super::*;

pub(super) fn render(
    mi: usize,
    row: &ModelBreakdownRow,
    is_en: bool,
    cx: &gpui::App,
) -> impl IntoElement + use<> {
    let pal = crate::theme::current_palette();
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let is_dark = cx.theme().is_dark();
    let row_hover = pal.row_hover;
    let brand_col = match row.kind {
        Some(k) if !pal.monochrome => {
            crate::usage_ring::brand_accent_for_model(k, &row.model_label, is_dark)
        }
        _ => pal.primary,
    };
    let mark = match row.kind {
        Some(k) => crate::usage_ring::provider_mark_for_model(k, &row.model_label, brand_col, 13.),
        None => Icon::new(LucideIconName::Sparkles)
            .size(ui_px(12.))
            .text_color(muted)
            .into_any_element(),
    };
    let bar_frac = (row.share_pct / 100.0).clamp(0.03, 1.0);
    let cost_line = if row.is_free {
        if is_en {
            format!("$0 free (API equiv ~${:.2})", row.api_usd)
        } else {
            format!("$0 gratis (equiv. API ~${:.2})", row.api_usd)
        }
    } else {
        format!("~${:.4} API", row.api_usd)
    };
    let think_part = if row.thinking > 0 {
        if is_en {
            format!(" · {} reasoning", fmt_tokens(row.thinking))
        } else {
            format!(" · {} razonamiento", fmt_tokens(row.thinking))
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
    let shown_name = compact_model_row_name(&row.model_label);

    let primary = cx.theme().primary;
    v_flex()
        .id(("rp-model-row", mi))
        .w_full()
        .px_1p5()
        .py_1()
        .gap_1()
        .rounded(crate::theme::radius::control())
        .hover(move |s| s.bg(row_hover))
        .tooltip(move |w, cx| make_wrapped_tooltip(row_tip.clone(), w, cx))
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
                                .font_weight(gpui::FontWeight::NORMAL)
                                .text_color(fg)
                                .truncate()
                                .child(shown_name),
                        ),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .text_size(ui_px(10.5))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .text_color(muted)
                                .child(format!(
                                    "{} · {}t",
                                    fmt_tokens(row.total_tokens),
                                    row.turns
                                )),
                        )
                        .child(if row.is_free {
                            div()
                                .text_size(ui_px(10.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(if pal.monochrome { fg } else { primary })
                                .child("$0")
                        } else {
                            div()
                                .text_size(ui_px(10.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(fg)
                                .child(format!("~${:.2}", row.api_usd))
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
                        .h(ui_px(3.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(pal.row_hover)
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(bar_frac))
                                .rounded_full()
                                .bg(brand_col),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(ui_px(10.))
                        .font_weight(gpui::FontWeight::NORMAL)
                        .text_color(muted)
                        .child(format!("{:.0}%", row.share_pct)),
                ),
        )
}
