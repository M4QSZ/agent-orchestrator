use super::*;

/// Build the path list only when the user expands the summary.
pub(super) fn render_file_list(
    title: &'static str,
    id_prefix: &'static str,
    files: Vec<String>,
    is_modified: bool,
    cx: &mut Context<AgentCockpitApp>,
) -> gpui::AnyElement {
    let theme_pal = crate::theme::current_palette();
    let muted = cx.theme().muted_foreground;
    let theme_fg = cx.theme().foreground;
        let count = files.len();
        let copy_all = files.join("\n");
            let row_hover = theme_pal.row_hover;
        let count_bg = theme_pal.pill_active_bg;
        let ok_col = theme_pal.ok;
        v_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_shrink_0()
                    .px_3()
                    .py_1p5()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Icon::new(LucideIconName::FileText)
                                    .size(ui_px(12.))
                                    .flex_shrink_0()
                                    .text_color(if is_modified { gpui::rgb_to_hsla(ok_col) } else { muted }),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme_fg)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_1p5()
                                    .py(ui_px(0.5))
                                    .rounded_full()
                                    .bg(count_bg)
                                    .text_size(ui_px(10.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(count.to_string()),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(
                                Clipboard::new((id_prefix, 9999usize))
                                    .xsmall()
                                    .tooltip(crate::i18n::t("Copy file list", "Copiar lista de archivos"))
                                    .value(copy_all),
                            ),
                    ),
            )
            .child(
                div()
                    .id((id_prefix, 9996usize))
                    .w_full()
                    .max_h(ui_px(280.))
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .flex_shrink_0()
                            .children(files.into_iter().enumerate().map(|(ix, raw_path)| {
                            let target_file = raw_path.clone();
                            let rel_path = raw_path;
                            let file_name = Path::new(&rel_path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| short_file_label(&rel_path));
                            let parent_dir = rel_path
                                .rsplit_once('/')
                                .map(|(dir, _)| compact_display_dir(dir))
                                .filter(|s| !s.is_empty());
                            let tip_text = if is_modified {
                                format!("{rel_path}\n{}", crate::i18n::t("Click to review diff", "Clic para revisar diff"))
                            } else {
                                rel_path.clone()
                            };
                            let rel_copy = rel_path.clone();
                            v_flex()
                                .w_full()
                                .when(ix > 0, |r| r.mt(ui_px(1.)))
                                .child(
                                    h_flex()
                                        .w_full()
                                        .px_3()
                                        .py_1p5()
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .hover(move |s| s.bg(row_hover))
                                        .child(
                                            h_flex()
                                                .id((id_prefix, ix))
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_1p5()
                                                .tooltip(move |w, cx| make_wrapped_tooltip(tip_text.clone(), w, cx))
                                                .when(is_modified, |r| {
                                                    r.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                                        this.open_file_in_changes_panel(Some(target_file.clone()), cx);
                                                    }))
                                                })
                                                .child(
                                                    Icon::new(LucideIconName::FileText)
                                                        .size(ui_px(12.))
                                                        .text_color(gpui::Hsla { alpha: 0.65, ..muted }),
                                                )
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .flex_shrink_0()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(theme_fg)
                                                        .child(file_name),
                                                )
                                                .when_some(parent_dir, |r, dir_s| {
                                                    r.child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_size(ui_px(11.))
                                                            .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                                            .child(dir_s),
                                                    )
                                                }),
                                        )
                                        .child(
                                            Clipboard::new((id_prefix, ix + 1000))
                                                .xsmall()
                                                .tooltip(crate::i18n::t("Copy path", "Copiar ruta"))
                                                .value(rel_copy),
                                        ),
                                )
                                })),
                    ),
            )
        .into_any_element()
}
