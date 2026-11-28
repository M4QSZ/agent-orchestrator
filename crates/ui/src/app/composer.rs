//! Tarjeta flotante del compositor con entrada de texto, adjuntos y barra inferior.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_composer_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let model = self.current_model();
        let dot = kind_accent(model.kind, is_dark);
        let active_th = self.active_thread_ref();
        let is_running = active_th.is_some_and(|t| t.is_running());
        let interrupting = active_th.is_some_and(|t| t.interrupting);
        let preparing_attachments = self.pending_attachments != 0;
        let should_enqueue = active_th.is_some_and(ChatThread::should_enqueue_message);
        let active_queue: Vec<QueuedPrompt> = active_th
            .map(|t| t.queued_prompts.clone())
            .unwrap_or_default();
        let queue_tid = active_th.map(|t| t.id);
        let active_auto_resume = active_th.and_then(|t| t.auto_resume_at.map(|ts| (t.id, ts)));
        let recording = self.voice_recorder.is_some();

        let pal = floating_palette(is_dark);
        let muted = cx.theme().muted_foreground;
        let hairline = if is_dark { rgba(0xffffff14) } else { rgba(0x00000014) };
        let divider_border = if is_dark { rgba(0xffffff0f) } else { rgba(0x0000000f) };
        let card_bg = pal.card_bg;
        let card_border: gpui::Hsla = if recording {
            cx.theme().danger
        } else if is_dark {
            gpui::hsla(0., 0., 1., 0.125)
        } else {
            gpui::hsla(0., 0., 0., 0.10)
        };

        v_flex()
            .id("composer-drop-zone")
            .occlude()
            .w_full()
            .px_3p5()
            .pt_3()
            .pb_2()
            .gap_2p5()
            .rounded_2xl()
            .border_1()
            .border_color(card_border)
            .bg(card_bg)
            .shadow(floating_card_shadow(is_dark, false))
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.border_color(cx.theme().primary))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.drop_external_paths(paths, cx);
            }))
            .on_drag_over::<roblox_explorer_view::DraggedRobloxNode>(|style, _, _, cx| {
                style.border_color(cx.theme().primary)
            })
            .on_drop(cx.listener(|this, dragged: &roblox_explorer_view::DraggedRobloxNode, window, cx| {
                this.insert_roblox_ref_into_composer(&dragged.composer_ref, window, cx);
            }))
            .when(
                preparing_attachments
                    || self.voice_error.is_some()
                    || self.attach_notice.is_some()
                    || !self.attachments.is_empty()
                    || !self.code_quotes.is_empty()
                    || active_auto_resume.is_some()
                    || self.prompt_opt_notice.is_some(),
                |col| {
                    col.child(self.render_composer_banners(
                        preparing_attachments,
                        active_auto_resume,
                        is_dark,
                        hairline,
                        muted,
                        cx,
                    ))
                },
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_w_0()
                    .px_0p5()
                    .pb_0p5()
                    .when(!self.draft_was_empty, |d| d.pr_8())
                    .child(
                        Textarea::new(&self.prompt_input).appearance(false).on_paste({
                            let view = cx.weak_entity();
                            move |item, _, cx| {
                                // Inspect clipboard without mutating GPUI entities synchronously inside `on_paste`
                                // (re-entrant `update` + `notify` during InputState::paste can panic and close the app).
                                const LONG_PASTE_BYTES: usize = 4_000;
                                const LONG_PASTE_LINES: usize = 80;
                                let mut should_intercept = false;
                                for entry in item.entries() {
                                    match entry {
                                        ClipboardEntry::Image(_) | ClipboardEntry::ExternalPaths(_) => {
                                            should_intercept = true;
                                            break;
                                        }
                                        ClipboardEntry::String(s) => {
                                            let txt = s.text();
                                            if txt.len() >= LONG_PASTE_BYTES
                                                || txt.as_bytes().iter().filter(|&&b| b == b'\n').count()
                                                    >= LONG_PASTE_LINES
                                            {
                                                should_intercept = true;
                                                break;
                                            }
                                        }
                                    }
                                }
                                if !should_intercept {
                                    return false;
                                }
                                let item_clone = item.clone();
                                let view_clone = view.clone();
                                cx.defer(move |cx| {
                                    let _ = view_clone.update(cx, |this, cx| {
                                        this.stage_clipboard_attachments(&item_clone, cx);
                                    });
                                });
                                true
                            }
                        }),
                    )
                    .when_some(
                        self.autocomplete
                            .is_none()
                            .then(|| self.inline_ghost_suggestion.clone())
                            .flatten(),
                        |box_div, ghost| {
                            let input_entity = self.prompt_input.clone();
                            let ghost_color: gpui::Hsla = if is_dark {
                                gpui::Hsla { alpha: 0.42, ..muted }
                            } else {
                                gpui::Hsla { alpha: 0.46, ..muted }
                            };
                            box_div.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .text_sm()
                                    .line_height(gpui::rems(1.25))
                                    .child(
                                        gpui::canvas(
                                            |_, _, _| (),
                                            move |_, _, window, cx| {
                                                let first_line = ghost.lines().next().unwrap_or("");
                                                if first_line.is_empty() {
                                                    return;
                                                }
                                                let (
                                                    focused,
                                                    sel_empty,
                                                    at_line_end,
                                                    cursor_layout,
                                                    input_bounds,
                                                    scroll_y,
                                                ) = {
                                                    let st = input_entity.read(cx);
                                                    let val = st.value();
                                                    let mut cur = st.cursor().min(val.len());
                                                    while cur > 0 && !val.is_char_boundary(cur) {
                                                        cur -= 1;
                                                    }
                                                    let tail = &val[cur..];
                                                    let line_end = tail.is_empty() || tail.starts_with('\n');
                                                    (
                                                        st.presentation().focus_handle().is_focused(window),
                                                        st.selected_range().is_empty(),
                                                        line_end,
                                                        st.cursor_layout(),
                                                        st.input_bounds(),
                                                        st.scroll_offset().y,
                                                    )
                                                };
                                                if !focused || !sel_empty || !at_line_end {
                                                    return;
                                                }
                                                let Some((cursor_bounds, line_height)) = cursor_layout else {
                                                    return;
                                                };
                                                let cursor_height = line_height * 0.85;
                                                let line_y = cursor_bounds.origin.y + scroll_y
                                                    - (line_height - cursor_height) * 0.5;
                                                let ghost_x = cursor_bounds.origin.x + cursor_bounds.size.width;
                                                let available_w = input_bounds.right() - ghost_x - px(4.);
                                                if available_w <= px(12.)
                                                    || line_y + line_height <= input_bounds.top()
                                                    || line_y >= input_bounds.bottom()
                                                {
                                                    return;
                                                }
                                                let text_style = window.text_style();
                                                let font = text_style.font();
                                                let font_size =
                                                    text_style.font_size.to_pixels(window.rem_size());
                                                let shape_ghost = |s: &str, window: &mut gpui::Window| {
                                                    let run = gpui::TextRun {
                                                        len: s.len(),
                                                        font: font.clone(),
                                                        color: ghost_color,
                                                        background_color: None,
                                                        underline: None,
                                                        strikethrough: None,
                                                        letter_spacing: None,
                                                    };
                                                    window.text_system().shape_line(
                                                        gpui::SharedString::from(s.to_string()),
                                                        font_size,
                                                        &[run],
                                                    )
                                                };
                                                let mut shaped = shape_ghost(first_line, window);
                                                if shaped.width > available_w {
                                                    let char_ends: Vec<usize> = first_line
                                                        .char_indices()
                                                        .map(|(i, c)| i + c.len_utf8())
                                                        .collect();
                                                    let mut lo = 0usize;
                                                    let mut hi = char_ends.len();
                                                    let mut best: Option<gpui::ShapedLine> = None;
                                                    while lo < hi {
                                                        let mid = (lo + hi + 1) / 2;
                                                        let cand =
                                                            format!("{}…", &first_line[..char_ends[mid - 1]]);
                                                        let line = shape_ghost(&cand, window);
                                                        if line.width <= available_w {
                                                            best = Some(line);
                                                            lo = mid;
                                                        } else {
                                                            hi = mid - 1;
                                                        }
                                                    }
                                                    if let Some(fit) = best {
                                                        shaped = fit;
                                                    } else {
                                                        return;
                                                    }
                                                }
                                                let clip = gpui::Bounds::new(
                                                    gpui::point(ghost_x, input_bounds.top()),
                                                    gpui::size(
                                                        available_w.max(px(0.)),
                                                        input_bounds.size.height,
                                                    ),
                                                );
                                                window.with_content_mask(
                                                    Some(gpui::ContentMask {
                                                        bounds: clip,
                                                        fade_out: gpui::Edges::default(),
                                                    }),
                                                    |window| {
                                                        let _ = shaped.paint(
                                                            gpui::point(ghost_x, line_y),
                                                            line_height,
                                                            gpui::TextAlign::Left,
                                                            None,
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                );
                                            },
                                        )
                                        .size_full(),
                                    ),
                            )
                        },
                    )
                    .when(!self.draft_was_empty || self.structuring_prompt_ai, |box_div| {
                        box_div.child(
                            div()
                                .absolute()
                                .top_0()
                                .right_0()
                                .child(self.render_prompt_structure_popover(cx)),
                        )
                    }),
            )
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_wrap()
                    .pt_2()
                    .border_t_1()
                    .border_color(divider_border)
                    .items_center()
                    .justify_between()
                    .gap_x_2()
                    .gap_y_1p5()
                    .child(if self.simple_mode {
                        h_flex()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(self.render_simple_model_popover(&model, dot, cx))
                            .into_any_element()
                    } else {
                        // Left: Clean pill controls (Model+Effort · Permissions · Extras/Settings)
                        h_flex()
                            .min_w_0()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .child(self.render_model_popover(&model, dot, cx))
                            .child(self.render_permissions_popover(cx))
                            .child(self.render_extras_popover(cx))
                            .into_any_element()
                    })
                    .child(
                        // Right: Compact calm actions (Attach · Mic · Usage · Stop / Send Now / Send)
                        h_flex()
                            .flex_shrink_0()
                            .ml_auto()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("comp-attach-btn")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::Paperclip)
                                    .tooltip(if cfg!(target_os = "macos") {
                                        "Adjuntar fotos, PDFs o archivos (también ⌘V o arrastrar)"
                                    } else {
                                        "Adjuntar fotos, PDFs o archivos (también Ctrl+V o arrastrar)"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.attach_files_dialog(cx);
                                    })),
                            )
                            .child(
                                Button::new("comp-voice-btn")
                                    .xsmall()
                                    .rounded_full()
                                    .when(recording, |b| b.danger())
                                    .when(!recording, |b| b.ghost())
                                    .icon(if recording {
                                        LucideIconName::MicOff
                                    } else {
                                        LucideIconName::Mic
                                    })
                                    .when(recording || self.voice_busy, |b| {
                                        b.label(if self.voice_busy { "…" } else { "Parar" })
                                    })
                                    .tooltip("Nota de voz (clic para grabar, otro clic para transcribir con Whisper)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_voice_recording(window, cx);
                                    })),
                            )
                            .when(!self.simple_mode, |row| row.child(self.render_usage_bubble(cx)))
                            .child({
                                let has_draft = !self.draft_was_empty
                                    || !self.attachments.is_empty();
                                let can_run_next_queued = !is_running
                                    && !has_draft
                                    && !active_queue.is_empty()
                                    && active_auto_resume.is_none();
                                let next_q_tid = queue_tid;
                                // Single adaptive action button: Save queued edit | Stop (running & empty) | Run next queued | Enqueue / Send
                                if self.editing_queue_item.is_some() {
                                    Button::new("comp-action-save-edit")
                                        .xsmall()
                                        .rounded_full()
                                        .primary()
                                        .icon(LucideIconName::Check)
                                        .label("Guardar")
                                        .disabled(preparing_attachments)
                                        .tooltip("Guardar cambios en este mensaje en fila (Enter)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.submit_prompt(false, window, cx);
                                        }))
                                        .into_any_element()
                                } else if is_running && !has_draft {
                                    let stop_bg = if is_dark { rgb(0xe8e8ed) } else { rgb(0x18181b) };
                                    let stop_bg_hover = if is_dark { rgb(0xffffff) } else { rgb(0x27272a) };
                                    let stop_glyph = if is_dark { rgb(0x121215) } else { rgb(0xffffff) };
                                    div()
                                        .id("comp-action-stop")
                                        .flex_shrink_0()
                                        .size(px(20.))
                                        .rounded_full()
                                        .bg(stop_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(interrupting, |d| d.opacity(0.45))
                                        .when(!interrupting, |d| {
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(stop_bg_hover))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.stop_active_thread(cx);
                                                }))
                                        })
                                        .tooltip(|w, cx| {
                                            make_wrapped_tooltip("Detener respuesta actual".into(), w, cx)
                                        })
                                        .child(
                                            gpui::canvas(
                                                |_, _, _| (),
                                                move |bounds, _, window, _| {
                                                    let sq = px(8.);
                                                    let rect = gpui::Bounds::centered_at(
                                                        bounds.center(),
                                                        gpui::size(sq, sq),
                                                    );
                                                    window.paint_quad(
                                                        gpui::PaintQuad::new(rect)
                                                            .background(stop_glyph)
                                                            .corner_radii(px(2.)),
                                                    );
                                                },
                                            )
                                            .size_full(),
                                        )
                                        .into_any_element()
                                } else if can_run_next_queued {
                                    Button::new("comp-action-run-queue")
                                        .xsmall()
                                        .rounded_full()
                                        .primary()
                                        .icon(LucideIconName::ArrowUp)
                                        .disabled(interrupting)
                                        .tooltip("Ejecutar siguiente mensaje en fila")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(tid) = next_q_tid {
                                                this.pop_and_run_next_queued(tid, cx);
                                            }
                                        }))
                                        .into_any_element()
                                } else if is_running && has_draft {
                                    h_flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            Button::new("comp-action-steer")
                                                .xsmall()
                                                .rounded_full()
                                                .outline()
                                                .disabled(preparing_attachments)
                                                .label("Guiar")
                                                .tooltip("Mid-Run Steering: inyecta texto y/o imágenes en vivo al agente en su siguiente paso sin detener el turno")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.steer_active_thread(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("comp-action-send")
                                                .xsmall()
                                                .rounded_full()
                                                .primary()
                                                .icon(LucideIconName::ArrowUp)
                                                .disabled(preparing_attachments)
                                                .tooltip("Encolar mensaje para el siguiente turno (Enter)")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.submit_prompt(false, window, cx);
                                                })),
                                        )
                                        .into_any_element()
                                } else {
                                    Button::new("comp-action-send")
                                        .xsmall()
                                        .rounded_full()
                                        .primary()
                                        .icon(LucideIconName::ArrowUp)
                                        .disabled(preparing_attachments || (!has_draft && !is_running))
                                        .tooltip(if should_enqueue {
                                            "Encolar mensaje (Enter)"
                                        } else {
                                            "Enviar mensaje (Enter)"
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.submit_prompt(false, window, cx);
                                        }))
                                        .into_any_element()
                                }
                            }),
                    ),
            )
    }

}
