//! Fila desplegable sencilla de carpeta de proyecto y sus hilos en la barra lateral izquierda.

use super::*;

impl AgentCockpitApp {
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

        let pal = crate::theme::current_palette();
        let active_folder_bg = pal.row_active;
        let actions_mask_bg = if is_cur_folder {
            cx.theme().sidebar_accent
        } else {
            cx.theme().sidebar
        };
        let unread_pill_bg = pal.pill_active_bg;
        let unread_pill_fg = gpui::Hsla { alpha: 0.88, ..cx.theme().foreground };
        let eq_bar_col = if is_dark { rgba(0xffffffb8) } else { rgba(0x00000099) };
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
