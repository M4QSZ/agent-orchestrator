use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_starred_outputs_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = crate::theme::current_palette();
        let star_gold = gpui::rgb_to_hsla(if is_dark {
            rgb(0xfbbf24)
        } else {
            rgb(0xd97706)
        });
        let card_bg = pal.pill_bg;
        let hover_bg = pal.row_hover;

        struct StarredItem {
            thread_id: ThreadId,
            thread_title: String,
            archived: bool,
            turn_ix: usize,
            turn_id: usize,
            model_label: String,
            preview: String,
            full_markdown: String,
        }

        let mut items: Vec<StarredItem> = Vec::new();
        for th in &self.threads {
            if th.is_trashed() {
                continue;
            }
            let clean_title = sidebar_rows::clean_sidebar_thread_title(&th.title, &th.working_dir);
            for (turn_ix, tu) in th.turns.iter().enumerate() {
                if !tu.is_user && tu.starred {
                    let full = tu.markdown_text.trim().to_string();
                    let collapsed: String = full.split_whitespace().collect::<Vec<_>>().join(" ");
                    let mut preview: String = collapsed.chars().take(240).collect();
                    if collapsed.chars().count() > 240 {
                        preview.push('…');
                    }
                    items.push(StarredItem {
                        thread_id: th.id,
                        thread_title: clean_title.clone(),
                        archived: th.archived,
                        turn_ix,
                        turn_id: tu.id,
                        model_label: tu.model_label.clone(),
                        preview,
                        full_markdown: full,
                    });
                }
            }
        }
        items.sort_by(|a, b| b.turn_id.cmp(&a.turn_id));

        let fav_images: Vec<PathBuf> = self
            .favorite_images
            .iter()
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .collect();

        if items.is_empty() && fav_images.is_empty() {
            return v_flex()
                .w_full()
                .py_10()
                .items_center()
                .justify_center()
                .gap_2p5()
                .child(
                    div()
                        .size(ui_px(40.))
                        .rounded_full()
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::empty()
                                .data(sidebar_rows::STAR_OUTLINE_ICON_SVG)
                                .size(ui_px(18.))
                                .text_color(muted),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(crate::i18n::tr(
                            lang,
                            "No starred outputs yet",
                            "Aún no tienes outputs favoritos",
                        )),
                )
                .child(
                    div()
                        .max_w(ui_px(380.))
                        .text_center()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::tr(
                            lang,
                            "Click the star icon on any assistant response or image to save it here for quick access.",
                            "Haz clic en la estrella de cualquier respuesta o imagen para guardarla aquí y volver rápido.",
                        )),
                );
        }

        v_flex()
            .w_full()
            .gap_3()
            .when(!fav_images.is_empty(), |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(muted)
                                .child(format!(
                                    "★ {} ({})",
                                    crate::i18n::tr(lang, "Starred images", "Imágenes favoritas"),
                                    fav_images.len()
                                )),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .flex_wrap()
                                .gap_2()
                                .children(fav_images.into_iter().enumerate().map(|(ix, img_path)| {
                                    let open_p = img_path.clone();
                                    let unfav_p = img_path.clone();
                                    let fname = img_path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("image")
                                        .to_string();
                                    v_flex()
                                        .id(("starred-fav-img", ix))
                                        .w(ui_px(148.))
                                        .max_w_full()
                                        .p(ui_px(4.))
                                        .gap(ui_px(4.))
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .bg(card_bg)
                                        .child(
                                            div()
                                                .id(("starred-fav-img-open", ix))
                                                .w_full()
                                                .h(ui_px(84.))
                                                .rounded(crate::theme::controls::concentric_radius(
                                                    crate::theme::radius::CONTROL,
                                                    4.0,
                                                ))
                                                .overflow_hidden()
                                                .cursor_pointer()
                                                .on_click(move |_, _, _| {
                                                    open_path_in_system(&open_p);
                                                })
                                                .child(
                                                    crate::thumb_cache::thumbnail_img(img_path, 148.0)
                                                        .w_full()
                                                        .h_full()
                                                        .object_fit(gpui::ObjectFit::Cover),
                                                ),
                                        )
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
                                                        .truncate()
                                                        .text_size(ui_px(10.5))
                                                        .text_color(fg)
                                                        .child(fname),
                                                )
                                                .child(
                                                    Button::new(("starred-fav-img-unstar", ix))
                                                        .xsmall()
                                                        .rounded_full()
                                                        .ghost()
                                                        .child(
                                                            div()
                                                                .text_size(ui_px(11.))
                                                                .text_color(star_gold)
                                                                .child("★"),
                                                        )
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.toggle_favorite_image(&unfav_p, cx);
                                                        })),
                                                ),
                                        )
                                })),
                        ),
                )
            })
            .when(!items.is_empty(), |col| {
                col.child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(muted)
                        .child(format!(
                            "★ {} ({})",
                            crate::i18n::tr(lang, "Starred responses", "Respuestas favoritas"),
                            items.len()
                        )),
                )
            })
            .children(items.into_iter().map(|item| {
                let tid = item.thread_id;
                let turn_ix = item.turn_ix;
                let turn_id = item.turn_id;
                let full_md = item.full_markdown;
                let copied = self
                    .copied_turn
                    .is_some_and(|(id, at)| id == turn_id && at.elapsed() < std::time::Duration::from_secs(2));
                v_flex()
                    .id(("starred-output-card", turn_id))
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(card_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Icon::empty()
                                            .data(sidebar_rows::STAR_FILLED_ICON_SVG)
                                            .size(ui_px(12.))
                                            .flex_shrink_0()
                                            .text_color(star_gold),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(item.thread_title),
                                    )
                                    .when(item.archived, |row| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .px(ui_px(6.))
                                                .py(ui_px(1.))
                                                .rounded_full()
                                                .bg(hover_bg)
                                                .text_size(ui_px(9.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(lang, "Archived", "Archivado")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .child(item.model_label),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_xs()
                            .line_height(ui_px(17.))
                            .text_color(gpui::Hsla { alpha: 0.86, ..fg })
                            .child(item.preview),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_end()
                            .gap_1()
                            .child(
                                Button::new(("starred-open-btn", turn_id))
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::ArrowUpRight)
                                    .label(crate::i18n::tr(lang, "Open", "Abrir"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.switch_to_thread(tid, window, cx);
                                        this.jump_to_turn(turn_ix, cx);
                                        this.active_modal = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(("starred-copy-btn", turn_id))
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(if copied {
                                        LucideIconName::Check
                                    } else {
                                        LucideIconName::Copy
                                    })
                                    .label(if copied {
                                        crate::i18n::tr(lang, "Copied", "Copiado")
                                    } else {
                                        crate::i18n::tr(lang, "Copy", "Copiar")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            full_md.clone(),
                                        ));
                                        this.copied_turn =
                                            Some((turn_id, std::time::Instant::now()));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(("starred-unstar-btn", turn_id))
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .label(crate::i18n::tr(lang, "Unstar", "Quitar"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_star_turn(tid, turn_id, cx);
                                    })),
                            ),
                    )
            }))
    }
}
