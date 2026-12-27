//! Modales de cambios rápidos, modelos personalizados, habilidades `/skills` y cuentas.

use crate::readability::ui_px;
use super::*;

mod models;
mod skill_search;
mod skills;

use skill_search::{skill_category_label, skill_category_subtitle, skill_columns};
pub(in crate::app) use skill_search::skill_matches_need_query;

impl AgentCockpitApp {
    pub(in crate::app) fn render_changes_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let muted = cx.theme().muted_foreground;
        let add_fg = if is_dark { rgb(0x4ade80) } else { rgb(0x15803d) };
        let del_fg = if is_dark { rgb(0xf87171) } else { rgb(0xb91c1c) };
        let hdr_fg = if is_dark { rgb(0xa78bfa) } else { rgb(0x6d28d9) };

        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                format!("Folder: {}", self.working_dir.display())
                            } else {
                                format!("Carpeta: {}", self.working_dir.display())
                            }),
                    )
                    .child(
                        Button::new("refresh-diff-btn")
                            .xsmall()
                            .rounded_full()
                            .outline()
                            .icon(LucideIconName::RefreshCw)
                            .label(crate::i18n::t("Refresh", "Actualizar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_changes_diff(cx);
                            })),
                    ),
            )
            .when(self.diff_loading, |col| {
                col.child(
                    div()
                        .p_3()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::t("Reading git changes…", "Leyendo cambios con git…")),
                )
            })
            .when(!self.diff_loading, |col| {
                col.child(
                    v_flex()
                        .p_3()
                        .gap_0p5()
                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .font_family(crate::theme::MONO_FONT)
                        .when(self.diff_selected_lines.is_empty(), |box_v| {
                            box_v.child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(self.diff_status_note.clone().unwrap_or_else(|| {
                                        crate::i18n::t("No pending changes.", "Sin cambios pendientes.").into()
                                    })),
                            )
                        })
                        .children(self.diff_selected_lines.iter().map(|pl| {
                            let color = match pl.kind {
                                1 => Some((add_fg, Some(rgba(0x22c55e14)))),
                                2 => Some((del_fg, Some(rgba(0xef444414)))),
                                3 | 4 => Some((hdr_fg, None)),
                                _ => None,
                            };
                            div()
                                .px_1p5()
                                .py(ui_px(1.))
                                .rounded(crate::theme::radius::micro())
                                .text_size(ui_px(11.))
                                .when_some(color, |d, (fg, bg_opt)| {
                                    d.text_color(fg).when_some(bg_opt, |dd, bg| dd.bg(bg))
                                })
                                .when(color.is_none(), |d| d.text_color(muted))
                                .child(pl.text.clone())
                        })),
                )
            })
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_accounts_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let kind = self.account_tab;
        let muted = cx.theme().muted_foreground;
        let supports = accounts::supports_profiles(kind);

        v_flex()
            .gap_3()
            .child(self.render_account_switcher_body("modal-acc", false, cx))
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(ui_px(11.))
                            .text_color(muted)
                            .whitespace_normal()
                            .child(if supports {
                                crate::i18n::t(
                                    "Each profile stores an independent session so you can switch accounts in 1 click.",
                                    "Cada perfil guarda una sesión independiente para alternar cuentas en 1 clic.",
                                )
                            } else if kind == AgentKind::OpenCode {
                                crate::i18n::t(
                                    "OpenCode unifies free models with your connected providers (Copilot, OpenRouter, Google…).",
                                    "OpenCode unifica modelos gratis con tus proveedores conectados (Copilot, OpenRouter, Google…).",
                                )
                            } else {
                                crate::i18n::t(
                                    "Antigravity and Google Gemini automatically record their limits in Quotas.",
                                    "Antigravity y Google Gemini registran sus límites automáticamente en Cuotas.",
                                )
                            }),
                    )
                    .child(
                        Button::new("modal-acc-open-usage")
                            .xsmall()
                            .ghost()
                            .label(crate::i18n::t("View quotas", "Ver cuotas"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_modal = Some(ActiveModal::Quotas);
                                this.refresh_all_accounts_telemetry(cx);
                                cx.notify();
                            })),
                    ),
            )
    }
}
