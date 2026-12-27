//! Encabezado del Project Hub: título, proveedor cloud, acciones rápidas y descripción editable.

use super::*;

impl AgentCockpitApp {
    pub(super) fn render_hub_header(
        &self,
        dir: &Path,
        project_name: &str,
        cloud_drive_provider: Option<&'static str>,
        cfg: &ProjectConfig,
        hp: HubPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let dir_for_modal = dir.to_path_buf();
        let dir_for_pin = dir.to_path_buf();
        let is_pinned = cfg.pinned;

        // Description display state
        let desc_text = cfg.description.clone().unwrap_or_default();
        let desc_is_long = desc_text.chars().count() > 220 || desc_text.lines().count() > 3;
        let desc_preview = if !self.project_hub_desc_expanded && desc_is_long {
            let cut: String = desc_text.chars().take(220).collect();
            format!("{cut}…")
        } else {
            desc_text.clone()
        };

        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(ui_px(26.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(hp.fg)
                                    .truncate()
                                    .child(project_name.to_string()),
                            )
                            .when_some(cloud_drive_provider, |row, prov| {
                                row.child(
                                    div()
                                        .px_2()
                                        .py(ui_px(2.))
                                        .rounded_full()
                                        .bg(hp.accent_blue.opacity(0.14))
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(hp.accent_blue)
                                        .child(prov),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("hub-pin-project")
                                    .small()
                                    .rounded_full()
                                    .when(is_pinned, |b| b.primary())
                                    .when(!is_pinned, |b| b.ghost())
                                    .icon(LucideIconName::Pin)
                                    .tooltip(if is_pinned {
                                        crate::i18n::tr(lang, "Unpin project", "Desfijar proyecto")
                                    } else {
                                        crate::i18n::tr(lang, "Pin project", "Fijar proyecto")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let d = dir_for_pin.clone();
                                        this.toggle_pin_project(&d, cx);
                                    })),
                            )
                            .child(
                                Button::new("hub-edit-desc-icon")
                                    .small()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::Pencil)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Edit project description",
                                        "Editar descripción del proyecto",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.project_hub_editing_desc =
                                            !this.project_hub_editing_desc;
                                        if this.project_hub_editing_desc {
                                            this.project_hub_desc_input
                                                .update(cx, |i, cx| i.focus(window, cx));
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("hub-advanced-settings")
                                    .small()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::SlidersHorizontal)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Advanced project settings (model, bridges, hooks)",
                                        "Ajustes avanzados del proyecto (modelo, puentes, hooks)",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_project_settings_modal(
                                            dir_for_modal.clone(),
                                            window,
                                            cx,
                                        );
                                    })),
                            ),
                    ),
            )
            // Project path subtitle
            .child(
                div()
                    .text_size(ui_px(11.))
                    .text_color(gpui::Hsla {
                        alpha: 0.58,
                        ..hp.muted
                    })
                    .truncate()
                    .child(dir.display().to_string()),
            )
            // Description display or inline editor
            .child(if self.project_hub_editing_desc {
                v_flex()
                    .mt_1()
                    .gap_2()
                    .p_3()
                    .rounded(crate::theme::radius::control())
                    .bg(hp.card_bg)
                    .border_1()
                    .border_color(hp.primary.opacity(0.45))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .h(ui_px(88.))
                            .overflow_hidden()
                            .rounded(crate::theme::radius::control())
                            .child(
                                Textarea::new(&self.project_hub_desc_input)
                                    .w_full()
                                    .h_full(),
                            ),
                    )
                    .child(
                        h_flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("hub-desc-cancel")
                                    .small()
                                    .rounded_full()
                                    .ghost()
                                    .label(crate::i18n::tr(lang, "Cancel", "Cancelar"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.project_hub_editing_desc = false;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("hub-desc-save")
                                    .small()
                                    .rounded_full()
                                    .primary()
                                    .label(crate::i18n::tr(lang, "Save", "Guardar"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_project_hub_description(cx);
                                    })),
                            ),
                    )
                    .into_any_element()
            } else if !desc_text.is_empty() {
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_size(ui_px(13.))
                            .line_height(ui_px(19.))
                            .text_color(gpui::Hsla {
                                alpha: 0.84,
                                ..hp.fg
                            })
                            .child(desc_preview),
                    )
                    .when(desc_is_long, |col| {
                        col.child(
                            div()
                                .id("hub-desc-toggle")
                                .w_auto()
                                .cursor_pointer()
                                .text_size(ui_px(12.))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(hp.fg)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.project_hub_desc_expanded =
                                        !this.project_hub_desc_expanded;
                                    cx.notify();
                                }))
                                .child(if self.project_hub_desc_expanded {
                                    crate::i18n::tr(lang, "Show less", "Mostrar menos")
                                } else {
                                    crate::i18n::tr(lang, "Show more", "Mostrar más")
                                }),
                        )
                    })
                    .into_any_element()
            } else {
                div()
                    .id("hub-desc-empty-cta")
                    .cursor_pointer()
                    .text_size(ui_px(12.5))
                    .text_color(gpui::Hsla {
                        alpha: 0.65,
                        ..hp.muted
                    })
                    .hover(move |s| s.text_color(hp.fg))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.project_hub_editing_desc = true;
                        this.project_hub_desc_input
                            .update(cx, |i, cx| i.focus(window, cx));
                        cx.notify();
                    }))
                    .child(crate::i18n::tr(
                        lang,
                        "+ Add project description (category, tone, goals…)",
                        "+ Añadir descripción del proyecto (categoría, tono, objetivos…)",
                    ))
                    .into_any_element()
            })
    }
}
