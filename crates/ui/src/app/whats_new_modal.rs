//! Modal "Novedades / What's New" mostrado automáticamente una vez tras actualizar de versión.

use crate::readability::ui_px;
use orchestrator_runtime::updater::{
    CURRENT_VERSION, REPO_SLUG, current_release_notes, mark_current_version_seen,
    recent_release_notes,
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
        let _is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let lang = self.ui_language;
        let is_en = matches!(lang, crate::i18n::UiLanguage::En);
        let latest = current_release_notes();
        let history = recent_release_notes(5);
        let releases_url = format!("https://github.com/{REPO_SLUG}/releases");
        let pending_update = self
            .available_update
            .as_ref()
            .filter(|u| u.update_available && !self.disk_binary_updated)
            .cloned();
        let has_disk_update = self.disk_binary_updated;

        let clean_prose = |raw: &str| raw.replace('`', "");

        v_flex()
            .w_full()
            .gap_3p5()
            // 0. Update controls (version, auto-update, check now)
            .child(self.render_update_settings(cx))
            // 1. Version Header Card (unified across all 5 apps — #20)
            .child(
                v_flex()
                    .w_full()
                    .p_3p5()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(pal.surface_tint)
                    .border_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .px_2p5()
                                            .py(ui_px(2.))
                                            .rounded_full()
                                            .bg(pal.accent_tint)
                                            .border_1()
                                            .border_color(pal.accent_border)
                                            .text_size(ui_px(11.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().primary)
                                            .child(format!("v{CURRENT_VERSION}")),
                                    )
                                    .child(
                                        div()
                                            .text_size(crate::theme::type_scale::subtitle())
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(tr(
                                                lang,
                                                "What's new in Cockpit",
                                                "Novedades en Cockpit",
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .child(latest.local_date()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .whitespace_normal()
                            .child(clean_prose(if is_en {
                                latest.headline_en
                            } else {
                                latest.headline_es
                            })),
                    ),
            )
            .when_some(self.update_check_status.clone(), |col, text| {
                col.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded(crate::theme::radius::control())
                        .bg(pal.accent_tint)
                        .text_xs()
                        .whitespace_normal()
                        .text_color(cx.theme().primary)
                        .child(clean_prose(&text)),
                )
            })
            .when(has_disk_update, |col| {
                col.child(
                    h_flex()
                        .flex_wrap()
                        .w_full()
                        .p_3()
                        .gap_2p5()
                        .items_center()
                        .justify_between()
                        .rounded(crate::theme::radius::surface())
                        .bg(pal.accent_tint)
                        .border_1()
                        .border_color(pal.accent_border)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(tr(
                                            lang,
                                            "Updated version ready to launch",
                                            "Nueva versión lista para iniciar",
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .whitespace_normal()
                                        .child(tr(
                                            lang,
                                            "Cockpit was updated on disk. Click to restart automatically and load all changes.",
                                            "Cockpit ya se actualizó en disco. Haz clic para reiniciar automáticamente y cargar los cambios.",
                                        )),
                                ),
                        )
                        .child(
                            Button::new("whats-new-disk-restart")
                                .small()
                                .primary()
                                .icon(LucideIconName::RefreshCw)
                                .label(tr(lang, "Restart to update", "Reiniciar y actualizar"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.restart_to_apply_disk_update(cx);
                                })),
                        ),
                )
            })
            .when_some(pending_update.clone(), |col, update| {
                let is_staged = self
                    .staged_update
                    .as_ref()
                    .is_some_and(|s| s.version == update.latest_version);
                let can_ota = update.install_asset_url.is_some();
                let notes_clean = clean_prose(update.notes_preview.trim());
                col.child(
                    v_flex()
                        .w_full()
                        .p_3()
                        .gap_2()
                        .rounded(crate::theme::radius::surface())
                        .bg(pal.accent_tint)
                        .border_1()
                        .border_color(pal.accent_border)
                        .child(
                            h_flex()
                                .flex_wrap()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(format!(
                                            "{} v{}",
                                            if is_staged {
                                                tr(lang, "Ready to restart into", "Lista para reiniciar a")
                                            } else {
                                                tr(lang, "New version available", "Nueva versión disponible")
                                            },
                                            update.latest_version,
                                        )),
                                )
                                .child(
                                    h_flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1()
                                        .when(can_ota, |row| {
                                            row.child(self.update_install_button(
                                                ("whats-new-install", 2usize),
                                                is_staged,
                                                cx,
                                            ))
                                        })
                                        .when(!can_ota, |row| {
                                            row.child(self.update_download_button(
                                                ("whats-new-download", 2usize),
                                                &update,
                                            ))
                                        }),
                                ),
                        )
                        .when(!notes_clean.is_empty(), |box_el| {
                            box_el.child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .whitespace_normal()
                                    .child(notes_clean),
                            )
                        }),
                )
            })
            // 2. Uniform Feature Cards (no loose text mixed above cards)
            .child(
                v_flex()
                    .w_full()
                    .gap_2()
                    .children(latest.items.iter().enumerate().map(|(ix, item)| {
                        v_flex()
                            .id(("whats-new-item", ix))
                            .w_full()
                            .p_3()
                            .gap_1p5()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .w_full()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .px_2()
                                            .py(ui_px(2.))
                                            .rounded_full()
                                            .bg(pal.accent_tint)
                                            .border_1()
                                            .border_color(pal.accent_border)
                                            .text_size(ui_px(10.5))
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
                                            .child(clean_prose(if is_en {
                                                item.title_en
                                            } else {
                                                item.title_es
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .whitespace_normal()
                                    .child(clean_prose(if is_en {
                                        item.detail_en
                                    } else {
                                        item.detail_es
                                    })),
                            )
                    })),
            )
            .when(!history.is_empty(), |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .pt_2()
                        .gap_2()
                        .child(
                            div()
                                .text_size(ui_px(11.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(fg)
                                .child(tr(
                                    lang,
                                    "Recent release history",
                                    "Historial de versiones recientes",
                                )),
                        )
                        .children(history.into_iter().enumerate().map(|(h_ix, rel)| {
                            v_flex()
                                .id(("whats-new-hist", h_ix))
                                .w_full()
                                .p_3()
                                .gap_1()
                                .rounded(crate::theme::radius::surface())
                                .bg(pal.pill_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                .child(
                                    h_flex()
                                        .flex_wrap()
                                        .w_full()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            h_flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .px_2()
                                                        .py(ui_px(1.5))
                                                        .rounded_full()
                                                        .bg(pal.accent_tint)
                                                        .text_size(ui_px(10.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(cx.theme().primary)
                                                        .child(format!("v{}", rel.version)),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(ui_px(11.5))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(fg)
                                                        .whitespace_normal()
                                                        .child(clean_prose(if is_en {
                                                            rel.headline_en
                                                        } else {
                                                            rel.headline_es
                                                        })),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(rel.date),
                                        ),
                                )
                                .children(rel.items.iter().map(|item| {
                                    div()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .whitespace_normal()
                                        .child(clean_prose(&format!(
                                            "• {} — {}",
                                            if is_en { item.title_en } else { item.title_es },
                                            if is_en { item.detail_en } else { item.detail_es }
                                        )))
                                }))
                        })),
                )
            })
            // 3. Fixed Bottom Footer Bar (1:1 across all 5 apps — #20)
            .child(
                h_flex()
                    .flex_wrap()
                    .w_full()
                    .pt_2()
                    .pb_1()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(ui_px(11.5))
                                    .text_color(muted)
                                    .child(if has_disk_update || pending_update.is_some() {
                                        format!(
                                            "{} · v{CURRENT_VERSION}",
                                            tr(lang, "Update available", "Actualización disponible")
                                        )
                                    } else {
                                        format!(
                                            "{} · v{CURRENT_VERSION}",
                                            tr(lang, "You're up to date", "Estás al día")
                                        )
                                    }),
                            )
                            .child(
                                Button::new("whats-new-check-updates")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(if self.checking_update.requested() {
                                        tr(lang, "Checking…", "Buscando…")
                                    } else {
                                        tr(lang, "Check for updates", "Buscar actualizaciones")
                                    })
                                    .disabled(self.checking_update.requested() || self.update_installing)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.check_for_updates(true, cx);
                                    })),
                            )
                            .child(
                                Button::new("whats-new-releases-link")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::ExternalLink)
                                    .tooltip(tr(lang, "Full changelog", "Historial completo"))
                                    .label(tr(lang, "History", "Historial"))
                                    .on_click(move |_, _, _| {
                                        let _ = orchestrator_runtime::browser_open::open_url(
                                            &releases_url,
                                        );
                                    }),
                            ),
                    )
                    .child(
                        Button::new("whats-new-got-it")
                            .small()
                            .primary()
                            .label(tr(lang, "Got it", "Entendido"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dismiss_whats_new_modal(cx);
                            })),
                    ),
            )
    }
}
