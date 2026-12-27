//! Rejilla de 2 columnas para archivos, carpetas e imágenes locales en la tarjeta de contexto.

use super::*;

impl AgentCockpitApp {
    pub(super) fn render_hub_local_files_grid(
        &self,
        filtered_files: &[&ProjectFileItem],
        hp: HubPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;

        if filtered_files.is_empty() {
            div()
                .py_3()
                .text_size(ui_px(11.5))
                .text_color(hp.muted)
                .child(crate::i18n::tr(
                    lang,
                    "No local files found in this folder.",
                    "No se encontraron archivos locales en esta carpeta.",
                ))
                .into_any_element()
        } else {
            let pairs: Vec<Vec<&ProjectFileItem>> = filtered_files
                .chunks(2)
                .take(12)
                .map(|chunk| chunk.to_vec())
                .collect();
            v_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .children(pairs.into_iter().enumerate().map(|(row_ix, pair)| {
                    let is_single = pair.len() == 1;
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_2()
                        .items_stretch()
                        .children(pair.into_iter().enumerate().map(|(col_ix, item)| {
                            let item_id = row_ix * 2 + col_ix;
                            let p_open = item.path.clone();
                            let name = item.name.clone();
                            if item.is_image {
                                div()
                                    .id(("hub-file-card", item_id))
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h(ui_px(88.))
                                    .rounded(crate::theme::radius::control())
                                    .overflow_hidden()
                                    .border_1()
                                    .border_color(hp.card_border)
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.9))
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        open_path_in_system(&p_open);
                                    }))
                                    .child(
                                        crate::thumb_cache::thumbnail_img(item.path.clone(), 160.0)
                                            .size_full()
                                            .object_fit(gpui::ObjectFit::Cover),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .left_0()
                                            .right_0()
                                            .bottom_0()
                                            .px_1p5()
                                            .py(ui_px(2.))
                                            .bg(rgba(0x00000099))
                                            .text_size(ui_px(9.5))
                                            .text_color(gpui::white())
                                            .truncate()
                                            .child(name),
                                    )
                                    .into_any_element()
                            } else if item.is_dir {
                                let sub_lbl = format!(
                                    "{} {}",
                                    item.child_count,
                                    if item.child_count == 1 {
                                        crate::i18n::tr(lang, "item", "elemento")
                                    } else {
                                        crate::i18n::tr(lang, "items", "elementos")
                                    }
                                );
                                v_flex()
                                    .id(("hub-file-card", item_id))
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .h(ui_px(88.))
                                    .p_2p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(hp.row_hover)
                                    .border_1()
                                    .border_color(hp.card_border)
                                    .justify_between()
                                    .cursor_pointer()
                                    .hover(move |s| s.border_color(hp.primary.opacity(0.5)))
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        open_path_in_system(&p_open);
                                    }))
                                    .child(
                                        v_flex()
                                            .w_full()
                                            .min_w_0()
                                            .gap(ui_px(2.))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .min_w_0()
                                                    .text_size(ui_px(12.))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(hp.fg)
                                                    .truncate()
                                                    .child(name),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(ui_px(10.5))
                                                    .text_color(hp.muted)
                                                    .child(sub_lbl),
                                            ),
                                    )
                                    .child(
                                        Icon::new(LucideIconName::Folder)
                                            .size(ui_px(14.))
                                            .text_color(hp.muted),
                                    )
                                    .into_any_element()
                            } else {
                                let ext_lbl = if item.ext.is_empty() {
                                    "FILE".to_string()
                                } else {
                                    item.ext.to_ascii_uppercase()
                                };
                                let size_lbl = format_human_bytes(item.size_bytes);
                                v_flex()
                                    .id(("hub-file-card", item_id))
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .h(ui_px(88.))
                                    .p_2p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(hp.row_hover)
                                    .border_1()
                                    .border_color(hp.card_border)
                                    .justify_between()
                                    .cursor_pointer()
                                    .hover(move |s| s.border_color(hp.primary.opacity(0.5)))
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        open_path_in_system(&p_open);
                                    }))
                                    .child(
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .text_size(ui_px(11.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(hp.fg)
                                            .truncate()
                                            .child(name),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .min_w_0()
                                            .items_center()
                                            .justify_between()
                                            .gap_1()
                                            .child(
                                                h_flex()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap_1()
                                                    .child(
                                                        Icon::new(LucideIconName::FileText)
                                                            .size(ui_px(12.))
                                                            .flex_shrink_0()
                                                            .text_color(hp.muted),
                                                    )
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_size(ui_px(9.5))
                                                            .text_color(hp.muted)
                                                            .child(ext_lbl),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(ui_px(9.5))
                                                    .text_color(hp.muted)
                                                    .child(size_lbl),
                                            ),
                                    )
                                    .into_any_element()
                            }
                        }))
                        .when(is_single, |r| r.child(div().flex_1().min_w_0()))
                }))
                .into_any_element()
        }
    }
}
