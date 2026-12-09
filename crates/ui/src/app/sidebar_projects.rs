//! Secciones editables de proyectos (estilo ChatGPT / Slack), carpetas de proyecto
//! y soporte de arrastrar y soltar (chats dentro/fuera de proyectos y proyectos entre secciones).

use super::*;

/// Vista flotante minimalista mientras se arrastra un chat en la barra lateral.
pub(in crate::app) struct DraggedThreadPreview {
    pub(in crate::app) title: String,
}

impl gpui::Render for DraggedThreadPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = floating_palette(cx.theme().is_dark());
        h_flex()
            .px_2p5()
            .py_1()
            .rounded(px(8.))
            .bg(pal.card_bg)
            .border_1()
            .border_color(cx.theme().primary)
            .shadow(floating_card_shadow(cx.theme().is_dark(), false))
            .items_center()
            .gap_1p5()
            .max_w(px(220.))
            .child(
                Icon::new(LucideIconName::MessageSquare)
                    .size(px(12.))
                    .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground)
                    .child(self.title.clone()),
            )
    }
}

/// Vista flotante minimalista mientras se arrastra una carpeta de proyecto entre secciones.
pub(in crate::app) struct DraggedProjectFolderPreview {
    pub(in crate::app) name: String,
}

impl gpui::Render for DraggedProjectFolderPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = floating_palette(cx.theme().is_dark());
        h_flex()
            .px_2p5()
            .py_1()
            .rounded(px(8.))
            .bg(pal.card_bg)
            .border_1()
            .border_color(cx.theme().primary)
            .shadow(floating_card_shadow(cx.theme().is_dark(), false))
            .items_center()
            .gap_1p5()
            .max_w(px(220.))
            .child(
                gpui::svg()
                    .data(SIDEBAR_FOLDER_CLOSED_SVG)
                    .size(px(13.))
                    .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground)
                    .child(self.name.clone()),
            )
    }
}

/// Helper puro para asignar una ruta de proyecto a una sección (o quitarla de todas si `section_id` es `None`).
pub(in crate::app) fn assign_project_path_in_sections(
    sections: &mut [ProjectSection],
    project_path: &str,
    target_section_id: Option<&str>,
) {
    for sec in sections.iter_mut() {
        sec.projects.retain(|p| p != project_path);
    }
    if let Some(target_id) = target_section_id
        && let Some(sec) = sections.iter_mut().find(|s| s.id == target_id)
    {
        sec.projects.push(project_path.to_string());
        sec.collapsed = false;
    }
}

/// Helper puro para reordenar secciones (`delta = -1` subir, `+1` bajar).
pub(in crate::app) fn reorder_project_section(
    sections: &mut [ProjectSection],
    section_id: &str,
    delta: isize,
) -> bool {
    let Some(pos) = sections.iter().position(|s| s.id == section_id) else {
        return false;
    };
    let next = pos as isize + delta;
    if next < 0 || next >= sections.len() as isize {
        return false;
    }
    sections.swap(pos, next as usize);
    true
}

