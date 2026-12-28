use super::*;

impl AgentCockpitApp {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_sidebar_project_section(
        &self,
        s_ix: usize,
        total_sections: usize,
        section: &ProjectSection,
        section_folders: Vec<(usize, PathBuf)>,
        can_close_project: bool,
        is_dark: bool,
        row_hover_bg: gpui::Rgba,
        muted: gpui::Hsla,
        folder_buckets: &HashMap<&Path, FolderThreadBucket<'_>>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let lang = self.ui_language;
        let pal = crate::theme::current_palette();
        let sec_id = section.id.clone();
        let sec_id_toggle = sec_id.clone();
        let sec_id_hover = sec_id.clone();
        let sec_id_drop = sec_id.clone();
        let sec_id_drop_sec = sec_id.clone();
        let sec_id_rename = sec_id.clone();
        let sec_id_del = sec_id.clone();
        let sec_name = section.name.clone();
        let drag_section_payload = DraggedProjectSection {
            section_id: sec_id,
            name: sec_name.clone(),
        };
        let _ = total_sections;
        let is_collapsed = section.collapsed;
        let is_renaming = self.renaming_section.as_deref() == Some(section.id.as_str());
        let proj_count = section_folders.len();
        let section_label_col = gpui::Hsla { alpha: 0.78, ..muted };

        v_flex()
            .gap(ui_px(crate::theme::controls::ROW_GAP))
            .mt(ui_px(3.))
            .child(
                h_flex()
                    .id(("proj-sec-hdr", s_ix))
                    .child(crate::pet_surfaces::edge(("proj-sec-hdr", s_ix)))
                    .relative()
                    .h(ui_px(crate::theme::controls::HEADER_CTRL_SIZE))
                    .pl(ui_px(ICON_PAD)).pr(ui_px(ACTION_PAD))
                    .rounded_full()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover_bg))
                    .drag_over::<DraggedProjectFolder>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.16))
                            .border_1()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedProjectFolder, _, cx| {
                        this.assign_project_to_section(&dragged.path, Some(&sec_id_drop), cx);
                    }))
                    .drag_over::<DraggedProjectSection>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.14))
                            .border_t_2()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedProjectSection, _, cx| {
                        this.drop_section_onto_target(&dragged.section_id, &sec_id_drop_sec, cx);
                    }))
                    .when(!is_renaming, |d| {
                        d.on_drag(drag_section_payload, move |drag, _pos, _window, cx| {
                            let name = drag.name.clone();
                            cx.new(move |_| DraggedProjectSectionPreview { name })
                        })
                        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                            let next = if *hovered {
                                if this.active_modal.is_some()
                                    || this.renaming_section.as_deref() == Some(sec_id_hover.as_str())
                                {
                                    return;
                                }
                                Some(s_ix)
                            } else if this.hovered_section_ix == Some(s_ix) {
                                None
                            } else {
                                return;
                            };
                            let cleared_other = *hovered
                                && (this.hovered_sidebar_row.is_some()
                                    || this.hovered_folder_ix.is_some());
                            if this.hovered_section_ix != next || cleared_other {
                                this.hovered_section_ix = next;
                                if *hovered {
                                    this.hovered_sidebar_row = None;
                                    this.hovered_folder_ix = None;
                                }
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_section_collapsed(&sec_id_toggle, cx);
                        }))
                    })
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(ui_px(ICON_GAP))
                            .child(
                                Icon::new(if is_collapsed {
                                    LucideIconName::ChevronRight
                                } else {
                                    LucideIconName::ChevronDown
                                })
                                .size(ui_px(NAV_ICON))
                                .flex_shrink_0()
                                .text_color(section_label_col),
                            )
                            .child(if is_renaming {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .child(Input::new(&self.rename_section_input).xsmall())
                                    .into_any_element()
                            } else {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(section_label_col)
                                    .child(sec_name)
                                    .into_any_element()
                            })
                            .when(!is_renaming && self.hovered_section_ix != Some(s_ix), |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .min_w(ui_px(ACTION_SIZE)).text_center()
                                            .text_size(ui_px(9.5))
                                        .text_color(gpui::Hsla { alpha: 0.55, ..muted })
                                        .child(format!("{proj_count}")),
                                )
                            }),
                    )
                    .when(is_renaming, |row| {
                        row.child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_0p5()
                                .child(
                                    sidebar_action(("sec-save-rename", s_ix))
                                        .ghost()
                                        .icon(LucideIconName::Check)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.commit_rename_section(cx);
                                        })),
                                )
                                .child(
                                    sidebar_action(("sec-cancel-rename", s_ix))
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.cancel_rename_section(cx);
                                        })),
                                ),
                        )
                    })
                    .when(!is_renaming && self.hovered_section_ix == Some(s_ix), |row| {
                        row.child(
                            h_flex()
                                // Keep hover actions mounted until mouse-up instead of starting a section drag.
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .flex_shrink_0()
                                .items_center()
                                .gap(ui_px(1.))
                                .child(
                                    sidebar_action(("sec-rename", s_ix))
                                        .ghost()
                                        .icon(LucideIconName::Pencil)
                                        .tooltip(crate::i18n::tr(lang, "Rename section", "Renombrar sección"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.start_rename_section(sec_id_rename.clone(), window, cx);
                                        })),
                                )
                                .child(
                                    sidebar_action(("sec-delete", s_ix))
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Delete section (projects stay)",
                                            "Eliminar sección (los proyectos se conservan)",
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            let id = sec_id_del.clone();
                                            let Some(section) = this.project_sections.iter().find(|s| s.id == id) else { return; };
                                            let info = crate::i18n::t("Delete this section and keep its projects?", "¿Eliminar la sección y conservar sus proyectos?");
                                            let description = format!("{}\n{info}", section.name);
                                            let owner = cx.weak_entity();
                                            crate::app::confirm_removal::ask(description, false, this.skip_list_delete_prompt, window, cx, move |remember, _, cx| {
                                                let _ = owner.update(cx, |this, cx| {
                                                    if this.project_sections.iter().any(|s| s.id == id) {
                                                        this.skip_list_delete_prompt |= remember;
                                                        this.delete_section(&id, cx);
                                                    }
                                                });
                                            });
                                        })),
                                ),
                        )
                    }),
            )
            .when(!is_collapsed, |col| {
                if section_folders.is_empty() {
                    let drop_id_empty = section.id.clone();
                    col.child(
                        div()
                            .id(("proj-sec-empty", s_ix))
                            .ml(ui_px(12.))
                            .px_3()
                            .py(ui_px(4.))
                            .rounded_full()
                            .border_1()
                            .border_color(pal.hairline)
                            .text_size(ui_px(10.))
                            .text_color(gpui::Hsla { alpha: 0.55, ..muted })
                            .drag_over::<DraggedProjectFolder>(|style, _, _, cx| {
                                style
                                    .bg(cx.theme().primary.opacity(0.16))
                                    .border_color(cx.theme().primary)
                            })
                            .on_drop(cx.listener(move |this, dragged: &DraggedProjectFolder, _, cx| {
                                this.assign_project_to_section(&dragged.path, Some(&drop_id_empty), cx);
                            }))
                            .child(crate::i18n::tr(
                                lang,
                                "Drop a project here",
                                "Arrastra un proyecto aquí",
                            )),
                    )
                } else {
                    let sec_id_for_items = section.id.clone();
                    col.child(
                        v_flex()
                            .gap(ui_px(crate::theme::controls::ROW_GAP))
                            .children(section_folders.into_iter().enumerate().map(|(p_ix, (f_ix, folder))| {
                                self.render_sidebar_project_folder(
                                    f_ix,
                                    folder,
                                    Some(sec_id_for_items.clone()),
                                    p_ix,
                                    proj_count,
                                    can_close_project,
                                    is_dark,
                                    row_hover_bg,
                                    muted,
                                    folder_buckets,
                                    cx,
                                )
                            })),
                    )
                }
            })
            .into_any_element()
    }
}
