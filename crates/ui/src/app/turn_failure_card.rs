//! Línea editorial de fallos, saldo, cuota y pausas (cerrada sin caja; desplegada en tarjeta compacta).

#[path = "turn_failure_card_meta.rs"]
mod meta;

use crate::readability::ui_px;
use super::*;

/// Superficie y borde nativos del tema para tarjetas del chat (Tareas, Archivos, Fallos/Saldo, Subagentes).
pub(super) fn turn_card_chrome(pal: crate::theme::ActivePalette) -> (gpui::Rgba, gpui::Rgba) {
    (pal.glass_card_bg(), pal.border)
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_failure_card(
        &self,
        thread_id: ThreadId,
        turn: &ChatTurn,
        is_latest_assistant: bool,
        thread_auto_resume: Option<i64>,
        error: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let turn_id = turn.id;
        let failure_kind = classify_failure(error);
        let pres = meta::failure_presentation(failure_kind);
        let is_error = !pres.is_interrupted && !pres.is_warn;
        let expanded = pres.can_expand && self.expanded_failures.contains(&turn_id);
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let quota_auto_resume = (failure_kind == FailureKind::Quota && is_latest_assistant)
            .then_some(thread_auto_resume)
            .flatten();
        let quota_wait_label = if failure_kind == FailureKind::Quota {
            let windows = self.account_telemetry[kind_slot(turn.kind)]
                .as_ref()
                .map(|t| t.windows.as_slice())
                .unwrap_or(&[]);
            meta::resolve_quota_wait_label(error, quota_auto_resume, windows, is_en)
        } else {
            None
        };

        let pal = crate::theme::current_palette();
        let is_dark = pal.is_dark;
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let row_hover = pal.row_hover;
        let (card_bg, card_border) = turn_card_chrome(pal);
        let accent: gpui::Hsla = if pres.is_interrupted {
            muted
        } else if pres.is_warn {
            gpui::rgb_to_hsla(pal.warn)
        } else {
            gpui::rgb_to_hsla(pal.err)
        };

        let redacted_err = orchestrator_runtime::diagnostics::redact_secrets(error);
        let show_tech_err = self.space_display().raw_console_and_tech_errors;
        let console_tail: Vec<String> = if !expanded || !show_tech_err {
            Vec::new()
        } else {
            collect_turn_ansi_tail(&turn.ansi_lines, 18)
                .into_iter()
                .map(|l| orchestrator_runtime::diagnostics::redact_secrets(&l))
                .filter(|l| !l.trim().is_empty())
                .collect()
        };
        let full_copy = if expanded {
            meta::build_failure_copy_payload(turn, &redacted_err, &console_tail, is_en)
        } else {
            String::new()
        };
        let detail_bg = if is_dark { rgba(0x00000024) } else { rgba(0x00000006) };
        let detail_border = pal.hairline;
        let toggle_tip = if expanded {
            crate::i18n::t("Hide error details", "Ocultar detalle del error")
        } else {
            crate::i18n::t("Show error details", "Ver detalle del error")
        };

        v_flex()
            .w_full()
            .when(pres.can_expand, |d| d.max_w(ui_px(480.)))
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
                            .id(("turn-error-hdr-toggle", turn_id))
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .px_1p5()
                            .py(ui_px(3.))
                            .rounded(crate::theme::radius::compact())
                            .when(pres.can_expand, |row| {
                                row.cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(toggle_tip.into(), w, cx)
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.expanded_failures.remove(&turn_id) {
                                            this.expanded_failures.insert(turn_id);
                                        }
                                        cx.notify();
                                    }))
                            })
                            .child(if pres.is_interrupted {
                                render_interrupted_glyph(is_dark).into_any_element()
                            } else {
                                Icon::new(LucideIconName::TriangleAlert)
                                    .size(ui_px(12.))
                                    .text_color(accent)
                                    .into_any_element()
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(accent)
                                    .child(pres.tag),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .child("·"),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(pres.title),
                            )
                            .when_some(quota_wait_label, |row, wait_txt| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .child(format!("· {wait_txt}")),
                                )
                            })
                            .when(pres.can_expand, |row| {
                                row.child(
                                    Icon::new(if expanded {
                                        LucideIconName::ChevronUp
                                    } else {
                                        LucideIconName::ChevronDown
                                    })
                                    .size(ui_px(12.))
                                    .text_color(muted),
                                )
                            }),
                    )
                    .child(
                        div().flex_shrink_0().child(
                            Button::new(("turn-error-retry", turn_id))
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::RefreshCw)
                                .label(if pres.is_interrupted {
                                    crate::i18n::t("Continue", "Continuar")
                                } else {
                                    crate::i18n::t("Retry", "Reintentar")
                                })
                                .tooltip(crate::i18n::t(
                                    "Resume or retry from where it left off",
                                    "Reanudar o reintentar desde donde quedó",
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if quota_auto_resume.is_some() {
                                        this.run_auto_resume_for_thread(thread_id, cx);
                                    } else {
                                        this.continue_from_partial_turn(turn_id, window, cx);
                                    }
                                })),
                        ),
                    ),
            )
            .when(expanded, |wrap| {
                let preview = clip_chars(&redacted_err, 8_000);
                let line_col: gpui::Hsla = if is_error {
                    gpui::Hsla { alpha: 0.90, ..fg }
                } else {
                    gpui::Hsla { alpha: 0.82, ..fg }
                };
                wrap.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(card_border)
                        .bg(card_bg)
                        .px_2p5()
                        .py_2()
                        .gap_2()
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(ui_px(11.))
                                        .whitespace_normal()
                                        .text_color(muted)
                                        .child(pres.help),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1()
                                        .when(!full_copy.trim().is_empty(), |row| {
                                            row.child(
                                                Clipboard::new(("turn-error-copy", turn_id))
                                                    .xsmall()
                                                    .tooltip(crate::i18n::t(
                                                        "Copy error and last console lines",
                                                        "Copiar error y últimas líneas de consola",
                                                    ))
                                                    .value(full_copy),
                                            )
                                        })
                                        .when(!self.bug_logs.is_empty(), |row| {
                                            row.child(
                                                Button::new(("turn-error-open-bugs", turn_id))
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(LucideIconName::Bug)
                                                    .tooltip(crate::i18n::t(
                                                        "Open full error viewer (Ctrl+Shift+E)",
                                                        "Abrir el visor completo de errores (Ctrl+Shift+E)",
                                                    ))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.open_bug_detector(cx);
                                                    })),
                                            )
                                        }),
                                ),
                        )
                        .child(meta::render_error_log_blocks(
                            turn_id,
                            preview.clone(),
                            preview != redacted_err,
                            console_tail,
                            is_en,
                            line_col,
                            muted,
                            detail_bg,
                            detail_border,
                        )),
                )
            })
    }
}