impl AgentCockpitApp {
    pub(in crate::app) fn start_new_section(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.adding_section = true;
        self.new_section_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(in crate::app) fn commit_new_section(&mut self, cx: &mut Context<Self>) {
        let name = self.new_section_input.read(cx).value().trim().to_string();
        self.adding_section = false;
        if !name.is_empty() {
            let id = format!("sec-{}", orchestrator_core::AgentId::new());
            self.project_sections.push(ProjectSection {
                id,
                name: name.chars().take(48).collect(),
                projects: Vec::new(),
                collapsed: false,
            });
            self.save_workspace_snapshot();
        }
        cx.notify();
    }

    pub(in crate::app) fn cancel_new_section(&mut self, cx: &mut Context<Self>) {
        if self.adding_section {
            self.adding_section = false;
            cx.notify();
        }
    }

    pub(in crate::app) fn start_rename_section(
        &mut self,
        section_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(cur_name) = self
            .project_sections
            .iter()
            .find(|s| s.id == section_id)
            .map(|s| s.name.clone())
        else {
            return;
        };
        self.renaming_section = Some(section_id);
        self.rename_section_input.update(cx, |input, cx| {
            input.set_value(cur_name, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(in crate::app) fn commit_rename_section(&mut self, cx: &mut Context<Self>) {
        let Some(sec_id) = self.renaming_section.take() else {
            return;
        };
        let raw = self.rename_section_input.read(cx).value().trim().to_string();
        if !raw.is_empty()
            && let Some(sec) = self.project_sections.iter_mut().find(|s| s.id == sec_id)
        {
            sec.name = raw.chars().take(48).collect();
            self.save_workspace_snapshot();
        }
        cx.notify();
    }

    pub(in crate::app) fn cancel_rename_section(&mut self, cx: &mut Context<Self>) {
        if self.renaming_section.take().is_some() {
            cx.notify();
        }
    }

    pub(in crate::app) fn toggle_section_collapsed(&mut self, section_id: &str, cx: &mut Context<Self>) {
        if let Some(sec) = self.project_sections.iter_mut().find(|s| s.id == section_id) {
            sec.collapsed = !sec.collapsed;
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn move_section_order(
        &mut self,
        section_id: &str,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        if reorder_project_section(&mut self.project_sections, section_id, delta) {
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn delete_section(&mut self, section_id: &str, cx: &mut Context<Self>) {
        if self.renaming_section.as_deref() == Some(section_id) {
            self.renaming_section = None;
        }
        let before = self.project_sections.len();
        self.project_sections.retain(|s| s.id != section_id);
        if self.project_sections.len() != before {
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn assign_project_to_section(
        &mut self,
        folder: &Path,
        section_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let key = folder.display().to_string();
        assign_project_path_in_sections(&mut self.project_sections, &key, section_id);
        self.save_workspace_snapshot();
        cx.notify();
    }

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
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let lang = self.ui_language;
        let pal = crate::theme::current_palette();
        let sec_id = section.id.clone();
        let sec_id_toggle = sec_id.clone();
        let sec_id_drop = sec_id.clone();
        let sec_id_rename = sec_id.clone();
        let sec_id_up = sec_id.clone();
        let sec_id_down = sec_id.clone();
        let sec_id_del = sec_id.clone();
        let sec_name = section.name.clone();
        let is_collapsed = section.collapsed;
        let is_renaming = self.renaming_section.as_deref() == Some(section.id.as_str());
        let proj_count = section_folders.len();
        let grp_name: gpui::SharedString = format!("sb-proj-sec-{s_ix}").into();
        let actions_mask_bg = cx.theme().sidebar;
        let section_label_col = gpui::Hsla { alpha: 0.78, ..muted };

        v_flex()
            .gap(px(1.5))
            .mt(px(3.))
            .child(
                h_flex()
                    .id(("proj-sec-hdr", s_ix))
                    .group(grp_name.clone())
                    .relative()
                    .h(px(26.))
                    .px_1p5()
                    .rounded(px(6.))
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
                    .when(!is_renaming, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_section_collapsed(&sec_id_toggle, cx);
                        }))
                    })
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1()
                            .child(
                                Icon::new(if is_collapsed {
                                    LucideIconName::ChevronRight
                                } else {
                                    LucideIconName::ChevronDown
                                })
                                .size(px(11.))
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
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(section_label_col)
                                    .child(sec_name)
                                    .into_any_element()
                            })
                            .when(!is_renaming, |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(9.5))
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
                                    Button::new(("sec-save-rename", s_ix))
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Check)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.commit_rename_section(cx);
                                        })),
                                )
                                .child(
                                    Button::new(("sec-cancel-rename", s_ix))
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.cancel_rename_section(cx);
                                        })),
                                ),
                        )
                    })
                    .when(!is_renaming, |row| {
                        row.child(
                            h_flex()
                                .absolute()
                                .right(px(3.))
                                .top(px(2.))
                                .bottom(px(2.))
                                .pl_1()
                                .rounded(px(5.))
                                .bg(actions_mask_bg)
                                .items_center()
                                .gap(px(1.))
                                .opacity(0.0)
                                .group_hover(grp_name, |s| s.opacity(1.0))
                                .when(s_ix > 0, |acts| {
                                    acts.child(
                                        Button::new(("sec-move-up", s_ix))
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::ChevronUp)
                                            .tooltip(crate::i18n::tr(lang, "Move section up", "Subir sección"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.move_section_order(&sec_id_up, -1, cx);
                                            })),
                                    )
                                })
                                .when(s_ix + 1 < total_sections, |acts| {
                                    acts.child(
                                        Button::new(("sec-move-down", s_ix))
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::ChevronDown)
                                            .tooltip(crate::i18n::tr(lang, "Move section down", "Bajar sección"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.move_section_order(&sec_id_down, 1, cx);
                                            })),
                                    )
                                })
                                .child(
                                    Button::new(("sec-rename", s_ix))
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Pencil)
                                        .tooltip(crate::i18n::tr(lang, "Rename section", "Renombrar sección"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.start_rename_section(sec_id_rename.clone(), window, cx);
                                        })),
                                )
                                .child(
                                    Button::new(("sec-delete", s_ix))
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Delete section (projects stay)",
                                            "Eliminar sección (los proyectos se conservan)",
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.delete_section(&sec_id_del, cx);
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
                            .ml(px(12.))
                            .px_2()
                            .py(px(4.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(pal.hairline)
                            .text_size(px(10.))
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
                    col.child(
                        v_flex()
                            .pl(px(8.))
                            .gap(px(1.5))
                            .children(section_folders.into_iter().map(|(f_ix, folder)| {
                                self.render_sidebar_project_folder(
                                    f_ix,
                                    folder,
                                    can_close_project,
                                    is_dark,
                                    row_hover_bg,
                                    muted,
                                    cx,
                                )
                            })),
                    )
                }
            })
            .into_any_element()
    }

    pub(in crate::app) fn render_sidebar_project_folder(
        &self,
        f_ix: usize,
        folder: PathBuf,
        can_close_project: bool,
        is_dark: bool,
        row_hover_bg: gpui::Rgba,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let folder_name = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| folder.display().to_string());
        let folder_path_tip = folder.display().to_string();
        let collapsed = self.collapsed_folders.contains(&folder);
        let is_cur_folder = self.working_dir == folder;
        let is_expanded = !collapsed && is_cur_folder;

        let mut folder_threads: Vec<&ChatThread> = Vec::new();
        let mut total_in_folder = 0usize;
        let mut unread_ready = 0usize;
        let mut any_error = false;
        let mut any_running = false;
        for t in &self.threads {
            if t.working_dir == folder {
                total_in_folder += 1;
                if !t.pinned {
                    if let Some(ref att) = t.needs_attention {
                        unread_ready += 1;
                        if att == "Error" {
                            any_error = true;
                        }
                    }
                    if t.is_running() {
                        any_running = true;
                    }
                    folder_threads.push(t);
                }
            }
        }
        let count = folder_threads.len();
        let show_all_in_folder = self.expanded_folder_all.contains(&folder);
        let visible_limit = 7usize;
        let hidden_count = if show_all_in_folder {
            0
        } else {
            count.saturating_sub(visible_limit)
        };
        let f_more = folder.clone();
        let f_toggle = folder.clone();
        let f_new = folder.clone();
        let f_close = folder.clone();
        let f_drop = folder.clone();
        let drag_folder_payload = DraggedProjectFolder {
            path: folder.clone(),
            name: folder_name.clone(),
        };

        let pal = crate::theme::current_palette();
        let active_folder_bg = pal.row_active;
        let actions_mask_bg = if is_cur_folder {
            cx.theme().sidebar_accent
        } else {
            cx.theme().sidebar
        };
        let unread_pill_bg = pal.pill_active_bg;
        let unread_pill_fg = gpui::Hsla { alpha: 0.88, ..cx.theme().foreground };
        let eq_bar_col = pal.primary;
        let err_dot_col = pal.err;
        let grp_name: gpui::SharedString = format!("sb-folder-{f_ix}").into();

        v_flex()
            .gap(px(1.5))
            .child(
                h_flex()
                    .id(("folder-grp", f_ix))
                    .group(grp_name.clone())
                    .relative()
                    .h(px(29.))
                    .px_2()
                    .rounded(px(7.))
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .cursor_pointer()
                    .tooltip(move |w, cx| {
                        make_wrapped_tooltip(
                            format!("{folder_path_tip} · {total_in_folder} chats"),
                            w,
                            cx,
                        )
                    })
                    .when(is_cur_folder, |d| d.bg(active_folder_bg))
                    .when(!is_cur_folder, |d| d.hover(move |s| s.bg(row_hover_bg)))
                    .on_drag(drag_folder_payload, move |drag, _pos, _window, cx| {
                        let name = drag.name.clone();
                        cx.new(move |_| DraggedProjectFolderPreview { name })
                    })
                    .drag_over::<DraggedThread>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.18))
                            .border_1()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedThread, _, cx| {
                        this.move_thread_to_dir(dragged.thread_id, f_drop.clone(), cx);
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.working_dir != f_toggle {
                            this.working_dir = f_toggle.clone();
                            this.collapsed_folders.remove(&f_toggle);
                            this.refresh_workspace_entries(cx);
                        } else if !this.collapsed_folders.remove(&f_toggle) {
                            this.collapsed_folders.insert(f_toggle.clone());
                        }
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .child(
                                gpui::svg()
                                    .data(if is_expanded {
                                        SIDEBAR_FOLDER_OPEN_SVG
                                    } else {
                                        SIDEBAR_FOLDER_CLOSED_SVG
                                    })
                                    .size(px(14.))
                                    .flex_shrink_0()
                                    .text_color(if is_cur_folder {
                                        cx.theme().foreground
                                    } else {
                                        gpui::Hsla { alpha: 0.72, ..muted }
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .font_weight(if is_cur_folder {
                                        gpui::FontWeight::MEDIUM
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(if is_cur_folder {
                                        cx.theme().foreground
                                    } else {
                                        gpui::Hsla { alpha: 0.80, ..cx.theme().foreground }
                                    })
                                    .truncate()
                                    .child(folder_name),
                            )
                            .when(!is_expanded && any_running, |r| {
                                r.child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .h(px(12.))
                                        .items_center()
                                        .gap(px(1.5))
                                        .with_animation(
                                            ("sb-folder-eq", f_ix),
                                            Animation::new(Duration::from_millis(1100))
                                                .repeat_synced()
                                                .with_max_fps(10.),
                                            move |eq, delta| {
                                                eq.children([0usize, 1, 2].into_iter().map(move |b_ix| {
                                                    let t = (delta + b_ix as f32 * 0.33) * std::f32::consts::TAU;
                                                    let wave = 0.5 + 0.5 * t.sin();
                                                    div()
                                                        .w(px(2.))
                                                        .h(px(3.5 + 7.5 * wave))
                                                        .rounded_full()
                                                        .bg(eq_bar_col)
                                                        .opacity(0.4 + 0.6 * wave)
                                                }))
                                            },
                                        ),
                                )
                            })
                            .when(!is_expanded && any_error, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .size(px(5.))
                                        .rounded_full()
                                        .bg(err_dot_col),
                                )
                            })
                            .when(!is_expanded && unread_ready > 0, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py(px(0.5))
                                        .rounded_full()
                                        .bg(unread_pill_bg)
                                        .text_size(px(9.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(unread_pill_fg)
                                        .child(unread_ready.to_string()),
                                )
                            }),
                    )
                    // Pure CSS-style group_hover actions: zero `cx.notify()` on sidebar hover.
                    .child(
                        h_flex()
                            .absolute()
                            .right(px(4.))
                            .top(px(3.))
                            .bottom(px(3.))
                            .pl_1()
                            .rounded(px(6.))
                            .bg(actions_mask_bg)
                            .items_center()
                            .gap_0p5()
                            .opacity(0.0)
                            .group_hover(grp_name, |s| s.opacity(1.0))
                            .child(
                                Button::new(("folder-new-chat", f_ix))
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Plus)
                                    .tooltip("Nuevo chat en este proyecto")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.new_chat_in_folder(f_new.clone(), window, cx);
                                    })),
                            )
                            .when(can_close_project && total_in_folder == 0, |r| {
                                r.child(
                                    Button::new(("folder-close-proj", f_ix))
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip("Quitar proyecto vacío")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.close_project(&f_close, cx);
                                        })),
                                )
                            }),
                    ),
            )
            // Hijos de la carpeta indentados limpiamente sin línea vertical.
            .when(is_expanded && count > 0, |grp| {
                let visible_iter = if show_all_in_folder {
                    folder_threads.into_iter().collect::<Vec<_>>()
                } else {
                    folder_threads.into_iter().take(visible_limit).collect::<Vec<_>>()
                };
                grp.child(
                    v_flex()
                        .pl(px(14.))
                        .mt(px(1.5))
                        .mb(px(3.))
                        .gap(px(1.5))
                        .children(visible_iter.into_iter().map(|t| {
                            self.render_sidebar_thread_row(t, 1, is_dark, cx)
                        }))
                        .when(hidden_count > 0 || (show_all_in_folder && count > visible_limit), |list| {
                            list.child(
                                div()
                                    .id(("folder-toggle-all", f_ix))
                                    .px_2()
                                    .py(px(3.5))
                                    .rounded_md()
                                    .cursor_pointer()
                                    .text_size(px(10.))
                                    .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                                    .hover(move |s| s.bg(row_hover_bg))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.expanded_folder_all.remove(&f_more) {
                                            this.expanded_folder_all.insert(f_more.clone());
                                        }
                                        cx.notify();
                                    }))
                                    .child(if hidden_count > 0 {
                                        format!("Ver todos ({count})")
                                    } else {
                                        "Mostrar menos".to_string()
                                    }),
                            )
                        }),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assign_and_reorder_project_sections_cleanly() {
        let mut sections = vec![
            ProjectSection {
                id: "s1".into(),
                name: "Clientes".into(),
                projects: vec!["/repo/a".into()],
                collapsed: true,
            },
            ProjectSection {
                id: "s2".into(),
                name: "Personal".into(),
                projects: vec![],
                collapsed: true,
            },
        ];

        assign_project_path_in_sections(&mut sections, "/repo/a", Some("s2"));
        assert!(sections[0].projects.is_empty());
        assert_eq!(sections[1].projects, vec!["/repo/a"]);
        assert!(!sections[1].collapsed);

        assign_project_path_in_sections(&mut sections, "/repo/a", None);
        assert!(sections[1].projects.is_empty());

        assert!(reorder_project_section(&mut sections, "s2", -1));
        assert_eq!(sections[0].id, "s2");
        assert!(!reorder_project_section(&mut sections, "s2", -1));
    }
}
