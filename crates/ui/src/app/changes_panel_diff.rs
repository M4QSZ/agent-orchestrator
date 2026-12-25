//! Cuerpo del visor de diffs (vista unificada y lado a lado) con syntax highlighting multi-lenguaje.

use crate::readability::ui_px;
use super::*;
use orchestrator_runtime::code_intel::{
    HighlightSpan, HighlightState, TokenKind, highlight_code_line_stateful,
};

#[inline]
fn strip_diff_sigil(raw_line: &str, kind: u8) -> (&'static str, &str) {
    match raw_line.chars().next() {
        Some('+') if kind == 1 => ("+", &raw_line[1..]),
        Some('-') if kind == 2 => ("-", &raw_line[1..]),
        Some(' ') if kind == 0 => (" ", &raw_line[1..]),
        _ => ("", raw_line),
    }
}

struct CachedUnifiedHighlights {
    key: u64,
    spans: std::sync::Arc<Vec<Vec<HighlightSpan>>>,
}

struct CachedSplitHighlights {
    key: u64,
    spans: std::sync::Arc<Vec<(Option<Vec<HighlightSpan>>, Option<Vec<HighlightSpan>>)>>,
}

thread_local! {
    static DIFF_UNIFIED_HL_CACHE: std::cell::RefCell<Option<CachedUnifiedHighlights>> =
        const { std::cell::RefCell::new(None) };
    static DIFF_SPLIT_HL_CACHE: std::cell::RefCell<Option<CachedSplitHighlights>> =
        const { std::cell::RefCell::new(None) };
}

fn diff_lines_cache_key(file_path: &str, lines: &[ParsedDiffLine]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix_bytes = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    let mix_u64 = |h: &mut u64, v: u64| mix_bytes(h, &v.to_le_bytes());
    mix_bytes(&mut h, file_path.as_bytes());
    mix_u64(&mut h, lines.len() as u64);
    for pl in lines {
        mix_bytes(&mut h, &[pl.kind]);
        mix_u64(&mut h, pl.line_no.unwrap_or(usize::MAX) as u64);
        mix_u64(&mut h, pl.text.len() as u64);
        mix_bytes(&mut h, pl.text.as_bytes());
    }
    h
}

fn cached_unified_diff_highlights(
    file_path: &str,
    all_lines: &[ParsedDiffLine],
) -> std::sync::Arc<Vec<Vec<HighlightSpan>>> {
    let key = diff_lines_cache_key(file_path, all_lines);
    if let Some(hit) = DIFF_UNIFIED_HL_CACHE.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|c| c.key == key && c.spans.len() == all_lines.len())
            .map(|c| std::sync::Arc::clone(&c.spans))
    }) {
        return hit;
    }
    let mut hl_old = HighlightState::Normal;
    let mut hl_new = HighlightState::Normal;
    let mut out = Vec::with_capacity(all_lines.len());
    for pl in all_lines {
        if pl.kind == 3 {
            hl_old = HighlightState::Normal;
            hl_new = HighlightState::Normal;
            out.push(Vec::new());
            continue;
        }
        let hl_state = match pl.kind {
            2 => &mut hl_old,
            1 => &mut hl_new,
            _ => {
                hl_old = hl_new;
                &mut hl_new
            }
        };
        let (_, code_body) = strip_diff_sigil(&pl.text, pl.kind);
        out.push(highlight_code_line_stateful(file_path, code_body, hl_state));
    }
    let spans = std::sync::Arc::new(out);
    DIFF_UNIFIED_HL_CACHE.with(|cell| {
        *cell.borrow_mut() = Some(CachedUnifiedHighlights {
            key,
            spans: std::sync::Arc::clone(&spans),
        });
    });
    spans
}

