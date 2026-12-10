//! GitHub Releases checks, background staging, and 1-click OTA auto-update controls.

use orchestrator_runtime::updater::{
    CURRENT_VERSION, UpdateInfo, check_github_release, download_and_stage_release,
    is_packaged_install, set_auto_update_enabled, spawn_release_update_installer,
};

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
                    let changed_version = this
                        .available_update
                        .as_ref()
                        .is_none_or(|previous| previous.latest_version != update.latest_version);
                    if changed_version {
                        this.update_banner_dismissed = false;
                        if this
                            .staged_update
                            .as_ref()
                            .is_some_and(|s| s.version != update.latest_version)
                        {
                            this.staged_update = None;
                        }
                    }
                    let should_prestage = update.update_available
                        && update.install_asset_url.is_some()
                        && this.auto_update_enabled
                        && is_packaged_install()
                        && !this.update_installing
                        && this
                            .staged_update
                            .as_ref()
                            .is_none_or(|s| s.version != update.latest_version);
                    this.available_update = Some(update);
                    if should_prestage {
                        this.start_update_install(false, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Descarga y prepara la nueva versión en segundo plano.
    /// Si `apply_immediately == true`, lanza el instalador desacoplado y cierra Cockpit para reiniciar actualizado.
    pub(in crate::app) fn start_update_install(
        &mut self,
        apply_immediately: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(update) = self.available_update.clone() else {
            return;
        };
        if !update.update_available {
            return;
        }
        let lang = self.ui_language;

        // Si ya fue descargada y validada en segundo plano y el usuario pidió instalar, aplica al instante.
        if apply_immediately
            && let Some(staged) = self
                .staged_update
                .as_ref()
                .filter(|s| s.version == update.latest_version)
                .cloned()
        {
            self.apply_staged_update(staged, cx);
            return;
        }

        if self.update_installing {
            return;
        }
        self.update_installing = true;
        if apply_immediately {
            self.update_check_status = Some(format!(
                "{} v{}…",
                tr(lang, "Downloading update", "Descargando actualización"),
                update.latest_version,
            ));
        }
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let staged_res = cx
                .background_executor()
                .spawn(async move { download_and_stage_release(&update) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.update_installing = false;
                let lang = this.ui_language;
                match staged_res {
                    Ok(staged) => {
                        let ver = staged.version.clone();
                        this.staged_update = Some(staged.clone());
                        if apply_immediately {
                            this.apply_staged_update(staged, cx);
                        } else {
                            this.update_check_status = Some(format!(
                                "{} v{} — {}",
                                tr(lang, "Ready to install", "Lista para instalar"),
                                ver,
                                tr(lang, "click Restart to update.", "haz clic en Reiniciar."),
                            ));
                        }
                    }
                    Err(err) => {
                        if apply_immediately {
                            this.update_check_status = Some(format!(
                                "{}: {err}",
                                tr(lang, "Update failed", "Error al actualizar"),
                            ));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_staged_update(
        &mut self,
        staged: orchestrator_runtime::updater::StagedRelease,
        cx: &mut Context<Self>,
    ) {
        let lang = self.ui_language;
        self.save_workspace_snapshot();
        match spawn_release_update_installer(&staged) {
            Ok(_) => {
                self.update_check_status = Some(
                    tr(
                        lang,
                        "Installing update and restarting…",
                        "Instalando actualización y reiniciando…",
                    )
                    .into(),
                );
                cx.notify();
                cx.quit();
            }
            Err(err) => {
                self.update_check_status = Some(format!(
                    "{}: {err}",
                    tr(lang, "Could not launch updater", "No se pudo iniciar el actualizador"),
                ));
                cx.notify();
            }
        }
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
        let can_ota = update.install_asset_url.is_some();
        let is_staged = self
            .staged_update
            .as_ref()
            .is_some_and(|s| s.version == update.latest_version);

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
                .child(if can_ota {
                    self.update_install_button("update-banner-install", is_staged, cx)
                } else {
                    self.update_download_button("update-banner-download", update)
                })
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
            .rounded(crate::theme::radius::surface()).rounded_smoothing_ios()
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
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("toggle-auto-updates")
                                    .xsmall()
                                    .outline()
                                    .label(if self.auto_update_enabled {
                                        tr(lang, "Auto-update: On", "Auto-actualizar: Sí")
                                    } else {
                                        tr(lang, "Auto-update: Off", "Auto-actualizar: No")
                                    })
                                    .tooltip(tr(
                                        lang,
                                        "Automatically download new versions in the background so you can update in 1 click.",
                                        "Descarga automáticamente versiones nuevas en segundo plano para actualizar en 1 clic.",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let next = !this.auto_update_enabled;
                                        this.auto_update_enabled = next;
                                        let _ = set_auto_update_enabled(next);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("open-whats-new")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Sparkles)
                                    .label(tr(lang, "What's new", "Novedades"))
                                    .tooltip(tr(
                                        lang,
                                        "See what was added in this version",
                                        "Ver qué se agregó en esta versión",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = Some(ActiveModal::WhatsNew);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("check-for-updates")
                                    .xsmall()
                                    .outline()
                                    .label(tr(lang, "Check for updates", "Buscar actualizaciones"))
                                    .disabled(
                                        self.checking_update && self.update_check_status.is_some(),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.check_for_updates(true, cx);
                                    })),
                            ),
                    ),
            )
            .when_some(self.update_check_status.clone(), |card, status| {
                card.child(div().text_xs().text_color(muted).child(status))
            })
            .when_some(update, |card, update| {
                let is_staged = self
                    .staged_update
                    .as_ref()
                    .is_some_and(|s| s.version == update.latest_version);
                let can_ota = update.install_asset_url.is_some();
                card.child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(div().text_xs().child(format!(
                            "{} v{}",
                            tr(lang, "Update available", "Actualización disponible"),
                            update.latest_version,
                        )))
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .when(can_ota, |row| {
                                    row.child(self.update_install_button(
                                        "update-settings-install",
                                        is_staged,
                                        cx,
                                    ))
                                })
                                .child(self.update_download_button(
                                    "update-settings-download",
                                    update,
                                )),
                        ),
                )
            })
    }

    fn update_install_button(
        &self,
        id: &'static str,
        is_staged: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let lang = self.ui_language;
        let label = if self.update_installing {
            tr(lang, "Downloading…", "Descargando…")
        } else if is_staged {
            tr(lang, "Restart to update", "Reiniciar y actualizar")
        } else {
            tr(lang, "Update", "Actualizar")
        };
        Button::new(id)
            .xsmall()
            .ghost()
            .label(label)
            .disabled(self.update_installing)
            .on_click(cx.listener(|this, _, _, cx| {
                this.start_update_install(true, cx);
            }))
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
            .label(tr(self.ui_language, "Web", "Web"))
            .on_click(move |_, _, _| {
                let _ = orchestrator_runtime::browser_open::open_url(&url);
            })
    }
}
