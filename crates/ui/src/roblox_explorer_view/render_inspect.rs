//! Tarjeta inferior de inspección rápida, edición directa (`Edit $0`) y pin a Watchlist.

use crate::readability::ui_px;
use super::super::*;
use orchestrator_runtime::roblox_explorer::{self, RobloxNodeInspect, WatchKind};

impl AgentCockpitApp {
    /// Renderiza el pie con datos inspeccionados, controles de edición directa (`Edit $0`) y pin Watch.
    pub(super) fn render_roblox_inspected_footer(
        &self,
        info: RobloxNodeInspect,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(is_dark);
        let badge_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000a) };
        let snippet = info.compact_prompt_snippet();
        let ref_only = info.composer_ref();
        let node_path = info.path.clone();
        let can_direct_edit = self.roblox_explorer.datamodel_type.eq_ignore_ascii_case("Edit");
        let dm_badge_label = if can_direct_edit {
            "Edit $0".to_string()
        } else {
            format!("{} · Watch", self.roblox_explorer.datamodel_type)
        };
        let is_value_base = info.class_name.ends_with("Value")
            || info.properties.iter().any(|(k, _)| k == "Value");
        let current_val_prop = info
            .properties
            .iter()
            .find(|(k, _)| k == "Value")
            .map(|(_, v)| v.clone());
        let is_ui_node = matches!(
            info.class_name.as_str(),
            "ScreenGui" | "StarterGui" | "PlayerGui" | "Frame" | "ScrollingFrame"
        );
        let path_watch_val = node_path.clone();
        let path_ui_audit = node_path.clone();
        let edit_busy = self.roblox_explorer.edit_busy;
        let selected_prop = self.roblox_explorer.edit_prop_name.clone();
        let quick_bools: Vec<(String, bool)> = ["Anchored", "CanCollide", "Enabled"]
            .iter()
            .filter_map(|&k| {
                info.properties
                    .iter()
                    .find(|(pk, _)| pk == k)
                    .and_then(|(_, pv)| match pv.as_str() {
                        "true" => Some((k.to_string(), true)),
                        "false" => Some((k.to_string(), false)),
                        _ => None,
                    })
            })
            .collect();
        let path_prop_apply = node_path.clone();
        let prop_apply_name = selected_prop.clone();
        let path_attr_add = node_path.clone();
        let path_tag_add = node_path.clone();

        v_flex()
            .w_full()
            .px_3()
            .py_2()
            .gap_1p5()
            .border_t_1()
            .border_color(pal.hairline)
            .bg(if is_dark { rgba(0xffffff05) } else { rgba(0x00000003) })
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(ui_px(10.5))
                            .font_family(crate::theme::MONO_FONT)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .truncate()
                            .child(ref_only),
                    )
                    .child(
                        div()
                            .px_1()
                            .py(ui_px(1.))
                            .rounded(crate::theme::radius::micro())
                            .bg(badge_bg)
                            .text_size(ui_px(9.))
                            .text_color(muted)
                            .flex_shrink_0()
                            .child(dm_badge_label),
                    )
                    .when(is_value_base, |h| {
                        h.child(
                            Button::new("rbx-inspect-pin-val")
                                .xsmall()
                                .outline()
                                .icon(LucideIconName::Pin)
                                .label(crate::i18n::t("Watch", "Seguir"))
                                .tooltip(crate::i18n::t("Pin .Value to the live watchlist (Client/Server/Edit, $0)", "Fijar .Value al Watchlist en vivo (Client/Server/Edit, $0)"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.roblox_explorer_pin_watch(
                                        path_watch_val.clone(),
                                        WatchKind::ValueBase,
                                        current_val_prop.clone(),
                                        cx,
                                    );
                                })),
                        )
                    })
                    .when(is_ui_node, |h| {
                        h.child(
                            Button::new("rbx-inspect-ui-audit")
                                .xsmall()
                                .outline()
                                .label(crate::i18n::t("UI Audit", "Auditar interfaz"))
                                .loading(self.roblox_explorer.ui_audit_busy)
                                .tooltip(crate::i18n::t("Check this GUI for overlaps, offscreen items, TextFits and mobile layout ($0)", "Auditar solapes, offscreen, TextFits y móvil en este GUI ($0)"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.roblox_explorer_run_ui_audit(
                                        Some(path_ui_audit.clone()),
                                        cx,
                                    );
                                })),
                        )
                    })
                    .child(
                        Button::new("rbx-inspect-attach")
                            .xsmall()
                            .outline()
                            .label(crate::i18n::t("+ Prompt", "+ Mensaje"))
                            .tooltip(crate::i18n::t("Insert path, properties, attributes and tags in the prompt", "Insertar ruta, propiedades, atributos y tags en el composer"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.insert_roblox_ref_into_composer(&snippet, window, cx);
                            })),
                    )
                    .child(
                        Button::new("rbx-inspect-close")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.roblox_explorer.inspected = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(ui_px(10.))
                    .text_color(muted)
                    .child(format!(
                        "{} hijos directos · {} descendientes",
                        info.children_count, info.total_descendants
                    )),
            )
            .when(!info.properties.is_empty(), |c| {
                let props = info
                    .properties
                    .iter()
                    .take(5)
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect::<Vec<_>>()
                    .join(" · ");
                c.child(
                    div()
                        .text_size(ui_px(10.))
                        .font_family(crate::theme::MONO_FONT)
                        .text_color(muted)
                        .whitespace_normal()
                        .child(props),
                )
            })
            .when(can_direct_edit && !quick_bools.is_empty(), |c| {
                let base_path = node_path.clone();
                c.child(
                    h_flex().w_full().gap_1().flex_wrap().children(
                        quick_bools.into_iter().enumerate().map(|(ix, (k, cur))| {
                            let p = base_path.clone();
                            let k_click = k.clone();
                            let next_str = if cur { "false" } else { "true" }.to_string();
                            div()
                                .id(("rbx-qbool", ix))
                                .px_1p5()
                                .py(ui_px(2.))
                                .rounded(crate::theme::radius::compact())
                                .cursor_pointer()
                                .border_1()
                                .border_color(if cur {
                                    if is_dark { rgba(0x4ade8066) } else { rgba(0x16a34a66) }
                                } else {
                                    pal.hairline
                                })
                                .bg(if cur {
                                    if is_dark { rgba(0x4ade8018) } else { rgba(0x16a34a14) }
                                } else {
                                    badge_bg
                                })
                                .text_size(ui_px(9.5))
                                .font_family(crate::theme::MONO_FONT)
                                .text_color(fg)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.roblox_explorer_apply_property(
                                        p.clone(),
                                        k_click.clone(),
                                        next_str.clone(),
                                        cx,
                                    );
                                }))
                                .child(format!("{k}={cur}"))
                        }),
                    ),
                )
            })
            .when(can_direct_edit, |c| {
                let cur_prop_label = selected_prop.clone();
                c.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .id("rbx-edit-prop-cycle")
                                .px_1p5()
                                .py(ui_px(3.))
                                .rounded(crate::theme::radius::compact())
                                .bg(badge_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                .cursor_pointer()
                                .flex_shrink_0()
                                .text_size(ui_px(10.))
                                .font_family(crate::theme::MONO_FONT)
                                .text_color(fg)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let list = roblox_explorer::EDITABLE_PROPERTIES;
                                    let ix = list
                                        .iter()
                                        .position(|&p| p == this.roblox_explorer.edit_prop_name)
                                        .unwrap_or(0);
                                    this.roblox_explorer.edit_prop_name =
                                        list[(ix + 1) % list.len()].to_string();
                                    cx.notify();
                                }))
                                .child(format!("{cur_prop_label} ▾")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.roblox_explorer.edit_prop_input).xsmall()),
                        )
                        .child(
                            Button::new("rbx-edit-prop-apply")
                                .xsmall()
                                .outline()
                                .label(crate::i18n::t("Set", "Aplicar"))
                                .loading(edit_busy)
                                .tooltip(crate::i18n::t("Apply the property in Studio (Edit mode, $0)", "Aplicar propiedad directo en Studio (modo Edit, $0)"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let v = this
                                        .roblox_explorer
                                        .edit_prop_input
                                        .read(cx)
                                        .value()
                                        .to_string();
                                    this.roblox_explorer_apply_property(
                                        path_prop_apply.clone(),
                                        prop_apply_name.clone(),
                                        v,
                                        cx,
                                    );
                                    this.roblox_explorer.edit_prop_input.update(cx, |i, cx| {
                                        i.set_value("", window, cx);
                                    });
                                })),
                        ),
                )
            })
            .when(!info.attributes.is_empty(), |c| {
                let base_path = node_path.clone();
                c.child(
                    h_flex().w_full().gap_1().flex_wrap().children(
                        info.attributes.iter().enumerate().map(|(ix, (k, v))| {
                            let k_fill = k.clone();
                            let v_fill = v.clone();
                            let k_del = k.clone();
                            let p_del = base_path.clone();
                            let k_pin = k.clone();
                            let v_pin = v.clone();
                            let p_pin = base_path.clone();
                            h_flex()
                                .id(("rbx-attr-chip", ix))
                                .px_1p5()
                                .py(ui_px(1.5))
                                .gap_1()
                                .rounded(crate::theme::radius::compact())
                                .bg(badge_bg)
                                .items_center()
                                .when(can_direct_edit, |chip| {
                                    chip.cursor_pointer().on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            this.roblox_explorer.edit_attr_key_input.update(
                                                cx,
                                                |i, cx| i.set_value(&k_fill, window, cx),
                                            );
                                            this.roblox_explorer.edit_attr_val_input.update(
                                                cx,
                                                |i, cx| i.set_value(&v_fill, window, cx),
                                            );
                                        },
                                    ))
                                })
                                .child(
                                    div()
                                        .text_size(ui_px(9.5))
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_color(fg)
                                        .child(format!("@{k}={v}")),
                                )
                                .child(
                                    div()
                                        .id(("rbx-attr-pin", ix))
                                        .cursor_pointer()
                                        .text_size(ui_px(9.))
                                        .text_color(muted)
                                        .hover(|s| s.text_color(fg))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.roblox_explorer_pin_watch(
                                                p_pin.clone(),
                                                WatchKind::Attribute(k_pin.clone()),
                                                Some(v_pin.clone()),
                                                cx,
                                            );
                                        }))
                                        .child(
                                            Icon::new(LucideIconName::Pin)
                                                .size(ui_px(9.5))
                                                .text_color(muted),
                                        ),
                                )
                                .when(can_direct_edit, |chip| {
                                    chip.child(
                                        div()
                                            .id(("rbx-attr-del", ix))
                                            .cursor_pointer()
                                            .text_size(ui_px(9.5))
                                            .text_color(muted)
                                            .hover(|s| s.text_color(cx.theme().danger))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.roblox_explorer_apply_attribute(
                                                    p_del.clone(),
                                                    k_del.clone(),
                                                    None,
                                                    cx,
                                                );
                                            }))
                                            .child("×"),
                                    )
                                })
                        }),
                    ),
                )
            })
            .when(can_direct_edit, |c| {
                c.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.roblox_explorer.edit_attr_key_input).xsmall()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.roblox_explorer.edit_attr_val_input).xsmall()),
                        )
                        .child(
                            Button::new("rbx-attr-add")
                                .xsmall()
                                .outline()
                                .label(crate::i18n::t("+ Attr", "+ Atrib."))
                                .loading(edit_busy)
                                .tooltip(crate::i18n::t("Add or edit an attribute using SetAttribute ($0)", "Agregar/editar atributo via SetAttribute ($0)"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let k = this
                                        .roblox_explorer
                                        .edit_attr_key_input
                                        .read(cx)
                                        .value()
                                        .to_string();
                                    let v = this
                                        .roblox_explorer
                                        .edit_attr_val_input
                                        .read(cx)
                                        .value()
                                        .to_string();
                                    this.roblox_explorer_apply_attribute(
                                        path_attr_add.clone(),
                                        k,
                                        Some(v),
                                        cx,
                                    );
                                    this.roblox_explorer.edit_attr_key_input.update(
                                        cx,
                                        |i, cx| i.set_value("", window, cx),
                                    );
                                    this.roblox_explorer.edit_attr_val_input.update(
                                        cx,
                                        |i, cx| i.set_value("", window, cx),
                                    );
                                })),
                        ),
                )
            })
            .when(!info.tags.is_empty(), |c| {
                let base_path = node_path.clone();
                c.child(
                    h_flex().w_full().gap_1().flex_wrap().children(
                        info.tags.iter().enumerate().map(|(ix, tag)| {
                            let t_del = tag.clone();
                            let p_del = base_path.clone();
                            h_flex()
                                .id(("rbx-tag-chip", ix))
                                .px_1p5()
                                .py(ui_px(1.5))
                                .gap_1()
                                .rounded(crate::theme::radius::compact())
                                .bg(if is_dark { rgba(0x38bdf81c) } else { rgba(0x0284c714) })
                                .items_center()
                                .child(
                                    div()
                                        .text_size(ui_px(9.5))
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_color(fg)
                                        .child(format!("#{tag}")),
                                )
                                .when(can_direct_edit, |chip| {
                                    chip.child(
                                        div()
                                            .id(("rbx-tag-del", ix))
                                            .cursor_pointer()
                                            .text_size(ui_px(9.5))
                                            .text_color(muted)
                                            .hover(|s| s.text_color(cx.theme().danger))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.roblox_explorer_apply_tag(
                                                    p_del.clone(),
                                                    t_del.clone(),
                                                    false,
                                                    cx,
                                                );
                                            }))
                                            .child("×"),
                                    )
                                })
                        }),
                    ),
                )
            })
            .when(can_direct_edit, |c| {
                c.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.roblox_explorer.edit_tag_input).xsmall()),
                        )
                        .child(
                            Button::new("rbx-tag-add")
                                .xsmall()
                                .outline()
                                .label(crate::i18n::t("+ Tag", "+ Etiqueta"))
                                .loading(edit_busy)
                                .tooltip(crate::i18n::t("Add a CollectionService tag ($0)", "Agregar tag CollectionService ($0)"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let t = this
                                        .roblox_explorer
                                        .edit_tag_input
                                        .read(cx)
                                        .value()
                                        .to_string();
                                    this.roblox_explorer_apply_tag(
                                        path_tag_add.clone(),
                                        t,
                                        true,
                                        cx,
                                    );
                                    this.roblox_explorer.edit_tag_input.update(
                                        cx,
                                        |i, cx| i.set_value("", window, cx),
                                    );
                                })),
                        ),
                )
            })
    }
}