fn cached_split_diff_highlights(
    file_path: &str,
    all_lines: &[ParsedDiffLine],
    pairs: &[(Option<(Option<usize>, String, u8)>, Option<(Option<usize>, String, u8)>)],
) -> std::sync::Arc<Vec<(Option<Vec<HighlightSpan>>, Option<Vec<HighlightSpan>>)>> {
    let key = diff_lines_cache_key(file_path, all_lines);
    if let Some(hit) = DIFF_SPLIT_HL_CACHE.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|c| c.key == key && c.spans.len() == pairs.len())
            .map(|c| std::sync::Arc::clone(&c.spans))
    }) {
        return hit;
    }
    let mut hl_left = HighlightState::Normal;
    let mut hl_right = HighlightState::Normal;
    let mut out = Vec::with_capacity(pairs.len());
    for (left, right) in pairs {
        if left.as_ref().is_some_and(|(_, _, k)| *k == 3) {
            hl_left = HighlightState::Normal;
            hl_right = HighlightState::Normal;
            out.push((None, None));
            continue;
        }
        let l_spans = left.as_ref().map(|(_, t, k)| {
            let (_, code_body) = strip_diff_sigil(t, *k);
            highlight_code_line_stateful(file_path, code_body, &mut hl_left)
        });
        let r_spans = right.as_ref().map(|(_, t, k)| {
            let (_, code_body) = strip_diff_sigil(t, *k);
            highlight_code_line_stateful(file_path, code_body, &mut hl_right)
        });
        out.push((l_spans, r_spans));
    }
    let spans = std::sync::Arc::new(out);
    DIFF_SPLIT_HL_CACHE.with(|cell| {
        *cell.borrow_mut() = Some(CachedSplitHighlights {
            key,
            spans: std::sync::Arc::clone(&spans),
        });
    });
    spans
}

