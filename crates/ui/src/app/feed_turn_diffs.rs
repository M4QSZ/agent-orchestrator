//! Línea editorial de Archivos modificados (cerrada sin caja; desplegada en tarjeta compacta).

#[path = "feed_turn_diffs_stats.rs"]
mod stats;

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_feed_turn_diffs(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        thread: &ChatThread,
        turn: &ChatTurn,
        modified_count: usize,
        show_diffs: bool,
        _is_dark: bool,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let fg = cx.theme().foreground;
        let pal = crate::theme::current_palette();
        let (card_bg, card_border) = super::turn_failure_card::turn_card_chrome(pal);
        let (total_add, total_del) = stats::cached_turn_diff_totals(turn, modified_count);
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let summary_label = stats::modified_files_summary_label(modified_count, is_en);
        let row_hover = pal.row_hover;
        let ok_col = pal.ok;
        let err_col = pal.err;

        let ws_root_norm = thread
            .working_dir
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches("//?/")
            .trim_end_matches('/')
            .to_string();
        let first_mod = turn.modified_files.first().map(|f| f.path.clone());
        let toggle_tip = if show_diffs {
            crate::i18n::t("Hide modified files", "Ocultar archivos modificados")
        } else {
            crate::i18n::t("Show modified files", "Ver lista de archivos modificados")
        };

        v_flex()
            .w_full()
            .max_w(ui_px(480.))
            .min_w_0()
            .flex_shrink_0()
            .gap_1p5()
            .pt_0p5()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .px_0p5()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        crate::chat_clipboard::suppress_text_selection(cx);
                    })
                    .child(
                        h_flex()
                            .id(("toggle-mod-files-dd", turn.id))
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .px_1p5()
                            .py(ui_px(3.))
                            .rounded(crate::theme::radius::compact())
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .tooltip(move |w, cx| make_wrapped_tooltip(toggle_tip.into(), w, cx))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id)
                                    && let Some(tu) = th.turns.get_mut(turn_ix)
                                {
                                    tu.show_diffs = !tu.show_diffs;
                                }
                                cx.notify();
                            }))
                            .child(Icon::new(LucideIconName::FileText).size(ui_px(12.)).text_color(muted))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(summary_label),
                            )
                            .when(total_add > 0, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(ui_px(11.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(ok_col)
                                        .child(format!("+{total_add}")),
                                )
                            })
                            .when(total_del > 0, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(ui_px(11.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(err_col)
                                        .child(format!("-{total_del}")),
                                )
                            })
                            .child(
                                Icon::new(if show_diffs {
                                    LucideIconName::ChevronUp
                                } else {
                                    LucideIconName::ChevronDown
                                })
                                .size(ui_px(12.))
                                .text_color(muted),
                            ),
                    )
                    .child(
                        div().flex_shrink_0().child(
                            Button::new(("card-review-right", turn.id))
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::PanelRightOpen)
                                .label(crate::i18n::t("Review", "Revisar"))
                                .tooltip(crate::i18n::t(
                                    "Open code review panel on the right",
                                    "Abrir panel de code review a la derecha",
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_file_in_changes_panel(first_mod.clone(), cx);
                                })),
                        ),
                    ),
            )
            .when(show_diffs, |wrap| {
                let rows_col = v_flex()
                    .w_full()
                    .min_w_0()
                    .gap(ui_px(1.))
                    .children(turn.modified_files.iter().enumerate().map(|(mf_ix, mf)| {
                        let review_path = mf.path.clone();
                        let (f_add, f_del) = mf
                            .snippet
                            .as_deref()
                            .map(stats::count_diff_lines)
                            .unwrap_or((0, 0));
                        let file_name = Path::new(&mf.path)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| mf.path.clone());
                        let rel_path = super::subagent_panel::normalize_subagent_rel_path(
                            &mf.path,
                            &ws_root_norm,
                        );
                        let parent_dir = rel_path
                            .rsplit_once('/')
                            .map(|(dir, _)| compact_display_dir(dir))
                            .filter(|s| !s.is_empty());

                        h_flex()
                            .id(("open-diff-file", turn.id * 64 + mf_ix))
                            .w_full()
                            .min_w_0()
                            .px_2()
                            .py(ui_px(5.))
                            .rounded(crate::theme::radius::compact())
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .tooltip(|w, cx| {
                                make_wrapped_tooltip(
                                    crate::i18n::t(
                                        "Click to review this file in right panel",
                                        "Clic para revisar este archivo en el panel derecho",
                                    )
                                    .into(),
                                    w,
                                    cx,
                                )
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_file_in_changes_panel(Some(review_path.clone()), cx);
                            }))
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(file_name),
                                    )
                                    .when_some(parent_dir, |r, dir_s| {
                                        r.child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(ui_px(11.))
                                                .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                                .truncate()
                                                .child(dir_s),
                                        )
                                    }),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .when(f_add > 0, |r| {
                                        r.child(
                                            div()
                                                .text_size(ui_px(11.))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(ok_col)
                                                .child(format!("+{f_add}")),
                                        )
                                    })
                                    .when(f_del > 0, |r| {
                                        r.child(
                                            div()
                                                .text_size(ui_px(11.))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(err_col)
                                                .child(format!("-{f_del}")),
                                        )
                                    })
                                    .child(
                                        Icon::new(LucideIconName::ChevronRight)
                                            .size(ui_px(11.5))
                                            .text_color(gpui::Hsla { alpha: 0.55, ..muted }),
                                    ),
                            )
                    }));

                let card = v_flex()
                    .w_full()
                    .min_w_0()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(card_border)
                    .bg(card_bg);

                if modified_count > 7 {
                    wrap.child(
                        card.on_scroll_wheel(|_, _, cx| cx.stop_propagation()).child(
                            div()
                                .id(("mod-files-list", turn.id))
                                .w_full()
                                .max_h(ui_px(224.))
                                .overflow_y_scroll()
                                .px_1p5()
                                .py_1p5()
                                .child(rows_col),
                        ),
                    )
                } else {
                    wrap.child(
                        card.child(
                            div()
                                .id(("mod-files-list", turn.id))
                                .w_full()
                                .px_1p5()
                                .py_1p5()
                                .child(rows_col),
                        ),
                    )
                }
            })
    }
}
