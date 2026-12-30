use super::*;

pub(super) fn render(
    breakdown: &ModelBreakdownSummary,
    lang: crate::i18n::UiLanguage,
    cx: &gpui::App,
) -> impl IntoElement + use<> {
    let pal = crate::theme::current_palette();
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let tile = |label: String, val: String, dot_col: gpui::Rgba| {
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
    let cache_lbl = crate::i18n::tr(lang, "Cache", "Caché").to_string();
    if breakdown.thinking_tokens > 0 {
        v_flex()
            .w_full()
            .gap_1p5()
            .child(
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .child(tile(
                        crate::i18n::tr(lang, "Input", "Entrada").to_string(),
                        fmt_tokens(breakdown.input_tokens),
                        pal.primary,
                    ))
                    .child(tile(
                        crate::i18n::tr(lang, "Output", "Salida").to_string(),
                        fmt_tokens(breakdown.output_tokens),
                        pal.sel,
                    )),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .child(tile(cache_lbl, fmt_tokens(breakdown.cache_tokens), pal.ok))
                    .child(tile(
                        crate::i18n::tr(lang, "Reasoning", "Razonamiento").to_string(),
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
                    crate::i18n::tr(lang, "Input", "Entrada").to_string(),
                    fmt_tokens(breakdown.input_tokens),
                    pal.primary,
                ))
                .child(tile(
                    crate::i18n::tr(lang, "Output", "Salida").to_string(),
                    fmt_tokens(breakdown.output_tokens),
                    pal.sel,
                ))
                .child(tile(cache_lbl, fmt_tokens(breakdown.cache_tokens), pal.ok)),
        )
    }
}
