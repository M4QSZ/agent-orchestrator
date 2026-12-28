use super::*;

impl AgentCockpitApp {
    fn is_folder_usable_cached(&self, folder: &PathBuf) -> bool {
        const TTL: std::time::Duration = std::time::Duration::from_secs(10);
        let now = std::time::Instant::now();
        let mut cache = self.folder_usable_cache.borrow_mut();
        if let Some(&(usable, checked_at)) = cache.get(folder)
            && now.saturating_duration_since(checked_at) < TTL
        {
            return usable;
        }
        if cache.len() >= 128 {
            cache.retain(|_, &mut (_, ts)| now.saturating_duration_since(ts) < TTL);
            if cache.len() >= 128 {
                cache.clear();
            }
        }
        let usable = usable_working_dir(folder);
        cache.insert(folder.clone(), (usable, now));
        usable
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_sidebar_project_folder(
        &self,
        f_ix: usize,
        folder: PathBuf,
        section_id: Option<String>,
        pos_in_group: usize,
        group_len: usize,
        can_close_project: bool,
        is_dark: bool,
        row_hover_bg: gpui::Rgba,
        muted: gpui::Hsla,
        folder_buckets: &HashMap<&Path, FolderThreadBucket<'_>>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let lang = self.ui_language;
        let folder_name = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| folder.display().to_string());
        let folder_path_tip = folder.display().to_string();
        let folder_missing = !self.is_folder_usable_cached(&folder);
        let collapsed = self.collapsed_folders.contains(&folder);
        let is_cur_folder = self.working_dir == folder;
        let is_expanded = !collapsed;

        let bucket = folder_buckets.get(folder.as_path());
        let folder_threads: &[&ChatThread] = bucket.map_or(&[], |b| b.threads.as_slice());
        let total_in_folder = bucket.map_or(0, |b| b.total_in_folder);
        let unread_ready = bucket.map_or(0, |b| b.unread_ready);
        let any_error = bucket.is_some_and(|b| b.any_error);
        let any_running = bucket.is_some_and(|b| b.any_running);
        let count = folder_threads.len();
        let show_all_in_folder = self.expanded_folder_all.contains(&folder);
        let visible_limit = 7usize;
        let project_icon = self.spaces.project_icons.get(folder.to_string_lossy().as_ref())
            .and_then(|key| crate::app::spaces::project_glyph(key));
        let f_more = folder.clone();
        let f_toggle = folder.clone();
        let f_dbl = folder.clone();
        let f_pin = folder.clone();
        let f_hub = folder.clone();
        let f_new = folder.clone();
        let f_relink = folder.clone();
        let f_relink_badge = folder.clone();
        let f_close = folder.clone();
        let f_drop = folder.clone();
        let f_drop_proj = folder.clone();
        let is_pinned_folder = self.pinned_projects.contains(&folder);
        let _ = (section_id, pos_in_group, group_len);
        let drag_folder_payload = DraggedProjectFolder {
            path: folder.clone(),
            name: folder_name.clone(),
        };

        let pal = crate::theme::current_palette();
        let active_folder_bg = pal.row_active;
        let unread_pill_bg = pal.pill_active_bg;
        let unread_pill_fg = gpui::Hsla { alpha: 0.88, ..cx.theme().foreground };
        let eq_bar_col = pal.primary;
        let err_dot_col = pal.err;
        let is_folder_hovered = self.hovered_folder_ix == Some(f_ix);

        v_flex()
            .gap(ui_px(crate::theme::controls::ROW_GAP))
            .child(
                h_flex()
                    .id(("folder-grp", f_ix))
                    .child(crate::pet_surfaces::edge(("folder-grp", f_ix)))
                    .relative()
                    .h(ui_px(ROW_H))
                    .pl(ui_px(ICON_PAD))
                    .pr(ui_px(ACTION_PAD))
                    .rounded_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .cursor_pointer()
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        let next = if *hovered {
                            if this.active_modal.is_some() {
                                return;
                            }
                            Some(f_ix)
                        } else if this.hovered_folder_ix == Some(f_ix) {
                            None
                        } else {
                            return;
                        };
                        let cleared_other = *hovered
                            && (this.hovered_sidebar_row.is_some()
                                || this.hovered_section_ix.is_some());
                        if this.hovered_folder_ix != next || cleared_other {
                            this.hovered_folder_ix = next;
                            if *hovered {
                                this.hovered_sidebar_row = None;
                                this.hovered_section_ix = None;
                            }
                            cx.notify();
                        }
                    }))
                    .tooltip(move |w, cx| {
                        let hint = if folder_missing {
                            crate::i18n::tr(
                                lang,
                                "Folder not found on disk · Click Re-link to point chats to the real path",
                                "Carpeta no encontrada en disco · Pulsa Re-vincular para apuntar los chats a la ruta real",
                            )
                        } else {
                            crate::i18n::tr(
                                lang,
                                "Double-click to open Project Hub",
                                "Doble clic para abrir Project Hub",
                            )
                        };
                        make_wrapped_tooltip(
                            format!("{folder_path_tip} · {total_in_folder} chats\n{hint}"),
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
                    .drag_over::<DraggedProjectFolder>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.14))
                            .border_t_2()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedProjectFolder, _, cx| {
                        this.drop_project_onto_target(&dragged.path, &f_drop_proj, cx);
                    }))
                    .drag_over::<DraggedThread>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.18))
                            .border_1()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedThread, _, cx| {
                        this.move_thread_to_dir(dragged.thread_id, f_drop.clone(), cx);
                    }))
                    .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _window, cx| {
                        // Double-click is handled on `on_mouse_down` (before `.on_drag` can
                        // swallow `ClickEvent::click_count`); ignore the 2nd click here so it
                        // does not collapse the folder right after opening Project Hub.
                        if ev.click_count() >= 2 {
                            return;
                        }
                        if count == 0 {
                            if this.working_dir != f_toggle {
                                this.working_dir = f_toggle.clone();
                                this.refresh_workspace_entries(cx);
                            }
                            this.collapsed_folders.remove(&f_toggle);
                        } else if this.collapsed_folders.contains(&f_toggle) {
                            this.collapsed_folders.remove(&f_toggle);
                            if this.working_dir != f_toggle {
                                this.working_dir = f_toggle.clone();
                                this.refresh_workspace_entries(cx);
                            }
                        } else {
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
                            .gap(ui_px(ICON_GAP))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                                    if ev.click_count >= 2 {
                                        cx.stop_propagation();
                                        this.collapsed_folders.remove(&f_dbl);
                                        this.open_project_hub(f_dbl.clone(), window, cx);
                                        this.save_workspace_snapshot();
                                    }
                                }),
                            )
                            .child({
                                let theme_pal = crate::theme::current_palette();
                                let folder_col = if is_cur_folder {
                                    crate::duotone_icons::theme_icon_color(
                                        &theme_pal,
                                        crate::duotone_icons::IconRole::Folder,
                                        true,
                                        cx.theme().foreground,
                                        muted,
                                    )
                                } else if is_expanded {
                                    crate::duotone_icons::theme_icon_color(
                                        &theme_pal,
                                        crate::duotone_icons::IconRole::Neutral,
                                        true,
                                        cx.theme().foreground,
                                        muted,
                                    )
                                } else {
                                    crate::duotone_icons::theme_icon_color(
                                        &theme_pal,
                                        crate::duotone_icons::IconRole::Folder,
                                        false,
                                        cx.theme().foreground,
                                        muted,
                                    )
                                };
                                if let Some(icon) = project_icon {
                                    Icon::new(icon).size(ui_px(NAV_ICON)).text_color(folder_col).into_any_element()
                                } else {
                                    gpui::svg()
                                    .data(if is_expanded || is_cur_folder {
                                        SIDEBAR_FOLDER_OPEN_SVG
                                    } else {
                                        SIDEBAR_FOLDER_CLOSED_SVG
                                    })
                                    .size(ui_px(NAV_ICON))
                                    .flex_shrink_0()
                                    .text_color(folder_col).into_any_element()
                                }
                            })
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
                            .when(folder_missing && !is_folder_hovered, |r| {
                                r.child(
                                    sidebar_action(("folder-missing-relink", f_ix))
                                        .ghost()
                                        .icon(LucideIconName::TriangleAlert)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Folder missing on disk · Click to relink",
                                            "Carpeta faltante en disco · Clic para re-vincular",
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.relink_project_folder_dialog(
                                                f_relink_badge.clone(),
                                                cx,
                                            );
                                        })),
                                )
                            })
                            .when(is_pinned_folder && !is_folder_hovered, |r| {
                                r.child(
                                    Icon::new(LucideIconName::Pin)
                                        .size(ui_px(11.))
                                        .flex_shrink_0()
                                        .text_color(cx.theme().primary),
                                )
                            })
                            .when(!is_expanded && any_running && !is_folder_hovered, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .child(crate::usage_ring::sidebar_eq_bars(
                                            ("sb-folder-eq", f_ix),
                                            gpui::rgb_to_hsla(eq_bar_col),
                                        )),
                                )
                            })
                            .when(!is_expanded && any_error && !is_folder_hovered, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .size(ui_px(5.))
                                        .rounded_full()
                                        .bg(err_dot_col),
                                )
                            })
                            .when(!is_expanded && unread_ready > 0 && !is_folder_hovered, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py(ui_px(0.5))
                                        .rounded_full()
                                        .bg(unread_pill_bg)
                                        .text_size(ui_px(9.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(unread_pill_fg)
                                        .child(unread_ready.to_string()),
                                )
                            }),
                    )
                    // In-flow hover actions so long project names cleanly truncate with `...`
                    // instead of rendering behind the hover buttons.
                    .when(is_folder_hovered, |row| {
                        row.child(
                            h_flex()
                                // A pointer move during a pending row press clears GPUI hover.
                                // Keep the actions mounted until their buttons receive mouse-up.
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .flex_shrink_0()
                                .items_center()
                                .gap_0p5()
                            .when(folder_missing, |r| {
                                r.child(
                                    sidebar_action(("folder-relink-proj", f_ix))
                                        .ghost()
                                        .icon(LucideIconName::FolderOpen)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Relink missing folder",
                                            "Re-vincular carpeta faltante",
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.relink_project_folder_dialog(
                                                f_relink.clone(),
                                                cx,
                                            );
                                        })),
                                )
                            })
                            .child(
                                sidebar_action(("folder-pin-proj", f_ix))
                                    .when(is_pinned_folder, |b| b.primary())
                                    .when(!is_pinned_folder, |b| b.ghost())
                                    .icon(LucideIconName::Pin)
                                    .tooltip(if is_pinned_folder {
                                        crate::i18n::tr(lang, "Unpin project", "Desfijar proyecto")
                                    } else {
                                        crate::i18n::tr(lang, "Pin project", "Fijar proyecto")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_pin_project(&f_pin, cx);
                                    })),
                            )
                            .child(
                                sidebar_action(("folder-open-hub", f_ix))
                                    .ghost()
                                    .icon(LucideIconName::SlidersHorizontal)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Project hub (files, cloud, memory, instructions)",
                                        "Menú del proyecto (archivos, cloud, memoria, instrucciones)",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.open_project_hub(f_hub.clone(), window, cx);
                                    })),
                            )
                            .child(
                                sidebar_action(("folder-new-chat", f_ix))
                                    .ghost()
                                    .icon(LucideIconName::Plus)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "New chat in this project",
                                        "Nuevo chat en este proyecto",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.new_chat_in_folder(f_new.clone(), window, cx);
                                    })),
                            )
                            .when(can_close_project, |r| {
                                r.child(
                                    sidebar_action(("folder-close-proj", f_ix))
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Move project to Trash (15d recovery)",
                                            "Mover proyecto a la papelera (recuperable 15d)",
                                        ))
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            cx.stop_propagation();
                                            let path = f_close.clone();
                                            let info = crate::i18n::t(
                                                "Move this project and its conversations to Trash? Files on disk will be kept.",
                                                "¿Mover este proyecto y sus conversaciones a la papelera? Se conservarán los archivos del disco.",
                                            );
                                            let owner = cx.weak_entity();
                                            let proj_name = short_file_label(&path.to_string_lossy());
                                            crate::app::confirm_removal::ask(format!("{proj_name}\n{info}"), true, false, window, cx, move |_, _, cx| {
                                                let _ = owner.update(cx, |this, cx| {
                                                    if this.open_projects.contains(&path) {
                                                        this.close_project(&path, cx);
                                                    }
                                                });
                                            });
                                        })),
                                )
                            }),
                        )
                    }),
            )
            // Hijos de la carpeta indentados limpiamente sin línea vertical.
            .when(is_expanded && count > 0, |grp| {
                let visible_iter: Vec<&ChatThread> = if show_all_in_folder {
                    folder_threads.to_vec()
                } else {
                    let mut shown: Vec<&ChatThread> =
                        folder_threads.iter().copied().take(visible_limit).collect();
                    if let Some(active_id) = self.active_thread
                        && !shown.iter().any(|t| t.id == active_id)
                        && let Some(active_th) =
                            folder_threads.iter().copied().find(|t| t.id == active_id)
                    {
                        shown.push(active_th);
                    }
                    shown
                };
                let hidden_count = if show_all_in_folder {
                    0
                } else {
                    count.saturating_sub(visible_iter.len())
                };
                grp.child(
                    v_flex()
                        .pl(ui_px(14.))
                        .mt(ui_px(1.5))
                        .mb(ui_px(3.))
                        .gap(ui_px(crate::theme::controls::ROW_GAP))
                        .children(visible_iter.into_iter().map(|t| {
                            self.render_sidebar_thread_row(t, 1, is_dark, cx)
                        }))
                        .when(hidden_count > 0 || (show_all_in_folder && count > visible_limit), |list| {
                            list.child(
                                div()
                                    .id(("folder-toggle-all", f_ix))
                                    .px_3()
                                    .py(ui_px(3.5))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(ui_px(10.))
                                    .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                                    .hover(move |s| s.bg(row_hover_bg))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.expanded_folder_all.remove(&f_more) {
                                            this.expanded_folder_all.insert(f_more.clone());
                                        }
                                        cx.notify();
                                    }))
                                    .child(if hidden_count > 0 {
                                        if lang == crate::i18n::UiLanguage::En {
                                            format!("Show all ({count})")
                                        } else {
                                            format!("Ver todos ({count})")
                                        }
                                    } else {
                                        crate::i18n::tr(lang, "Show less", "Mostrar menos").to_string()
                                    }),
                            )
                        }),
                )
            })
            .into_any_element()
    }
}