fn render_syntax_diff_line_cached(
    raw_line: &str,
    kind: u8,
    spans: &[HighlightSpan],
    is_dark: bool,
    high_contrast: bool,
    add_col: gpui::Hsla,
    del_col: gpui::Hsla,
    hunk_col: gpui::Hsla,
    base_fg: gpui::Hsla,
    muted: gpui::Hsla,
    font_px: f32,
) -> gpui::AnyElement {
    if kind == 3 {
        return div()
            .flex_1()
            .min_w_0()
            .font_family(crate::theme::MONO_FONT)
            .text_size(ui_px(font_px))
            .text_color(hunk_col)
            .whitespace_normal()
            .child(raw_line.to_string())
            .into_any_element();
    }
    let (sigil, _) = strip_diff_sigil(raw_line, kind);
    let sigil_col = match kind {
        1 => add_col,
        2 => del_col,
        _ => muted,
    };
    let pal = crate::theme::current_palette();
    let token_color = |tk: TokenKind| -> gpui::Hsla {
        if pal.monochrome {
            return match tk {
                TokenKind::Keyword | TokenKind::Macro => base_fg,
                TokenKind::Plain => if high_contrast { base_fg } else { gpui::Hsla { alpha: 0.92, ..base_fg } },
                TokenKind::Type | TokenKind::Function => if high_contrast { base_fg } else { gpui::Hsla { alpha: 0.86, ..base_fg } },
                TokenKind::String | TokenKind::Number => gpui::Hsla { alpha: if high_contrast { 0.94 } else { 0.78 }, ..base_fg },
                TokenKind::Comment | TokenKind::Operator => muted,
            };
        }
        if high_contrast {
            return match tk {
                TokenKind::Plain => base_fg,
                TokenKind::Keyword => gpui::rgb_to_hsla(if is_dark { rgb(0xd8b4fe) } else { rgb(0x581c87) }),
                TokenKind::Type => gpui::rgb_to_hsla(if is_dark { rgb(0x7dd3fc) } else { rgb(0x004a77) }),
                TokenKind::Function => gpui::rgb_to_hsla(if is_dark { rgb(0x93c5fd) } else { rgb(0x1e3a8a) }),
                TokenKind::String => gpui::rgb_to_hsla(if is_dark { rgb(0xbbf7d0) } else { rgb(0x14532d) }),
                TokenKind::Number => gpui::rgb_to_hsla(if is_dark { rgb(0xfed7aa) } else { rgb(0x7c2d12) }),
                TokenKind::Comment => muted,
                TokenKind::Macro => gpui::rgb_to_hsla(if is_dark { rgb(0xf9a8d4) } else { rgb(0x831843) }),
                TokenKind::Operator => gpui::rgb_to_hsla(if is_dark { rgb(0xcbd5e1) } else { rgb(0x1e293b) }),
            };
        }
        match tk {
            TokenKind::Plain => gpui::Hsla { alpha: 0.90, ..base_fg },
            TokenKind::Keyword => gpui::rgb_to_hsla(if is_dark { rgb(0xc084fc) } else { rgb(0x7e22ce) }),
            TokenKind::Type => gpui::rgb_to_hsla(if is_dark { rgb(0x38bdf8) } else { rgb(0x0369a1) }),
            TokenKind::Function => gpui::rgb_to_hsla(if is_dark { rgb(0x60a5fa) } else { rgb(0x1d4ed8) }),
            TokenKind::String => gpui::rgb_to_hsla(if is_dark { rgb(0x86efac) } else { rgb(0x15803d) }),
            TokenKind::Number => gpui::rgb_to_hsla(if is_dark { rgb(0xfdba74) } else { rgb(0xc2410c) }),
            TokenKind::Comment => muted,
            TokenKind::Macro => gpui::rgb_to_hsla(if is_dark { rgb(0xf472b6) } else { rgb(0xbe185d) }),
            TokenKind::Operator => gpui::rgb_to_hsla(if is_dark { rgb(0x94a3b8) } else { rgb(0x475569) }),
        }
    };
    let mut full_text = String::with_capacity(raw_line.len());
    let mut highlights: Vec<(std::ops::Range<usize>, gpui::HighlightStyle)> =
        Vec::with_capacity(spans.len());
    for sp in spans {
        let start = full_text.len();
        full_text.push_str(&sp.text);
        let end = full_text.len();
        if end > start {
            highlights.push((
                start..end,
                gpui::HighlightStyle {
                    color: Some(token_color(sp.kind)),
                    ..Default::default()
                },
            ));
        }
    }
    if full_text.is_empty() {
        full_text.push(' ');
    }
    h_flex()
        .flex_1()
        .min_w_0()
        .items_start()
        .font_family(crate::theme::MONO_FONT)
        .text_size(ui_px(font_px))
        .when(!sigil.is_empty(), |r| {
            r.child(
                div()
                    .flex_shrink_0()
                    .w(ui_px(10.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(sigil_col)
                    .child(sigil),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .child(gpui::StyledText::new(full_text).with_highlights(highlights)),
        )
        .into_any_element()
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_selected_diff_lines(
        &self,
        sel_for_lines: String,
        sel_for_more: String,
        ws_for_sel: PathBuf,
        active_target: Option<(String, usize, String)>,
        file_loading: bool,
        truncated: bool,
        is_dark: bool,
        muted: gpui::Hsla,
        border: gpui::Hsla,
        card_bg: gpui::Rgba,
        add_col: gpui::Hsla,
        del_col: gpui::Hsla,
        hunk_col: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let _ = border;
        let hc_mode = self.theme_high_contrast;
        let pal = crate::theme::current_palette();
        let base_fg = cx.theme().foreground;
        let row_tint_a = if hc_mode { 0.16 } else if is_dark { 0.11 } else { 0.09 };
        let add_row_bg = crate::theme::rgba_with_alpha(pal.ok_hex, row_tint_a);
        let del_row_bg = crate::theme::rgba_with_alpha(pal.err_hex, row_tint_a);
        let comment_count = self.diff_line_comments.len();
        let mut line_comment_counts: HashMap<usize, usize> = HashMap::new();
        for (cf, cl, _) in &self.diff_line_comments {
            if cf == &sel_for_lines {
                *line_comment_counts.entry(*cl).or_insert(0) += 1;
            }
        }
        v_flex()
            .w_full()
            .gap_0p5()
                                    .when(file_loading, |box_v| {
                                        box_v.child(div().py_2().text_xs().text_color(muted).child(crate::i18n::t("Loading file diff…", "Cargando diff del archivo…")))
                                    })
                                    .when(!file_loading && !self.diff_split_view, |box_v| {
                                        let all_lines = &self.diff_selected_lines;
                                        let unified_spans = cached_unified_diff_highlights(&sel_for_lines, all_lines);
                                        box_v.children(all_lines.iter().enumerate().map(|(l_ix, pl)| {
                                            let line_no = pl.line_no;
                                            let row_bg = match pl.kind {
                                                1 => Some(add_row_bg),
                                                2 => Some(del_row_bg),
                                                _ => None,
                                            };
                                            let fname = sel_for_lines.clone();
                                            let snip = pl.text.clone();
                                            let is_hunk = pl.kind == 3 && pl.text.trim_start().starts_with("@@");
                                            let is_targeted = line_no.is_some()
                                                && active_target
                                                    .as_ref()
                                                    .is_some_and(|(f, ln, _)| f == &fname && Some(*ln) == line_no);
                                            let line_note_count = line_no
                                                .and_then(|ln| line_comment_counts.get(&ln).copied())
                                                .unwrap_or(0);
                                            let spans = unified_spans
                                                .get(l_ix)
                                                .map(Vec::as_slice)
                                                .unwrap_or(&[]);
                                            h_flex()
                                                .id(("diff-line-row", l_ix))
                                                .w_full()
                                                .items_center()
                                                .gap_1()
                                                .px_1()
                                                .rounded(crate::theme::radius::micro())
                                                .when_some(row_bg, |r, bg| r.bg(bg))
                                                .when(line_no.is_some(), |r| {
                                                    r.cursor_pointer().hover(|s| s.bg(card_bg))
                                                })
                                                .when(is_targeted, |r| r.bg(cx.theme().accent))
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    if let Some(ln) = line_no {
                                                        this.diff_comment_target = Some((fname.clone(), ln, snip.clone()));
                                                        this.diff_comment_input.update(cx, |i, cx| {
                                                            i.set_value("", window, cx);
                                                            i.focus(window, cx);
                                                        });
                                                        cx.notify();
                                                    }
                                                }))
                                                .child(
                                                    div()
                                                        .w(ui_px(28.))
                                                        .flex_shrink_0()
                                                        .font_family(crate::theme::MONO_FONT)
                                                        .text_size(ui_px(9.5))
                                                        .text_color(muted)
                                                        .child(line_no.map(|n| format!("{n}")).unwrap_or_default()),
                                                )
                                                .child(render_syntax_diff_line_cached(
                                                    &pl.text,
                                                    pl.kind,
                                                    spans,
                                                    is_dark,
                                                    hc_mode,
                                                    add_col,
                                                    del_col,
                                                    hunk_col,
                                                    base_fg,
                                                    muted,
                                                    10.5,
                                                ))
                                                .when(line_note_count > 0, |row| {
                                                    row.child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .px_1()
                                                            .rounded(crate::theme::radius::micro())
                                                            .bg(cx.theme().primary)
                                                            .text_size(ui_px(9.))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(cx.theme().primary_foreground)
                                                            .child(format!("{}×{line_note_count}", crate::i18n::t("note", "nota"))),
                                                    )
                                                })
                                                .when(is_hunk, |row| {
                                                    let h_file = sel_for_lines.clone();
                                                    let h_root = ws_for_sel.clone();
                                                    row.child(
                                                        Button::new(("diff-discard-hunk", l_ix))
                                                            .xsmall()
                                                            .ghost()
                                                            .label(crate::i18n::t("Discard hunk", "Descartar bloque"))
                                                            .tooltip(crate::i18n::t(
                                                                "Revert only this hunk (git apply -R) without touching the rest of the file",
                                                                "Revertir solo este hunk (git apply -R) sin tocar el resto del archivo",
                                                            ))
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                let Some(hdr) = this
                                                                    .diff_selected_lines
                                                                    .get(l_ix)
                                                                    .map(|p| p.text.clone())
                                                                else {
                                                                    return;
                                                                };
                                                                let body: Vec<String> = this
                                                                    .diff_selected_lines
                                                                    .get(l_ix + 1..)
                                                                    .unwrap_or(&[])
                                                                    .iter()
                                                                    .take_while(|x| x.kind != 3 && !x.text.starts_with("diff --git "))
                                                                    .map(|x| x.text.clone())
                                                                    .collect();
                                                                let f = h_file.clone();
                                                                let root = h_root.clone();
                                                                this.diff_status_note = Some(crate::i18n::t("Discarding hunk…", "Descartando bloque…").into());
                                                                cx.notify();
                                                                cx.spawn(async move |weak, cx| {
                                                                    let res = cx
                                                                        .background_executor()
                                                                        .spawn(async move {
                                                                            orchestrator_runtime::worktree::discard_diff_hunk(&root, &f, &hdr, &body)
                                                                        })
                                                                        .await;
                                                                    let _ = weak.update(cx, |this, cx| {
                                                                        match res {
                                                                            Ok(()) => {
                                                                                this.diff_status_note = Some(crate::i18n::t("Hunk discarded.", "Bloque descartado.").into());
                                                                                let mk = this
                                                                                    .active_thread_mut()
                                                                                    .map(|t| format!("{} · {}", kind_short(t.last_kind), t.last_model_label))
                                                                                    .unwrap_or_else(|| "unknown".into());
                                                                                let rej_ev = orchestrator_runtime::telemetry::TelemetryEvent::DiffFeedback {
                                                                                    ts_utc: chrono::Utc::now().timestamp(),
                                                                                    model_key: mk,
                                                                                    accepted: false,
                                                                                    hunks: 1,
                                                                                };
                                                                                this.telemetry_events.push(rej_ev.clone());
                                                                                std::thread::spawn(move || orchestrator_runtime::telemetry::append_event(&rej_ev));
                                                                                this.refresh_changes_diff(cx);
                                                                            }
                                                                            Err(e) => {
                                                                                this.diff_status_note = Some(format!(
                                                                                    "{}: {e}",
                                                                                    crate::i18n::t("Could not discard hunk", "No se pudo descartar bloque")
                                                                                ));
                                                                                cx.notify();
                                                                            }
                                                                        }
                                                                    });
                                                                })
                                                                .detach();
                                                            })),
                                                    )
                                                })
                                        }))
                                    })
                                    .when(!file_loading && self.diff_split_view, |box_v| {
                                        // Pair adjacent deletions (left) and additions (right) into side-by-side rows.
                                        let mut pairs: Vec<(Option<(Option<usize>, String, u8)>, Option<(Option<usize>, String, u8)>)> = Vec::new();
                                        let lines_ref = &self.diff_selected_lines;
                                        let mut i = 0usize;
                                        while i < lines_ref.len() {
                                            if lines_ref[i].kind == 2 {
                                                let del_start = i;
                                                while i < lines_ref.len() && lines_ref[i].kind == 2 {
                                                    i += 1;
                                                }
                                                let add_start = i;
                                                while i < lines_ref.len() && lines_ref[i].kind == 1 {
                                                    i += 1;
                                                }
                                                let dels = &lines_ref[del_start..add_start];
                                                let adds = &lines_ref[add_start..i];
                                                let n = dels.len().max(adds.len());
                                                for k in 0..n {
                                                    let l = dels.get(k).map(|p| (p.line_no, p.text.clone(), p.kind));
                                                    let r = adds.get(k).map(|p| (p.line_no, p.text.clone(), p.kind));
                                                    pairs.push((l, r));
                                                }
                                            } else if lines_ref[i].kind == 1 {
                                                let p = &lines_ref[i];
                                                pairs.push((None, Some((p.line_no, p.text.clone(), p.kind))));
                                                i += 1;
                                            } else {
                                                let p = &lines_ref[i];
                                                let cell = Some((p.line_no, p.text.clone(), p.kind));
                                                pairs.push((cell.clone(), cell));
                                                i += 1;
                                            }
                                        }
                                        let del_bg = del_row_bg;
                                        let add_bg = add_row_bg;
                                        let split_spans = cached_split_diff_highlights(&sel_for_lines, lines_ref, &pairs);
                                        box_v.children(pairs.into_iter().enumerate().map(|(p_ix, (left, right))| {
                                            let is_hunk = left.as_ref().is_some_and(|(_, _, k)| *k == 3);
                                            if is_hunk {
                                                let txt = left.map(|(_, t, _)| t).unwrap_or_default();
                                                return div()
                                                    .w_full()
                                                    .px_1()
                                                    .py(ui_px(1.))
                                                    .font_family(crate::theme::MONO_FONT)
                                                    .text_size(ui_px(10.))
                                                    .text_color(hunk_col)
                                                    .child(txt)
                                                    .into_any_element();
                                            }
                                            let (l_spans, r_spans) = split_spans
                                                .get(p_ix)
                                                .map(|(l, r)| (l.as_deref().unwrap_or(&[]), r.as_deref().unwrap_or(&[])))
                                                .unwrap_or((&[], &[]));
                                            let r_ln = right.as_ref().and_then(|(ln, _, _)| *ln);
                                            let r_txt = right.as_ref().map(|(_, t, _)| t.clone()).unwrap_or_default();
                                            let fname = sel_for_lines.clone();
                                            h_flex()
                                                .id(("diff-split-row", p_ix))
                                                .w_full()
                                                .gap_1()
                                                .items_stretch()
                                                .when(r_ln.is_some(), |r| r.cursor_pointer())
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    if let Some(ln) = r_ln {
                                                        this.diff_comment_target = Some((fname.clone(), ln, r_txt.clone()));
                                                        this.diff_comment_input.update(cx, |i, cx| {
                                                            i.set_value("", window, cx);
                                                            i.focus(window, cx);
                                                        });
                                                        cx.notify();
                                                    }
                                                }))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .px_1()
                                                        .rounded(crate::theme::radius::micro())
                                                        .when(left.as_ref().is_some_and(|(_, _, k)| *k == 2), |d| d.bg(del_bg))
                                                .child(match left {
                                                    Some((_, t, k)) => render_syntax_diff_line_cached(&t, k, l_spans, is_dark, hc_mode, add_col, del_col, hunk_col, base_fg, muted, 10.0),
                                                    None => div().into_any_element(),
                                                }),
                                        )
                                        .child(div().w(px(1.)).bg(border))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .px_1()
                                                .rounded(crate::theme::radius::micro())
                                                .when(right.as_ref().is_some_and(|(_, _, k)| *k == 1), |d| d.bg(add_bg))
                                                .child(match right {
                                                    Some((_, t, k)) => render_syntax_diff_line_cached(&t, k, r_spans, is_dark, hc_mode, add_col, del_col, hunk_col, base_fg, muted, 10.0),
                                                    None => div().into_any_element(),
                                                }),
                                                )
                                                .into_any_element()
                                        }))
                                    })
                                    .when_some(self.diff_comment_target.clone(), |box_v, (t_file, t_line, _)| {
                                        let f_save = t_file.clone();
                                        let f_quote = t_file.clone();
                                        box_v.child(
                                            v_flex()
                                                .mt_2()
                                                .p_2()
                                                .gap_1p5()
                                                .rounded(crate::theme::radius::control())
                                                .border_1()
                                                .border_color(cx.theme().primary)
                                                .bg(crate::theme::current_palette().glass_card_bg())
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .child(format!("{}: {t_file}:L{t_line}", crate::i18n::t("Anchored line", "Línea anclada"))),
                                                )
                                                .child(Input::new(&self.diff_comment_input).small())
                                                .child(
                                                    h_flex()
                                                        .gap_1()
                                                        .justify_end()
                                                        .child(
                                                            Button::new("diff-quote-range-btn")
                                                                .xsmall()
                                                                .outline()
                                                                .label(crate::i18n::t("Cite ±5L", "Citar ±5L"))
                                                                .tooltip(crate::i18n::t(
                                                                    "Attach exact range with hash to composer",
                                                                    "Adjuntar rango exacto con hash al composer",
                                                                ))
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    let start = t_line.saturating_sub(5).max(1);
                                                                    let end = t_line.saturating_add(5);
                                                                    let spec = format!("{f_quote}:L{start}-L{end}");
                                                                    this.add_code_quote(&spec, cx);
                                                                    this.diff_comment_target = None;
                                                                    cx.notify();
                                                                })),
                                                        )
                                                        .child(
                                                            Button::new("diff-comment-cancel")
                                                                .xsmall()
                                                                .ghost()
                                                                .label(crate::i18n::t("Cancel", "Cancelar"))
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    this.diff_comment_target = None;
                                                                    cx.notify();
                                                                })),
                                                        )
                                                        .child(
                                                            Button::new("diff-comment-add")
                                                                .xsmall()
                                                                .primary()
                                                                .label(crate::i18n::t("Add note", "Añadir nota"))
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    let note = this.diff_comment_input.read(cx).value().trim().to_string();
                                                                    if !note.is_empty() {
                                                                        this.diff_line_comments.push((f_save.clone(), t_line, note));
                                                                        this.diff_comment_input.update(cx, |i, cx| i.set_value("", window, cx));
                                                                        this.diff_comment_target = None;
                                                                        cx.notify();
                                                                    }
                                                                })),
                                                        ),
                                                ),
                                        )
                                    })
                                    .when(comment_count > 0, |box_v| {
                                        box_v.child(
                                            v_flex()
                                                .mt_2()
                                                .p_2()
                                                .gap_1()
                                                .rounded(crate::theme::radius::control())
                                                .border_1()
                                                .border_color(border)
                                                .bg(card_bg)
                                                .child(
                                                    h_flex()
                                                        .justify_between()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .text_size(ui_px(10.5))
                                                                .font_weight(gpui::FontWeight::BOLD)
                                                                .child(format!(
                                                                    "{} ({comment_count})",
                                                                    crate::i18n::t("Review comments", "Comentarios de revisión")
                                                                )),
                                                        )
                                                        .child(
                                                            Button::new("diff-send-review-btn")
                                                                .xsmall()
                                                                .primary()
                                                                .label(crate::i18n::t("Send review (1 turn)", "Enviar revisión (1 turno)"))
                                                                .on_click(cx.listener(|this, _, window, cx| {
                                                                    this.send_diff_review(window, cx);
                                                                })),
                                                        ),
                                                )
                                                .children(self.diff_line_comments.iter().enumerate().map(|(c_ix, (cf, cl, cn))| {
                                                    h_flex()
                                                        .justify_between()
                                                        .items_center()
                                                        .gap_1()
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .text_size(ui_px(10.5))
                                                                .truncate()
                                                                .child(format!("{}:L{} — {}", short_file_label(cf), cl, cn)),
                                                        )
                                                        .child(
                                                            Button::new(("diff-rm-comment", c_ix))
                                                                .xsmall()
                                                                .ghost()
                                                                .icon(LucideIconName::Close)
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    if c_ix < this.diff_line_comments.len() {
                                                                        this.diff_line_comments.remove(c_ix);
                                                                        cx.notify();
                                                                    }
                                                                })),
                                                        )
                                                })),
                                        )
                                    })
                                    .when(truncated && !file_loading, |box_v| {
                                        box_v.child(
                                            h_flex()
                                                .pt_1p5()
                                                .justify_between()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.))
                                                        .text_color(muted)
                                                        .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                            format!("Showing {} lines (quick view)", self.diff_selected_lines.len())
                                                        } else {
                                                            format!("Mostrando {} líneas (vista rápida)", self.diff_selected_lines.len())
                                                        }),
                                                )
                                                .child(
                                                    Button::new("diff-load-more-btn")
                                                        .xsmall()
                                                        .outline()
                                                        .label(crate::i18n::t("Load +160 lines", "Cargar +160 líneas"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.diff_selected_limit = (this.diff_selected_limit + 160).min(800);
                                                            this.load_selected_change_file_diff(sel_for_more.clone(), cx);
                                                        })),
                                                ),
                                        )
                                    })
    }
}
