//! Cuerpo del visor de diffs (vista unificada y lado a lado) en el panel de cambios Git.

use super::*;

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
        let _ = (is_dark, border);
        let comment_count = self.diff_line_comments.len();
        v_flex()
            .w_full()
            .gap_0p5()
                                    .when(file_loading, |box_v| {
                                        box_v.child(div().py_2().text_xs().text_color(muted).child("Cargando diff del archivo…"))
                                    })
                                    .when(!file_loading && !self.diff_split_view, |box_v| {
                                        let all_lines = &self.diff_selected_lines;
                                        box_v.children(all_lines.iter().enumerate().map(|(l_ix, pl)| {
                                            let line_no = pl.line_no;
                                            let color = match pl.kind {
                                                1 => add_col,
                                                2 => del_col,
                                                3 => hunk_col,
                                                _ => gpui::Hsla { alpha: 0.82, ..cx.theme().foreground },
                                            };
                                            let fname = sel_for_lines.clone();
                                            let snip = pl.text.clone();
                                            let is_hunk = pl.kind == 3 && pl.text.trim_start().starts_with("@@");
                                            let hunk_payload: Option<(String, String, Vec<String>, PathBuf)> = if is_hunk {
                                                let body: Vec<String> = all_lines[l_ix + 1..]
                                                    .iter()
                                                    .take_while(|x| x.kind != 3 && !x.text.starts_with("diff --git "))
                                                    .map(|x| x.text.clone())
                                                    .collect();
                                                Some((fname.clone(), pl.text.clone(), body, ws_for_sel.clone()))
                                            } else {
                                                None
                                            };
                                            let is_targeted = line_no.is_some()
                                                && active_target
                                                    .as_ref()
                                                    .is_some_and(|(f, ln, _)| f == &fname && Some(*ln) == line_no);
                                            h_flex()
                                                .id(("diff-line-row", l_ix))
                                                .w_full()
                                                .items_center()
                                                .gap_1()
                                                .px_1()
                                                .rounded_sm()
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
                                                        .w(px(28.))
                                                        .flex_shrink_0()
                                                        .font_family(crate::theme::MONO_FONT)
                                                        .text_size(px(9.5))
                                                        .text_color(muted)
                                                        .child(line_no.map(|n| format!("{n}")).unwrap_or_default()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .font_family(crate::theme::MONO_FONT)
                                                        .text_size(px(10.5))
                                                        .text_color(color)
                                                        .whitespace_normal()
                                                        .child(pl.text.clone()),
                                                )
                                                .when_some(hunk_payload, |row, (h_file, h_hdr, h_body, h_root)| {
                                                    row.child(
                                                        Button::new(("diff-discard-hunk", l_ix))
                                                            .xsmall()
                                                            .ghost()
                                                            .label("Descartar bloque")
                                                            .tooltip("Revertir solo este hunk (git apply -R) sin tocar el resto del archivo")
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                let f = h_file.clone();
                                                                let hdr = h_hdr.clone();
                                                                let body = h_body.clone();
                                                                let root = h_root.clone();
                                                                this.diff_status_note = Some("Descartando bloque…".into());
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
                                                                                this.diff_status_note = Some("Bloque descartado.".into());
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
                                                                                this.diff_status_note = Some(format!("No se pudo descartar bloque: {e}"));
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
                                        let del_bg = rgba(0xef444416);
                                        let add_bg = rgba(0x22c55e16);
                                        let ctx_fg = gpui::Hsla { alpha: 0.82, ..cx.theme().foreground };
                                        box_v.children(pairs.into_iter().enumerate().map(|(p_ix, (left, right))| {
                                            let is_hunk = left.as_ref().is_some_and(|(_, _, k)| *k == 3);
                                            if is_hunk {
                                                let txt = left.map(|(_, t, _)| t).unwrap_or_default();
                                                return div()
                                                    .w_full()
                                                    .px_1()
                                                    .py(px(1.))
                                                    .font_family(crate::theme::MONO_FONT)
                                                    .text_size(px(10.))
                                                    .text_color(hunk_col)
                                                    .child(txt)
                                                    .into_any_element();
                                            }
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
                                                        .rounded_sm()
                                                        .when(left.as_ref().is_some_and(|(_, _, k)| *k == 2), |d| d.bg(del_bg))
                                                        .font_family(crate::theme::MONO_FONT)
                                                        .text_size(px(10.))
                                                        .text_color(if left.as_ref().is_some_and(|(_, _, k)| *k == 2) { del_col } else { ctx_fg })
                                                        .whitespace_normal()
                                                        .child(left.map(|(_, t, _)| t).unwrap_or_default()),
                                                )
                                                .child(div().w(px(1.)).bg(border))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .px_1()
                                                        .rounded_sm()
                                                        .when(right.as_ref().is_some_and(|(_, _, k)| *k == 1), |d| d.bg(add_bg))
                                                        .font_family(crate::theme::MONO_FONT)
                                                        .text_size(px(10.))
                                                        .text_color(if right.as_ref().is_some_and(|(_, _, k)| *k == 1) { add_col } else { ctx_fg })
                                                        .whitespace_normal()
                                                        .child(right.map(|(_, t, _)| t).unwrap_or_default()),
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
                                                .rounded_lg()
                                                .border_1()
                                                .border_color(cx.theme().primary)
                                                .bg(cx.theme().sidebar)
                                                .child(
                                                    div()
                                                        .text_size(px(10.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .child(format!("Línea anclada: {t_file}:L{t_line}")),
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
                                                                .label("Citar ±5L")
                                                                .tooltip("Adjuntar rango exacto con hash al composer")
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
                                                                .label("Cancelar")
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    this.diff_comment_target = None;
                                                                    cx.notify();
                                                                })),
                                                        )
                                                        .child(
                                                            Button::new("diff-comment-add")
                                                                .xsmall()
                                                                .primary()
                                                                .label("Añadir nota")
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
                                                .rounded_lg()
                                                .border_1()
                                                .border_color(border)
                                                .bg(card_bg)
                                                .child(
                                                    h_flex()
                                                        .justify_between()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .text_size(px(10.5))
                                                                .font_weight(gpui::FontWeight::BOLD)
                                                                .child(format!("Comentarios de revisión ({comment_count})")),
                                                        )
                                                        .child(
                                                            Button::new("diff-send-review-btn")
                                                                .xsmall()
                                                                .primary()
                                                                .label("Enviar revisión (1 turno)")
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
                                                                .text_size(px(10.5))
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
                                                        .text_size(px(10.))
                                                        .text_color(muted)
                                                        .child(format!("Mostrando {} líneas (vista rápida)", self.diff_selected_lines.len())),
                                                )
                                                .child(
                                                    Button::new("diff-load-more-btn")
                                                        .xsmall()
                                                        .outline()
                                                        .label("Cargar +160 líneas")
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.diff_selected_limit = (this.diff_selected_limit + 160).min(800);
                                                            this.load_selected_change_file_diff(sel_for_more.clone(), cx);
                                                        })),
                                                ),
                                        )
                                    })
    }
}
