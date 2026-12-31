//! Controls for the full-app warm/yellow light filter inside the Appearance modal.

use super::*;
use crate::readability::ui_px;
use crate::theme::warm_filter::WARM_FILTER_PRESETS;
use orchestrator_runtime::app_settings::{
    MAX_WARM_FILTER_PCT, MIN_WARM_FILTER_PCT, clamp_warm_filter_pct,
};

impl AgentCockpitApp {
    pub(in crate::app) fn set_warm_filter(
        &mut self,
        enabled: bool,
        pct: u8,
        cx: &mut Context<Self>,
    ) {
        self.theme_warm_filter = enabled;
        self.theme_warm_filter_pct = clamp_warm_filter_pct(pct);
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn render_warm_filter_controls(
        &self,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let accent = cx.theme().primary;
        let pct = clamp_warm_filter_pct(self.theme_warm_filter_pct);
        let pill_bg = if is_dark {
            gpui::hsla(0.0, 0.0, 1.0, 0.05)
        } else {
            gpui::hsla(0.0, 0.0, 0.0, 0.03)
        };
        let active_bg = gpui::hsla(38.0 / 360.0, 0.92, 0.54, if is_dark { 0.22 } else { 0.24 });
        let active_border = gpui::hsla(38.0 / 360.0, 0.92, 0.54, 0.65);

        v_flex()
            .w_full()
            .gap_1p5()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Warm filter intensity",
                                "Intensidad de luz cálida",
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(format!("{pct}%")),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .flex_wrap()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .flex_wrap()
                            .children(WARM_FILTER_PRESETS.iter().map(|&(preset_pct, en, es)| {
                                let selected = pct == preset_pct;
                                let label = crate::i18n::tr(lang, en, es);
                                h_flex()
                                    .id(("theme-warm-preset", preset_pct as usize))
                                    .map(|b| cockpit_button::keyboard_button(b, label))
                                    .aria_toggled(selected.into())
                                    .px_2()
                                    .h(ui_px(24.))
                                    .items_center()
                                    .rounded_full()
                                    .cursor_pointer()
                                    .border_1()
                                    .border_color(if selected { active_border } else { gpui::transparent_black() })
                                    .bg(if selected { active_bg } else { pill_bg })
                                    .text_size(ui_px(11.))
                                    .font_weight(if selected {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .text_color(if selected { fg } else { muted })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_warm_filter(true, preset_pct, cx);
                                    }))
                                    .child(format!("{label} ({preset_pct}%)"))
                            })),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("theme-warm-dec")
                                    .xsmall()
                                    .rounded_full()
                                    .outline()
                                    .label("−")
                                    .disabled(pct <= MIN_WARM_FILTER_PCT)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let cur = clamp_warm_filter_pct(this.theme_warm_filter_pct);
                                        let next = cur.saturating_sub(10).max(MIN_WARM_FILTER_PCT);
                                        this.set_warm_filter(true, next, cx);
                                    })),
                            )
                            .child(
                                Button::new("theme-warm-inc")
                                    .xsmall()
                                    .rounded_full()
                                    .outline()
                                    .label("+")
                                    .disabled(pct >= MAX_WARM_FILTER_PCT)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let cur = clamp_warm_filter_pct(this.theme_warm_filter_pct);
                                        let next = cur.saturating_add(10).min(MAX_WARM_FILTER_PCT);
                                        this.set_warm_filter(true, next, cx);
                                    })),
                            ),
                    ),
            )
            .when(pct >= 75, |col| {
                col.child(
                    div()
                        .text_size(ui_px(10.5))
                        .text_color(accent)
                        .child(crate::i18n::tr(
                            lang,
                            "Night comfort active across workspace, modals, and overlays.",
                            "Confort nocturno activo en toda la app, modales y capas.",
                        )),
                )
            })
    }
}
