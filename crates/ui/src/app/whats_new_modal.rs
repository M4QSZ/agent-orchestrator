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
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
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

        v_flex()
            .w_full()
            .gap_3p5()
            .child(
                v_flex().w_full().gap_1()
                    .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg)
                        .child(tr(lang, "Companions and queued commands · Dec 13, 2026", "Mascotas y comandos en cola · 13 dic 2026")))
                    .child(div().text_xs().whitespace_normal().text_color(muted)
                        .child(tr(lang,
                            "Companions remember open and pinned windows and show activity with chat closed. Interrupted commands keep their logs.",
                            "Las mascotas recuerdan si estaban abiertas o ancladas y muestran su actividad con el chat cerrado. Los comandos interrumpidos conservan su registro.",
                        )))
                    .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg)
                        .child(tr(lang, "Chat keyboard shortcuts · Dec 13, 2026", "Atajos de chat · 13 dic 2026")))
                    .child(div().text_xs().whitespace_normal().text_color(muted)
                        .child(tr(lang,
                            "Tab to a chat title or an assistant preset. On a chat, press Delete or Backspace to review the Trash confirmation. Escape cancels.",
                            "Usa Tab para llegar a un chat o a un perfil del asistente. En un chat, pulsa Supr o Retroceso para revisar la confirmación de la papelera. Escape cancela.",
                        )))
                    .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg)
                        .child(tr(lang, "Project queues · Dec 13, 2026", "Colas de proyecto · 13 dic 2026")))
                    .child(div().text_xs().whitespace_normal().text_color(muted)
                        .child(tr(lang,
                            "If a folder is offline, its chat and files stay with the original project. Live corrections keep the full text when you send them now or queue them.",
                            "Si una carpeta se desconecta, el chat y los archivos siguen en su proyecto. Guiar conserva el texto completo al enviar la corrección o ponerla en cola.",
                        )))
                    .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg)
                        .child(tr(lang, "Faster panels · Dec 13, 2026", "Paneles más rápidos · 13 dic 2026")))
                    .child(div().text_xs().whitespace_normal().text_color(muted)
                        .child(tr(lang,
                            "Panels settle sooner. Galleries load nearby thumbnails first, and the web chat keeps your place while replies arrive.",
                            "Los paneles se abren antes. La galería da prioridad a las miniaturas cercanas y el chat web mantiene el foco mientras llegan las respuestas.",
                        ))),
            )
            .when_some(self.update_check_status.clone(), |col, text| {
                col.child(div().text_xs().whitespace_normal().text_color(cx.theme().primary).child(text))
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .w_full()
                    .pb_2()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .border_b_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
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
                            )
                            .child(
                                Button::new("whats-new-check-updates")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(if self.checking_update.requested() {
                                        tr(lang, "Checking…", "Buscando…")
                                    } else {
                                        tr(lang, "Check updates", "Buscar actualizaciones")
                                    })
                                    .disabled(self.checking_update.requested() || self.update_installing)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.check_for_updates(true, cx);
                                    })),
                            ),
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
            .when(has_disk_update, |col| {
                col.child(
                    h_flex()
                        .flex_wrap()
                        .w_full()
                        .p_3()
                        .gap_2p5()
                        .items_center()
                        .justify_between()
                        .rounded(crate::theme::radius::control())
                        .bg(pal.pill_active_bg)
                        .border_1()
                        .border_color(cx.theme().primary)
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
            .when_some(pending_update, |col, update| {
                let is_staged = self
                    .staged_update
                    .as_ref()
                    .is_some_and(|s| s.version == update.latest_version);
                let can_ota = update.install_asset_url.is_some();
                let notes_clean = update.notes_preview.trim().to_string();
                col.child(
                    v_flex()
                        .w_full()
                        .p_3()
                        .gap_2()
                        .rounded(crate::theme::radius::control())
                        .bg(pal.pill_active_bg)
                        .border_1()
                        .border_color(cx.theme().primary)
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
                                            .px_2()
                                            .py(ui_px(2.))
                                            .rounded_full()
                                            .bg(pal.pill_active_bg)
                                            .text_size(ui_px(11.))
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
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .child(latest.local_date()),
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
                                    .flex_wrap()
                                    .w_full()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py(ui_px(1.5))
                                            .rounded(crate::theme::radius::compact())
                                            .bg(pal.pill_bg)
                                            .border_1()
                                            .border_color(pal.hairline)
                                            .text_size(ui_px(10.))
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
            .when(!history.is_empty(), |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .pt_2()
                        .gap_2p5()
                        .border_t_1()
                        .border_color(pal.hairline)
                        .child(
                            div()
                                .text_size(ui_px(11.))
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
                                .p_2p5()
                                .gap_1()
                                .rounded(crate::theme::radius::control())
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
                                                        .px_1p5()
                                                        .py(ui_px(1.))
                                                        .rounded_full()
                                                        .bg(pal.pill_active_bg)
                                                        .text_size(ui_px(10.))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(cx.theme().primary)
                                                        .child(format!("v{}", rel.version)),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(ui_px(11.))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(fg)
                                                        .whitespace_normal()
                                                        .child(if is_en {
                                                            rel.headline_en
                                                        } else {
                                                            rel.headline_es
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(rel.date),
                                        ),
                                )
                                .children(rel.items.iter().map(|item| {
                                    div()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .whitespace_normal()
                                        .child(format!(
                                            "• {} — {}",
                                            if is_en { item.title_en } else { item.title_es },
                                            if is_en { item.detail_en } else { item.detail_es }
                                        ))
                                }))
                        })),
                )
            })
    }
}
