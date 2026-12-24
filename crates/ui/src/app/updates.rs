//! GitHub Releases checks, background staging, and 1-click OTA auto-update controls.

use crate::readability::ui_px;
use orchestrator_runtime::updater::{
    CURRENT_VERSION, UpdateInfo, check_github_release, download_and_stage_release,
    is_packaged_install, probe_running_exe_change, set_auto_update_enabled,
    spawn_relaunch_current_app, spawn_release_update_installer,
};

use crate::i18n::tr;

use super::*;

pub(super) const NOTICE_LIFETIME: std::time::Duration = std::time::Duration::from_secs(20);

impl AgentCockpitApp {
    fn show_update_notice(&mut self, cx: &mut Context<Self>) {
        self.update_banner_dismissed = false;
        // A restart is actionable until the user applies or dismisses it.
        cx.notify();
    }

    pub(in crate::app) fn check_for_updates(&mut self, show_status: bool, cx: &mut Context<Self>) {
        if self.disk_binary_updated || self.update_installing {
            if show_status {
                self.show_update_notice(cx);
            }
            return;
        }
        let start = self.checking_update.begin(show_status);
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
        if !start {
            return;
        }

        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async { check_github_release() })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if result.is_err() {
                    orchestrator_runtime::incident_inbox::update_failed();
                }
                let requested = this.checking_update.finish();
                if this.disk_binary_updated || this.update_installing {
                    cx.notify();
                    return;
                }
                let lang = this.ui_language;
                match &result {
                    Ok(info) if info.update_available => {
                        if requested {
                            this.show_update_notice(cx);
                        }
                        this.update_check_status = None;
                    }
                    Ok(_) if requested || this.update_check_status.is_some() => {
                        this.update_check_status = Some(format!(
                            "{} · v{CURRENT_VERSION}", tr(lang, "You’re up to date", "Estás al día"),
                        ));
                    }
                    Err(err) if requested => {
                        this.update_check_status = Some(format!(
                            "{} {err}",
                            tr(lang, "Could not check for updates.", "No se pudieron buscar actualizaciones."),
                        ));
                    }
                    _ => {}
                }
                if let Ok(update) = result {
                    let changed_version = this
                        .available_update
                        .as_ref()
                        .is_none_or(|previous| previous.latest_version != update.latest_version);
                    let asset_just_arrived = update.install_asset_url.is_some()
                        && this
                            .available_update
                            .as_ref()
                            .is_none_or(|previous| previous.install_asset_url.is_none());
                    if changed_version || asset_just_arrived {
                        this.show_update_notice(cx);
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
        if self.disk_binary_updated || !update.update_available {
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
        self.update_check_status = Some(format!(
            "{} v{}…",
            tr(lang, "Downloading update", "Descargando actualización"),
            update.latest_version,
        ));
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let staged_res = cx
                .background_executor()
                .spawn(async move { download_and_stage_release(&update) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.update_installing = false;
                if this.disk_binary_updated {
                    cx.notify();
                    return;
                }
                let lang = this.ui_language;
                match staged_res {
                    Ok(staged) => {
                        let ver = staged.version.clone();
                        this.staged_update = Some(staged.clone());
                        // Asegurar que el botón de "Reiniciar y actualizar" siempre sea visible al terminar de descargar.
                        this.show_update_notice(cx);
                        if apply_immediately {
                            this.apply_staged_update(staged, cx);
                        } else {
                            this.update_check_status = Some(format!(
                                "{} v{}",
                                tr(lang, "Ready to install", "Lista para instalar"),
                                ver,
                            ));
                        }
                    }
                    Err(err) => {
                        orchestrator_runtime::incident_inbox::update_failed();
                        this.update_check_status = Some(format!(
                            "{}: {err}",
                            tr(lang, "Update failed", "Error al actualizar"),
                        ));
                        if apply_immediately {
                            this.active_modal = Some(ActiveModal::WhatsNew);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Al salir de Cockpit, instala en silencio la versión ya descargada (sin reabrir la app).
    pub(crate) fn install_staged_update_on_exit(&mut self) {
        if !self.auto_update_enabled || self.update_installing || self.disk_binary_updated {
            return;
        }
        if let Some(staged) = self.staged_update.take()
            && orchestrator_runtime::updater::spawn_release_update_installer_on_exit(&staged)
                .is_err()
        {
            orchestrator_runtime::incident_inbox::update_failed();
        }
    }

    fn apply_staged_update(
        &mut self,
        staged: orchestrator_runtime::updater::StagedRelease,
        cx: &mut Context<Self>,
    ) {
        if self.update_installing {
            return;
        }
        let lang = self.ui_language;
        self.update_installing = true;
        self.update_check_status = Some(
            tr(
                lang,
                "Installing update and restarting…",
                "Instalando actualización y reiniciando…",
            )
            .into(),
        );
        let snap = self.prepare_workspace_snapshot_for_close(None, cx);
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _ = orchestrator_runtime::workspace_state::flush_workspace_state_durable(
                        snap,
                        std::time::Duration::from_millis(2000),
                    );
                    spawn_release_update_installer(&staged)
                })
                .await;
            let _ = weak.update(cx, |this, cx| match result {
                Ok(_) => {
                    this.workspace_saved_for_exit = true;
                    #[cfg(target_os = "windows")]
                    {
                        crate::tray::remove_tray_icon();
                        crate::tray::exit_completely();
                    }
                    cx.quit();
                }
                Err(err) => {
                    this.update_installing = false;
                    orchestrator_runtime::incident_inbox::update_failed();
                    this.staged_update = None;
                    this.active_modal = Some(ActiveModal::WhatsNew);
                    this.update_check_status = Some(format!(
                        "{}: {err}",
                        tr(this.ui_language, "Could not launch updater", "No se pudo iniciar el actualizador"),
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Detecta en segundo plano si el binario de Cockpit en disco fue reemplazado mientras la app corre
    /// (rebuild local, actualización externa o DMG) usando confirmación en 2 ticks para evitar lecturas parciales.
    pub(in crate::app) fn tick_disk_binary_update_check(&mut self, cx: &mut Context<Self>) {
        if self.disk_binary_updated {
            return;
        }
        let Some(stamp) = self.running_exe_stamp.as_ref() else {
            return;
        };
        let Some(current_meta) = probe_running_exe_change(stamp) else {
            self.disk_binary_pending_confirm = None;
            return;
        };
        if self.disk_binary_pending_confirm == Some(current_meta) {
            self.disk_binary_updated = true;
            self.disk_binary_pending_confirm = None;
            self.show_update_notice(cx);
            self.available_update = None;
            self.staged_update = None;
            self.update_check_status = None;
            cx.notify();
        } else {
            self.disk_binary_pending_confirm = Some(current_meta);
        }
    }

    /// Guarda la sesión actual, lanza un relanzador desacoplado de Cockpit y cierra para reiniciar actualizado.
    pub(in crate::app) fn restart_to_apply_disk_update(&mut self, cx: &mut Context<Self>) {
        if self.update_installing {
            return;
        }
        let lang = self.ui_language;
        self.update_installing = true;
        self.update_check_status = Some(
            tr(
                lang,
                "Restarting Cockpit with the new version…",
                "Reiniciando Cockpit con la nueva versión…",
            )
            .into(),
        );
        let snap = self.prepare_workspace_snapshot_for_close(None, cx);
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _ = orchestrator_runtime::workspace_state::flush_workspace_state_durable(
                        snap,
                        std::time::Duration::from_millis(2000),
                    );
                    spawn_relaunch_current_app()
                })
                .await;
            let _ = weak.update(cx, |this, cx| match result {
                Ok(()) => {
                    this.workspace_saved_for_exit = true;
                    #[cfg(target_os = "windows")]
                    {
                        crate::tray::remove_tray_icon();
                        crate::tray::exit_completely();
                    }
                    cx.quit();
                }
                Err(err) => {
                    this.update_installing = false;
                    orchestrator_runtime::incident_inbox::update_failed();
                    this.staged_update = None;
                    this.active_modal = Some(ActiveModal::WhatsNew);
                    this.update_check_status = Some(format!(
                        "{}: {err}",
                        tr(this.ui_language, "Could not restart Cockpit", "No se pudo reiniciar Cockpit"),
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn render_update_banner(
        &self,
        slot: usize,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let lang = self.ui_language;
        let pal = crate::theme::current_palette();
        let accent_icon = cx.theme().button_primary;
        let row_hover = pal.row_hover;

        if self.update_banner_dismissed {
            return None;
        }
        // Caso 1: el binario/app en disco ya fue actualizado -> icono limpio sin fondo.
        if self.disk_binary_updated {
            let tip: String = tr(
                lang,
                "Restart to update\nAn updated version of Cockpit is ready — click to restart automatically",
                "Reiniciar y actualizar\nHay una versión actualizada de Cockpit lista — clic para reiniciar automáticamente",
            )
            .into();
            return Some(
                div()
                    .id(("update-disk-restart", slot))
                    .flex_shrink_0()
                    .size(ui_px(24.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.restart_to_apply_disk_update(cx);
                    }))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(LucideIconName::RefreshCw)
                                    .size(ui_px(14.))
                                    .text_color(accent_icon),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(ui_px(-1.5))
                                    .right(ui_px(-2.))
                                    .size(ui_px(4.5))
                                    .rounded_full()
                                    .bg(accent_icon),
                            ),
                    ),
            );
        }

        let update = self
            .available_update
            .as_ref()
            .filter(|update| update.update_available)?;
        let is_staged = self
            .staged_update
            .as_ref()
            .is_some_and(|s| s.version == update.latest_version);
        let can_ota = update.install_asset_url.is_some();
        let ver = update.latest_version.clone();
        let installing = self.update_installing;
        let icon = if is_staged || installing {
            LucideIconName::RefreshCw
        } else {
            LucideIconName::Download
        };
        let tip: String = if installing {
            if lang == crate::i18n::UiLanguage::En {
                format!("Downloading Cockpit v{ver}…")
            } else {
                format!("Descargando Cockpit v{ver}…")
            }
        } else if is_staged {
            if lang == crate::i18n::UiLanguage::En {
                format!("Restart to update to v{ver}\nClick to restart automatically")
            } else {
                format!("Reiniciar y actualizar a v{ver}\nClic para reiniciar automáticamente")
            }
        } else if can_ota {
            if lang == crate::i18n::UiLanguage::En {
                format!("Update available: v{ver}\nClick to download & restart (right-click to dismiss)")
            } else {
                format!("Actualización disponible: v{ver}\nClic para descargar y reiniciar (clic derecho para ocultar)")
            }
        } else if lang == crate::i18n::UiLanguage::En {
            format!("Update available: v{ver}\nClick to open release page (right-click to dismiss)")
        } else {
            format!("Actualización disponible: v{ver}\nClic para abrir la página de descarga (clic derecho para ocultar)")
        };

        let web_url = update
            .asset_url
            .as_deref()
            .unwrap_or(&update.release_url)
            .to_owned();
        let installing_fg = cx.theme().muted_foreground;

        Some(
            div()
                .id(("update-banner-circle", slot))
                .flex_shrink_0()
                .size(ui_px(24.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .when(installing, |d| {
                    d.opacity(0.65).cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                        this.active_modal = Some(ActiveModal::WhatsNew);
                        cx.notify();
                    }))
                })
                .when(!installing, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(row_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if can_ota {
                                this.start_update_install(true, cx);
                            } else {
                                let _ = orchestrator_runtime::browser_open::open_url(&web_url);
                            }
                        }))
                        .when(!is_staged, |d| {
                            d.on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|this, _, _, cx| {
                                    this.update_banner_dismissed = true;
                                    cx.notify();
                                }),
                            )
                        })
                })
                .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(icon)
                                .size(ui_px(14.))
                                .text_color(if installing { installing_fg } else { accent_icon }),
                        )
                        .when(!installing && is_staged, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(ui_px(-1.5))
                                    .right(ui_px(-2.))
                                    .size(ui_px(4.5))
                                    .rounded_full()
                                    .bg(accent_icon),
                            )
                        }),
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
            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(crate::theme::current_palette().border)
            .child(
                h_flex()
                    .flex_wrap()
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
                            .flex_wrap()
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
                                        "Downloads new versions in the background and installs them when you quit Cockpit.",
                                        "Descarga versiones nuevas en segundo plano y las instala al salir de Cockpit.",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let next = !this.auto_update_enabled;
                                        match set_auto_update_enabled(next) {
                                            Ok(()) => {
                                                this.auto_update_enabled = next;
                                                if next && is_packaged_install()
                                                    && this.staged_update.is_none()
                                                    && this.available_update.as_ref().is_some_and(|u| u.install_asset_url.is_some())
                                                {
                                                    this.start_update_install(false, cx);
                                                }
                                            }
                                            Err(err) => this.update_check_status = Some(err),
                                        }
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
                            ),
                    ),
            )
            .when_some(self.update_check_status.clone(), |card, status| {
                card.child(div().text_xs().whitespace_normal().text_color(muted).child(status))
            })
            .when(self.disk_binary_updated, |card| {
                card.child(
                    h_flex()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(div().text_xs().child(tr(
                            lang,
                            "Updated version ready on disk",
                            "Versión actualizada lista para reiniciar",
                        )))
                        .child(
                            Button::new("update-settings-disk-restart")
                                .xsmall()
                                .primary()
                                .icon(LucideIconName::RefreshCw)
                                .label(tr(lang, "Restart to update", "Reiniciar y actualizar"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.restart_to_apply_disk_update(cx);
                                })),
                        ),
                )
            })
            .when_some(update, |card, update| {
                let is_staged = self
                    .staged_update
                    .as_ref()
                    .is_some_and(|s| s.version == update.latest_version);
                let can_ota = update.install_asset_url.is_some();
                card.child(
                    h_flex()
                        .flex_wrap()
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
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .when(can_ota, |row| {
                                    row.child(self.update_install_button(
                                        ("update-settings-install", 1usize),
                                        is_staged,
                                        cx,
                                    ))
                                })
                                .child(self.update_download_button(
                                    ("update-settings-download", 1usize),
                                    update,
                                )),
                        ),
                )
            })
    }

    pub(in crate::app) fn update_install_button(
        &self,
        id: impl Into<gpui::ElementId>,
        is_staged: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let lang = self.ui_language;
        let label = if self.update_installing {
            tr(lang, "Downloading…", "Descargando…")
        } else if is_staged {
            tr(lang, "Restart to update", "Reiniciar y actualizar")
        } else {
            tr(lang, "Update & restart", "Actualizar y reiniciar")
        };
        let icon = if is_staged {
            LucideIconName::RefreshCw
        } else {
            LucideIconName::Download
        };
        let btn = Button::new(id)
            .xsmall()
            .icon(icon)
            .label(label)
            .disabled(self.update_installing)
            .on_click(cx.listener(|this, _, _, cx| {
                this.start_update_install(true, cx);
            }));
        if self.update_installing {
            btn.outline()
        } else {
            btn.primary()
        }
    }

    pub(in crate::app) fn update_download_button(
        &self,
        id: impl Into<gpui::ElementId>,
        update: &UpdateInfo,
    ) -> Button {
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

/// A manual click can join a background request. Result delivery must not
/// depend on the lifetime of a toast or the first caller's intent.
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) enum ReleaseCheck {
    #[default]
    Idle,
    Background,
    Requested,
}

impl ReleaseCheck {
    pub fn begin(&mut self, requested: bool) -> bool {
        let start = *self == Self::Idle;
        if requested {
            *self = Self::Requested;
        } else if start {
            *self = Self::Background;
        }
        start
    }

    pub fn requested(&self) -> bool {
        *self == Self::Requested
    }

    pub fn finish(&mut self) -> bool {
        std::mem::take(self).requested()
    }
}

#[test]
fn manual_update_check_can_join_a_silent_request_and_retry() {
    let mut check = ReleaseCheck::default();
    assert!(check.begin(false));
    assert!(!check.requested());
    assert!(!check.begin(true));
    assert!(!check.begin(false));
    assert!(!check.begin(true));
    assert!(check.requested());
    assert!(check.finish());
    assert!(check.begin(true));
    assert!(check.finish());
    assert!(check.begin(false));
    assert!(!check.finish());
}
