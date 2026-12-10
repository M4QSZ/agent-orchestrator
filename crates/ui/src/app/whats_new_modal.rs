//! Modal "Novedades / What's New" mostrado automáticamente una vez tras actualizar de versión.

use orchestrator_runtime::updater::{
    CURRENT_VERSION, RELEASE_NOTES, REPO_SLUG, current_release_notes, mark_current_version_seen,
};

use crate::i18n::tr;

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn dismiss_whats_new_modal(&mut self, cx: &mut Context<Self>) {
        mark_current_version_seen();
        if self.active_modal == Some(ActiveModal::WhatsNew) {
            self.active_modal = None;
        }
        cx.notify();
    }

    pub(in crate::app) fn render_whats_new_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let lang = self.ui_language;
        let is_en = matches!(lang, crate::i18n::UiLanguage::En);
        let latest = current_release_notes();
        let prev = RELEASE_NOTES.iter().find(|r| r.version != latest.version);
        let releases_url = format!("https://github.com/{REPO_SLUG}/releases");

        v_flex()
            .w_full()
            .gap_3p5()
            .child(
                v_flex()
                    .w_full()
                    .p_3p5()
                    .gap_1p5()
                    .rounded(crate::theme::radius::surface()).rounded_smoothing_ios()
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .px_2()
                                            .py(px(2.))
                                            .rounded_full()
                                            .bg(pal.pill_active_bg)
                                            .text_size(px(11.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().primary)
                                            .child(format!("v{CURRENT_VERSION}")),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(tr(
                                                lang,
                                                "What's new in Cockpit",
                                                "Qué hay de nuevo en Cockpit",
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(muted)
                                    .child(latest.date),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .whitespace_normal()
                            .child(if is_en {
                                latest.headline_en
                            } else {
                                latest.headline_es
                            }),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap_2()
                    .children(latest.items.iter().enumerate().map(|(ix, item)| {
                        v_flex()
                            .id(("whats-new-item", ix))
                            .w_full()
                            .p_3()
                            .gap_1()
                            .rounded(crate::theme::radius::control())
                            .bg(cx.theme().secondary)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py(px(1.5))
                                            .rounded(crate::theme::radius::compact())
                                            .bg(pal.pill_bg)
                                            .border_1()
                                            .border_color(pal.hairline)
                                            .text_size(px(10.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().primary)
                                            .flex_shrink_0()
                                            .child(if is_en {
                                                item.badge_en
                                            } else {
                                                item.badge_es
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .whitespace_normal()
                                            .child(if is_en {
                                                item.title_en
                                            } else {
                                                item.title_es
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .whitespace_normal()
                                    .child(if is_en {
                                        item.detail_en
                                    } else {
                                        item.detail_es
                                    }),
                            )
                    })),
            )
            .when_some(prev, |col, prev_rel| {
                col.child(
                    v_flex()
                        .w_full()
                        .pt_1()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(muted)
                                .child(format!(
                                    "{} v{} ({})",
                                    tr(lang, "Previous release", "Versión anterior"),
                                    prev_rel.version,
                                    prev_rel.date
                                )),
                        )
                        .children(prev_rel.items.iter().map(|item| {
                            div()
                                .text_size(px(11.))
                                .text_color(muted)
                                .whitespace_normal()
                                .child(format!(
                                    "• {}",
                                    if is_en { item.title_en } else { item.title_es }
                                ))
                        })),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .pt_2()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .border_t_1()
                    .border_color(pal.hairline)
                    .child(
                        Button::new("whats-new-releases-link")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::ExternalLink)
                            .label(tr(lang, "Full changelog", "Historial completo"))
                            .on_click(move |_, _, _| {
                                let _ = orchestrator_runtime::browser_open::open_url(&releases_url);
                            }),
                    )
                    .child(
                        Button::new("whats-new-got-it")
                            .small()
                            .primary()
                            .icon(LucideIconName::Check)
                            .label(tr(lang, "Got it", "Entendido"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dismiss_whats_new_modal(cx);
                            })),
                    ),
            )
    }
}
