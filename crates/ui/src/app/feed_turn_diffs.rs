//! Tarjetas de archivos modificados y diffs en línea dentro de un turno del asistente.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_feed_turn_diffs(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        thread: &ChatThread,
        turn: &ChatTurn,
        modified_count: usize,
        show_diffs: bool,
        is_dark: bool,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let col = v_flex().w_full().min_w_0();
        let fg = cx.theme().foreground;
                                    let count_diff = |sn: &str| -> (usize, usize) {
                                        let mut add = 0usize;
                                        let mut del = 0usize;
                                        for l in sn.lines() {
                                            if l.starts_with('+') && !l.starts_with("+++") {
                                                add += 1;
                                            } else if l.starts_with('-') && !l.starts_with("---") {
                                                del += 1;
                                            }
                                        }
                                        (add, del)
                                    };
                                    let last_snip_len = turn
                                        .modified_files
                                        .last()
                                        .and_then(|mf| mf.snippet.as_ref().map(String::len))
                                        .unwrap_or(0);
                                    let (total_add, total_del) = {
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
                                            let computed = turn.modified_files.iter().fold(
                                                (0usize, 0usize),
                                                |(a, d), mf| {
                                                    let (fa, fd) = mf
                                                        .snippet
                                                        .as_deref()
                                                        .map(count_diff)
                                                        .unwrap_or((0, 0));
                                                    (a + fa, d + fd)
                                                },
                                            );
                                            let mut map = cell.borrow_mut();
                                            if map.len() >= 256 {
                                                map.clear();
                                            }
                                            map.insert(key, computed);
                                            computed
                                        })
                                    };
                                    let pal = crate::theme::current_palette();
                                    let card_border = pal.border;
                                    let row_divider = pal.hairline;
                                    let row_hover = pal.row_hover;
                                    let count_bg = pal.pill_active_bg;
                                    let ok_col = pal.ok;
                                    let err_col = pal.err;
                                    let ws_root_for_open = thread.working_dir.clone();
                                    let ws_root_norm = ws_root_for_open
                                        .to_string_lossy()
                                        .replace('\\', "/")
                                        .trim_start_matches("//?/")
                                        .trim_end_matches('/')
                                        .to_string();
                                    // Always render Modified Files inside the collapsible dropdown
                                    // (collapsed by default) so both 1-file and multi-file turns
                                    // can be expanded and collapsed cleanly.
                                    let _ = (&ws_root_for_open, row_divider, is_dark);
                                    col.child(
                                        v_flex()
                                            .w_full()
                                            .flex_shrink_0()
                                            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                            .border_1()
                                            .border_color(card_border)
                                            .overflow_hidden()
                                            .child(
                                                h_flex()
                                                    .w_full()
                                                    .px_3()
                                                    .py_1p5()
                                                    .rounded_tl(crate::theme::radius::surface_inner())
                                                    .rounded_tr(crate::theme::radius::surface_inner())
                                                    .when(!show_diffs, |h| h.rounded_bl(crate::theme::radius::surface_inner()).rounded_br(crate::theme::radius::surface_inner()))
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
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                if let Some(th) = this
                                                                    .threads
                                                                    .iter_mut()
                                                                    .find(|t| t.id == thread_id)
                                                                    && let Some(tu) = th.turns.get_mut(turn_ix)
                                                                {
                                                                    tu.show_diffs = !tu.show_diffs;
                                                                }
                                                                cx.notify();
                                                            }))
                                                            .child(
                                                                Icon::new(if show_diffs {
                                                                    LucideIconName::ChevronDown
                                                                } else {
                                                                    LucideIconName::ChevronRight
                                                                })
                                                                .size(ui_px(12.))
                                                                .text_color(muted),
                                                            )
                                                            .child(
                                                                Icon::new(LucideIconName::FileText)
                                                                    .size(ui_px(12.5))
                                                                    .text_color(muted),
                                                            )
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
                                                            .items_center()
                                                            .gap_1()
                                                            .child({
                                                                let first_mod = turn.modified_files.first().map(|f| f.path.clone());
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
                                                                    }))
                                                            })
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
                                                                        if let Some(th) = this
                                                                            .threads
                                                                            .iter()
                                                                            .find(|t| t.id == thread_id)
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
                                                            ),
                                                    ),
                                            )
                                            .when(show_diffs, |card| {
                                                card.child(
                                                div()
                                                    .id(("mod-files-list", turn.id))
                                                    .w_full()
                                                    .child(
                                                        v_flex()
                                                            .w_full()
                                                            .children(turn.modified_files.iter().enumerate().map(|(mf_ix, mf)| {
                                                                let single_diff = match &mf.snippet {
                                                                    Some(sn) => format!("=== {} ===\n{sn}", mf.path),
                                                                    None => mf.path.clone(),
                                                                };
                                                                let review_path = mf.path.clone();
                                                                let (f_add, f_del) = mf.snippet.as_deref().map(count_diff).unwrap_or((0, 0));
                                                                let p_obj = Path::new(&mf.path);
                                                                let file_name = p_obj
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
                                                        let is_last_row = mf_ix + 1 == modified_count;
                                                        let has_snippet = mf.snippet.is_some();
                                                        let _ = &ws_root_for_open;
                                                        v_flex()
                                                            .w_full()
                                                            .border_t_1()
                                                            .border_color(row_divider)
                                                            .child(
                                                                h_flex()
                                                                    .w_full()
                                                                    .px_3()
                                                                    .py_1p5()
                                                                    .when(is_last_row && !has_snippet, |r| {
                                                                        r.rounded_bl(crate::theme::radius::surface_inner()).rounded_br(crate::theme::radius::surface_inner())
                                                                    })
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
                                                                            .gap_2()
                                                                            .cursor_pointer()
                                                                            .tooltip(|window, cx| {
                                                                                make_wrapped_tooltip(
                                                                                    crate::i18n::t(
                                                                                        "Click to review this file in right panel",
                                                                                        "Clic para revisar este archivo en el panel derecho",
                                                                                    )
                                                                                    .into(),
                                                                                    window,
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
                                                                                    .text_color(cx.theme().foreground)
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
                                                                                        .text_size(ui_px(10.5))
                                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                                        .text_color(ok_col)
                                                                                        .child(format!("+{f_add}")),
                                                                                )
                                                                            })
                                                                            .when(f_del > 0, |r| {
                                                                                r.child(
                                                                                    div()
                                                                                        .text_size(ui_px(10.5))
                                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                                        .text_color(err_col)
                                                                                        .child(format!("-{f_del}")),
                                                                                )
                                                                            })
                                                                            .child(
                                                                                Clipboard::new(("copy-diff-file", turn.id * 64 + mf_ix))
                                                                                    .xsmall()
                                                                                    .tooltip(crate::i18n::t(
                                                                                        "Copy change or path for this file",
                                                                                        "Copiar cambio o ruta de este archivo",
                                                                                    ))
                                                                                    .value(single_diff),
                                                                            ),
                                                                    ),
                                                            )
                                                            .when_some(mf.snippet.clone(), |bx, snip| {
                                                                let tint_a = if pal.high_contrast { 0.16 } else { 0.11 };
                                                                let bar_a = if pal.high_contrast { 0.90 } else { 0.72 };
                                                                bx.child(
                                                                    div()
                                                                        .id(("diff-snip-scroll", turn.id * 64 + mf_ix))
                                                                        .w_full()
                                                                        .max_h(ui_px(220.))
                                                                        .overflow_y_scroll()
                                                                        .when(is_last_row, |s| {
                                                                            s.rounded_bl(crate::theme::radius::surface_inner()).rounded_br(crate::theme::radius::surface_inner())
                                                                        })
                                                                        .border_t_1()
                                                                        .border_color(row_divider)
                                                                        .py_1()
                                                                        .font_family(crate::theme::MONO_FONT)
                                                                        .text_size(ui_px(11.))
                                                                        .child(
                                                                            v_flex()
                                                                                .w_full()
                                                                                .children(snip.lines().map(|ln| {
                                                                                    let is_add = ln.starts_with('+') && !ln.starts_with("+++");
                                                                                    let is_del = ln.starts_with('-') && !ln.starts_with("---");
                                                                                    let is_hunk = ln.starts_with("@@");
                                                                                    let (clr, row_bg, left_bar) = if is_add {
                                                                                        (pal.ok, crate::theme::rgba_with_alpha(pal.ok_hex, tint_a), crate::theme::rgba_with_alpha(pal.ok_hex, bar_a))
                                                                                    } else if is_del {
                                                                                        (pal.err, crate::theme::rgba_with_alpha(pal.err_hex, tint_a), crate::theme::rgba_with_alpha(pal.err_hex, bar_a))
                                                                                    } else if is_hunk {
                                                                                        (pal.sel, crate::theme::rgba_with_alpha(pal.sel_hex, tint_a), crate::theme::rgba_with_alpha(pal.sel_hex, bar_a))
                                                                                    } else {
                                                                                        (pal.fg, rgba(0x00000000), rgba(0x00000000))
                                                                                    };
                                                                                    div()
                                                                                        .w_full()
                                                                                        .px_2()
                                                                                        .py(ui_px(1.))
                                                                                        .bg(row_bg)
                                                                                        .border_l_2()
                                                                                        .border_color(left_bar)
                                                                                        .text_color(clr)
                                                                                        .whitespace_normal()
                                                                                        .child(ln.to_string())
                                                                                })),
                                                                        ),
                                                                )
                                                            })
                                                    }))
                                                    ),
                                                )
                                            }),
                                    )
    }
}
