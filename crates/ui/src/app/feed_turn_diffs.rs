//! Tarjeta pulida de Archivos modificados (chevron a la derecha, solo lista; diffs vía Revisar).

use crate::readability::ui_px;
use super::*;

fn count_diff_lines(sn: &str) -> (usize, usize) {
    let mut add = 0usize;
    let mut del = 0usize;
    for line in sn.lines() {
        if line.starts_with('+') && !line.starts_with("+++") {
            add += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            del += 1;
        }
    }
    (add, del)
}

fn cached_turn_diff_totals(turn: &ChatTurn, modified_count: usize) -> (usize, usize) {
    let last_snip_len = turn
        .modified_files
        .last()
        .and_then(|mf| mf.snippet.as_ref().map(String::len))
        .unwrap_or(0);
    let key = (turn.id, modified_count, last_snip_len);
    thread_local! {
        static DIFF_TOTALS_CACHE: std::cell::RefCell<
            HashMap<(usize, usize, usize), (usize, usize)>,
        > = std::cell::RefCell::new(HashMap::new());
    }
    DIFF_TOTALS_CACHE.with(|cell| {
        if let Some(&cached) = cell.borrow().get(&key) {
            return cached;
        }
        let computed = turn.modified_files.iter().fold((0usize, 0usize), |(a, d), mf| {
            let (fa, fd) = mf.snippet.as_deref().map(count_diff_lines).unwrap_or((0, 0));
            (a + fa, d + fd)
        });
        let mut map = cell.borrow_mut();
        if map.len() >= 256 {
            map.clear();
        }
        map.insert(key, computed);
        computed
    })
}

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
        let (total_add, total_del) = cached_turn_diff_totals(turn, modified_count);

        let card_border = pal.border;
        let row_divider = pal.hairline;
        let row_hover = pal.row_hover;
        let count_bg = pal.pill_active_bg;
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
            .min_w_0()
            .flex_shrink_0()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .border_1()
            .border_color(card_border)
            .child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_1p5()
                    .rounded_tl(crate::theme::radius::surface_inner())
                    .rounded_tr(crate::theme::radius::surface_inner())
                    .when(!show_diffs, |h| {
                        h.rounded_bl(crate::theme::radius::surface_inner())
                            .rounded_br(crate::theme::radius::surface_inner())
                    })
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        h_flex()
                            .id(("toggle-mod-files-dd", turn.id))
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .cursor_pointer()
                            .tooltip(move |w, cx| make_wrapped_tooltip(toggle_tip.into(), w, cx))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id)
                                    && let Some(tu) = th.turns.get_mut(turn_ix)
                                {
                                    tu.show_diffs = !tu.show_diffs;
                                }
                                cx.notify();
                            }))
                            .child(Icon::new(LucideIconName::FileText).size(ui_px(12.5)).text_color(muted))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(crate::i18n::t("Modified files", "Archivos modificados")),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py(ui_px(0.5))
                                    .rounded_full()
                                    .bg(count_bg)
                                    .text_size(ui_px(10.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(modified_count.to_string()),
                            )
                            .when(total_add > 0, |r| {
                                r.child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(ok_col)
                                        .child(format!("+{total_add}")),
                                )
                            })
                            .when(total_del > 0, |r| {
                                r.child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(err_col)
                                        .child(format!("-{total_del}")),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(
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
                            )
                            .child(
                                Button::new(("copy-diffs-all", turn.id))
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Copy)
                                    .tooltip(crate::i18n::t(
                                        "Copy changes report",
                                        "Copiar reporte de cambios",
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(th) =
                                            this.threads.iter().find(|t| t.id == thread_id)
                                            && let Some(tu) = th.turns.get(turn_ix)
                                        {
                                            let report = tu
                                                .modified_files
                                                .iter()
                                                .map(|mf| match &mf.snippet {
                                                    Some(sn) => format!("=== {} ===\n{sn}", mf.path),
                                                    None => mf.path.clone(),
                                                })
                                                .collect::<Vec<_>>()
                                                .join("\n\n");
                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(report));
                                        }
                                    })),
                            )
                            .child(
                                Button::new(("toggle-mod-files-chev", turn.id))
                                    .xsmall()
                                    .ghost()
                                    .icon(if show_diffs {
                                        LucideIconName::ChevronUp
                                    } else {
                                        LucideIconName::ChevronDown
                                    })
                                    .tooltip(toggle_tip)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(th) =
                                            this.threads.iter_mut().find(|t| t.id == thread_id)
                                            && let Some(tu) = th.turns.get_mut(turn_ix)
                                        {
                                            tu.show_diffs = !tu.show_diffs;
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .when(show_diffs, |card| {
                card.child(
                    v_flex()
                        .id(("mod-files-list", turn.id))
                        .w_full()
                        .border_t_1()
                        .border_color(row_divider)
                        .px_1p5()
                        .py_1p5()
                        .gap(ui_px(2.))
                        .children(turn.modified_files.iter().enumerate().map(|(mf_ix, mf)| {
                            let review_path = mf.path.clone();
                            let row_review_path = mf.path.clone();
                            let (f_add, f_del) = mf.snippet.as_deref().map(count_diff_lines).unwrap_or((0, 0));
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
                                .w_full()
                                .px_2()
                                .py(ui_px(5.))
                                .rounded(crate::theme::radius::compact())
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .hover(move |s| s.bg(row_hover))
                                .child(
                                    h_flex()
                                        .id(("open-diff-file", turn.id * 64 + mf_ix))
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_1p5()
                                        .cursor_pointer()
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
                                            Icon::new(LucideIconName::FileText)
                                                .size(ui_px(12.))
                                                .text_color(gpui::Hsla { alpha: 0.65, ..muted }),
                                        )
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
                                        .gap_2()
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
                                            Button::new(("row-review-file", turn.id * 64 + mf_ix))
                                                .xsmall()
                                                .ghost()
                                                .label(crate::i18n::t("Review", "Revisar"))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.open_file_in_changes_panel(Some(row_review_path.clone()), cx);
                                                })),
                                        ),
                                )
                        })),
                )
            })
    }
}
