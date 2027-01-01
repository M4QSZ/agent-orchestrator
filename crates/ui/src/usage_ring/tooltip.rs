//! Tooltip accesible de cuotas disponibles para Claude, Codex, Antigravity y OpenCode.

use crate::readability::ui_px;
use gpui::{ParentElement, Styled, div, prelude::FluentBuilder as _, px};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use orchestrator_core::AgentKind;
use orchestrator_runtime::accounts::{self, AccountTelemetry, PlanQuotaWindow};

use super::animations::mini_ring;
use super::branding::provider_mark;

const PROVIDER_META: [(AgentKind, &str); 4] = [
    (AgentKind::ClaudeCode, "Claude"),
    (AgentKind::CodexCli, "Codex"),
    (AgentKind::Antigravity, "Antigravity"),
    (AgentKind::OpenCode, "OpenCode"),
];

pub(super) fn ordered_provider_slots(active_kind: Option<AgentKind>) -> [usize; 4] {
    let mut slots = [0, 1, 2, 3];
    if let Some(kind) = active_kind
        && let Some(pos) = PROVIDER_META.iter().position(|(k, _)| *k == kind)
    {
        slots[..=pos].rotate_right(1);
    }
    slots
}

/// Option 4 smart filter: keep active + connected providers expanded, collapse disconnected ones into a 1-line summary.
pub(super) fn partition_tooltip_slots(
    telemetry: &[Option<AccountTelemetry>; 4],
    active_kind: Option<AgentKind>,
) -> (Vec<usize>, Vec<&'static str>) {
    let ordered = ordered_provider_slots(active_kind);
    let mut visible = Vec::with_capacity(ordered.len());
    let mut disconnected = Vec::new();
    for slot in ordered {
        let (kind, name) = PROVIDER_META[slot];
        let is_active = active_kind == Some(kind);
        let is_connected = telemetry[slot]
            .as_ref()
            .is_some_and(|t| t.logged_in || !t.windows.is_empty());
        if is_active || is_connected {
            visible.push(slot);
        } else {
            disconnected.push(name);
        }
    }
    if visible.is_empty() {
        return (ordered.to_vec(), Vec::new());
    }
    (visible, disconnected)
}

pub(super) fn ordered_windows_for_provider<'a>(
    kind: AgentKind,
    windows: &'a [PlanQuotaWindow],
    active_model_id: Option<&str>,
) -> Vec<&'a PlanQuotaWindow> {
    let Some(model_id) = active_model_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return windows.iter().collect();
    };
    let preferred: Vec<&PlanQuotaWindow> = match kind {
        AgentKind::Antigravity => accounts::agy_quota_windows_for_model(windows, model_id).collect(),
        AgentKind::ClaudeCode => accounts::claude_quota_windows_for_model(windows, model_id).collect(),
        _ => return windows.iter().collect(),
    };
    if preferred.is_empty() || preferred.len() == windows.len() {
        return windows.iter().collect();
    }
    let mut out = preferred;
    for w in windows {
        if !out.iter().any(|p| std::ptr::eq(*p, w)) {
            out.push(w);
        }
    }
    out
}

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

/// Construye el tooltip flotante con las ventanas de uso reales de cada proveedor,
/// priorizando primero el proveedor y las ventanas del modelo activo en el chat actual.
pub fn tooltip(
    telemetry: [Option<AccountTelemetry>; 4],
    active_kind: Option<AgentKind>,
    active_model_id: Option<String>,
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
        let pill_active_bg = pal.pill_active_bg;
        let (visible_slots, disconnected_names) =
            partition_tooltip_slots(&telemetry, active_kind);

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
            .children(visible_slots.into_iter().map(|slot| {
                let (kind, name) = PROVIDER_META[slot];
                let color = crate::catalog::kind_accent(kind, is_dark);
                let is_active = active_kind == Some(kind);
                let entry = &telemetry[slot];
                let raw_windows = entry
                    .as_ref()
                    .map(|t| t.windows.as_slice())
                    .unwrap_or_default();
                let windows = ordered_windows_for_provider(
                    kind,
                    raw_windows,
                    if is_active {
                        active_model_id.as_deref()
                    } else {
                        None
                    },
                );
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
                                            .font_weight(if is_active {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::MEDIUM
                                            })
                                            .text_color(fg)
                                            .child(name),
                                    )
                                    .when(is_active, |row| {
                                        row.child(
                                            div()
                                                .px_1p5()
                                                .py(ui_px(0.5))
                                                .rounded_full()
                                                .bg(pill_active_bg)
                                                .text_size(ui_px(9.))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(crate::i18n::t("Active", "Activo")),
                                        )
                                    }),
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
                    .children(windows.into_iter().map(|quota| {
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
            }))
            .when(!disconnected_names.is_empty(), |col| {
                let count = disconnected_names.len();
                let joined = disconnected_names.join(", ");
                col.child(
                    div()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(border)
                        .text_size(ui_px(10.5))
                        .text_color(muted)
                        .child(crate::i18n::format_text!(
                            "+{count} signed out ({joined})",
                            "+{count} sin sesión ({joined})"
                        )),
                )
            })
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
