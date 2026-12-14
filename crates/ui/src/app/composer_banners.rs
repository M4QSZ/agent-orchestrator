//! Banners superiores del compositor: adjuntos, citas de código, auto-reanudación y avisos.

use crate::readability::ui_px;
use super::*;

/// #7: Compact, readable Gemini-style short label for attachments inside composer pills & chat.
pub(in crate::app) fn compact_attachment_label(name: &str, ix: usize) -> String {
    let trimmed = name.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("screenshot") || lower.starts_with("captura") || lower.starts_with("screen shot") {
        let ext = Path::new(trimmed)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png");
        return format!("shot-{}.{}", ix + 1, ext.to_ascii_lowercase());
    }
    if lower.starts_with("texto-pegado") {
        return format!("paste-{}.txt", ix + 1);
    }
    let stem = Path::new(trimmed)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(trimmed);
    let ext = Path::new(trimmed)
        .extension()
        .and_then(|e| e.to_str());
    let clean_stem: String = stem.chars().take(14).collect();
    if let Some(ext) = ext.filter(|e| !e.is_empty() && e.len() <= 5) {
        if stem.chars().count() > 14 {
            format!("{clean_stem}….{}", ext.to_ascii_lowercase())
        } else {
            format!("{clean_stem}.{}", ext.to_ascii_lowercase())
        }
    } else if stem.chars().count() > 16 {
        format!("{clean_stem}…")
    } else {
        trimmed.to_string()
    }
}

impl AgentCockpitApp {
    /// #7: Insert an inline `@short_name` attachment reference at the current cursor position.
    pub(in crate::app) fn insert_inline_attachment_ref(
        &mut self,
        short_label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let token = format!("@{short_label} ");
        self.prompt_input.update(cx, |input, cx| {
            let val = input.value().to_string();
            let mut cur = input.cursor().min(val.len());
            while cur > 0 && !val.is_char_boundary(cur) {
                cur -= 1;
            }
            let prefix = &val[..cur];
            let suffix = &val[cur..];
            let pad_left = if prefix.is_empty() || prefix.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let next = format!("{prefix}{pad_left}{token}{suffix}");
            input.set_value(next, window, cx);
            input.focus(window, cx);
        });
        self.draft_was_empty = false;
        self.schedule_draft_write(false, cx);
        cx.notify();
    }

