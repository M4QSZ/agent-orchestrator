//! GitHub Releases checks and update controls.

use orchestrator_runtime::updater::{CURRENT_VERSION, UpdateInfo, check_github_release};

use crate::i18n::tr;

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn check_for_updates(&mut self, show_status: bool, cx: &mut Context<Self>) {
        if show_status {
            self.update_check_status = Some(
                tr(
                    self.ui_language,
                    "Checking for updates…",
                    "Buscando actualizaciones…",
                )
                .into(),
            );
            cx.notify();
        }
        // A manual request can use an in-flight startup check and still display its result.
        if self.checking_update {
            return;
        }
        self.checking_update = true;

        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async { check_github_release() })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.checking_update = false;
                if this.update_check_status.is_some() {
                    let lang = this.ui_language;
                    this.update_check_status = match &result {
                        Ok(update) if update.update_available => None,
                        Ok(_) => Some(tr(lang, "You're up to date.", "Estás al día.").into()),
                        Err(_) => Some(
                            tr(
                                lang,
                                "Could not check for updates. Try again.",
                                "No se pudo buscar actualizaciones. Inténtalo de nuevo.",
                            )
                            .into(),
                        ),
                    };
                }
                if let Ok(update) = result {
                    if this
                        .available_update
                        .as_ref()
                        .is_none_or(|previous| previous.latest_version != update.latest_version)
                    {
                        this.update_banner_dismissed = false;
                    }
                    this.available_update = Some(update);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn render_update_banner(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let update = self
            .available_update
            .as_ref()
            .filter(|update| update.update_available && !self.update_banner_dismissed)?;
        let lang = self.ui_language;
        let pal = crate::theme::current_palette();

        Some(
            h_flex()
                .items_center()
                .gap_1()
                .pl_2()
                .pr_1()
                .rounded_full()
                .border_1()
                .border_color(pal.border)
                .bg(pal.pill_active_bg)
                .child(
                    div()
                        .min_w_0()
                        .max_w(px(90.))
                        .truncate()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(format!("v{}", update.latest_version)),
                )
                .child(self.update_download_button("update-banner-download", update))
                .child(
                    Button::new("update-banner-dismiss")
                        .xsmall()
                        .ghost()
                        .label("×")
                        .tooltip(tr(
                            lang,
                            "Dismiss update notice",
                            "Ocultar aviso de actualización",
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_banner_dismissed = true;
                            cx.notify();
                        })),
                ),
        )
    }

    pub(in crate::app) fn render_update_settings(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let muted = cx.theme().muted_foreground;
        let update = self
            .available_update
            .as_ref()
            .filter(|info| info.update_available);

        v_flex()
            .w_full()
            .gap_2()
            .p_3()
            .rounded(px(12.))
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(crate::theme::current_palette().border)
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(format!(
                                "{} v{CURRENT_VERSION}",
                                tr(lang, "Version", "Versión"),
                            )),
                    )
                    .child(
                        Button::new("check-for-updates")
                            .xsmall()
                            .outline()
                            .label(tr(lang, "Check for updates", "Buscar actualizaciones"))
                            .disabled(self.checking_update && self.update_check_status.is_some())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.check_for_updates(true, cx);
                            })),
                    ),
            )
            .when_some(self.update_check_status.clone(), |card, status| {
                card.child(div().text_xs().text_color(muted).child(status))
            })
            .when_some(update, |card, update| {
                card.child(
                    h_flex()
                        .justify_between()
                        .gap_2()
                        .child(div().text_xs().child(format!(
                            "{} v{}",
                            tr(lang, "Update available", "Actualización disponible"),
                            update.latest_version,
                        )))
                        .child(self.update_download_button("update-settings-download", update)),
                )
            })
    }

    fn update_download_button(&self, id: &'static str, update: &UpdateInfo) -> Button {
        let url = update
            .asset_url
            .as_deref()
            .unwrap_or(&update.release_url)
            .to_owned();
        Button::new(id)
            .xsmall()
            .ghost()
            .label(tr(self.ui_language, "Download", "Descargar"))
            .on_click(move |_, _, _| {
                let _ = orchestrator_runtime::browser_open::open_url(&url);
            })
    }
}
