use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_trash_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = crate::theme::current_palette();
        let card_bg = pal.pill_bg;
        let hover_bg = pal.row_hover;
        let err_col = gpui::rgb_to_hsla(pal.err);
        let now = now_unix_secs();

        let trashed_threads: Vec<&ChatThread> = self
            .threads
            .iter()
            .filter(|t| t.is_trashed())
            .collect();
        let total_items = trashed_threads.len() + self.trashed_projects.len();

        v_flex()
            .w_full()
            .gap_3()
            // Retention notice + Empty Trash button
            .child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(card_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Trashed chats and projects are automatically deleted after 15 days.",
                                "Los chats y proyectos en la papelera se eliminan automáticamente tras 15 días.",
                            )),
                    )
                    .when(total_items > 0, |row| {
                        row.child(
                            Button::new("trash-empty-all-btn")
                                .small()
                                .outline()
                                .label(crate::i18n::tr(lang, "Empty Trash", "Vaciar papelera"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let title = crate::i18n::t("Empty Trash?", "¿Vaciar la papelera?");
                                    this.confirm_permanent_removal(title.into(), window, cx, |app, cx| app.empty_trash(cx));
                                })),
                        )
                    }),
            )
            .child(if total_items == 0 {
                v_flex()
                    .w_full()
                    .py_10()
                    .items_center()
                    .justify_center()
                    .gap_2p5()
                    .child(
                        div()
                            .size(ui_px(40.))
                            .rounded_full()
                            .bg(card_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::empty()
                                    .data(TRASH_ICON_SVG)
                                    .size(ui_px(18.))
                                    .text_color(muted),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(crate::i18n::tr(lang, "Trash is empty", "La papelera está vacía")),
                    )
                    .child(
                        div()
                            .max_w(ui_px(360.))
                            .text_center()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Deleted chats and projects will appear here for 15 days so you can recover them.",
                                "Los chats y proyectos eliminados aparecerán aquí durante 15 días para que puedas recuperarlos.",
                            )),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .w_full()
                    .gap_3()
                    .when(!self.trashed_projects.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_1p5()
                                .child(
                                    div()
                                        .px_1()
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(muted)
                                        .child(format!(
                                            "{} ({})",
                                            crate::i18n::tr(lang, "Projects", "Proyectos"),
                                            self.trashed_projects.len()
                                        )),
                                )
                                .children(self.trashed_projects.iter().enumerate().map(|(ix, proj)| {
                                    let p_restore = proj.path.clone();
                                    let p_del = proj.path.clone();
                                    let days = retention_days_remaining(
                                        proj.trashed_at,
                                        TRASH_RETENTION_DAYS,
                                        now,
                                    );
                                    h_flex()
                                        .id(("trash-proj-row", ix))
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .rounded(crate::theme::radius::surface())
                                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                        .bg(card_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .hover(move |s| s.bg(hover_bg))
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Icon::new(LucideIconName::Folder)
                                                        .size(ui_px(14.))
                                                        .flex_shrink_0()
                                                        .text_color(muted),
                                                )
                                                .child(
                                                    v_flex()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(fg)
                                                                .child(proj.name.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_size(ui_px(10.))
                                                                .text_color(muted)
                                                                .child(format!(
                                                                    "{} · {}d {}",
                                                                    proj.path,
                                                                    days,
                                                                    crate::i18n::tr(lang, "left", "restantes")
                                                                )),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new(("trash-proj-restore", ix))
                                                        .xsmall()
                                                        .outline()
                                                        .label(crate::i18n::tr(lang, "Recover", "Recuperar"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.restore_trashed_project(&p_restore, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("trash-proj-purge", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Close)
                                                        .tooltip(crate::i18n::tr(
                                                            lang,
                                                            "Delete permanently",
                                                            "Eliminar definitivamente",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            let path = p_del.clone();
                                                            let info = crate::i18n::t("Delete the project and its trashed chats?", "¿Eliminar el proyecto y sus chats en la papelera?");
                                                            this.confirm_permanent_removal(format!("{info}\n{path}"), window, cx, move |app, cx| {
                                                                if app.trashed_projects.iter().any(|p| p.path == path) {
                                                                    app.permanently_delete_trashed_project(&path, cx);
                                                                }
                                                            });
                                                        })),
                                                ),
                                        )
                                })),
                        )
                    })
                    .when(!trashed_threads.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_1p5()
                                .child(
                                    div()
                                        .px_1()
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(muted)
                                        .child(format!(
                                            "{} ({})",
                                            crate::i18n::tr(lang, "Chats", "Chats"),
                                            trashed_threads.len()
                                        )),
                                )
                                .children(trashed_threads.into_iter().enumerate().map(|(ix, th)| {
                                    let tid = th.id;
                                    let title = sidebar_rows::clean_sidebar_thread_title(
                                        &th.title,
                                        &th.working_dir,
                                    );
                                    let days = retention_days_remaining(
                                        th.trashed_at.unwrap_or(now),
                                        TRASH_RETENTION_DAYS,
                                        now,
                                    );
                                    let proj_label = if is_general_chat_dir(&th.working_dir) {
                                        crate::i18n::tr(lang, "General", "General").to_string()
                                    } else {
                                        th.working_dir
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_else(|| th.working_dir.display().to_string())
                                    };
                                    h_flex()
                                        .id(("trash-chat-row", ix))
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .rounded(crate::theme::radius::surface())
                                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                        .bg(card_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .hover(move |s| s.bg(hover_bg))
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Icon::new(LucideIconName::MessageSquare)
                                                        .size(ui_px(13.5))
                                                        .flex_shrink_0()
                                                        .text_color(muted),
                                                )
                                                .child(
                                                    v_flex()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(fg)
                                                                .child(title),
                                                        )
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_size(ui_px(10.))
                                                                .text_color(if days <= 2 { err_col } else { muted })
                                                                .child(format!(
                                                                    "{proj_label} · {}d {}",
                                                                    days,
                                                                    crate::i18n::tr(lang, "left", "restantes")
                                                                )),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new(("trash-chat-restore", ix))
                                                        .xsmall()
                                                        .outline()
                                                        .label(crate::i18n::tr(lang, "Recover", "Recuperar"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.restore_trashed_thread(tid, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("trash-chat-purge", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Close)
                                                        .tooltip(crate::i18n::tr(
                                                            lang,
                                                            "Delete permanently",
                                                            "Eliminar definitivamente",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            let Some(chat) = this.threads.iter().find(|t| t.id == tid && t.is_trashed()) else { return; };
                                                            this.confirm_permanent_removal(chat.title.clone(), window, cx, move |app, cx| {
                                                                if app.threads.iter().any(|t| t.id == tid && t.is_trashed()) {
                                                                    app.permanently_delete_thread(tid, cx);
                                                                }
                                                            });
                                                        })),
                                                ),
                                        )
                                })),
                        )
                    })
                    .into_any_element()
            })
    }
}