    pub(in crate::app) fn render_composer_banners(
        &self,
        preparing_attachments: bool,
        active_auto_resume: Option<(ThreadId, i64)>,
        is_dark: bool,
        hairline: gpui::Rgba,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_dir = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        let trust_status = orchestrator_runtime::hooks::check_workspace_trust(&active_dir);
        let trust_dir_click = active_dir.clone();
        let pending_steers: Vec<(usize, String)> = self
            .active_thread_ref()
            .map(|th| {
                th.turns
                    .iter()
                    .filter(|t| turn_steer_fork::pending_steer(t))
                    .map(|t| (t.id, clip_chars(t.user_text.trim(), 72)))
                    .collect()
            })
            .unwrap_or_default();
        v_flex()
            .w_full()
            .gap_1p5()
            // #26: Pending Guide messages can be cancelled/edited in 1 click before tokens are spent.
            .when(!pending_steers.is_empty(), |col| {
                let pal = crate::theme::current_palette();
                let fg = cx.theme().foreground;
                col.children(pending_steers.into_iter().map(|(turn_id, preview)| {
                    h_flex()
                        .id(("pending-steer-cancel-bar", turn_id))
                        .w_full()
                        .px_3()
                        .py_1p5()
                        .gap_2()
                        .rounded_full()
                        .bg(pal.accent_tint)
                        .border_1()
                        .border_color(pal.accent_border)
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(div().size(ui_px(6.)).rounded_full().bg(pal.primary).flex_shrink_0())
                                .child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(pal.primary)
                                        .flex_shrink_0()
                                        .child(crate::i18n::t("Guide queued", "Guía en cola")),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(ui_px(11.))
                                        .text_color(fg)
                                        .child(preview),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new(("cancel-edit-steer", turn_id))
                                        .xsmall()
                                        .ghost()
                                        .rounded_full()
                                        .label(crate::i18n::t("Cancel & edit", "Cancelar y editar"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.cancel_pending_steer(turn_id, true, window, cx);
                                        })),
                                )
                                .child(
                                    Button::new(("discard-steer", turn_id))
                                        .xsmall()
                                        .ghost()
                                        .rounded_full()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::t("Discard guide message", "Descartar mensaje de Guía"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.cancel_pending_steer(turn_id, false, window, cx);
                                        })),
                                ),
                        )
                }))
            })
            .when(trust_status.needs_user_approval(), |col| {
                let msg = match trust_status {
                    orchestrator_runtime::hooks::TrustStatus::HooksModified => crate::i18n::t(
                        "`.cockpit/hooks.json` changed since your last approval — hooks paused for safety.",
                        "`.cockpit/hooks.json` cambió desde tu última aprobación — hooks pausados por seguridad.",
                    ),
                    _ => crate::i18n::t(
                        "This project defines hooks in `.cockpit/hooks.json` (paused until trusted).",
                        "Este proyecto define hooks en `.cockpit/hooks.json` (pausados hasta aprobar confianza).",
                    ),
                };
                col.child(
                    h_flex()
                        .w_full()
                        .px_2p5()
                        .py_1()
                        .gap_2()
                        .rounded(crate::theme::radius::control())
                        .bg(if is_dark { rgba(0xf59e0b16) } else { rgba(0xf59e0b18) })
                        .border_1()
                        .border_color(hairline)
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(Icon::new(LucideIconName::TriangleAlert).size(ui_px(12.)).text_color(crate::theme::current_palette().warn))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(ui_px(10.5))
                                        .text_color(cx.theme().foreground)
                                        .child(msg),
                                ),
                        )
                        .child(
                            Button::new("trust-workspace-banner-btn")
                                .xsmall()
                                .primary()
                                .label(crate::i18n::t("Trust", "Confiar"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let _ = orchestrator_runtime::hooks::trust_workspace(&trust_dir_click);
                                    this.attach_notice = Some(
                                        crate::i18n::t(
                                            "Workspace approved for `.cockpit/hooks.json`.",
                                            "Workspace aprobado para `.cockpit/hooks.json`.",
                                        )
                                        .into(),
                                    );
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when(preparing_attachments, |col| {
                col.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::t("Preparing attachments…", "Preparando adjuntos…")),
                )
            })
            .when_some(
                self.voice_error
                    .clone()
                    .map(|msg| (msg, true, true))
                    .or_else(|| {
                        self.attach_notice
                            .clone()
                            .map(|msg| (msg.clone(), is_attach_notice_error(&msg), false))
                    }),
                |col, (notice, is_err, is_voice)| {
                    let pill_bg = crate::theme::current_palette().pill_bg;
                    let icon_name = if is_voice {
                        LucideIconName::MicOff
                    } else if is_err {
                        LucideIconName::TriangleAlert
                    } else {
                        LucideIconName::FileText
                    };
                    let icon_col: gpui::Hsla = if is_err {
                        gpui::rgb_to_hsla(if is_dark { rgb(0xf87171) } else { rgb(0xdc2626) })
                    } else {
                        muted
                    };
                    let txt_col: gpui::Hsla = if is_err {
                        gpui::Hsla {
                            alpha: 0.88,
                            ..cx.theme().foreground
                        }
                    } else {
                        muted
                    };
                    col.child(
                        h_flex()
                            .w_full()
                            .px_2p5()
                            .py(ui_px(4.))
                            .gap_2()
                            .rounded(crate::theme::radius::control())
                            .bg(pill_bg)
                            .border_1()
                            .border_color(hairline)
                            .justify_between()
                            .items_center()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(Icon::new(icon_name).size(ui_px(11.5)).text_color(icon_col))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(ui_px(10.5))
                                            .text_color(txt_col)
                                            .child(notice),
                                    ),
                            )
                            .child(
                                div()
                                    .id("dismiss-voice-err")
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::t("Dismiss notice", "Cerrar aviso")))
                                    .flex_shrink_0()
                                    .cursor_pointer()
                                    .px_1()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .hover(|s| s.text_color(cx.theme().foreground))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.voice_error = None;
                                        this.attach_notice = None;
                                        cx.notify();
                                    }))
                                    .child("×"),
                            ),
                    )
                },
            )
            .when(!self.attachments.is_empty(), |col| {
                let pal = crate::theme::current_palette();
                let hover_bg = pal.row_hover;
                col.child(
                    h_flex()
                        .gap_1p5()
                        .flex_wrap()
                        .children(self.attachments.iter().enumerate().map(|(ix, att)| {
                            let path = att.path.clone();
                            let short_name = compact_attachment_label(&att.name, ix);
                            let short_for_insert = short_name.clone();
                            let chip_bg = pal.pill_bg;
                            let tip_inline = format!(
                                "{} ({})\n{}",
                                att.name,
                                attachments::fmt_bytes(att.size_bytes),
                                crate::i18n::t(
                                    "Click to insert @reference inline between words",
                                    "Haz clic para insertar @referencia inline entre palabras",
                                )
                            );
                            h_flex()
                                .id(("att-pill", ix))
                                .pl_1p5()
                                .pr_2()
                                .py(ui_px(3.))
                                .gap_1p5()
                                .rounded_full()
                                .bg(chip_bg)
                                .border_1()
                                .border_color(hairline)
                                .items_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .tooltip(move |w, cx| make_wrapped_tooltip(tip_inline.clone(), w, cx))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.insert_inline_attachment_ref(&short_for_insert, window, cx);
                                }))
                                .when(att.is_image, |chip| chip.child(
                                    crate::thumb_cache::thumbnail_img(att.path.clone(), 48.0)
                                        .size(ui_px(20.))
                                        .rounded_full()
                                        .object_fit(gpui::ObjectFit::Cover),
                                ))
                                .when(!att.is_image, |chip| chip.child(
                                    div()
                                        .size(ui_px(20.))
                                        .rounded_full()
                                        .bg(pal.accent_tint)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::new(LucideIconName::FileText)
                                                .size(ui_px(11.))
                                                .text_color(pal.primary),
                                        ),
                                ))
                                .child(
                                    div()
                                        .max_w(ui_px(120.))
                                        .text_size(ui_px(11.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .truncate()
                                        .child(format!("@{short_name}")),
                                )
                                .when(attachments::can_reduce_image(att), |chip| {
                                    chip.child(Button::new(("reduce-att", ix)).xsmall().ghost().rounded_full()
                                        .icon(LucideIconName::Minimize2)
                                        .accessibility_label(format!("{}: {}", crate::i18n::t("Resize image", "Reducir imagen"), att.name))
                                        .disabled(preparing_attachments)
                                        .tooltip(crate::i18n::t(
                                            "Resize to 1600 px to send less detail",
                                            "Reducir a 1600 px para enviar menos detalle",
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.reduce_attachment(&path, cx);
                                        })))
                                })
                                .child(
                                    div()
                                        .id(("rm-att", ix))
                                        .map(|b| cockpit_button::keyboard_button(b, format!("{}: {}", crate::i18n::t("Remove attachment", "Quitar adjunto"), att.name)))
                                        .cursor_pointer()
                                        .size(ui_px(16.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .hover(|s| s.text_color(cx.theme().danger))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if ix < this.attachments.len() {
                                                this.attachments.remove(ix);
                                                this.schedule_draft_write(false, cx);
                                                if this.attachments.is_empty()
                                                    && this.attach_notice.as_deref().is_some_and(|n| !is_attach_notice_error(n))
                                                {
                                                    this.attach_notice = None;
                                                }
                                                cx.notify();
                                            }
                                        }))
                                        .child("×"),
                                )
                        })),
                )
            })
            .when(!self.code_quotes.is_empty(), |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_1p5()
                        .px_1()
                        .children(self.code_quotes.iter().enumerate().map(|(q_ix, quote)| {
                            let stale = quote.stale;
                            h_flex()
                                .id(("code-quote-chip", q_ix))
                                .items_center()
                                .gap_1()
                                .px_2()
                                .py_0p5()
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .when(stale, |d| {
                                    let warn_hex = crate::theme::current_palette().warn_hex;
                                    d.border_color(crate::theme::rgba_with_alpha(warn_hex, 0.60))
                                        .bg(crate::theme::rgba_with_alpha(warn_hex, 0.12))
                                })
                                .when(!stale, |d| d.border_color(hairline).bg(crate::theme::current_palette().pill_bg))
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .font_family(crate::theme::MONO_FONT)
                                        .child(format!(
                                            "{}{} · #{} (~{} tok)",
                                            if stale { "⚠ " } else { "" },
                                            quote.label(),
                                            quote.hash,
                                            quote.estimated_tokens()
                                        )),
                                )
                                .when(stale, |chip| {
                                    chip.child(
                                        Button::new(("refresh-quote", q_ix))
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Refresh", "Actualizar"))
                                            .accessibility_label(format!("{}: {}", crate::i18n::t("Refresh code quote", "Actualizar cita de código"), quote.label()))
                                            .tooltip(crate::i18n::t(
                                                "Reload updated lines from disk",
                                                "Releer líneas actualizadas desde disco",
                                            ))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.refresh_code_quote(q_ix, cx);
                                            })),
                                    )
                                })
                                .child(
                                    div()
                                        .id(("rm-quote", q_ix))
                                        .map(|b| cockpit_button::keyboard_button(b, format!("{}: {}", crate::i18n::t("Remove code quote", "Quitar cita de código"), quote.label())))
                                        .cursor_pointer()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .hover(|s| s.text_color(cx.theme().danger))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if q_ix < this.code_quotes.len() {
                                                this.code_quotes.remove(q_ix);
                                                this.schedule_draft_write(false, cx);
                                                cx.notify();
                                            }
                                        }))
                                        .child("×"),
                                )
                        })),
                )
            })
            .when_some(active_auto_resume, |col, (ar_tid, resume_ts)| {
                let now = chrono::Utc::now().timestamp();
                let rem = (resume_ts - now).max(0);
                let h = rem / 3600;
                let m = (rem % 3600) / 60;
                let s = rem % 60;
                let rem_str = if h > 0 {
                    format!("{h}h {m:02}m {s:02}s")
                } else {
                    format!("{m}m {s:02}s")
                };
                let target_local = chrono::DateTime::from_timestamp(resume_ts, 0)
                    .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
                    .unwrap_or_default();
                let text_col = if is_dark { rgb(0xfcd34d) } else { rgb(0xb45309) };
                col.child(
                    h_flex()
                        .w_full()
                        .p_2()
                        .gap_2()
                        .rounded(crate::theme::radius::control())
                        .border_1()
                        .border_color(rgba(0xf59e0b55))
                        .bg(rgba(0xf59e0b16))
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(text_col)
                                .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                    format!(
                                        "Limit reached · Auto-resumes in {rem_str} ({target_local})"
                                    )
                                } else {
                                    format!(
                                        "Límite alcanzado · Reanuda automáticamente en {rem_str} ({target_local})"
                                    )
                                }),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .gap_1()
                                .child(
                                    Button::new("auto-resume-now-btn")
                                        .xsmall()
                                        .primary()
                                        .label(crate::i18n::t("Retry now", "Reintentar ya"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.run_auto_resume_for_thread(ar_tid, cx);
                                        })),
                                )
                                .child(
                                    Button::new("auto-resume-cancel-btn")
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Cancel wait", "Cancelar espera"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(t) = this.threads.iter_mut().find(|x| x.id == ar_tid) {
                                                t.auto_resume_at = None;
                                                t.auto_resume_prompt = None;
                                            }
                                            this.save_workspace_snapshot();
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
            })
            .when_some(self.prompt_opt_notice.clone(), |col, msg| {
                let pill_bg = crate::theme::current_palette().pill_bg;
                col.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_end()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .px_2()
                                .py(ui_px(2.))
                                .rounded_full()
                                .bg(pill_bg)
                                .border_1()
                                .border_color(hairline)
                                .child(
                                    Icon::new(LucideIconName::Sparkles)
                                        .size(ui_px(11.))
                                        .text_color(muted),
                                )
                                .child(
                                    div()
                                        .max_w(ui_px(340.))
                                        .truncate()
                                        .text_size(ui_px(10.5))
                                        .text_color(muted)
                                        .child(msg),
                                )
                                .child(
                                    div()
                                        .id("dismiss-prompt-opt-notice")
                                        .map(|b| cockpit_button::keyboard_button(b, crate::i18n::t("Dismiss notice", "Cerrar aviso")))
                                        .cursor_pointer()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .hover(|s| s.text_color(cx.theme().foreground))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.prompt_opt_notice = None;
                                            cx.notify();
                                        }))
                                        .child("×"),
                                ),
                        ),
                )
            })
    }
}

pub(in crate::app) fn is_attach_notice_error(msg: &str) -> bool {
    let low = msg.trim().to_ascii_lowercase();
    low.starts_with('⚠')
        || low.contains("error")
        || low.contains("inválid")
        || low.contains("invalid")
        || low.contains("no se pudo")
        || low.contains("no se restauró")
        || low.contains("no hay ")
        || low.contains("espera a que")
        || low.contains("abre una carpeta")
        || low.starts_with("no active chat")
        || low.starts_with("no user message")
        || low.starts_with("wait for the current turn")
        || low.starts_with("open a project folder")
        || low.contains("demasiado")
        || low.contains("falló")
        || low.contains("failed")
        || low.contains("unavailable")
        || low.contains("could not")
        || low.contains("couldn't")
}
