//! Tarjetas detalladas de incidentes individuales en el modal de diagnóstico de errores.

use crate::readability::ui_px;
use super::*;

pub(in crate::app) fn bug_badge_colors(is_dark: bool, tag: &str) -> (gpui::Rgba, gpui::Rgba) {
            match tag {
                "Delegación" | "Permisos" => (
                    if is_dark { rgba(0xf59e0b22) } else { rgba(0xf59e0b1a) },
                    if is_dark { rgb(0xfbbf24) } else { rgb(0xb45309) },
                ),
                "Límite / Cuota" | "Sin créditos" | "Contexto lleno" => (
                    if is_dark { rgba(0xa855f724) } else { rgba(0xa855f71a) },
                    if is_dark { rgb(0xd8b4fe) } else { rgb(0x7e22ce) },
                ),
                "Región / VPN" | "Red / Conexión" | "Supabase" => (
                    if is_dark { rgba(0x3b82f624) } else { rgba(0x3b82f61a) },
                    if is_dark { rgb(0x93c5fd) } else { rgb(0x1d4ed8) },
                ),
                "Interrumpido" => (
                    if is_dark { rgba(0x94a3b822) } else { rgba(0x64748b1a) },
                    if is_dark { rgb(0xcbd5e1) } else { rgb(0x475569) },
                ),
                _ => (
                    if is_dark { rgba(0xef444424) } else { rgba(0xef44441a) },
                    if is_dark { rgb(0xfca5a5) } else { rgb(0xb91c1c) },
                ),
            }
}

impl AgentCockpitApp {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_bug_entry_card(
        &self,
        ix: usize,
        entry: &BugReportEntry,
        repeat_count: usize,
        is_dark: bool,
        muted: gpui::Hsla,
        hover_bg: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use orchestrator_runtime::diagnostics::{Category, humanize_entry, sanitize_error_snippet};
            let d = &entry.diag;
            let entry_id = entry.id;
            let expanded = self.expanded_bug_ids.contains(&entry_id);
            let human = humanize_entry(d);
            let (tag_bg, tag_fg) = bug_badge_colors(is_dark, human.tag);
            let dot = entry.kind.map(|k| kind_accent(k, is_dark)).unwrap_or(tag_fg);
            let single_rep = format_bug_report_clipboard(&[entry]);
            let single_rep_ai = single_rep.clone();
            let copied_this = self.bug_copied_id == Some(entry_id);
            let clean_err = sanitize_error_snippet(&d.message, 900);
            let repeat_pill_bg = if is_dark { rgba(0xffffff16) } else { rgba(0x00000010) };
            let subtitle = {
                let mut parts = vec![format!("{} · {}", d.engine, d.model), d.timestamp.clone()];
                if let Some(code) = d.exit_code {
                    parts.push(format!("exit {code}"));
                }
                if let Some(tool) = d.tool.as_deref().filter(|t| !t.trim().is_empty()) {
                    parts.push(tool.rsplit('/').next().unwrap_or(tool).to_string());
                }
                parts.join(" · ")
            };

            let detail = |label: &'static str, value: String| {
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .items_start()
                    .child(
                        div()
                            .w(ui_px(78.))
                            .flex_none()
                            .text_size(ui_px(10.5))
                            .text_color(muted)
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_normal()
                            .text_size(ui_px(10.5))
                            .child(value),
                    )
            };

            let pal = floating_palette(is_dark);
            let surface = modal_surface_bg(is_dark);

