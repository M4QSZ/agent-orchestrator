//! Vista minimalista de Actualizaciones y Novedades.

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
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tile_bg = modal_tile_bg(is_dark);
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
            // 1. Update status, auto-update toggle & actions
            .child(self.render_update_settings(cx))
            // 2. Pending / ready update action banner
            .when(has_disk_update, |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .p_3()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .map(|g| settings_section(g, tile_bg, pal.hairline))
                        .child(settings_row(
                            tr(lang, "Updated version ready to launch", "Nueva versión lista para iniciar"),
                            Some(
                                tr(
                                    lang,
                                    "Cockpit was updated on disk. Restart to load all changes.",
                                    "Cockpit ya se actualizó en disco. Reinicia para cargar los cambios.",
                                )
                                .into(),
                            ),
                            Button::new("whats-new-disk-restart")
                                .small()
                                .primary()
                                .rounded_full()
                                .label(tr(lang, "Restart now", "Reiniciar ahora"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.restart_to_apply_disk_update(cx);
                                }))
                                .into_any_element(),
                            fg,
                            muted,
                        )),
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
                        .gap_1p5()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .map(|g| settings_section(g, tile_bg, pal.hairline))
                        .child(settings_row(
                            format!(
                                "{} v{}",
                                if is_staged {
                                    tr(lang, "Ready to restart into", "Lista para reiniciar a")
                                } else {
                                    tr(lang, "New version available", "Nueva versión disponible")
                                },
                                update.latest_version,
                            ),
                            (!notes_clean.is_empty()).then(|| notes_clean.into()),
                            if can_ota {
                                self.update_install_button(("whats-new-install", 2usize), is_staged, cx)
                                    .rounded_full()
                                    .into_any_element()
                            } else {
                                self.update_download_button(("whats-new-download", 2usize), &update)
                                    .rounded_full()
                                    .into_any_element()
                            },
                            fg,
                            muted,
                        )),
                )
            })
            // 3. Current release highlights (flat list with subtle hairlines)
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(modal_section_label(
                                format!(
                                    "{} · v{CURRENT_VERSION}",
                                    tr(lang, "WHAT'S NEW", "NOVEDADES")
                                ),
                                muted,
                            ))
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .child(latest.local_date()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(ui_px(13.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(fg)
                            .whitespace_normal()
                            .child(clean_prose(if is_en { latest.headline_en } else { latest.headline_es })),
                    )
                    .child(
                        v_flex().w_full().children(latest.items.iter().enumerate().map(|(ix, item)| {
                            v_flex()
                                .id(("whats-new-item", ix))
                                .w_full()
                                .py(ui_px(8.))
                                .border_t_1()
                                .border_color(pal.hairline)
                                .gap(px(3.))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .px_2()
                                                .py(px(1.5))
                                                .rounded_full()
                                                .bg(pal.pill_bg)
                                                .text_size(ui_px(10.))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(muted)
                                                .child(if is_en { item.badge_en } else { item.badge_es }),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(ui_px(12.5))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(fg)
                                                .whitespace_normal()
                                                .child(clean_prose(if is_en { item.title_en } else { item.title_es })),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(11.5))
                                        .text_color(muted)
                                        .whitespace_normal()
                                        .child(clean_prose(if is_en { item.detail_en } else { item.detail_es })),
                                )
                        })),
                    ),
            )
            // 4. Recent history (compact timeline)
            .when(!history.is_empty(), |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .p_3()
                        .gap_1p5()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .map(|g| settings_section(g, tile_bg, pal.hairline))
                        .child(modal_section_label(
                            tr(lang, "RECENT RELEASES", "VERSIONES RECIENTES"),
                            muted,
                        ))
                        .children(history.into_iter().enumerate().map(|(h_ix, rel)| {
                            v_flex()
                                .id(("whats-new-hist", h_ix))
                                .w_full()
                                .py(ui_px(8.))
                                .when(h_ix > 0, |r| r.border_t_1().border_color(pal.hairline))
                                .gap(px(4.))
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
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .font_family(crate::theme::MONO_FONT)
                                                        .text_size(ui_px(11.))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(fg)
                                                        .child(format!("v{}", rel.version)),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(ui_px(12.))
                                                        .text_color(fg)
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
                                            "· {} — {}",
                                            if is_en { item.title_en } else { item.title_es },
                                            if is_en { item.detail_en } else { item.detail_es }
                                        )))
                                }))
                        })),
                )
            })
            // 5. Minimal footer
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .pt_1()
                    .child(settings_status_text(
                        if has_disk_update || pending_update.is_some() {
                            format!("{} · v{CURRENT_VERSION}", tr(lang, "Update available", "Actualización disponible"))
                        } else {
                            format!("{} · v{CURRENT_VERSION}", tr(lang, "Up to date", "Estás al día"))
                        },
                        if has_disk_update || pending_update.is_some() {
                            theme_pal.warn
                        } else {
                            theme_pal.ok
                        },
                        muted,
                    ))
                    .child(
                        settings_soft_button(
                            "whats-new-github-releases",
                            tr(lang, "GitHub releases", "Ver en GitHub"),
                            is_dark,
                            fg,
                        )
                        .on_click(cx.listener(move |_, _, _, _| {
                            let _ = orchestrator_runtime::browser_open::open_url(&releases_url);
                        })),
                    ),
            )
    }
}
