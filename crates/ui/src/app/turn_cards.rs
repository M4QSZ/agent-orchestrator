//! Barra de copiado rápido por turno y tarjeta de diagnóstico de fallos.
// cockpit-size: Turn copy bar, prompt split popover, and failure diagnostic card share turn state and clipboard handlers.

use crate::readability::ui_px;
use super::*;

pub(super) fn starred_output_color(is_dark: bool) -> gpui::Hsla {
    gpui::rgb_to_hsla(if is_dark { rgb(0xfbbf24) } else { rgb(0xd97706) })
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_copy_bar(&self, turn: &ChatTurn, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let chip_bg = pal.pill_bg;
        let chip_border = pal.border;
        let hover_bg = pal.row_hover;
        let turn_id = turn.id;
        let is_starred = turn.starred;
        let active_tid = self.active_thread;
        let star_gold = starred_output_color(is_dark);
        let copied = self.copied_turn.is_some_and(|(id, at)| id == turn_id && at.elapsed() < std::time::Duration::from_secs(2));
        let parts = self.cached_copy_parts(turn_id, &turn.markdown_text);
        let total_parts = parts.len();
        let show_parts_popover = total_parts >= 2;
        let verifiable_files: Vec<String> = turn
            .modified_files
            .iter()
            .map(|f| f.path.clone())
            .filter(|p| {
                p.ends_with(".rs") || p.ends_with(".ts") || p.ends_with(".tsx") || p.ends_with(".py")
            })
            .collect();
        let can_verify = !turn.is_user && !verifiable_files.is_empty();
        let check_state = self.turn_checks.get(&turn_id).cloned();
        let check_cwd = turn.working_dir.clone();
        let view_more = cx.entity().clone();
        let files_for_menu = verifiable_files.clone();
        let cwd_for_menu = check_cwd.clone();
        let show_verify_in_menu = can_verify && check_state.is_none();

        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_1()
            .pt_1()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                crate::chat_clipboard::suppress_text_selection(cx);
            })
            .child(
                h_flex()
                    .id(("copy-answer", turn_id))
                    .px_1p5()
                    .py(ui_px(2.))
                    .rounded(crate::theme::radius::compact())
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .text_size(ui_px(11.))
                    .text_color(if copied { fg } else { muted })
                    .hover(move |s| s.bg(hover_bg).text_color(fg))
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        crate::chat_clipboard::suppress_text_selection(cx);
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(full) = this
                            .active_thread_ref()
                            .and_then(|t| t.turns.iter().find(|tu| tu.id == turn_id))
                            .map(|tu| tu.markdown_text.trim().to_string())
                            .filter(|s| !s.is_empty())
                        {
                            crate::chat_clipboard::copy_text_reliable(&full, cx);
                            orchestrator_runtime::ui_sounds::play(
                                orchestrator_runtime::ui_sounds::SoundCue::CopyTick,
                            );
                            this.copied_turn = Some((turn_id, std::time::Instant::now()));
                            cx.notify();
                        }
                    }))
                    .child(Icon::new(if copied { LucideIconName::Check } else { LucideIconName::Copy }).size(ui_px(11.5)))
                    .child(if copied {
                        crate::i18n::t("Copied", "Copiado")
                    } else {
                        crate::i18n::t("Copy", "Copiar")
                    }),
            )
            .when_some(active_tid, |row, tid| {
                row.child(
                    h_flex()
                        .id(("star-answer", turn_id))
                        .px_1p5()
                        .py(ui_px(2.))
                        .rounded(crate::theme::radius::compact())
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(if is_starred { star_gold } else { muted })
                        .hover(move |s| {
                            s.bg(hover_bg)
                                .text_color(if is_starred { star_gold } else { fg })
                        })
                        .tooltip(move |w, cx| {
                            make_wrapped_tooltip(
                                if is_starred {
                                    crate::i18n::tr(lang, "Remove from starred", "Quitar de favoritos")
                                } else {
                                    crate::i18n::tr(lang, "Star output", "Marcar como favorito")
                                }
                                .into(),
                                w,
                                cx,
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_star_turn(tid, turn_id, cx);
                        }))
                        .child(
                            Icon::empty()
                                .data(if is_starred {
                                    sidebar_rows::STAR_FILLED_ICON_SVG
                                } else {
                                    sidebar_rows::STAR_OUTLINE_ICON_SVG
                                })
                                .size(ui_px(12.)),
                        ),
                )
            })
            .when(show_parts_popover, |row| {
                row.child(render_copy_parts_popover(
                    ("copy-parts-pop", turn_id),
                    ("copy-parts-btn", turn_id),
                    ("copy-parts-scroll", turn_id),
                    "copy-part-pop",
                    turn_id,
                    Anchor::BottomLeft,
                    format!(
                        "{} ({total_parts})",
                        crate::i18n::t("Sections", "Apartados")
                    ),
                    crate::i18n::t(
                        "View and copy specific sections of the response",
                        "Ver y copiar apartados específicos de la respuesta",
                    ),
                    parts.clone(),
                    cx.theme().is_dark(),
                ))
            })
            .child(
                // Compact overflow menu grouping secondary turn actions (Fork / 2da opinión / Verificar)
                style_menu_popover(
                    Popover::new(("turn-more-pop", turn_id))
                        .anchor(Anchor::BottomLeft),
                    cx.theme().is_dark(),
                )
                    .trigger(
                        Button::new(("turn-more-btn", turn_id))
                            .xsmall()
                            .ghost()
                            .label("···")
                            .tooltip(crate::i18n::t(
                                "More actions (Fork, 2nd opinion, Verify)",
                                "Más acciones (Fork, 2da opinión, Verificar)",
                            )),
                    )
                    .content(move |_, window, pop_cx| {
                        let dark_now = pop_cx.theme().is_dark();
                        let pal = floating_palette(dark_now);
                        let p_fg = pop_cx.theme().foreground;
                        let p_muted = pop_cx.theme().muted_foreground;
                        let p_hover = pal.row_hover;
                        let v_fork = view_more.clone();
                        let v_op = view_more.clone();
                        let v_ver = view_more.clone();
                        let ver_files = files_for_menu.clone();
                        let ver_cwd = cwd_for_menu.clone();

                        v_flex()
                                .id(("turn-more-menu", turn_id))
                                .w(clamped_popover_w(POPOVER_MENU_W, window))
                                .max_h(clamped_popover_max_h(POPOVER_MENU_MAX_H, window))
                                .overflow_y_scroll()
                                .gap(ui_px(2.))
                                .child(menu_section_header(
                                    crate::i18n::t("ACTIONS", "ACCIONES"),
                                    p_muted,
                                ))
                                .child(
                                    h_flex()
                                        .id(("fork-turn", turn_id))
                                        .w_full()
                                        .px_2p5()
                                        .py(ui_px(6.5))
                                        .rounded(crate::theme::radius::control())
                                        .items_center()
                                        .gap_2()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(p_hover))
                                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                            v_fork.update(cx, |this, cx| this.fork_thread_at_turn(turn_id, window, cx));
                                            pop.dismiss(window, cx);
                                        }))
                                        .child(Icon::new(LucideIconName::Plus).size(ui_px(13.)).text_color(p_muted))
                                        .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..p_fg }).child(crate::i18n::t("Fork from here", "Bifurcar desde aquí"))),
                                )
                                .child(
                                    h_flex()
                                        .id(("second-opinion-turn", turn_id))
                                        .w_full()
                                        .px_2p5()
                                        .py(ui_px(6.5))
                                        .rounded(crate::theme::radius::control())
                                        .items_center()
                                        .gap_2()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(p_hover))
                                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                            v_op.update(cx, |this, cx| this.request_second_opinion(turn_id, window, cx));
                                            pop.dismiss(window, cx);
                                        }))
                                        .child(Icon::new(LucideIconName::Sparkles).size(ui_px(13.)).text_color(p_muted))
                                        .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..p_fg }).child(crate::i18n::t("Get 2nd opinion", "Pedir 2da opinión"))),
                                )
                                .when(show_verify_in_menu, |menu| {
                                    menu.child(
                                        h_flex()
                                            .id(("verify-turn", turn_id))
                                            .w_full()
                                            .px_2p5()
                                            .py(ui_px(6.5))
                                            .rounded(crate::theme::radius::control())
                                            .items_center()
                                            .gap_2()
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(p_hover))
                                            .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                                v_ver.update(cx, |this, cx| {
                                                    this.run_turn_verification(
                                                        turn_id,
                                                        ver_cwd.clone(),
                                                        ver_files.clone(),
                                                        cx,
                                                    );
                                                });
                                                pop.dismiss(window, cx);
                                            }))
                                            .child(Icon::new(LucideIconName::Check).size(ui_px(13.)).text_color(p_muted))
                                            .child(div().text_xs().text_color(gpui::Hsla { alpha: 0.9, ..p_fg }).child(crate::i18n::t("Verify build", "Verificar compilación"))),
                                    )
                                })
                        }),
            )
            .when(turn.status == AgentStatus::Error || turn.error_text.is_some(), |bar| {
                bar.child(
                    Button::new(("resume-cut-turn", turn_id))
                        .xsmall()
                        .outline()
                        .label(crate::i18n::t("Continue from here", "Continuar donde quedó"))
                        .tooltip(crate::i18n::t(
                            "Resume from saved partial text/code without losing progress",
                            "Reanudar desde el texto/código parcial guardado sin perder progreso",
                        ))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.continue_from_partial_turn(turn_id, window, cx);
                        })),
                )
            })
            .when(can_verify, |bar| {
                match check_state {
                    None => bar,
                    Some(TurnCheckState::Running) => bar.child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded(crate::theme::radius::compact())
                            .bg(chip_bg)
                            .border_1()
                            .border_color(chip_border)
                            .text_size(ui_px(11.))
                            .text_color(muted)
                            .child(crate::i18n::t("Verifying…", "Verificando…")),
                    ),
                    Some(TurnCheckState::Passed) => bar.child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .px_2()
                            .py_0p5()
                            .rounded_full()
                            .bg(chip_bg)
                            .border_1()
                            .border_color(chip_border)
                            .text_size(ui_px(11.))
                            .text_color(fg)
                            .child(Icon::new(LucideIconName::Check).size(ui_px(10.5)).text_color(fg))
                            .child(crate::i18n::t("Build OK", "Compila OK")),
                    ),
                    Some(TurnCheckState::Busy(reason)) => {
                        let tip = clip_chars(&reason, 240);
                        let retry_cwd = check_cwd.clone();
                        let retry_files = verifiable_files.clone();
                        bar.child(
                            Button::new(("retry-verify-turn", turn_id))
                                .xsmall()
                                .outline()
                                .label(crate::i18n::t(
                                    "↻ Busy · Retry verify",
                                    "↻ Ocupado · Reintentar",
                                ))
                                .tooltip(tip)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.run_turn_verification(
                                        turn_id,
                                        retry_cwd.clone(),
                                        retry_files.clone(),
                                        cx,
                                    );
                                })),
                        )
                    }
                    Some(TurnCheckState::Failed(err)) => {
                        let tip = clip_chars(&err, 240);
                        let fix_prompt = format!(
                            "Corrige este error de verificación:\n```text\n{err}\n```"
                        );
                        bar.child(
                            Button::new(("autofix-turn", turn_id))
                                .xsmall()
                                .danger()
                                .label(crate::i18n::t("✗ Error · Auto-fix", "✗ Error · Auto-reparar"))
                                .tooltip(tip)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.prompt_input.update(cx, |i, cx| {
                                        i.set_value(fix_prompt.clone(), window, cx);
                                        i.focus(window, cx);
                                    });
                                    cx.notify();
                                })),
                        )
                    }
                }
            })
            .when(turn.usage.total() > 0, |row| {
                let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
                let short = format!("{} tok", fmt_tokens(turn.usage.total_for(turn.kind)));
                let mut tip = if is_en {
                    format!(
                        "Turn tokens\nInput: {}\nOutput: {}",
                        fmt_tokens(turn.usage.input),
                        fmt_tokens(turn.usage.output),
                    )
                } else {
                    format!(
                        "Tokens del turno\nEntrada: {}\nSalida: {}",
                        fmt_tokens(turn.usage.input),
                        fmt_tokens(turn.usage.output),
                    )
                };
                if turn.usage.cache > 0 {
                    tip.push_str(&format!(
                        "\n{}: {}",
                        crate::i18n::t("Cache", "Caché"),
                        fmt_tokens(turn.usage.cache)
                    ));
                }
                if turn.usage.has_cost {
                    tip.push_str(&format!(
                        "\n{}: ${:.4}",
                        crate::i18n::t("Estimated cost", "Costo estimado"),
                        turn.usage.cost
                    ));
                }
                row.child(
                    div()
                        .id(("turn-tok-pill", turn_id))
                        .ml_auto()
                        .px_1p5()
                        .py_0p5()
                        .rounded(crate::theme::radius::compact())
                        .bg(chip_bg)
                        .border_1()
                        .border_color(chip_border)
                        .text_size(ui_px(10.))
                        .text_color(muted)
                        .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                        .child(short),
                )
            })
    }

    pub(in crate::app) fn render_failure_card(&self, turn: &ChatTurn, error: &str, cx: &mut Context<Self>) -> impl IntoElement {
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
        let card_bg = pal.pill_bg;
        let card_border = pal.border;
        let tag_bg = pal.pill_active_bg;
        let (icon_name, icon_color): (LucideIconName, gpui::Hsla) = if is_interrupted {
            (LucideIconName::Square, muted)
        } else if is_warn {
            (LucideIconName::TriangleAlert, gpui::rgb_to_hsla(pal.warn))
        } else {
            (LucideIconName::TriangleAlert, gpui::rgb_to_hsla(pal.err))
        };
        let redacted_err = orchestrator_runtime::diagnostics::redact_secrets(error);
        let first_line = redacted_err
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(|l| clip_chars(l, 130))
            .unwrap_or_default();
        let show_tech_err = self.space_display().raw_console_and_tech_errors;
        let inline_summary = if error.to_ascii_lowercase().contains("failed to drain session") {
            crate::i18n::t("The provider did not finish the session. Retry or change models.",
                "El proveedor no terminó la sesión. Reintenta o cambia de modelo.").to_string()
        } else if show_tech_err && !first_line.is_empty() {
            first_line.clone()
        } else {
            help.to_string()
        };
        let console_tail: Vec<String> = if !show_tech_err { Vec::new() } else {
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
        let detail_bg = if is_dark { rgba(0x00000028) } else { rgba(0x00000006) };
        let detail_border = if is_dark { rgba(0xffffff0e) } else { rgba(0x0000000e) };

        v_flex()
            .w_full()
            .px_3()
            .py_2()
            .gap_1p5()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .border_1()
            .border_color(card_border)
            .bg(card_bg)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .id(("turn-error-hdr-toggle", turn_id))
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.expanded_failures.remove(&turn_id) {
                                    this.expanded_failures.insert(turn_id);
                                }
                                cx.notify();
                            }))
                            .child(if is_interrupted {
                                render_interrupted_glyph(is_dark).into_any_element()
                            } else {
                                Icon::new(icon_name)
                                    .size(ui_px(13.))
                                    .text_color(icon_color)
                                    .into_any_element()
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_1p5()
                                    .py(ui_px(0.5))
                                    .rounded(crate::theme::radius::compact())
                                    .bg(tag_bg)
                                    .text_size(ui_px(9.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(tag),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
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
                                Button::new(("turn-error-retry", turn_id))
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(if is_interrupted {
                                        crate::i18n::t("Continue", "Continuar")
                                    } else {
                                        crate::i18n::t("Retry", "Reintentar")
                                    })
                                    .tooltip(crate::i18n::t(
                                        "Resume or retry from where it left off",
                                        "Reanudar o reintentar desde donde quedó",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.continue_from_partial_turn(turn_id, window, cx);
                                    })),
                            )
                            .child(
                                Button::new(("turn-error-toggle", turn_id))
                                    .xsmall()
                                    .ghost()
                                    .icon(if expanded {
                                        LucideIconName::ChevronUp
                                    } else {
                                        LucideIconName::ChevronDown
                                    })
                                    .label(if expanded {
                                        crate::i18n::t("Hide", "Ocultar")
                                    } else {
                                        crate::i18n::t("Details", "Detalle")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.expanded_failures.remove(&turn_id) {
                                            this.expanded_failures.insert(turn_id);
                                        }
                                        cx.notify();
                                    })),
                            )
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
            .when(expanded, |card| {
                let preview = clip_chars(&redacted_err, 8_000);
                let line_col: gpui::Hsla = if is_error {
                    gpui::Hsla { alpha: 0.90, ..fg }
                } else {
                    gpui::Hsla { alpha: 0.82, ..fg }
                };
                card.child(
                    div()
                        .text_size(ui_px(11.))
                        .whitespace_normal()
                        .text_color(muted)
                        .child(format!(
                            "{}: {help}",
                            crate::i18n::t("What to do", "Qué hacer")
                        )),
                )
                .when(!preview.trim().is_empty(), |c| {
                    c.child(
                        div()
                            .id(("turn-error-text", turn_id))
                            .w_full()
                            .max_h(ui_px(240.))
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
                                    .max_h(ui_px(160.))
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
                })
            })
    }

}