            let mut card = v_flex()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .border_1()
                .border_color(if expanded { pal.border } else { pal.hairline })
                .bg(surface)
                .child(
                    h_flex()
                        .id(("bug-card-hdr", entry_id))
                        .w_full()
                        .min_w_0()
                        .px_3()
                        .py_2()
                        .rounded_tl(crate::theme::radius::surface_inner())
                        .rounded_tr(crate::theme::radius::surface_inner())
                        .when(!expanded, |h| h.rounded_bl(crate::theme::radius::surface_inner()).rounded_br(crate::theme::radius::surface_inner()))
                        .gap_2()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.expanded_bug_ids.remove(&entry_id) {
                                this.expanded_bug_ids.insert(entry_id);
                            }
                            cx.notify();
                        }))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .child(
                                    Icon::new(if expanded {
                                        LucideIconName::ChevronDown
                                    } else {
                                        LucideIconName::ChevronRight
                                    })
                                    .xsmall()
                                    .text_color(muted),
                                )
                                .child(
                                    div()
                                        .w(ui_px(7.))
                                        .h(ui_px(7.))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .bg(dot),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_0p5()
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .min_w_0()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_2()
                                                        .py(ui_px(1.5))
                                                        .rounded_full()
                                                        .bg(tag_bg)
                                                        .text_size(ui_px(10.))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(tag_fg)
                                                        .child(human.tag),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .truncate()
                                                        .child(human.title),
                                                )
                                                .when(repeat_count > 1, |row| {
                                                    row.child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .px_1p5()
                                                            .py(ui_px(0.5))
                                                            .rounded_full()
                                                            .bg(repeat_pill_bg)
                                                            .text_size(ui_px(9.5))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(cx.theme().foreground)
                                                            .child(format!("×{repeat_count}")),
                                                    )
                                                }),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .min_w_0()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .truncate()
                                                .child(subtitle),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .gap_1()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    Button::new(("bug-ask-ai-one", ix))
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Sparkles)
                                        .tooltip(crate::i18n::t(
                                            "Send this error to chat for AI analysis",
                                            "Enviar este error al chat para que la IA lo analice",
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let prompt = if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                format!(
                                                    "Diagnose this Cockpit error and tell me how to fix it:\n\n{single_rep_ai}"
                                                )
                                            } else {
                                                format!(
                                                    "Diagnostica este error de Cockpit y dime cómo resolverlo:\n\n{single_rep_ai}"
                                                )
                                            };
                                            this.active_modal = None;
                                            this.draft_was_empty = false;
                                            this.prompt_input.update(cx, |i, cx| {
                                                i.set_value(prompt, window, cx);
                                                i.focus(window, cx);
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new(("bug-copy-one", ix))
                                        .xsmall()
                                        .ghost()
                                        .icon(if copied_this {
                                            LucideIconName::Check
                                        } else {
                                            LucideIconName::Copy
                                        })
                                        .label(if copied_this {
                                            crate::i18n::t("Copied", "Copiado")
                                        } else {
                                            crate::i18n::t("Copy", "Copiar")
                                        })
                                        .tooltip(crate::i18n::t(
                                            "Copy compact report (saves tokens)",
                                            "Copiar reporte compacto (ahorra tokens)",
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                                single_rep.clone(),
                                            ));
                                            this.bug_copied = false;
                                            this.bug_copied_id = Some(entry_id);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new(("bug-delete-one", entry_id))
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Delete)
                                        .tooltip(crate::i18n::t("Delete this diagnostic", "Borrar este diagnóstico"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(index) = this
                                                .bug_logs
                                                .iter()
                                                .position(|entry| entry.id == entry_id)
                                            {
                                                match orchestrator_runtime::diagnostics::delete(
                                                    &this.bug_logs[index].diag,
                                                ) {
                                                    Ok(()) => {
                                                        this.bug_logs.remove(index);
                                                        this.expanded_bug_ids.remove(&entry_id);
                                                        this.bug_copied = false;
                                                        if this.bug_copied_id == Some(entry_id) {
                                                            this.bug_copied_id = None;
                                                        }
                                                        this.bug_notice = None;
                                                    }
                                                    Err(error) => {
                                                        this.bug_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                            format!("Could not delete diagnostic: {error}")
                                                        } else {
                                                            format!("No se pudo borrar el diagnóstico: {error}")
                                                        });
                                                    }
                                                }
                                                cx.notify();
                                            }
                                        })),
                                ),
                        ),
                );

            if expanded {
                let mut body = v_flex()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .px_3()
                    .pb_2p5()
                    .pt_2()
                    .gap_2()
                    .border_t_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .gap_2()
                            .items_center()
                            .flex_wrap()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_xs()
                                    .text_color(cx.theme().foreground)
                                    .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                        format!("What to do: {}", human.hint)
                                    } else {
                                        format!("Qué hacer: {}", human.hint)
                                    }),
                            )
                            .when(
                                d.category == Category::Delegation
                                    && is_blocked_delegation_text(&d.message)
                                    && !d.mode.contains("Coordinador"),
                                |row| {
                                    let active = self.coordinating();
                                    row.child(
                                        Button::new(("bug-enable-coordinator", ix))
                                            .xsmall()
                                            .primary()
                                            .label(if active {
                                                crate::i18n::t("Coordinator active ✓", "Coordinador activo ✓")
                                            } else {
                                                crate::i18n::t("Enable Coordinator", "Activar Coordinador")
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_composer_mode(
                                                    None,
                                                    false,
                                                    true,
                                                    this.current_effort(),
                                                );
                                                cx.notify();
                                            })),
                                    )
                                },
                            ),
                    )
                    .child(
                        div()
                            .id(("bug-clean-err", entry_id))
                            .w_full()
                            .min_w_0()
                            .max_h(ui_px(190.))
                            .overflow_y_scroll()
                            .overflow_x_hidden()
                            .p_2p5()
                            .rounded(crate::theme::radius::control())
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .text_size(ui_px(11.))
                            .font_family(crate::theme::MONO_FONT)
                            .whitespace_normal()
                            .text_color(gpui::Hsla {
                                alpha: 0.90,
                                ..cx.theme().foreground
                            })
                            .child(clean_err),
                    )
                    .child(detail(crate::i18n::t("Mode", "Modo"), d.mode.clone()))
                    .child(detail(crate::i18n::t("Project", "Proyecto"), d.project.clone()))
                    .when_some(d.tool.clone(), |b, tool| b.child(detail(crate::i18n::t("Tool", "Herramienta"), tool)))
                    .when_some(d.arguments.as_deref(), |b, args| {
                        b.child(detail(crate::i18n::t("Arguments", "Argumentos"), sanitize_error_snippet(args, 260)))
                    })
                    .when(!d.turn_prompt.is_empty(), |b| {
                        b.child(detail(crate::i18n::t("Turn", "Turno"), sanitize_error_snippet(&d.turn_prompt, 220)))
                    });

                if !d.raw_tail.is_empty() {
                    let tail_text = d
                        .raw_tail
                        .iter()
                        .map(|l| sanitize_error_snippet(l, 220))
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !tail_text.is_empty() {
                        body = body.child(
                            div()
                                .id(("bug-raw-tail", entry_id))
                                .w_full()
                                .min_w_0()
                                .max_h(ui_px(130.))
                                .overflow_y_scroll()
                                .overflow_x_hidden()
                                .p_2()
                                .rounded(crate::theme::radius::compact())
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .text_size(ui_px(10.5))
                                .font_family(crate::theme::MONO_FONT)
                                .whitespace_normal()
                                .text_color(muted)
                                .child(tail_text),
                        );
                    }
                }
                card = card.child(body);
            }

            card
    }
}
