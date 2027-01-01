use super::*;

pub(super) fn render(
    breakdown: &ModelBreakdownSummary,
    lang: crate::i18n::UiLanguage,
    is_session_scope: bool,
    cx: &mut Context<AgentCockpitApp>,
) -> impl IntoElement + use<> {
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let primary = cx.theme().primary;
    let pal = crate::theme::current_palette();
    let row_hover = pal.row_hover;
    let scope_subtitle = if is_session_scope {
        crate::i18n::tr(lang, "this session", "esta sesión")
    } else {
        crate::i18n::tr(lang, "this chat", "este chat")
    };
    let meta = if breakdown.turns > 0 {
        format!("{scope_subtitle} · {}t", breakdown.turns)
    } else {
        scope_subtitle.to_string()
    };

    v_flex()
        .gap_1p5()
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap_1p5()
                .child(
                    div()
                        .text_size(ui_px(11.))
                        .font_weight(gpui::FontWeight::MEDIUM)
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
                                    BreakdownScope::CurrentSession,
                                    crate::i18n::tr(lang, "Session", "Sesión"),
                                ),
                                (
                                    BreakdownScope::ActiveChat,
                                    crate::i18n::tr(lang, "This chat", "Este chat"),
                                ),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(ix, (scope, lbl))| {
                                let sel = if is_session_scope {
                                    scope == BreakdownScope::CurrentSession
                                } else {
                                    scope == BreakdownScope::ActiveChat
                                };
                                div()
                                    .id(("rp-scope-pill", ix))
                                    .px_2()
                                    .py(ui_px(1.5))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(ui_px(10.5))
                                    .font_weight(if sel {
                                        gpui::FontWeight::MEDIUM
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .border_1()
                                    .border_color(if sel {
                                        pal.row_active_border
                                    } else {
                                        rgba(0x00000000)
                                    })
                                    .when(sel, |d| d.bg(pal.row_active).text_color(fg))
                                    .when(!sel, |d| {
                                        d.text_color(muted)
                                            .hover(move |s| s.bg(row_hover).text_color(fg))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.right_panel_breakdown_scope = scope;
                                        cx.notify();
                                    }))
                                    .child(lbl)
                            }),
                        ),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .items_baseline()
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
                                .text_size(ui_px(15.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(fg)
                                .child(fmt_tokens(breakdown.total_tokens)),
                        )
                        .child(
                            div()
                                .text_size(ui_px(11.))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .text_color(muted)
                                .child(meta),
                        ),
                )
                .when(breakdown.api_usd > 0.0005, |r| {
                    r.child(
                        div()
                            .flex_shrink_0()
                            .text_size(ui_px(11.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(if pal.monochrome { fg } else { primary })
                            .child(format!("~${:.2}", breakdown.api_usd)),
                    )
                }),
        )
}
