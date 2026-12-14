//! Cuerpo desplazable del Explorador universal de archivos del workspace y vista previa rápida.

use crate::readability::ui_px;
use super::super::*;
use super::state::{
    DraggedRobloxNode, DraggedRobloxNodePreview, FsTreeNode, filter_fs_entries, flatten_fs_tree,
    fmt_file_size, fs_entry_color, fs_entry_icon,
};

impl AgentCockpitApp {
    /// Renderiza el cuerpo del árbol de archivos y la tarjeta inferior de vista previa.
    pub(super) fn render_files_explorer_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(is_dark);
        let badge_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000a) };
        let row_hover = pal.row_hover;

        let active_ws = self.explorer_active_workspace();
        let ws_mismatch = self.roblox_explorer.fs_root != active_ws;
        let filter_raw = self.roblox_explorer.filter_input.read(cx).value().to_string();
        let filter_low = filter_raw.trim().to_ascii_lowercase();
        let is_searching = !filter_low.is_empty();

        let visible_rows: Vec<(usize, FsTreeNode, bool)> = if is_searching {
            filter_fs_entries(
                &self.roblox_explorer.fs_all_entries,
                &self.roblox_explorer.fs_children,
                &filter_low,
            )
            .into_iter()
            .map(|n| (0, n, true))
            .collect()
        } else {
            let mut flat = Vec::new();
            flatten_fs_tree(
                &self.roblox_explorer.fs_root,
                0,
                &self.roblox_explorer.fs_expanded,
                &self.roblox_explorer.fs_children,
                &mut flat,
            );
            flat.into_iter().map(|(d, n)| (d, n, false)).collect()
        };

        let preview = self.roblox_explorer.fs_preview.clone();
        let is_loading = self.roblox_explorer.fs_loading;
        let ws_name = active_ws
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| active_ws.to_string_lossy().to_string());

        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .when(ws_mismatch && !is_loading, |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .px_3()
                        .py_1p5()
                        .gap_2()
                        .items_center()
                        .justify_between()
                        .bg(pal.pill_bg)
                        .border_b_1()
                        .border_color(pal.hairline)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(ui_px(10.5))
                                .text_color(fg)
                                .truncate()
                                .child(format!("Carpeta activa: {ws_name}")),
                        )
                        .child(
                            Button::new("fs-exp-sync-ws")
                                .xsmall()
                                .outline()
                                .label(crate::i18n::t("Load", "Cargar"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.explorer_refresh_fs(cx);
                                })),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(
                        v_flex()
                            .id("fs-explorer-tree-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.roblox_explorer.fs_scroll)
                            .px_2()
                            .py_1p5()
                            .gap(ui_px(1.))
                            .when(is_loading && visible_rows.is_empty(), |col| {
                                col.child(
                                    h_flex()
                                        .w_full()
                                        .py_6()
                                        .justify_center()
                                        .items_center()
                                        .gap_2()
                                        .child(crate::usage_ring::orbital_arc(
                                            "rbx-files-arc",
                                            13.,
                                            cx.theme().primary,
                                            is_dark,
                                        ))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(crate::i18n::t("Reading project files…", "Leyendo archivos del proyecto…")),
                                        ),
                                )
                            })
                            .when(!is_loading && visible_rows.is_empty(), |col| {
                                col.child(
                                    v_flex()
                                        .w_full()
                                        .p_4()
                                        .gap_1p5()
                                        .items_center()
                                        .child(
                                            Icon::new(LucideIconName::Folder)
                                                .size(ui_px(18.))
                                                .text_color(muted),
                                        )
                                        .child(div().text_xs().text_color(muted).child(
                                            if is_searching {
                                                "Sin archivos que coincidan con el filtro."
                                            } else {
                                                "Esta carpeta está vacía."
                                            },
                                        )),
                                )
                            })
                            .children(visible_rows.into_iter().enumerate().map(
                                |(row_ix, (depth, node, flat_mode))| {
                                    self.render_fs_tree_row(
                                        row_ix, depth, node, flat_mode, is_dark, fg, muted,
                                        badge_bg, row_hover, cx,
                                    )
                                },
                            )),
                    )
                    .child(Scrollbar::vertical(&self.roblox_explorer.fs_scroll)),
            )
            .when_some(preview, |col, (path, rel_path, snippet)| {
                col.child(self.render_fs_preview_footer(path, rel_path, snippet, cx))
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn render_fs_tree_row(
        &self,
        row_ix: usize,
        depth: usize,
        node: FsTreeNode,
        flat_mode: bool,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        badge_bg: gpui::Rgba,
        row_hover: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let is_exp = node.is_dir && self.roblox_explorer.fs_expanded.contains(&node.path);
        let is_previewed = self
            .roblox_explorer
            .fs_preview
            .as_ref()
            .is_some_and(|(p, _, _)| p == &node.path);
        let composer_ref = if node.is_dir {
            format!("@{}/", node.rel_path)
        } else {
            format!("@{}", node.rel_path)
        };
        let drag_payload = DraggedRobloxNode {
            composer_ref: composer_ref.clone(),
        };
        let indent_px = if flat_mode {
            4.0
        } else {
            4.0 + (depth as f32) * 14.0
        };
        let icon_name = fs_entry_icon(&node.name, node.is_dir, is_exp);
        let icon_col = fs_entry_color(&node.name, node.is_dir, is_dark, muted);
        let drag_name = node.name.clone();
        let drag_parent = node
            .rel_path
            .rsplit_once('/')
            .map(|(parent, _)| format!("{parent}/"));
        let path_for_click = node.path.clone();
        let path_for_chev = node.path.clone();
        let path_for_preview = node.path.clone();
        let rel_for_preview = node.rel_path.clone();
        let ref_for_click = composer_ref;
        let is_dir = node.is_dir;
        let row_bg = if is_previewed {
            floating_palette(is_dark).row_active
        } else {
            rgba(0x00000000)
        };

        h_flex()
            .id(("fs-node-row", row_ix))
            .w_full()
            .pl(ui_px(indent_px))
            .pr_1p5()
            .py(ui_px(3.5))
            .gap_1()
            .rounded(crate::theme::radius::compact())
            .bg(row_bg)
            .items_center()
            .cursor_pointer()
            .hover(move |s| s.bg(row_hover))
            .on_drag(drag_payload, move |_drag, _pos, _window, cx| {
                let name = drag_name.clone();
                let context = drag_parent.clone();
                cx.new(move |_| DraggedRobloxNodePreview {
                    name,
                    context,
                    icon: icon_name,
                    icon_color: icon_col,
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if is_dir {
                    this.explorer_toggle_fs_dir(path_for_click.clone(), cx);
                } else {
                    this.insert_roblox_ref_into_composer(&ref_for_click, window, cx);
                }
            }))
            .child(
                div()
                    .id(("fs-node-chev", row_ix))
                    .w(ui_px(15.))
                    .h(ui_px(15.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .when(is_dir && !flat_mode, |d| {
                        d.rounded(crate::theme::radius::micro())
                            .hover(move |s| s.bg(badge_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.explorer_toggle_fs_dir(path_for_chev.clone(), cx);
                            }))
                            .child(
                                Icon::new(if is_exp {
                                    LucideIconName::ChevronDown
                                } else {
                                    LucideIconName::ChevronRight
                                })
                                .size(ui_px(11.))
                                .text_color(muted),
                            )
                    }),
            )
            .child(
                Icon::new(fs_entry_icon(&node.name, is_dir, is_exp))
                    .size(ui_px(12.5))
                    .text_color(icon_col)
                    .flex_shrink_0(),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(ui_px(11.5))
                            .font_weight(if is_dir {
                                gpui::FontWeight::MEDIUM
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(fg)
                            .truncate()
                            .child(node.name.clone()),
                    )
                    .when(flat_mode, |c| {
                        c.child(
                            div()
                                .text_size(ui_px(9.5))
                                .font_family(crate::theme::MONO_FONT)
                                .text_color(muted)
                                .truncate()
                                .child(node.rel_path.clone()),
                        )
                    }),
            )
            .when(!is_dir && node.size_bytes > 0, |r| {
                r.child(
                    div()
                        .text_size(ui_px(9.5))
                        .font_family(crate::theme::MONO_FONT)
                        .text_color(muted)
                        .flex_shrink_0()
                        .child(fmt_file_size(node.size_bytes)),
                )
            })
            .when(!is_dir, |r| {
                r.child(
                    div()
                        .id(("fs-node-eye", row_ix))
                        .p(ui_px(2.))
                        .rounded(crate::theme::radius::micro())
                        .flex_shrink_0()
                        .hover(move |s| s.bg(badge_bg))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.explorer_preview_file(
                                path_for_preview.clone(),
                                rel_for_preview.clone(),
                                cx,
                            );
                        }))
                        .child(
                            Icon::new(LucideIconName::Eye)
                                .size(ui_px(11.))
                                .text_color(if is_previewed { fg } else { muted }),
                        ),
                )
            })
            .into_any_element()
    }

    fn render_fs_preview_footer(
        &self,
        path: PathBuf,
        rel_path: String,
        snippet: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(is_dark);
        let code_bg = cx.theme().sidebar;
        let ref_copy = format!("@{rel_path}");
        let path_open = path;

        v_flex()
            .w_full()
            .max_h(ui_px(230.))
            .border_t_1()
            .border_color(pal.hairline)
            .bg(if is_dark { rgba(0xffffff05) } else { rgba(0x00000003) })
            .p_2p5()
            .gap_1p5()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(ui_px(10.5))
                            .font_family(crate::theme::MONO_FONT)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(fg)
                            .truncate()
                            .child(rel_path),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .flex_shrink_0()
                            .child(
                                Button::new("fs-prev-cite")
                                    .xsmall()
                                    .outline()
                                    .label(crate::i18n::t("@ Reference", "@ Citar"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.insert_roblox_ref_into_composer(&ref_copy, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("fs-prev-open")
                                    .xsmall()
                                    .ghost()
                                    .label(crate::i18n::t("Open", "Abrir"))
                                    .on_click(cx.listener(move |this, _, _, _| {
                                        this.explorer_open_path_in_os(&path_open);
                                    })),
                            )
                            .child(
                                Button::new("fs-prev-close")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Close)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.roblox_explorer.fs_preview = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .id("fs-prev-code")
                    .w_full()
                    .flex_1()
                    .min_h(ui_px(72.))
                    .max_h(ui_px(172.))
                    .overflow_y_scroll()
                    .p_2()
                    .rounded(crate::theme::radius::control())
                    .bg(code_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .text_size(ui_px(10.))
                    .font_family(crate::theme::MONO_FONT)
                    .text_color(muted)
                    .whitespace_normal()
                    .child(snippet),
            )
    }
}
