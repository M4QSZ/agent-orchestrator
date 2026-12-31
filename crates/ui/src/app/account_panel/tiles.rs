use super::*;

pub(super) fn render(
    breakdown: &ModelBreakdownSummary,
    lang: crate::i18n::UiLanguage,
    cx: &gpui::App,
) -> impl IntoElement + use<> {
    let pal = crate::theme::current_palette();
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let metric = |label: &'static str, val: String, dot_col: gpui::Rgba| {
        h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_between()
            .gap_1p5()
            .child(
                h_flex()
                    .min_w_0()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .size(ui_px(5.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(if pal.monochrome { pal.primary } else { dot_col }),
                    )
                    .child(
                        div()
                            .text_size(ui_px(10.5))
                            .font_weight(gpui::FontWeight::NORMAL)
                            .text_color(muted)
                            .truncate()
                            .child(label),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(ui_px(11.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(fg)
                    .child(val),
            )
    };

    let row_one = h_flex()
        .w_full()
        .gap_3()
        .child(metric(
            crate::i18n::tr(lang, "Input", "Entrada"),
            fmt_tokens(breakdown.input_tokens),
            pal.primary,
        ))
        .child(metric(
            crate::i18n::tr(lang, "Output", "Salida"),
            fmt_tokens(breakdown.output_tokens),
            pal.sel,
        ));

    let cache_cell = metric(
        crate::i18n::tr(lang, "Cache", "Caché"),
        fmt_tokens(breakdown.cache_tokens),
        pal.ok,
    );

    let row_two = h_flex()
        .w_full()
        .gap_3()
        .child(cache_cell)
        .child(if breakdown.thinking_tokens > 0 {
            metric(
                crate::i18n::tr(lang, "Reasoning", "Razonamiento"),
                fmt_tokens(breakdown.thinking_tokens),
                pal.warn,
            )
            .into_any_element()
        } else {
            div().flex_1().min_w_0().into_any_element()
        });

    v_flex().w_full().py(ui_px(2.)).gap_1().child(row_one).child(row_two)
}
