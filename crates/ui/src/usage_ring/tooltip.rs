//! Tooltip accesible de cuotas disponibles para Claude, Codex, Antigravity y OpenCode.

use crate::readability::ui_px;
use gpui::{ParentElement, Styled, div, prelude::FluentBuilder as _, px};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use orchestrator_core::AgentKind;
use orchestrator_runtime::accounts::AccountTelemetry;

use super::animations::mini_ring;
use super::branding::provider_mark;

/// Devuelve el color semántico (`ok`/`warn`/`err`) de la paleta activa según el porcentaje restante.
pub fn remaining_color(remaining: f32) -> gpui::Rgba {
    let pal = crate::theme::current_palette();
    if remaining >= 50. {
        pal.ok
    } else if remaining >= 15. {
        pal.warn
    } else {
        pal.err
    }
}

/// Normaliza las etiquetas de ventana de cuota a un formato compacto en español.
pub fn quota_label(label: &str) -> String {
    label
        .replace("Weekly Limit Remaining", "7 días")
        .replace("Five Hour Limit Remaining", "5 horas")
        .replace("Weekly Limit", "7 días")
        .replace("Five Hour Limit", "5 horas")
        .replace("Gemini Models", "Gemini")
        .replace("Claude and GPT models", "Claude / GPT")
        .replace("Gemini 4 Argon · Gemini 4 Argon", "Gemini 4 Argon")
}

/// Construye el tooltip flotante con las ventanas de uso reales de cada proveedor.
pub fn tooltip(
    telemetry: [Option<AccountTelemetry>; 4],
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> gpui::AnyView {
    let pal_shell = crate::theme::current_palette();
    let is_dark_shell = pal_shell.is_dark;
    let shell_bg = pal_shell.popover;
    let shell_border = pal_shell.border;
    let shell_shadow = vec![
        gpui::BoxShadow::new(
            px(0.),
            px(12.),
            gpui::hsla(0., 0., 0., if is_dark_shell { 0.48 } else { 0.12 }),
        )
        .blur_radius(px(16.))
        .spread_radius(px(-3.)),
        gpui::BoxShadow::new(
            px(0.),
            px(3.),
            gpui::hsla(0., 0., 0., if is_dark_shell { 0.30 } else { 0.07 }),
        )
        .blur_radius(px(6.))
        .spread_radius(px(-1.)),
    ];

    gpui_kit::component::tooltip::Tooltip::element(move |_, cx| {
        let pal = crate::theme::current_palette();
        let is_dark = pal.is_dark;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let border = pal.hairline;
        let track_bg = pal.row_active;
        let pill_bg = pal.pill_bg;
        let providers = [
            (
                AgentKind::ClaudeCode,
                "Claude",
                crate::catalog::kind_accent(AgentKind::ClaudeCode, is_dark),
            ),
            (
                AgentKind::CodexCli,
                "Codex",
                crate::catalog::kind_accent(AgentKind::CodexCli, is_dark),
            ),
            (
                AgentKind::Antigravity,
                "Antigravity",
                crate::catalog::kind_accent(AgentKind::Antigravity, is_dark),
            ),
            (
                AgentKind::OpenCode,
                "OpenCode",
                crate::catalog::kind_accent(AgentKind::OpenCode, is_dark),
            ),
        ];

        v_flex()
            .w(ui_px(340.))
            .max_w(gpui::relative(1.))
            .gap_2()
            .p_2()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(ui_px(10.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if pal.high_contrast {
                                muted
                            } else {
                                gpui::Hsla {
                                    alpha: 0.7,
                                    ..muted
                                }
                            })
                            .child(crate::i18n::t("AVAILABLE QUOTA", "CUOTA DISPONIBLE")),
                    )
                    .child(
                        div()
                            .px_2()
                            .py(ui_px(1.5))
                            .rounded_full()
                            .bg(pill_bg)
                            .text_size(ui_px(10.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(crate::i18n::t("Click to see usage", "Clic → Usos")),
                    ),
            )
            .children(
                providers
                    .into_iter()
                    .zip(telemetry.iter())
                    .map(|((kind, name, color), entry)| {
                        let windows = entry
                            .as_ref()
                            .map(|t| t.windows.as_slice())
                            .unwrap_or_default();
                        let plan_tag = entry
                            .as_ref()
                            .and_then(|t| t.plan_label.clone())
                            .filter(|s| !s.is_empty());
                        v_flex()
                            .pt_2()
                            .gap_1p5()
                            .border_t_1()
                            .border_color(border)
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        h_flex()
                                            .gap_1p5()
                                            .items_center()
                                            .child(provider_mark(kind, color, 13.))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(fg)
                                                    .child(name),
                                            ),
                                    )
                                    .when_some(plan_tag, |row, plan| {
                                        row.child(
                                            div()
                                                .px_2()
                                                .py(ui_px(1.))
                                                .rounded_full()
                                                .bg(pill_bg)
                                                .text_size(ui_px(9.5))
                                                .text_color(muted)
                                                .child(plan),
                                        )
                                    }),
                            )
                            .when(windows.is_empty(), |group| {
                                group.child(div().text_size(ui_px(11.)).text_color(muted).child(
                                    if entry.as_ref().is_some_and(|t| t.logged_in) {
                                        "Conectado · sin ventana activa"
                                    } else {
                                        "Sin datos de cuota"
                                    },
                                ))
                            })
                            .children(windows.iter().map(|quota| {
                                let remaining = (100. - quota.used_percent).clamp(0., 100.);
                                let fill_col = remaining_color(remaining);
                                v_flex()
                                    .w_full()
                                    .gap(ui_px(3.))
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .min_w_0()
                                            .items_center()
                                            .gap_1p5()
                                            .text_size(ui_px(11.))
                                            .child(mini_ring(Some(remaining), 12.))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_color(fg)
                                                    .truncate()
                                                    .child(quota_label(&quota.label)),
                                            )
                                            .when_some(quota.reset_label.clone(), |line, reset| {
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
                                                    .w(ui_px(34.))
                                                    .flex_shrink_0()
                                                    .text_right()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fill_col)
                                                    .child(format!("{remaining:.0}%")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .h(ui_px(3.5))
                                            .rounded_full()
                                            .bg(track_bg)
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(gpui::relative(remaining / 100.))
                                                    .rounded_full()
                                                    .bg(fill_col),
                                            ),
                                    )
                            }))
                    }),
            )
    })
    .rounded(crate::theme::radius::surface())
    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
    .p(ui_px(4.))
    .bg(shell_bg)
    .border_1()
    .border_color(shell_border)
    .shadow(shell_shadow)
    .build(window, cx)
}
