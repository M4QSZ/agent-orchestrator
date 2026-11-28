//! Modal del visor de errores, búsqueda en vivo, agrupación de repetidos, crash.log y exportación.

use super::*;

fn read_recent_crash_log_preview() -> Option<(String, String)> {
    let path = orchestrator_runtime::skills::app_data_dir().join("crash.log");
    let raw = std::fs::read_to_string(&path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let last_block = trimmed
        .rsplit("=== PANIC ")
        .next()
        .map(|s| format!("=== PANIC {s}"))
        .unwrap_or_else(|| trimmed.to_string());
    let redacted = orchestrator_runtime::diagnostics::redact_secrets(&last_block);
    let preview = clip_chars(&redacted, 1_400);
    Some((preview, redacted))
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_bug_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use orchestrator_runtime::diagnostics::{Category, humanize_entry, sanitize_error_snippet};
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let muted = cx.theme().muted_foreground;
        let query = self.bug_search_input.read(cx).value().trim().to_lowercase();

        let filtered_entries: Vec<&BugReportEntry> = self
            .bug_logs
            .iter()
            .filter(|e| self.bug_filter.is_none_or(|cat| e.diag.category == cat))
            .filter(|e| {
                if query.is_empty() {
                    return true;
                }
                let h = humanize_entry(&e.diag);
                let hay = format!(
                    "{} {} {} {} {} {} {} {}",
                    h.tag,
                    h.title,
                    e.diag.engine,
                    e.diag.model,
                    e.diag.project,
                    e.diag.tool.as_deref().unwrap_or(""),
                    e.diag.message,
                    e.diag.turn_prompt,
                )
                .to_lowercase();
                hay.contains(&query)
            })
            .collect();

        // Optional deduplication of identical consecutive/repeated incidents so retries don't flood the list.
        let mut grouped: Vec<(&BugReportEntry, usize)> = Vec::new();
        if self.bug_group_dupes {
            for e in &filtered_entries {
                let h = humanize_entry(&e.diag);
                let sig = sanitize_error_snippet(&e.diag.message, 160);
                if let Some((_, cnt)) = grouped.iter_mut().find(|(prev, _)| {
                    prev.diag.category == e.diag.category
                        && prev.diag.engine == e.diag.engine
                        && prev.diag.model == e.diag.model
                        && humanize_entry(&prev.diag).tag == h.tag
                        && sanitize_error_snippet(&prev.diag.message, 160) == sig
                }) {
                    *cnt += 1;
                } else {
                    grouped.push((e, 1));
                }
            }
        } else {
            grouped = filtered_entries.iter().map(|e| (*e, 1)).collect();
        }

        let copy_report = format_bug_report_clipboard(&filtered_entries);
        let crash_info = read_recent_crash_log_preview();
        let model_now = if self.automatic_model() {
            format!("Automático (último: {})", self.current_model().label)
        } else {
            self.current_model().label.clone()
        };
        let all_expanded = !grouped.is_empty()
            && grouped
                .iter()
                .all(|(e, _)| self.expanded_bug_ids.contains(&e.id));

        let status_row = |label: &'static str, value: String| {
            h_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .items_center()
                .child(div().w(px(64.)).flex_none().text_xs().text_color(muted).child(label))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .truncate()
                        .child(value),
                )
        };

        let all_cats = [
            (None, "Todos"),
            (Some(Category::Delegation), "Delegación"),
            (Some(Category::Permission), "Permisos"),
            (Some(Category::Supabase), "Supabase"),
            (Some(Category::Agent), "Agente"),
        ];

        let mut column = v_flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .gap_3()
            .child(
                v_flex()
                    .id("diag-now")
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_1()
                    .p_3()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .child(modal_section_label("ESTADO ACTUAL (SIN TOKENS)", muted))
                    .child(status_row("Modo", self.mode_label()))
                    .child(status_row("Proyecto", self.current_project().display().to_string()))
                    .child(status_row("Modelo", model_now)),
            )
            .when_some(crash_info, |col, (crash_preview, crash_full)| {
                let err_icon = gpui::rgb_to_hsla(theme_pal.err);
                col.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .p_3()
                        .gap_2()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            Icon::new(LucideIconName::TriangleAlert)
                                                .size(px(13.))
                                                .text_color(err_icon),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child("Último cierre inesperado registrado (crash.log)"),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .gap_1()
                                        .child(
                                            gpui_kit::component::clipboard::Clipboard::new("copy-crash-log")
                                                .xsmall()
                                                .tooltip("Copiar último backtrace de crash.log")
                                                .value(crash_full),
                                        )
                                        .child(
                                            Button::new("clear-crash-log")
                                                .xsmall()
                                                .ghost()
                                                .label("Limpiar crash.log")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    let path = orchestrator_runtime::skills::app_data_dir().join("crash.log");
                                                    let _ = std::fs::remove_file(path);
                                                    this.bug_notice = None;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .id("crash-log-scroll")
                                .w_full()
                                .max_h(px(120.))
                                .overflow_y_scroll()
                                .p_2()
                                .rounded(px(8.))
                                .bg(pal.pill_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                .font_family(crate::theme::MONO_FONT)
                                .text_size(px(10.5))
                                .text_color(muted)
                                .whitespace_normal()
                                .child(crash_preview),
                        ),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.bug_search_input).small()))
                    .child(
                        Button::new("bug-group-toggle")
                            .xsmall()
                            .when(self.bug_group_dupes, |b| b.secondary())
                            .when(!self.bug_group_dupes, |b| b.ghost())
                            .label(if self.bug_group_dupes { "Agrupados" } else { "Sin agrupar" })
                            .tooltip("Agrupar errores idénticos repetidos con contador ×N")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.bug_group_dupes = !this.bug_group_dupes;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        v_flex()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(if grouped.len() == filtered_entries.len() {
                                        format!(
                                            "{} error(es) · clic en cada tarjeta para expandir",
                                            filtered_entries.len()
                                        )
                                    } else {
                                        format!(
                                            "{} grupos ({} eventos) · clic para expandir",
                                            grouped.len(),
                                            filtered_entries.len()
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(muted)
                                    .child("Secretos redactados automáticamente · Ctrl+Shift+E abre este panel."),
                            ),
                    )
                    .child(
                        h_flex().flex_shrink_0().flex_wrap().gap_1p5().when(!filtered_entries.is_empty(), |row| {
                            let rep = copy_report.clone();
                            let rep_ai = copy_report.clone();
                            let visible_ids: Vec<usize> = grouped.iter().map(|(e, _)| e.id).collect();
                            row.child(
                                Button::new("bug-ask-ai-all")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::Sparkles)
                                    .label("Analizar con IA")
                                    .tooltip("Inserta el reporte compacto en el compositor para diagnosticarlo")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let prompt = format!(
                                            "Analiza estos errores capturados por Cockpit, identifica la causa raíz y propón la corrección:\n\n{rep_ai}"
                                        );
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
                                Button::new("bug-toggle-all")
                                    .xsmall()
                                    .ghost()
                                    .icon(if all_expanded {
                                        LucideIconName::ChevronUp
                                    } else {
                                        LucideIconName::ChevronDown
                                    })
                                    .label(if all_expanded { "Colapsar todo" } else { "Expandir todo" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if all_expanded {
                                            for id in &visible_ids {
                                                this.expanded_bug_ids.remove(id);
                                            }
                                        } else {
                                            for id in &visible_ids {
                                                this.expanded_bug_ids.insert(*id);
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("bug-copy-all")
                                    .xsmall()
                                    .primary()
                                    .icon(LucideIconName::Copy)
                                    .label(if self.bug_copied { "Copiado ✓" } else { "Copiar compacto" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(rep.clone()));
                                        this.bug_copied = true;
                                        this.bug_copied_id = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("bug-clear-all")
                                    .xsmall()
                                    .outline()
                                    .label("Limpiar")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        match orchestrator_runtime::diagnostics::clear() {
                                            Ok(()) => {
                                                this.bug_logs.clear();
                                                this.expanded_bug_ids.clear();
                                                this.unseen_bug_count = 0;
                                                this.bug_copied = false;
                                                this.bug_copied_id = None;
                                                this.bug_notice = None;
                                            }
                                            Err(error) => {
                                                this.bug_notice = Some(format!(
                                                    "No se pudo limpiar el historial: {error}"
                                                ));
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                        }),
                    ),
            )
            .child(
                h_flex()
                    .p(px(2.))
                    .gap(px(2.))
                    .flex_wrap()
                    .rounded(px(9.))
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .children(all_cats.into_iter().enumerate().map(|(ix, (cat_opt, label))| {
                        let count = match cat_opt {
                            None => self.bug_logs.len(),
                            Some(cat) => self.bug_logs.iter().filter(|e| e.diag.category == cat).count(),
                        };
                        let active = self.bug_filter == cat_opt;
                        div()
                            .id(("bug-filter-pill", ix))
                            .px_2p5()
                            .py(px(3.5))
                            .rounded(px(7.))
                            .cursor_pointer()
                            .text_size(px(11.))
                            .when(active, |d| {
                                d.bg(pal.pill_active_bg)
                                    .text_color(fg)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .when(!active, |d| {
                                d.text_color(muted)
                                    .hover(move |s| s.bg(row_hover).text_color(fg))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bug_filter = cat_opt;
                                this.bug_copied = false;
                                cx.notify();
                            }))
                            .child(format!("{label} ({count})"))
                    })),
            )
            .when_some(self.bug_notice.clone(), |column, notice| {
                column.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child(notice),
                )
            });

        if grouped.is_empty() {
            return column.child(
                div()
                    .w_full()
                    .py_6()
                    .text_center()
                    .text_xs()
                    .text_color(muted)
                    .child(if query.is_empty() {
                        "Sin errores registrados en esta categoría."
                    } else {
                        "Sin errores que coincidan con el filtro de búsqueda."
                    }),
            );
        }

        let hover_bg = row_hover;

        for (ix, (entry, repeat_count)) in grouped.into_iter().enumerate() {
            column = column.child(self.render_bug_entry_card(ix, entry, repeat_count, is_dark, muted, hover_bg, cx));
        }
        column
    }
}
