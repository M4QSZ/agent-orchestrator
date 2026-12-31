//! Barra de copiado rápido y acciones por turno del asistente.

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
        let chip_border = pal.hairline;
        let hover_bg = pal.row_hover;
        let turn_id = turn.id;
        let is_starred = turn.starred;
        let console_available = self.space_display().raw_console_and_tech_errors
            && !turn.ansi_lines.is_empty();
        let console_visible = turn.show_raw;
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
                                .when(console_available, |menu| {
                            let owner = view_more.clone();
                            let label = if console_visible {
                                crate::i18n::t("Hide console output", "Ocultar salida de consola")
                            } else {
                                crate::i18n::t("Show console output", "Ver salida de consola")
                            };
                            menu.child(
                                Button::new(("toggle-raw", turn_id))
                                    .small()
                                    .ghost()
                                    .w_full()
                                    .justify_start()
                                    .icon(LucideIconName::SquareTerminal)
                                    .label(label)
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        owner.update(cx, |this, cx| {
                                            if let Some(thread) = this.active_thread_mut()
                                                && Some(thread.id) == active_tid
                                                && let Some(turn) = thread.turns.iter_mut().find(|t| t.id == turn_id)
                                            {
                                                turn.show_raw = !turn.show_raw;
                                                cx.notify();
                                            }
                                        });
                                        pop.dismiss(window, cx);
                                    })),
                            )
                        })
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
            .when(turn.status == AgentStatus::Error && turn.error_text.is_none(), |bar| {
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
                            .child(
                                Icon::new(LucideIconName::Check)
                                    .size(ui_px(10.5))
                                    .text_color(cx.theme().primary),
                            )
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
}
