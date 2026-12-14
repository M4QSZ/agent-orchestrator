//! Cuerpo desplazable del árbol y ensamblaje principal del panel Roblox Explorer.

use crate::readability::ui_px;
use super::super::*;
use super::state::{
    DraggedRobloxNode, DraggedRobloxNodePreview, ExplorerMode, class_accent_color, class_icon,
    collect_local_matches, flatten_visible_tree,
};
use orchestrator_runtime::roblox_explorer::RobloxTreeNode;

impl AgentCockpitApp {
    /// Ensambla el panel lateral derecho completo (Explorador universal de archivos + Roblox Studio).
    pub(in crate::app) fn render_roblox_explorer_panel(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_studio = self.roblox_explorer.active_studio().cloned();
        let is_loading_root = self.roblox_explorer.loading_paths.contains("");

        if self.roblox_explorer.mode == ExplorerMode::Files {
            return v_flex()
                .size_full()
                .min_w_0()
                .min_h_0()
                .child(self.render_roblox_explorer_header(active_studio, is_loading_root, cx))
                .child(self.render_roblox_explorer_banners(cx))
                .child(self.render_files_explorer_body(cx))
                .into_any_element();
        }

        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(is_dark);
        let badge_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000a) };
        let row_hover = pal.row_hover;
        let filter_raw = self.roblox_explorer.filter_input.read(cx).value().to_string();
        let filter_trim = filter_raw.trim().to_string();
        let filter_low = filter_trim.to_ascii_lowercase();
        let has_remote_results = self.roblox_explorer.remote_query.is_some();

        let visible_rows: Vec<(usize, RobloxTreeNode, bool)> = if has_remote_results {
            self.roblox_explorer
                .remote_results
                .iter()
                .cloned()
                .map(|n| (0, n, true))
                .collect()
        } else if !filter_low.is_empty() {
            collect_local_matches(
                &self.roblox_explorer.root_nodes,
                &self.roblox_explorer.children_cache,
                &filter_low,
            )
            .into_iter()
            .map(|n| (0, n, true))
            .collect()
        } else {
            let mut flat = Vec::new();
            flatten_visible_tree(
                &self.roblox_explorer.root_nodes,
                0,
                &self.roblox_explorer.expanded,
                &self.roblox_explorer.children_cache,
                &mut flat,
            );
            flat.into_iter().map(|(d, n)| (d, n, false)).collect()
        };

        let inspected = self.roblox_explorer.inspected.clone();

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(self.render_roblox_explorer_header(active_studio.clone(), is_loading_root, cx))
            .child(self.render_roblox_explorer_banners(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(
                        v_flex()
                            .id("rbx-explorer-tree-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.roblox_explorer.tree_scroll)
                            .px_2()
                            .py_1p5()
                            .gap(ui_px(1.))
                            .when(is_loading_root && visible_rows.is_empty(), |col| {
                                col.child(
                                    h_flex()
                                        .w_full()
                                        .py_6()
                                        .justify_center()
                                        .items_center()
                                        .gap_2()
                                        .child(crate::usage_ring::orbital_arc(
                                            "rbx-tree-root-arc",
                                            13.,
                                            cx.theme().primary,
                                            is_dark,
                                        ))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(crate::i18n::t("Connecting to Roblox Studio…", "Conectando con Roblox Studio…")),
                                        ),
                                )
                            })
                            .when(!is_loading_root && active_studio.is_none(), |col| {
                                col.child(
                                    v_flex()
                                        .w_full()
                                        .p_4()
                                        .gap_2()
                                        .items_center()
                                        .child(
                                            Icon::new(LucideIconName::Plug)
                                                .size(ui_px(18.))
                                                .text_color(muted),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(crate::i18n::t("Roblox Studio offline", "Roblox Studio sin conexión")),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(11.))
                                                .text_color(muted)
                                                .whitespace_normal()
                                                .child(crate::i18n::t("Open your .rbxlx in Roblox Studio to explore the hierarchy and drag exact paths into the prompt.", "Abre tu .rbxlx en Roblox Studio para explorar jerarquías y arrastrar rutas exactas al composer.")),
                                        )
                                        .child(
                                            Button::new("rbx-exp-retry")
                                                .xsmall()
                                                .outline()
                                                .icon(LucideIconName::RefreshCw)
                                                .label(crate::i18n::t("Connect", "Conectar"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.roblox_explorer_refresh_all(cx);
                                                })),
                                        ),
                                )
                            })
                            .when(
                                !is_loading_root
                                    && active_studio.is_some()
                                    && visible_rows.is_empty(),
                                |col| {
                                    let q_empty = filter_trim.is_empty();
                                    col.child(
                                        v_flex()
                                            .w_full()
                                            .p_4()
                                            .gap_2()
                                            .items_center()
                                            .child(div().text_xs().text_color(muted).child(
                                                if q_empty {
                                                    "Sin nodos visibles en este DataModel."
                                                } else {
                                                    "Sin coincidencias locales. Pulsa Enter para buscar en todo Studio."
                                                },
                                            ))
                                            .when(!q_empty, |c| {
                                                c.child(
                                                    Button::new("rbx-exp-deep-search")
                                                        .xsmall()
                                                        .outline()
                                                        .icon(LucideIconName::Search)
                                                        .label(crate::i18n::t("Search all of Studio", "Buscar en todo Studio"))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.roblox_explorer_run_remote_search(cx);
                                                        })),
                                                )
                                            }),
                                    )
                                },
                            )
                            .when(has_remote_results, |col| {
                                let count = visible_rows.len();
                                let q_label = self
                                    .roblox_explorer
                                    .remote_query
                                    .clone()
                                    .unwrap_or_default();
                                col.child(
                                    h_flex()
                                        .w_full()
                                        .px_1p5()
                                        .pb_1()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(format!(
                                                    "Resultados Studio «{q_label}» ({count})"
                                                )),
                                        )
                                        .child(
                                            div()
                                                .id("rbx-exp-clear-remote")
                                                .cursor_pointer()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .hover(|s| s.text_color(fg))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.roblox_explorer.remote_query = None;
                                                    this.roblox_explorer.remote_results.clear();
                                                    cx.notify();
                                                }))
                                                .child(crate::i18n::t("Back to tree", "Volver al árbol")),
                                        ),
                                )
                            })
                            .children(visible_rows.into_iter().enumerate().map(
                                |(row_ix, (depth, node, flat_mode))| {
                                    self.render_roblox_tree_row(
                                        row_ix, depth, node, flat_mode, is_dark, fg, muted,
                                        badge_bg, row_hover, cx,
                                    )
                                },
                            )),
                    )
                    .child(Scrollbar::vertical(&self.roblox_explorer.tree_scroll)),
            )
            .when_some(self.roblox_explorer.ui_audit_report.clone(), |col, rep| {
                col.child(self.render_roblox_ui_audit_card(rep, cx))
            })
            .when(self.roblox_explorer.watchlist_open, |col| {
                col.child(self.render_roblox_watchlist_card(cx))
            })
            .when_some(inspected, |col, info| {
                col.child(self.render_roblox_inspected_footer(info, cx))
            })
            .into_any_element()
    }

    /// Renderiza una fila individual del árbol con arrastre, expansión e inspección.
    #[allow(clippy::too_many_arguments)]
    fn render_roblox_tree_row(
        &self,
        row_ix: usize,
        depth: usize,
        node: RobloxTreeNode,
        flat_mode: bool,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        badge_bg: gpui::Rgba,
        row_hover: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let full_path = node.full_path.clone();
        let is_exp = self.roblox_explorer.expanded.contains(&full_path);
        let is_loading = self.roblox_explorer.loading_paths.contains(&full_path);
        let is_inspecting =
            self.roblox_explorer.inspecting_path.as_deref() == Some(full_path.as_str());
        let can_expand = !flat_mode
            && (node.has_children()
                || self
                    .roblox_explorer
                    .children_cache
                    .get(&full_path)
                    .is_some_and(|k| !k.is_empty()));
        let composer_ref = node.composer_ref();
        let drag_payload = DraggedRobloxNode {
            composer_ref: composer_ref.clone(),
        };
        let path_toggle = full_path.clone();
        let path_inspect = full_path.clone();
        let ref_click = composer_ref;
        let indent_px = if flat_mode {
            4.0
        } else {
            4.0 + (depth as f32) * 14.0
        };
        let icon_name = class_icon(&node.class_name, is_exp);
        let icon_col = class_accent_color(&node.class_name, is_dark, muted);
        let drag_name = node.name.clone();
        let short_cls = node.short_class_badge();
        let cls_display = if short_cls.is_empty() {
            node.class_name.clone()
        } else {
            short_cls.to_string()
        };
        let drag_ctx = (!cls_display.is_empty()).then(|| cls_display.clone());

        h_flex()
            .id(("rbx-node-row", row_ix))
            .w_full()
            .pl(ui_px(indent_px))
            .pr_1p5()
            .py(ui_px(3.5))
            .gap_1()
            .rounded(crate::theme::radius::compact())
            .items_center()
            .cursor_pointer()
            .hover(move |s| s.bg(row_hover))
            .on_drag(drag_payload, move |_drag, _pos, _window, cx| {
                let name = drag_name.clone();
                let context = drag_ctx.clone();
                cx.new(move |_| DraggedRobloxNodePreview {
                    name,
                    context,
                    icon: icon_name,
                    icon_color: icon_col,
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.insert_roblox_ref_into_composer(&ref_click, window, cx);
            }))
            .child(
                div()
                    .id(("rbx-node-chev", row_ix))
                    .w(ui_px(15.))
                    .h(ui_px(15.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .when(can_expand, |d| {
                        d.rounded(crate::theme::radius::micro())
                            .hover(move |s| s.bg(badge_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.roblox_explorer_toggle_node(path_toggle.clone(), cx);
                            }))
                    })
                    .when(is_loading, |d| {
                        d.child(crate::usage_ring::orbital_arc(
                            ("rbx-node-load-arc", row_ix),
                            11.5,
                            cx.theme().primary,
                            is_dark,
                        ))
                    })
                    .when(!is_loading && can_expand, |d| {
                        d.child(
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
                Icon::new(class_icon(&node.class_name, is_exp))
                    .size(ui_px(12.))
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
                                .child(full_path.clone()),
                        )
                    }),
            )
            .when(node.unexplored_child_count > 0 && !is_exp, |r| {
                r.child(
                    div()
                        .text_size(ui_px(9.5))
                        .text_color(muted)
                        .flex_shrink_0()
                        .child(format!("({})", node.unexplored_child_count)),
                )
            })
            .child(
                div()
                    .px_1()
                    .py(ui_px(1.))
                    .rounded(crate::theme::radius::micro())
                    .bg(badge_bg)
                    .text_size(ui_px(9.))
                    .text_color(muted)
                    .flex_shrink_0()
                    .child(cls_display),
            )
            .child(
                div()
                    .id(("rbx-node-eye", row_ix))
                    .p(ui_px(2.))
                    .rounded(crate::theme::radius::micro())
                    .flex_shrink_0()
                    .hover(move |s| s.bg(badge_bg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.roblox_explorer_inspect(path_inspect.clone(), cx);
                    }))
                    .child(if is_inspecting {
                        crate::usage_ring::orbital_arc(
                            ("rbx-node-inspect-arc", row_ix),
                            11.5,
                            cx.theme().primary,
                            is_dark,
                        )
                    } else {
                        Icon::new(LucideIconName::Eye)
                            .size(ui_px(11.))
                            .text_color(muted)
                            .into_any_element()
                    }),
            )
            .into_any_element()
    }
}
