//! Tarjetas de prompts «En fila» acopladas sobre el compositor con edición y prioridad.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_continuity_queue_section(
        &self,
        active_queue: Vec<QueuedPrompt>,
        queue_tid: Option<ThreadId>,
        is_running: bool,
        interrupting: bool,
        queue_paused: bool,
        has_auto_resume: bool,
        section_count: usize,
        is_dark: bool,
        muted: gpui::Hsla,
        hairline: gpui::Rgba,
        badge_bg: gpui::Rgba,
        badge_border: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let _ = (has_auto_resume, badge_bg, badge_border);
        let fg = cx.theme().foreground;
            let q_len = active_queue.len();
            let q_tid_clr = queue_tid;
            let editing_ix = self
                .editing_queue_item
                .filter(|(t, _)| Some(*t) == queue_tid)
                .map(|(_, ix)| ix);
            let card_bg = if is_dark { rgba(0xffffff08) } else { rgba(0x00000005) };
            let card_border = if is_dark { rgba(0xffffff13) } else { rgba(0x00000010) };
            let card_hover_bg = if is_dark { rgba(0xffffff0e) } else { rgba(0x00000009) };
            let card_hover_border = if is_dark { rgba(0xffffff1f) } else { rgba(0x0000001a) };
            let card_edit_bg = if is_dark { rgba(0xffffff14) } else { rgba(0x0000000d) };
            let card_edit_border = if is_dark { rgba(0xffffff2c) } else { rgba(0x00000024) };
            let num_bg = if is_dark { rgba(0xffffff14) } else { rgba(0x0000000c) };
            let num_border = if is_dark { rgba(0xffffff1f) } else { rgba(0x00000016) };
            let att_bg = if is_dark { rgba(0xffffff0e) } else { rgba(0x00000009) };
            let att_border = if is_dark { rgba(0xffffff17) } else { rgba(0x00000012) };
            let send_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000a) };
            let send_border = if is_dark { rgba(0xffffff1a) } else { rgba(0x00000014) };
            let send_hover_bg = if is_dark { rgb(0xececf1) } else { rgb(0x18181c) };
            let send_hover_fg = if is_dark { rgb(0x121215) } else { rgb(0xffffff) };
            let rm_hover_bg = if is_dark { rgba(0xffffff16) } else { rgba(0x00000010) };
            let dot_col = if is_dark { rgb(0xececf1) } else { rgb(0x27272a) };
            let dot_halo = if is_dark { rgba(0xececf124) } else { rgba(0x27272a1c) };

            let mut queue_sec = v_flex()
                .w_full()
                .min_w_0()
                .px_2p5()
                .pt(px(7.))
                .pb(px(8.))
                .gap_1p5()
                .when(section_count > 0, |s| s.border_t_1().border_color(hairline));

            queue_sec = queue_sec.child(
                h_flex()
                    .w_full()
                    .px(px(2.))
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(if editing_ix.is_some() {
                                Icon::new(LucideIconName::Pencil)
                                    .size(px(11.))
                                    .text_color(fg)
                                    .into_any_element()
                            } else {
                                div()
                                    .p(px(2.5))
                                    .rounded_full()
                                    .bg(dot_halo)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(div().size(px(5.5)).rounded_full().bg(dot_col))
                                    .into_any_element()
                            })
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if editing_ix.is_some() {
                                        fg
                                    } else {
                                        gpui::Hsla { alpha: 0.82, ..fg }
                                    })
                                    .child(if let Some(e_ix) = editing_ix {
                                        format!("Editando #{} en fila", e_ix + 1)
                                    } else if !is_running && (queue_paused || has_auto_resume) {
                                        "En fila · Pausada".to_string()
                                    } else {
                                        "En fila".to_string()
                                    }),
                            )
                            .when(editing_ix.is_none(), |hdr| {
                                hdr.child(
                                    div()
                                        .px(px(6.))
                                        .h(px(16.))
                                        .rounded_full()
                                        .bg(badge_bg)
                                        .border_1()
                                        .border_color(badge_border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(px(10.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(q_len.to_string()),
                                )
                            })
                            .when(editing_ix.is_some(), |hdr| {
                                hdr.child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(muted)
                                        .child("· Enter guarda"),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .when(editing_ix.is_none(), |rhs| {
                                rhs.child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                                        .child("Clic para editar"),
                                )
                            })
                            .when(editing_ix.is_some(), |rhs| {
                                rhs.child(
                                    Button::new("cancel-queue-edit")
                                        .xsmall()
                                        .ghost()
                                        .label("Cancelar")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.editing_queue_item = None;
                                            this.draft_was_empty = true;
                                            this.prompt_input
                                                .update(cx, |i, cx| i.set_value("", window, cx));
                                            this.attachments.clear();
                                            this.attach_notice = None;
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(editing_ix.is_none() && q_len > 1, |rhs| {
                                rhs.child(
                                    Button::new("queue-clear-btn")
                                        .xsmall()
                                        .ghost()
                                        .label("Vaciar")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(tid) = q_tid_clr
                                                && let Some(t) =
                                                    this.threads.iter_mut().find(|x| x.id == tid)
                                            {
                                                t.queued_prompts.clear();
                                                t.queue_paused = false;
                                            }
                                            this.editing_queue_item = None;
                                            this.save_workspace_snapshot();
                                            cx.notify();
                                        })),
                                )
                            }),
                    ),
            );

            queue_sec = queue_sec.child(
                v_flex()
                    .id("queued-messages")
                    .w_full()
                    .min_w_0()
                    .gap(px(4.))
                    .max_h(px(124.))
                    .overflow_y_scroll()
                    .children(active_queue.iter().enumerate().map(|(q_ix, qp)| {
                        let tid_now = queue_tid;
                        let tid_rm = queue_tid;
                        let tid_edit = queue_tid;
                        let is_editing_this = editing_ix == Some(q_ix);
                        let is_q_hovered = self.hovered_queue_item == Some(q_ix);
                        let att_count = qp.attachments.len();
                        let q_preview = qp
                            .text
                            .strip_prefix("[Corrección en vivo del usuario]")
                            .unwrap_or(&qp.text)
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");

                        h_flex()
                            .id(("q-card-wrap", q_ix))
                            .w_full()
                            .min_w_0()
                            .flex_shrink_0()
                            .pl(px(7.))
                            .pr(px(6.))
                            .py(px(5.))
                            .rounded(px(9.))
                            .border_1()
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                let next = if *hovered {
                                    Some(q_ix)
                                } else if this.hovered_queue_item == Some(q_ix) {
                                    None
                                } else {
                                    this.hovered_queue_item
                                };
                                if this.hovered_queue_item != next {
                                    this.hovered_queue_item = next;
                                    cx.notify();
                                }
                            }))
                            .when(is_editing_this, |r| {
                                r.bg(card_edit_bg).border_color(card_edit_border)
                            })
                            .when(!is_editing_this, |r| {
                                r.bg(card_bg).border_color(card_border).hover(move |s| {
                                    s.bg(card_hover_bg).border_color(card_hover_border)
                                })
                            })
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                h_flex()
                                    .id(("q-row-edit", q_ix))
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .cursor_pointer()
                                    .tooltip(|w, cx| {
                                        make_wrapped_tooltip(
                                            "Clic para editar este mensaje en su posición".into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Some(tid) = tid_edit
                                            && let Some(t) =
                                                this.threads.iter().find(|x| x.id == tid)
                                            && let Some(item) = t.queued_prompts.get(q_ix).cloned()
                                        {
                                            let editable = item
                                                .text
                                                .strip_prefix("[Corrección en vivo del usuario]\n")
                                                .or_else(|| {
                                                    item.text.strip_prefix(
                                                        "[Corrección en vivo del usuario]",
                                                    )
                                                })
                                                .map(|s| s.trim().to_string())
                                                .unwrap_or(item.text);
                                            this.editing_queue_item = Some((tid, q_ix));
                                            this.draft_was_empty = editable.trim().is_empty();
                                            this.attach_notice = None;
                                            this.prompt_input.update(cx, |i, cx| {
                                                i.set_value(editable, window, cx);
                                                i.focus(window, cx);
                                            });
                                            this.attachments = item.attachments;
                                            cx.notify();
                                        }
                                    }))
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .size(px(18.))
                                            .rounded(px(6.))
                                            .bg(num_bg)
                                            .border_1()
                                            .border_color(num_border)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(if is_editing_this {
                                                Icon::new(LucideIconName::Pencil)
                                                    .size(px(10.))
                                                    .text_color(fg)
                                                    .into_any_element()
                                            } else {
                                                div()
                                                    .font_family(crate::theme::MONO_FONT)
                                                    .text_size(px(10.))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child((q_ix + 1).to_string())
                                                    .into_any_element()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_xs()
                                            .text_color(gpui::Hsla { alpha: 0.92, ..fg })
                                            .truncate()
                                            .child(q_preview),
                                    )
                                    .when(att_count > 0, |r| {
                                        r.child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap(px(3.))
                                                .px(px(6.))
                                                .py(px(2.))
                                                .rounded(px(6.))
                                                .bg(att_bg)
                                                .border_1()
                                                .border_color(att_border)
                                                .child(
                                                    Icon::new(LucideIconName::Paperclip)
                                                        .size(px(10.))
                                                        .text_color(muted),
                                                )
                                                .child(
                                                    div()
                                                        .font_family(crate::theme::MONO_FONT)
                                                        .text_size(px(10.))
                                                        .text_color(gpui::Hsla {
                                                            alpha: 0.85,
                                                            ..fg
                                                        })
                                                        .child(att_count.to_string()),
                                                ),
                                        )
                                    }),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(px(3.))
                                    .child(
                                        h_flex()
                                            .id(("q-now", q_ix))
                                            .h(px(22.))
                                            .when(!is_q_hovered, |b| b.w(px(22.)).justify_center())
                                            .when(is_q_hovered, |b| b.px(px(7.)).gap(px(4.)))
                                            .rounded(px(7.))
                                            .border_1()
                                            .border_color(send_border)
                                            .bg(send_bg)
                                            .items_center()
                                            .text_color(gpui::Hsla { alpha: 0.88, ..fg })
                                            .when(!interrupting, |b| {
                                                b.cursor_pointer().hover(move |s| {
                                                    s.bg(send_hover_bg)
                                                        .text_color(send_hover_fg)
                                                        .border_color(gpui::transparent_black())
                                                })
                                            })
                                            .when(interrupting, |b| b.opacity(0.4))
                                            .tooltip(move |w, cx| {
                                                make_wrapped_tooltip(
                                                    if is_running {
                                                        "Interrumpir y enviar de una vez"
                                                    } else {
                                                        "Enviar de una vez"
                                                    }
                                                    .into(),
                                                    w,
                                                    cx,
                                                )
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if !interrupting
                                                    && let Some(tid) = tid_now
                                                {
                                                    this.send_queued_now(tid, q_ix, cx);
                                                }
                                            }))
                                            .child(Icon::new(LucideIconName::ArrowUp).size(px(11.)))
                                            .when(is_q_hovered, |b| {
                                                b.child(
                                                    div()
                                                        .text_size(px(10.5))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .child("Enviar de una vez"),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id(("q-rm", q_ix))
                                            .size(px(22.))
                                            .rounded(px(7.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .text_color(muted)
                                            .hover(move |s| s.bg(rm_hover_bg).text_color(fg))
                                            .tooltip(|w, cx| {
                                                make_wrapped_tooltip(
                                                    "Quitar de la fila".into(),
                                                    w,
                                                    cx,
                                                )
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(tid) = tid_rm
                                                    && let Some(t) = this
                                                        .threads
                                                        .iter_mut()
                                                        .find(|x| x.id == tid)
                                                    && !t.interrupting
                                                    && q_ix < t.queued_prompts.len()
                                                {
                                                    t.queued_prompts.remove(q_ix);
                                                    if this.editing_queue_item == Some((tid, q_ix))
                                                    {
                                                        this.editing_queue_item = None;
                                                    }
                                                    this.save_workspace_snapshot();
                                                    cx.notify();
                                                }
                                            }))
                                            .child(Icon::new(LucideIconName::Close).size(px(11.))),
                                    ),
                            )
                    })),
            );

        queue_sec
    }
}
