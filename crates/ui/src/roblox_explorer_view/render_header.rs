//! Cabecera, selector de instancia/DataModel, buscador del Roblox Explorer.

use super::super::*;
use super::state::ExplorerMode;
use crate::readability::ui_px;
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
        let badge_bg = if is_dark {
            rgba(0xffffff10)
        } else {
            rgba(0x0000000a)
        };
        let row_hover = pal.row_hover;

        let mode = self.roblox_explorer.mode;
        let active_ws = self.explorer_active_workspace();
        let ws_folder_name = active_ws
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| active_ws.to_string_lossy().to_string());

        let datamodels: Vec<String> = active_studio
            .as_ref()
            .map(|s| s.available_datamodels.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec!["Edit".into()]);
        let active_dm = self.roblox_explorer.datamodel_type.clone();
        let studio_count = self.roblox_explorer.studios.len();
        let live_dot_col = if active_studio.is_some() {
            gpui::rgb_to_hsla(if is_dark {
                rgb(0x4ade80)
            } else {
                rgb(0x16a34a)
            })
        } else {
            muted
        };

        let options = self.explorer_options(cx).into_any_element();
        let panel_close = || {
            Button::new("rbx-exp-close")
                .xsmall()
                .rounded_full()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t(
                    "Back to panels menu",
                    "Volver a paneles y herramientas",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.right_panel_roblox_open = false;
                    this.right_panel_menu_open = true;
                    cx.notify();
                }))
        };
        let win_ctrl_pad = self.right_panel_win_ctrl_pad();

        v_flex()
            .w_full()
            .px_3()
            .py_2p5()
            .gap_1p5()
            .child(
                h_flex()
                    .w_full()
                    .when(win_ctrl_pad > 0.0, |row| row.pr(ui_px(win_ctrl_pad)))
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .min_w_0()
                            .overflow_hidden()
                            .items_center()
                            .gap_1p5()
                            .when(mode == ExplorerMode::Roblox, |r| {
                                r.child(
                                    div()
                                        .size(ui_px(7.))
                                        .rounded_full()
                                        .bg(live_dot_col)
                                        .flex_shrink_0(),
                                )
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .truncate()
                                    .child(if mode == ExplorerMode::Files {
                                        ws_folder_name
                                    } else {
                                        "Roblox".to_string()
                                    }),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_0p5()
                            .when(mode == ExplorerMode::Roblox, |r| {
                                let wc = self.roblox_explorer.watchlist.len();
                                r.child(
                                    Button::new("rbx-exp-watch-toggle")
                                        .rounded_full()
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Pin)
                                        .toggled(self.roblox_explorer.watchlist_open)
                                        .when(wc > 0, |b| b.label(format!("{wc}")))
                                        .tooltip(crate::i18n::t("Live variable watchlist ($0 · Client/Server/Edit without print())", "Watchlist de variables en vivo ($0 · Client/Server/Edit sin print())"))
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
                                    Button::new("rbx-exp-refresh")
                                        .rounded_full()
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::RefreshCw)
                                        .loading(is_loading_root)
                                        .tooltip(crate::i18n::t("Reload the live Roblox Studio tree", "Recargar árbol desde Roblox Studio en vivo"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.roblox_explorer_refresh_all(cx);
                                        })),
                                )
                            })
                            .child(options)
                            .child(panel_close())
                            .flex_shrink_0(),
                    ),
            )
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
                                    .py(ui_px(2.))
                                    .rounded(crate::theme::radius::compact())
                                    .bg(badge_bg)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.roblox_explorer_cycle_studio(cx);
                                    }))
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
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
                                            .py(ui_px(2.))
                                            .rounded(crate::theme::radius::compact())
                                            .cursor_pointer()
                                            .bg(if is_sel { pal.row_active } else { badge_bg })
                                            .text_size(ui_px(10.))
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
                    .when(mode == ExplorerMode::Files, |row| {
                        row.child(
                            Icon::new(LucideIconName::Search)
                                .size(ui_px(13.))
                                .text_color(muted),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Input::new(&self.roblox_explorer.filter_input)
                                    .xsmall()
                                    .appearance(false),
                            ),
                    )
                    .when(mode == ExplorerMode::Roblox, |row| {
                        row.child(
                            Button::new("rbx-exp-search-btn")
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::Search)
                                .loading(self.roblox_explorer.remote_searching)
                                .tooltip(crate::i18n::t("Search all of Roblox Studio (Enter)", "Buscar en todo Roblox Studio (Enter)"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.roblox_explorer_run_remote_search(cx);
                                })),
                        )
                    }),
            )
    }
}
