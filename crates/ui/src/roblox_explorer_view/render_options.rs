//! Acciones secundarias de los dos modos del explorador.

use super::super::*;
use super::state::ExplorerMode;
use crate::i18n::t;

impl AgentCockpitApp {
    pub(super) fn explorer_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let mode = self.roblox_explorer.mode;
        let hidden = self.roblox_explorer.fs_show_hidden;
        let services = self.roblox_explorer.include_hidden_services;
        let loading = match mode {
            ExplorerMode::Files => self.roblox_explorer.fs_loading,
            ExplorerMode::Roblox => self.roblox_explorer.ui_audit_busy,
        };
        let more = t("More options", "Más opciones");
        style_menu_popover(
            Popover::new("explorer-options").anchor(Anchor::TopRight),
            cx.theme().is_dark(),
        )
        .trigger(
            Button::new("explorer-more")
                .xsmall()
                .ghost()
                .label("···")
                .tooltip(more)
                .accessibility_label(more),
        )
        .content(move |_, window, pop_cx| {
            let item = |id: &'static str,
                        icon: LucideIconName,
                        label: &'static str,
                        action: fn(&mut Self, &mut Context<Self>)| {
                let owner = view.clone();
                Button::new(id)
                    .small()
                    .ghost()
                    .w_full()
                    .justify_start()
                    .icon(icon)
                    .label(label)
                    .loading(loading && matches!(id, "fs-exp-refresh" | "rbx-exp-ui-audit"))
                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                        pop.dismiss(window, cx);
                        owner.update(cx, action);
                    }))
            };
            let menu = v_flex().w(clamped_popover_w(236., window));
            match mode {
                ExplorerMode::Files => menu
                    .child(item(
                        "fs-exp-hidden",
                        LucideIconName::Eye,
                        if hidden {
                            t("Hide hidden files", "Ocultar archivos ocultos")
                        } else {
                            t("Show hidden files", "Mostrar archivos ocultos")
                        },
                        |this, cx| {
                            this.roblox_explorer.fs_show_hidden =
                                !this.roblox_explorer.fs_show_hidden;
                            this.explorer_refresh_fs(cx);
                        },
                    ))
                    .child(item(
                        "fs-exp-collapse",
                        LucideIconName::Minimize,
                        t("Collapse all folders", "Colapsar todas las carpetas"),
                        |this, cx| {
                            this.roblox_explorer.fs_expanded.clear();
                            cx.notify();
                        },
                    ))
                    .child(item(
                        "fs-exp-open-os",
                        LucideIconName::FolderOpen,
                        t("Open folder in file manager", "Abrir carpeta en el sistema"),
                        |this, _| this.explorer_open_path_in_os(&this.explorer_active_workspace()),
                    ))
                    .child(item(
                        "fs-exp-refresh",
                        LucideIconName::RefreshCw,
                        t("Refresh file tree", "Actualizar archivos"),
                        Self::explorer_refresh_fs,
                    )),
                ExplorerMode::Roblox => menu
                    .child(item(
                        "rbx-exp-ui-audit",
                        LucideIconName::Sparkles,
                        t("Audit UI layout", "Auditar interfaz"),
                        |this, cx| this.roblox_explorer_run_ui_audit(None, cx),
                    ))
                    .child(item(
                        "rbx-exp-toggle-hidden",
                        LucideIconName::Eye,
                        if services {
                            t("Hide internal services", "Ocultar servicios internos")
                        } else {
                            t("Show internal services", "Mostrar servicios internos")
                        },
                        |this, cx| {
                            this.roblox_explorer.include_hidden_services =
                                !this.roblox_explorer.include_hidden_services;
                            this.roblox_explorer_refresh_all(cx);
                        },
                    )),
            }
        })
    }
}
