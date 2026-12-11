//! Cabecera, selector de instancia/DataModel, buscador y banners del Roblox Explorer.

use super::super::*;
use super::state::ExplorerMode;
use orchestrator_runtime::roblox_explorer::StudioInstanceInfo;

impl AgentCockpitApp {
    /// Renderiza la cabecera del panel Explorer (Archivos + Roblox Studio) con controles y buscador.
    pub(super) fn render_roblox_explorer_header(
        &self,
        active_studio: Option<StudioInstanceInfo>,
        is_loading_root: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(is_dark);
        let badge_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000a) };
        let row_hover = pal.row_hover;

        let mode = self.roblox_explorer.mode;
        let show_roblox_tabs =
            self.roblox_explorer.has_roblox_context() || mode == ExplorerMode::Roblox;
        let active_ws = self.explorer_active_workspace();
        let ws_folder_name = active_ws
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| active_ws.to_string_lossy().to_string());
        let open_ws_path = active_ws.clone();

        let datamodels: Vec<String> = active_studio
            .as_ref()
            .map(|s| s.available_datamodels.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec!["Edit".into()]);
        let active_dm = self.roblox_explorer.datamodel_type.clone();
        let studio_count = self.roblox_explorer.studios.len();
        let live_dot_col = if active_studio.is_some() {
            gpui::rgb_to_hsla(if is_dark { rgb(0x4ade80) } else { rgb(0x16a34a) })
        } else {
            muted
        };

        let win_ctrl_pad = self.right_panel_win_ctrl_pad();

        v_flex()
            .w_full()
            .px_3()
            .py_2p5()
            .gap_1p5()
            .border_b_1()
            .border_color(pal.hairline)
            .child(
                h_flex()
                    .w_full()
                    .when(win_ctrl_pad > 0.0, |row| row.pr(px(win_ctrl_pad)))
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .min_w_0()
                            .when(mode == ExplorerMode::Roblox, |r| {
                                r.child(
                                    div()
                                        .size(px(7.))
                                        .rounded_full()
                                        .bg(live_dot_col)
                                        .flex_shrink_0(),
                                )
                            })
                            .when(mode == ExplorerMode::Files, |r| {
                                r.child(
                                    Icon::new(LucideIconName::FolderOpen)
                                        .size(px(13.))
                                        .text_color(fg)
                                        .flex_shrink_0(),
                                )
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .truncate()
                                    .child(if mode == ExplorerMode::Files {
                                        ws_folder_name
                                    } else {
                                        "Roblox Explorer".to_string()
                                    }),
                            )
                            .when(mode == ExplorerMode::Roblox, |r| {
                                r.child(
                                    div()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded(crate::theme::radius::compact())
                                        .bg(badge_bg)
                                        .text_size(px(9.5))
                                        .text_color(muted)
                                        .flex_shrink_0()
                                        .child("$0"),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .when(mode == ExplorerMode::Files, |r| {
                                r.child(
                                    Button::new("fs-exp-hidden")
                                        .xsmall()
                                        .ghost()
                                        .label(if self.roblox_explorer.fs_show_hidden {
                                            "Ocultos ✓"
                                        } else {
                                            "Ocultos"
                                        })
                                        .tooltip("Mostrar archivos ocultos y carpetas compiladas")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.roblox_explorer.fs_show_hidden =
                                                !this.roblox_explorer.fs_show_hidden;
                                            this.explorer_refresh_fs(cx);
                                        })),
                                )
                                .child(
                                    Button::new("fs-exp-collapse")
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Minimize)
                                        .tooltip("Colapsar todas las carpetas")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.roblox_explorer.fs_expanded.clear();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("fs-exp-open-os")
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::FolderOpen)
                                        .tooltip("Abrir carpeta en el sistema")
                                        .on_click(cx.listener(move |this, _, _, _| {
                                            this.explorer_open_path_in_os(&open_ws_path);
                                        })),
                                )
                                .child(
                                    Button::new("fs-exp-refresh")
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::RefreshCw)
                                        .loading(self.roblox_explorer.fs_loading)
                                        .tooltip("Refrescar árbol de archivos")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.explorer_refresh_fs(cx);
                                        })),
                                )
                            })
                            .when(mode == ExplorerMode::Roblox, |r| {
                                let wc = self.roblox_explorer.watchlist.len();
                                let w_lbl = if wc > 0 {
                                    format!("{wc}")
                                } else {
                                    "Watch".to_string()
                                };
                                r.child(
                                    Button::new("rbx-exp-ui-audit")
                                        .xsmall()
                                        .ghost()
                                        .label("UI")
                                        .loading(self.roblox_explorer.ui_audit_busy)
                                        .tooltip("UI Layout / Overlap Audit ($0): solapes, fuera de pantalla, TextFits y móvil sin screenshots")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.roblox_explorer_run_ui_audit(None, cx);
                                        })),
                                )
                                .child(
                                    Button::new("rbx-exp-watch-toggle")
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Pin)
                                        .label(w_lbl)
                                        .tooltip("Watchlist de variables en vivo ($0 · Client/Server/Edit sin print())")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.roblox_explorer.watchlist_open =
                                                !this.roblox_explorer.watchlist_open;
                                            if this.roblox_explorer.watchlist_open
                                                && !this.roblox_explorer.watchlist.is_empty()
                                            {
                                                this.roblox_explorer_refresh_watchlist(cx);
                                            } else {
                                                cx.notify();
                                            }
                                        })),
                                )
                                .child(
                                    Button::new("rbx-exp-toggle-hidden")
                                        .xsmall()
                                        .ghost()
                                        .label(if self.roblox_explorer.include_hidden_services {
                                            "Todos ✓"
                                        } else {
                                            "Todos"
                                        })
                                        .tooltip("Mostrar también servicios internos ocultos de Roblox")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.roblox_explorer.include_hidden_services =
                                                !this.roblox_explorer.include_hidden_services;
                                            this.roblox_explorer_refresh_all(cx);
                                        })),
                                )
                                .child(
                                    Button::new("rbx-exp-refresh")
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::RefreshCw)
                                        .loading(is_loading_root)
                                        .tooltip("Recargar árbol desde Roblox Studio en vivo")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.roblox_explorer_refresh_all(cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("rbx-exp-close")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Close)
                                    .tooltip("Cerrar panel derecho")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.right_panel_roblox_open = false;
                                        this.right_panel_open = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .when(show_roblox_tabs, |col| {
                let seg_bg = if is_dark { rgba(0xffffff08) } else { rgba(0x00000006) };
                col.child(
                    h_flex()
                        .w_full()
                        .p(px(2.))
                        .gap_1()
                        .rounded(crate::theme::radius::control())
                        .bg(seg_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .child(
                            div()
                                .id("exp-tab-files")
                                .flex_1()
                                .py(px(3.5))
                                .rounded(crate::theme::radius::compact())
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap_1()
                                .bg(if mode == ExplorerMode::Files {
                                    pal.row_active
                                } else {
                                    rgba(0x00000000)
                                })
                                .text_size(px(11.))
                                .font_weight(if mode == ExplorerMode::Files {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(if mode == ExplorerMode::Files { fg } else { muted })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.explorer_set_mode(ExplorerMode::Files, cx);
                                }))
                                .child("Archivos"),
                        )
                        .child(
                            div()
                                .id("exp-tab-roblox")
                                .flex_1()
                                .py(px(3.5))
                                .rounded(crate::theme::radius::compact())
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap_1()
                                .bg(if mode == ExplorerMode::Roblox {
                                    pal.row_active
                                } else {
                                    rgba(0x00000000)
                                })
                                .text_size(px(11.))
                                .font_weight(if mode == ExplorerMode::Roblox {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(if mode == ExplorerMode::Roblox { fg } else { muted })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.explorer_set_mode(ExplorerMode::Roblox, cx);
                                }))
                                .child(
                                    div()
                                        .size(px(6.))
                                        .rounded_full()
                                        .bg(live_dot_col),
                                )
                                .child("Roblox Studio"),
                        ),
                )
            })
            .when_some(
                (mode == ExplorerMode::Roblox).then_some(active_studio).flatten(),
                |col, studio| {
                    col.child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .child(
                                div()
                                    .id("rbx-exp-studio-pill")
                                    .flex_1()
                                    .min_w_0()
                                    .px_1p5()
                                    .py(px(2.))
                                    .rounded(crate::theme::radius::compact())
                                    .bg(badge_bg)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.roblox_explorer_cycle_studio(cx);
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(fg)
                                            .truncate()
                                            .child(if studio_count > 1 {
                                                format!("{} ({studio_count})", studio.name)
                                            } else {
                                                studio.name.clone()
                                            }),
                                    ),
                            )
                            .child(
                                h_flex().items_center().gap_1().flex_shrink_0().children(
                                    datamodels.into_iter().enumerate().map(|(dm_ix, dm)| {
                                        let is_sel = dm == active_dm;
                                        let dm_click = dm.clone();
                                        div()
                                            .id(("rbx-dm", dm_ix))
                                            .px_1p5()
                                            .py(px(2.))
                                            .rounded(crate::theme::radius::compact())
                                            .cursor_pointer()
                                            .border_1()
                                            .border_color(if is_sel {
                                                pal.border
                                            } else {
                                                rgba(0x00000000)
                                            })
                                            .bg(if is_sel { pal.row_active } else { badge_bg })
                                            .text_size(px(10.))
                                            .font_weight(if is_sel {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(if is_sel { fg } else { muted })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.roblox_explorer_switch_datamodel(
                                                    dm_click.clone(),
                                                    cx,
                                                );
                                            }))
                                            .child(dm)
                                    }),
                                ),
                            ),
                    )
                },
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.roblox_explorer.filter_input).xsmall()),
                    )
                    .when(mode == ExplorerMode::Roblox, |row| {
                        row.child(
                            Button::new("rbx-exp-search-btn")
                                .xsmall()
                                .outline()
                                .icon(LucideIconName::Search)
                                .loading(self.roblox_explorer.remote_searching)
                                .tooltip("Buscar en todo Roblox Studio (Enter)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.roblox_explorer_run_remote_search(cx);
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(muted)
                    .child(if mode == ExplorerMode::Files {
                        "Clic o arrastra al composer para citar @ruta · 👁 vista previa"
                    } else {
                        "Clic o arrastra al composer para insertar ruta exacta · 👁 inspeccionar"
                    }),
            )
    }

    /// Renderiza los avisos de error o confirmación de inserción bajo la cabecera.
    pub(super) fn render_roblox_explorer_banners(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(is_dark);

        v_flex()
            .w_full()
            .when_some(self.roblox_explorer.error.clone(), |col, err| {
                col.child(
                    h_flex()
                        .w_full()
                        .px_3()
                        .py_1p5()
                        .gap_1p5()
                        .bg(rgba(0xef444418))
                        .border_b_1()
                        .border_color(rgba(0xef444433))
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(10.5))
                                .text_color(if is_dark { rgb(0xfca5a5) } else { rgb(0xb91c1c) })
                                .whitespace_normal()
                                .child(err),
                        )
                        .child(
                            Button::new("rbx-exp-err-dismiss")
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::Close)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.roblox_explorer.error = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when_some(self.roblox_explorer.notice.clone(), |col, msg| {
                col.child(
                    h_flex()
                        .w_full()
                        .px_3()
                        .py_1()
                        .gap_1p5()
                        .bg(if is_dark { rgba(0x38bdf818) } else { rgba(0x0284c714) })
                        .border_b_1()
                        .border_color(pal.hairline)
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(10.))
                                .font_family(crate::theme::MONO_FONT)
                                .text_color(fg)
                                .truncate()
                                .child(msg),
                        )
                        .child(
                            div()
                                .id("rbx-exp-notice-x")
                                .cursor_pointer()
                                .text_size(px(10.))
                                .text_color(muted)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.roblox_explorer.notice = None;
                                    cx.notify();
                                }))
                                .child("×"),
                        ),
                )
            })
    }
}
