//! Tarjeta sobria de fallos, saldo, cuota y pausas, alineada al sistema visual del chat.

use crate::readability::ui_px;
use super::*;

/// Superficie y borde hairline compartidos para tarjetas del chat (Tareas, Archivos, Saldo/Fallos).
pub(super) fn turn_card_chrome(pal: crate::theme::ActivePalette) -> (gpui::Rgba, gpui::Rgba) {
    let bg = if pal.high_contrast {
        pal.card
    } else if pal.glass {
        pal.glass_card_bg()
    } else {
        gpui::Rgba { alpha: if pal.is_dark { 0.30 } else { 0.70 }, ..pal.card }
    };
    let border = if pal.high_contrast {
        pal.border
    } else {
        gpui::Rgba { alpha: if pal.is_dark { 0.58 } else { 0.72 }, ..pal.border }
    };
    (bg, border)
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_failure_card(
        &self,
        turn: &ChatTurn,
        error: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let turn_id = turn.id;
        let kind = classify_failure(error);
        let (tag, title, help) = match kind {
            FailureKind::Quota => (
                crate::i18n::t("Quota", "Cuota"),
                crate::i18n::t("Temporary usage limit", "Límite temporal de uso"),
                crate::i18n::t(
                    "Wait for quota reset or pick another available model.",
                    "Espera el reinicio de la cuota o elige otro modelo disponible.",
                ),
            ),
            FailureKind::Credits => (
                crate::i18n::t("Balance", "Saldo"),
                crate::i18n::t("Out of credits or plan quota", "Sin saldo o cuota del plan"),
                crate::i18n::t(
                    "Check your plan and credits in Usage, or pick another model.",
                    "Revisa el plan y los créditos en Usos, o elige otro modelo.",
                ),
            ),
            FailureKind::Context => (
                crate::i18n::t("Context", "Contexto"),
                crate::i18n::t("Context too large", "Contexto demasiado grande"),
                crate::i18n::t(
                    "Shorten the message or use /compact if history is the issue.",
                    "Acorta el mensaje o usa /compact si el problema es el historial.",
                ),
            ),
            FailureKind::Region => (
                crate::i18n::t("Network / VPN", "Red / VPN"),
                crate::i18n::t("Region or network restriction", "Acceso limitado por región o red"),
                crate::i18n::t(
                    "Check provider availability or enable Proton VPN App-Only.",
                    "Revisa la disponibilidad del proveedor o activa Proton VPN Solo App.",
                ),
            ),
            FailureKind::Access => (
                crate::i18n::t("Session", "Sesión"),
                crate::i18n::t("Access denied", "Acceso rechazado"),
                crate::i18n::t(
                    "Check your account and provider permissions in Accounts.",
                    "Revisa la cuenta y los permisos del proveedor en Cuentas.",
                ),
            ),
            FailureKind::Interrupted => (
                crate::i18n::t("Paused", "Pausa"),
                crate::i18n::t("Response interrupted", "Respuesta interrumpida"),
                crate::i18n::t(
                    "You can continue the turn without losing history.",
                    "Puedes continuar el turno sin perder el historial.",
                ),
            ),
            FailureKind::Other => (
                crate::i18n::t("Failed", "Fallo"),
                crate::i18n::t("Response did not complete", "La respuesta no se completó"),
                crate::i18n::t(
                    "Open details to inspect the error.",
                    "Abre el detalle para ver el error.",
                ),
            ),
        };

        let is_interrupted = matches!(kind, FailureKind::Interrupted);
        let is_warn = matches!(kind, FailureKind::Quota | FailureKind::Credits | FailureKind::Context);
        let is_error = !is_interrupted && !is_warn;
        let expanded = self.expanded_failures.contains(&turn_id);
        let pal = crate::theme::current_palette();
        let is_dark = pal.is_dark;
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let (card_bg, base_border) = turn_card_chrome(pal);
        let accent: gpui::Hsla = if is_interrupted {
            muted
        } else if is_warn {
            gpui::rgb_to_hsla(pal.warn)
        } else {
            gpui::rgb_to_hsla(pal.err)
        };
        let card_border: gpui::Hsla = if pal.high_contrast || is_interrupted {
            gpui::rgb_to_hsla(base_border)
        } else {
            gpui::Hsla { alpha: if is_dark { 0.34 } else { 0.42 }, ..accent }
        };
        let tag_bg: gpui::Hsla = if is_interrupted {
            gpui::rgb_to_hsla(pal.pill_active_bg)
        } else {
            gpui::Hsla { alpha: if is_dark { 0.14 } else { 0.12 }, ..accent }
        };
        let action_bg = gpui::Rgba { alpha: if is_dark { 0.62 } else { 0.78 }, ..pal.pill_bg };
        let action_hover = pal.pill_active_bg;
        let row_hover = pal.row_hover;

        let redacted_err = orchestrator_runtime::diagnostics::redact_secrets(error);
        let first_line = redacted_err
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(|l| clip_chars(l, 120))
            .unwrap_or_default();
        let show_tech_err = self.space_display().raw_console_and_tech_errors;
        let inline_summary = if error.to_ascii_lowercase().contains("failed to drain session") {
            crate::i18n::t(
                "The provider did not finish the session. Retry or change models.",
                "El proveedor no terminó la sesión. Reintenta o cambia de modelo.",
            )
            .to_string()
        } else if show_tech_err && !first_line.is_empty() {
            first_line
        } else {
            help.to_string()
        };
        let console_tail: Vec<String> = if !show_tech_err {
            Vec::new()
        } else {
            collect_turn_ansi_tail(&turn.ansi_lines, 18)
        }
        .into_iter()
        .map(|l| orchestrator_runtime::diagnostics::redact_secrets(&l))
        .filter(|l| !l.trim().is_empty())
        .collect();
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let full_copy = if console_tail.is_empty() {
            redacted_err.clone()
        } else if is_en {
            format!(
                "[{} · {}]\n{}\n\n--- Console (last {} lines) ---\n{}",
                kind_short(turn.kind),
                turn.model_label,
                redacted_err,
                console_tail.len(),
                console_tail.join("\n")
            )
        } else {
            format!(
                "[{} · {}]\n{}\n\n--- Consola (últimas {} líneas) ---\n{}",
                kind_short(turn.kind),
                turn.model_label,
                redacted_err,
                console_tail.len(),
                console_tail.join("\n")
            )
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
            .min_w_0()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .border_1()
            .border_color(card_border)
            .bg(card_bg)
            .overflow_hidden()
            .child(
                h_flex()
                    .w_full()
                    .px_2p5()
                    .py_1p5()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .id(("turn-error-hdr-toggle", turn_id))
                            .flex_1()
                            .min_w_0()
                            .px_1()
                            .py(ui_px(2.5))
                            .rounded(crate::theme::radius::compact())
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .tooltip(move |w, cx| make_wrapped_tooltip(toggle_tip.into(), w, cx))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.expanded_failures.remove(&turn_id) {
                                    this.expanded_failures.insert(turn_id);
                                }
                                cx.notify();
                            }))
                            .child(if is_interrupted {
                                render_interrupted_glyph(is_dark).into_any_element()
                            } else {
                                Icon::new(LucideIconName::TriangleAlert)
                                    .size(ui_px(13.))
                                    .text_color(accent)
                                    .into_any_element()
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_2()
                                    .py(ui_px(0.5))
                                    .rounded_full()
                                    .bg(tag_bg)
                                    .text_size(ui_px(10.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(accent)
                                    .child(tag),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(title),
                            )
                            .when(!expanded && !inline_summary.is_empty(), |row| {
                                row.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .truncate()
                                        .child(format!("· {inline_summary}")),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(
                                h_flex()
                                    .id(("turn-error-retry", turn_id))
                                    .px_2()
                                    .py(ui_px(3.5))
                                    .rounded(crate::theme::radius::compact())
                                    .bg(action_bg)
                                    .items_center()
                                    .gap_1p5()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(action_hover))
                                    .tooltip(|w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::t(
                                                "Resume or retry from where it left off",
                                                "Reanudar o reintentar desde donde quedó",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.continue_from_partial_turn(turn_id, window, cx);
                                    }))
                                    .child(Icon::new(LucideIconName::RefreshCw).size(ui_px(11.5)).text_color(fg))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(if is_interrupted {
                                                crate::i18n::t("Continue", "Continuar")
                                            } else {
                                                crate::i18n::t("Retry", "Reintentar")
                                            }),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .id(("turn-error-toggle", turn_id))
                                    .size(ui_px(26.))
                                    .rounded(crate::theme::radius::compact())
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .tooltip(move |w, cx| make_wrapped_tooltip(toggle_tip.into(), w, cx))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.expanded_failures.remove(&turn_id) {
                                            this.expanded_failures.insert(turn_id);
                                        }
                                        cx.notify();
                                    }))
                                    .child(
                                        Icon::new(if expanded {
                                            LucideIconName::ChevronUp
                                        } else {
                                            LucideIconName::ChevronDown
                                        })
                                        .size(ui_px(12.5))
                                        .text_color(muted),
                                    ),
                            ),
                    ),
            )
            .when(expanded, |card| {
                let preview = clip_chars(&redacted_err, 8_000);
                let line_col: gpui::Hsla = if is_error {
                    gpui::Hsla { alpha: 0.90, ..fg }
                } else {
                    gpui::Hsla { alpha: 0.82, ..fg }
                };
                card.child(
                    v_flex()
                        .w_full()
                        .border_t_1()
                        .border_color(pal.hairline)
                        .px_3()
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
                                        .child(help),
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
                        .when(!preview.trim().is_empty(), |c| {
                            c.child(
                                div()
                                    .id(("turn-error-text", turn_id))
                                    .w_full()
                                    .max_h(ui_px(220.))
                                    .overflow_y_scroll()
                                    .px_2p5()
                                    .py_2()
                                    .rounded(crate::theme::radius::control())
                                    .border_1()
                                    .border_color(detail_border)
                                    .bg(detail_bg)
                                    .font_family(crate::theme::MONO_FONT)
                                    .text_size(ui_px(11.))
                                    .whitespace_normal()
                                    .children(preview.lines().map(move |line| {
                                        div().text_color(line_col).child(line.to_owned())
                                    })),
                            )
                        })
                        .when(!console_tail.is_empty(), |c| {
                            c.child(
                                v_flex()
                                    .w_full()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(ui_px(10.))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(muted)
                                            .child(if is_en {
                                                format!("Console output ({} lines)", console_tail.len())
                                            } else {
                                                format!("Salida de consola ({} líneas)", console_tail.len())
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id(("turn-error-console-tail", turn_id))
                                            .w_full()
                                            .max_h(ui_px(150.))
                                            .overflow_y_scroll()
                                            .px_2p5()
                                            .py_1p5()
                                            .rounded(crate::theme::radius::control())
                                            .border_1()
                                            .border_color(detail_border)
                                            .bg(detail_bg)
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_size(ui_px(10.5))
                                            .whitespace_normal()
                                            .children(console_tail.into_iter().map(move |line| {
                                                div().text_color(muted).child(line)
                                            })),
                                    ),
                            )
                        })
                        .when(preview != redacted_err, |c| {
                            c.child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .child(crate::i18n::t(
                                        "Partial view. Copy keeps the full text.",
                                        "Vista parcial. Copiar conserva el texto completo.",
                                    )),
                            )
                        }),
                )
            })
    }
}
