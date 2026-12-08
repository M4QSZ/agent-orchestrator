//! Barra lateral izquierda con proyectos agrupados, hilos fijados y recientes.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_sidebar(&self, left_traffic_inset: bool, is_fullscreen: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;

        let pinned_threads: Vec<&ChatThread> = self.threads.iter().filter(|t| t.pinned).collect();
        let cur_folder_expanded = !self.simple_mode
            && !is_general_chat_dir(&self.working_dir)
            && !self.collapsed_folders.contains(&self.working_dir);
        // Avoid duplicating threads already shown under the currently expanded project folder
        let recent_threads: Vec<&ChatThread> = self
            .threads
            .iter()
            .filter(|t| {
                !t.pinned && !(cur_folder_expanded && t.working_dir == self.working_dir)
            })
            .collect();

        let mut project_folders: Vec<PathBuf> = Vec::new();
        for p in &self.open_projects {
            if !is_general_chat_dir(p) && !project_folders.contains(p) {
                project_folders.push(p.clone());
            }
        }
        if !is_general_chat_dir(&self.working_dir) && !project_folders.contains(&self.working_dir) {
            project_folders.push(self.working_dir.clone());
        }
        for t in &self.threads {
            if !is_general_chat_dir(&t.working_dir) && !project_folders.contains(&t.working_dir) {
                project_folders.push(t.working_dir.clone());
            }
        }
        let can_close_project = project_folders.len() > 1;

        let pal = crate::theme::current_palette();
        let row_hover_bg = pal.row_hover;

        let lang = self.ui_language;
        let new_chat_shortcut = if cfg!(target_os = "macos") { "⌘N" } else { "Ctrl+N" };

        v_flex()
            .size_full()
            .bg(cx.theme().sidebar)
            .child(
                // Full-height sidebar owns its own 34px top header (matches TitleBar height, draggable).
                // On macOS / macOS-themed Linux (windowed), shifts brand right past traffic lights
                // instead of hiding the Cockpit logo.
                h_flex()
                    .id("sidebar-window-header")
                    .w_full()
                    .h(px(34.))
                    .flex_shrink_0()
                    .pl(if left_traffic_inset { px(76.) } else { px(14.) })
                    .pr_2()
                    .gap_1p5()
                    .items_center()
                    .justify_between()
                    .child(
                        // Keep WindowControlArea::Drag strictly on the left brand strip so
                        // Windows HTCAPTION never swallows clicks on the right action buttons.
                        h_flex()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .overflow_hidden()
                            .items_center()
                            .gap_1p5()
                            .window_control_area(gpui::WindowControlArea::Drag)
                            .when(!cfg!(target_os = "windows"), |h| {
                                h.on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &gpui::MouseDownEvent, window, _| {
                                        if ev.click_count >= 2 {
                                            this.titlebar_drag_armed = false;
                                            if cfg!(target_os = "macos") {
                                                window.titlebar_double_click();
                                            } else {
                                                window.zoom_window();
                                            }
                                        } else {
                                            this.titlebar_drag_armed = true;
                                        }
                                    }),
                                )
                                .on_mouse_up(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, _| {
                                        this.titlebar_drag_armed = false;
                                    }),
                                )
                                .on_mouse_up_out(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, _| {
                                        this.titlebar_drag_armed = false;
                                    }),
                                )
                                .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, window, _| {
                                    if this.titlebar_drag_armed {
                                        this.titlebar_drag_armed = false;
                                        if ev.pressed_button == Some(MouseButton::Left) {
                                            window.start_window_move();
                                        }
                                    }
                                }))
                            })
                            .child(
                                Icon::empty()
                                    .data(COCKPIT_LOGO_SVG)
                                    .size(px(14.))
                                    .flex_shrink_0()
                                    .text_color(cx.theme().foreground),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Cockpit"),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_0p5()
                            .child(
                                Button::new("new-general-chat-btn")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::MessageSquare)
                                    .tooltip(crate::i18n::tr(lang, "New chat without folder", "Nuevo chat sin carpeta"))
                                    .on_click(cx.listener(|this, _, window, cx| this.new_general_chat(window, cx))),
                            )
                            .child(
                                Button::new("sidebar-collapse-btn")
                                    .xsmall()
                                    .ghost()
                                    .tooltip(crate::i18n::tr(lang, "Hide chats sidebar", "Ocultar panel de chats"))
                                    .child(
                                        Icon::empty()
                                            .data(PANEL_LEFT_OPEN_SVG)
                                            .size(px(14.5))
                                            .text_color(muted),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sidebar_open = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(
                        // Top: clean "Chat nuevo" row (solo icono +)
                        h_flex()
                            .px_2()
                            .pt_1()
                            .pb_1p5()
                            .items_center()
                            .child(
                                h_flex()
                                    .id("new-chat-btn")
                                    .flex_1()
                                    .h(px(30.))
                                    .px_2()
                                    .rounded_md()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover_bg))
                                    .on_click(cx.listener(|this, _, window, cx| this.new_chat(window, cx)))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(Icon::new(LucideIconName::Plus).size(px(13.5)).text_color(muted))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .child(crate::i18n::tr(lang, "New chat", "Chat nuevo")),
                                            ),
                                    )
                                    .when(!self.simple_mode, |row| {
                                        row.child(
                                            div()
                                                .text_size(px(10.))
                                                .text_color(muted)
                                                .child(new_chat_shortcut),
                                        )
                                    }),
                            ),
                    )
                    .child({
                        let section_label_col = gpui::Hsla { alpha: 0.68, ..muted };
                        let has_pinned = !pinned_threads.is_empty();
                        let show_projects = !self.simple_mode;
                        let err_col = gpui::rgb_to_hsla(pal.err);
                        let warn_col = gpui::rgb_to_hsla(pal.warn);
                        let ok_col = gpui::rgb_to_hsla(pal.ok);
                        let primary_col = cx.theme().primary;
                        let fg_col = cx.theme().foreground;
                        let has_pending_approval = !self.pending_approvals.is_empty();

                        // Attention Inbox: surface threads needing action first (Error > Needs you > Working/Queued)
                        let mut attention_items: Vec<(u8, ThreadId, String, String, gpui::Hsla)> = Vec::new();
                        for th in &self.threads {
                            let is_cur = self.active_thread == Some(th.id);
                            let last_ai = th.turns.iter().rev().find(|t| !t.is_user);
                            let is_err = last_ai.is_some_and(|t| {
                                t.status == AgentStatus::Error || t.error_text.is_some()
                            });
                            let running = th.is_running();
                            let queued = th.queued_prompts.len();
                            if is_err {
                                attention_items.push((
                                    0,
                                    th.id,
                                    th.title.clone(),
                                    crate::i18n::tr(lang, "Error", "Error").into(),
                                    err_col,
                                ));
                            } else if let Some(ref attn) = th.needs_attention {
                                let tag = if attn.to_ascii_lowercase().contains("permis")
                                    || attn.to_ascii_lowercase().contains("aprob")
                                {
                                    crate::i18n::tr(lang, "Need you", "Permiso").into()
                                } else {
                                    crate::i18n::tr(lang, "Done", "Listo").into()
                                };
                                let dot = if tag == "Listo" || tag == "Done" { ok_col } else { warn_col };
                                attention_items.push((1, th.id, th.title.clone(), tag, dot));
                            } else if running && (!is_cur || self.threads.len() > 1) {
                                attention_items.push((
                                    2,
                                    th.id,
                                    th.title.clone(),
                                    crate::i18n::tr(lang, "Working", "En curso").into(),
                                    primary_col,
                                ));
                            } else if queued > 0 {
                                attention_items.push((
                                    3,
                                    th.id,
                                    th.title.clone(),
                                    format!("{} {}", queued, crate::i18n::tr(lang, "queued", "cola")),
                                    warn_col,
                                ));
                            }
                        }
                        attention_items.sort_by_key(|x| x.0);
                        let attention_total = attention_items.len() + usize::from(has_pending_approval);
                        let show_attention = attention_total > 0;
                        let pill_bg = pal.pill_bg;
                        let pill_border = pal.hairline;

                        div()
                            .id("threads-scroll-list")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px_2()
                            .py_1()
                            .child(
                                v_flex()
                                    .gap(px(10.))
                                    // Section 0: Attention Inbox (auto-surfaces Error / Need you / Working / Done)
                                    .when(show_attention, |col| {
                                        col.child(
                                            v_flex()
                                                .gap(px(2.))
                                                .p(px(5.))
                                                .rounded(px(9.))
                                                .bg(pill_bg)
                                                .border_1()
                                                .border_color(pill_border)
                                                .child(
                                                    h_flex()
                                                        .px_1p5()
                                                        .pb(px(1.))
                                                        .items_center()
                                                        .justify_between()
                                                        .child(
                                                            div()
                                                                .text_size(px(10.))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(section_label_col)
                                                                .child(format!(
                                                                    "{} ({attention_total})",
                                                                    crate::i18n::tr(lang, "Attention", "Atención")
                                                                )),
                                                        )
                                                        .child(
                                                            Button::new("sidebar-open-triage")
                                                                .xsmall()
                                                                .ghost()
                                                                .label(crate::i18n::tr(lang, "All", "Ver"))
                                                                .tooltip(crate::i18n::tr(
                                                                    lang,
                                                                    "Open Triage Inbox",
                                                                    "Abrir Bandeja Triage",
                                                                ))
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    this.active_modal = Some(ActiveModal::TriageInbox);
                                                                    cx.notify();
                                                                })),
                                                        ),
                                                )
                                                .when(has_pending_approval, |box_v| {
                                                    let n_appr = self.pending_approvals.len();
                                                    box_v.child(
                                                        h_flex()
                                                            .id("attn-pending-approval-row")
                                                            .h(px(26.))
                                                            .px_1p5()
                                                            .rounded_md()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_1p5()
                                                            .cursor_pointer()
                                                            .hover(move |s| s.bg(row_hover_bg))
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                this.active_modal = None;
                                                                cx.notify();
                                                            }))
                                                            .child(
                                                                h_flex()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .items_center()
                                                                    .gap_1p5()
                                                                    .child(div().size(px(6.5)).rounded_full().flex_shrink_0().bg(warn_col))
                                                                    .child(
                                                                        div()
                                                                            .flex_1()
                                                                            .min_w_0()
                                                                            .truncate()
                                                                            .text_size(px(11.5))
                                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                                            .text_color(fg_col)
                                                                            .child(format!(
                                                                                "{} ({n_appr})",
                                                                                crate::i18n::tr(
                                                                                    lang,
                                                                                    "Pending approval",
                                                                                    "Aprobación pendiente"
                                                                                )
                                                                            )),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .text_size(px(9.5))
                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                    .text_color(warn_col)
                                                                    .child(crate::i18n::tr(lang, "Need you", "Permiso")),
                                                            ),
                                                    )
                                                })
                                                .children(attention_items.into_iter().take(5).enumerate().map(
                                                    |(a_ix, (_prio, tid, title, tag, dot_col))| {
                                                        h_flex()
                                                            .id(("attn-inbox-row", a_ix))
                                                            .h(px(26.))
                                                            .px_1p5()
                                                            .rounded_md()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_1p5()
                                                            .cursor_pointer()
                                                            .hover(move |s| s.bg(row_hover_bg))
                                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                                this.switch_to_thread(tid, window, cx);
                                                            }))
                                                            .child(
                                                                h_flex()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .items_center()
                                                                    .gap_1p5()
                                                                    .child(div().size(px(6.5)).rounded_full().flex_shrink_0().bg(dot_col))
                                                                    .child(
                                                                        div()
                                                                            .flex_1()
                                                                            .min_w_0()
                                                                            .truncate()
                                                                            .text_size(px(11.5))
                                                                            .text_color(fg_col)
                                                                            .child(title),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .text_size(px(9.5))
                                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                                    .text_color(dot_col)
                                                                    .child(tag),
                                                            )
                                                    },
                                                )),
                                        )
                                    })
                                    // Section 1: Fijados (sencillo)
                                    .when(has_pinned, |col| {
                                        col.child(
                                            v_flex()
                                                .gap(px(1.5))
                                                .child(
                                                    div()
                                                        .px_2()
                                                        .pb(px(2.))
                                                        .text_size(px(10.5))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(section_label_col)
                                                        .child(crate::i18n::tr(lang, "Pinned", "Fijados")),
                                                )
                                                .children(pinned_threads.into_iter().map(|t| {
                                                    self.render_sidebar_thread_row(t, 0, is_dark, cx)
                                                })),
                                        )
                                    })
                                    // Section 2: Proyectos (sencillo, + solo para agregar carpeta)
                                    .when(show_projects, |col| {
                                        col.child(
                                            v_flex()
                                                .gap(px(2.))
                                                .child(
                                                    h_flex()
                                                        .px_2()
                                                        .pb(px(1.))
                                                        .items_center()
                                                        .justify_between()
                                                        .child(
                                                            div()
                                                                .text_size(px(10.5))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(section_label_col)
                                                                .child(crate::i18n::tr(lang, "Projects", "Proyectos")),
                                                        )
                                                        .child(
                                                            Button::new("projects-add-inline")
                                                                .xsmall()
                                                                .ghost()
                                                                .icon(LucideIconName::Plus)
                                                                .tooltip(crate::i18n::tr(lang, "Add project folder", "Agregar carpeta de proyecto"))
                                                                .on_click(cx.listener(|this, _, window, cx| {
                                                                    this.add_project_folder_dialog(window, cx);
                                                                })),
                                                        ),
                                                )
                                                .children(project_folders.into_iter().enumerate().map(|(f_ix, folder)| {
                                                    self.render_sidebar_project_folder(f_ix, folder, can_close_project, is_dark, row_hover_bg, muted, cx)
                                                })),
                                        )
                                    })
                                    // Section 3: Recientes (sencillo)
                                    .when(!recent_threads.is_empty(), |col| {
                                        const RECENT_VISIBLE_LIMIT: usize = 8;
                                        let total_recents = recent_threads.len();
                                        let show_all_rec = self.show_all_recents;
                                        let hidden_recents = if show_all_rec {
                                            0
                                        } else {
                                            total_recents.saturating_sub(RECENT_VISIBLE_LIMIT)
                                        };
                                        let take_n = if show_all_rec {
                                            total_recents
                                        } else {
                                            RECENT_VISIBLE_LIMIT
                                        };
                                        col.child(
                                            v_flex()
                                                .gap(px(1.5))
                                                .child(
                                                    div()
                                                        .px_2()
                                                        .pb(px(2.))
                                                        .text_size(px(10.5))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(section_label_col)
                                                        .child(if self.simple_mode {
                                                            crate::i18n::tr(lang, "My conversations", "Mis conversaciones")
                                                        } else {
                                                            crate::i18n::tr(lang, "Recent", "Recientes")
                                                        }),
                                                )
                                                .children(
                                                    recent_threads
                                                        .into_iter()
                                                        .take(take_n)
                                                        .map(|t| self.render_sidebar_thread_row(t, 2, is_dark, cx)),
                                                )
                                                .when(total_recents > RECENT_VISIBLE_LIMIT, |list| {
                                                    list.child(
                                                        div()
                                                            .id("recents-show-more")
                                                            .h(px(26.))
                                                            .flex()
                                                            .items_center()
                                                            .px_2()
                                                            .rounded_md()
                                                            .cursor_pointer()
                                                            .text_size(px(10.5))
                                                            .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                                                            .hover(move |s| s.bg(row_hover_bg))
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                this.show_all_recents = !this.show_all_recents;
                                                                cx.notify();
                                                            }))
                                                            .child(if hidden_recents > 0 {
                                                                format!(
                                                                    "{} ({total_recents})",
                                                                    crate::i18n::tr(lang, "Show all", "Ver todos")
                                                                )
                                                            } else {
                                                                crate::i18n::tr(lang, "Show less", "Mostrar menos").to_string()
                                                            }),
                                                    )
                                                }),
                                        )
                                    }),
                            )
                    }),
            )
            .child(self.render_sidebar_footer(is_fullscreen, cx))
    }

}
