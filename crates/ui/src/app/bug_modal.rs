//! Modal del visor de errores, búsqueda en vivo, agrupación de repetidos, crash.log y exportación.

use crate::readability::ui_px;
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
        if self.inbox.open {
            return self.render_inbox(cx).into_any_element();
        }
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
        let crash_full_for_send = crash_info.as_ref().map(|(_, full)| full.clone());
        let first_entry_meta = filtered_entries.first().map(|e| {
            let h = humanize_entry(&e.diag);
            (
                e.diag.engine.clone(),
                e.diag.model.clone(),
                format!("{:?}", e.diag.category).to_ascii_lowercase(),
                h.title,
            )
        });
        let model_now = if self.automatic_model() {
            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                format!("Automatic (last: {})", self.current_model().label)
            } else {
                format!("Automático (último: {})", self.current_model().label)
            }
        } else {
            self.current_model().label.clone()
        };
        let model_for_send = self.current_model().label.clone();
        let engine_for_send = kind_short(self.current_model().kind).to_string();
        let report_for_send = copy_report.clone();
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
                .child(div().w(ui_px(64.)).flex_none().text_xs().text_color(muted).child(label))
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
            (None, crate::i18n::t("All", "Todos")),
            (Some(Category::Delegation), crate::i18n::t("Delegation", "Delegación")),
            (Some(Category::Permission), crate::i18n::t("Permissions", "Permisos")),
            (Some(Category::Supabase), "Supabase"),
            (Some(Category::Agent), crate::i18n::t("Agent", "Agente")),
        ];

        let lang = self.ui_language;
        let active_tab = self.bugs_modal_tab;

        let mut column = v_flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .gap_3()
            // Status banner always visible on top
            .child(
                v_flex()
                    .id("diag-now")
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_1()
                    .p_3()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .child(modal_section_label(
                        crate::i18n::t("CURRENT STATUS (NO TOKENS)", "ESTADO ACTUAL (SIN TOKENS)"),
                        muted,
                    ))
                    .child(status_row(crate::i18n::t("Mode", "Modo"), self.mode_label()))
                    .child(status_row(
                        crate::i18n::t("Project", "Proyecto"),
                        self.current_project().display().to_string(),
                    ))
                    .child(status_row(crate::i18n::t("Model", "Modelo"), model_now)),
            )
            // Tab bar (Incidents | Diagnostics) + Inbox shortcut
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        h_flex()
                            .p(ui_px(3.))
                            .gap(ui_px(2.))
                            .rounded_full()
                            .bg(surface)
                            .border_1()
                            .border_color(pal.hairline)
                            .children(BugsModalTab::ALL.into_iter().enumerate().map(|(ix, tab)| {
                                let sel = active_tab == tab;
                                div()
                                    .id(("bugs-modal-tab", ix))
                                    .px_3()
                                    .py(ui_px(4.))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(ui_px(11.5))
                                    .font_weight(if sel {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .when(sel, |d| {
                                        d.bg(pal.row_active)
                                            .border_1()
                                            .border_color(pal.row_active_border)
                                            .text_color(fg)
                                    })
                                    .when(!sel, |d| {
                                        d.border_1()
                                            .border_color(rgba(0x00000000))
                                            .text_color(muted)
                                            .hover(move |s| s.bg(row_hover).text_color(fg))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.bugs_modal_tab = tab;
                                        cx.notify();
                                    }))
                                    .child(tab.label(lang))
                            })),
                    )
                    .child(self.inbox_button(cx)),
            )
            .when_some(self.bug_notice.clone(), |column, notice| {
                let col = if self.bug_sent_ok {
                    gpui::rgb_to_hsla(theme_pal.ok)
                } else {
                    cx.theme().danger
                };
                column.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .text_xs()
                        .text_color(col)
                        .child(notice),
                )
            });

        if active_tab == BugsModalTab::Diagnostics {
            let err_icon = gpui::rgb_to_hsla(theme_pal.err);
            let crash_card = match crash_info {
                Some((crash_preview, crash_full)) => v_flex()
                    .w_full()
                    .min_w_0()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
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
                                            .size(ui_px(13.))
                                            .text_color(err_icon),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::t(
                                                "Last recorded crash (crash.log)",
                                                "Último cierre inesperado registrado (crash.log)",
                                            )),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(
                                        Clipboard::new("copy-crash-log")
                                            .xsmall()
                                            .tooltip(crate::i18n::t(
                                                "Copy last backtrace from crash.log",
                                                "Copiar último backtrace de crash.log",
                                            ))
                                            .value(crash_full),
                                    )
                                    .child(
                                        Button::new("clear-crash-log")
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t(
                                                "Clear crash.log",
                                                "Limpiar crash.log",
                                            ))
                                            .on_click(cx.listener(|_, _, window, cx| {
                                                let view = cx.entity().downgrade();
                                                let desc = crate::i18n::t(
                                                    "Delete the local crash.log file? This cannot be undone.",
                                                    "¿Eliminar el archivo local crash.log? No se puede deshacer.",
                                                )
                                                .to_string();
                                                super::confirm_removal::ask(
                                                    desc,
                                                    true,
                                                    false,
                                                    window,
                                                    cx,
                                                    move |_, _, cx| {
                                                        let _ = view.update(cx, |this, cx| {
                                                            let path = orchestrator_runtime::skills::app_data_dir().join("crash.log");
                                                            let _ = std::fs::remove_file(path);
                                                            this.bug_notice = None;
                                                            cx.notify();
                                                        });
                                                    },
                                                );
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("crash-log-scroll")
                            .w_full()
                            .max_h(ui_px(120.))
                            .overflow_y_scroll()
                            .p_2()
                            .rounded(crate::theme::radius::control())
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .font_family(crate::theme::MONO_FONT)
                            .text_size(ui_px(10.5))
                            .text_color(muted)
                            .whitespace_normal()
                            .child(crash_preview),
                    ),
                None => v_flex()
                    .w_full()
                    .min_w_0()
                    .p_3()
                    .gap_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .child(modal_section_label(
                        crate::i18n::t("CRASH LOG (crash.log)", "REGISTRO DE CIERRES (crash.log)"),
                        muted,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::t(
                                "No unexpected crashes recorded locally.",
                                "No hay cierres inesperados registrados localmente.",
                            )),
                    ),
            };

            return column
                .child(crash_card)
                .child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .p_3()
                        .gap_2()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .child(modal_section_label(
                            crate::i18n::t(
                                "SEND DIRECT REPORT (SECRETS REDACTED)",
                                "ENVIAR REPORTE DIRECTO (SE REDACTAN SECRETOS)",
                            ),
                            muted,
                        ))
                        .child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(Input::new(&self.bug_note_input).small()),
                                )
                                .child({
                                    let rep = report_for_send.clone();
                                    let crash_log = crash_full_for_send.clone();
                                    let meta = first_entry_meta.clone();
                                    let eng_fallback = engine_for_send.clone();
                                    let mod_fallback = model_for_send.clone();
                                    Button::new("bug-send-direct-btn")
                                        .xsmall()
                                        .primary()
                                        .icon(if self.bug_sent_ok {
                                            LucideIconName::Check
                                        } else {
                                            LucideIconName::Send
                                        })
                                        .loading(self.bug_sending)
                                        .disabled(self.bug_sending)
                                        .label(if self.bug_sending {
                                            crate::i18n::t("Sending…", "Enviando…")
                                        } else if self.bug_sent_ok {
                                            crate::i18n::t("Sent", "Enviado")
                                        } else {
                                            crate::i18n::t("Send report", "Enviar reporte")
                                        })
                                        .tooltip(crate::i18n::t(
                                            "Uploads this report (without keys or secrets) directly to Supabase bug_reports",
                                            "Sube este reporte (sin claves ni secretos) directo a Supabase bug_reports",
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let note = this
                                                .bug_note_input
                                                .read(cx)
                                                .value()
                                                .trim()
                                                .to_string();
                                            let (engine, model, category, summary) =
                                                meta.clone().unwrap_or_else(|| {
                                                    (
                                                        eng_fallback.clone(),
                                                        mod_fallback.clone(),
                                                        "user".into(),
                                                        String::new(),
                                                    )
                                                });
                                            let req = orchestrator_runtime::telemetry::sharing::UserBugReportRequest {
                                                reporter_note: note,
                                                summary,
                                                report_text: rep.clone(),
                                                crash_log: crash_log.clone(),
                                                engine,
                                                model,
                                                category,
                                            };
                                            let features = this.collect_active_feature_tags();
                                            let also_flush_tel =
                                                this.privacy_config.share_crash_reports;
                                            this.bug_sending = true;
                                            this.bug_sent_ok = false;
                                            this.bug_notice = None;
                                            this.bug_note_input
                                                .update(cx, |i, cx| i.set_value("", window, cx));
                                            cx.notify();
                                            cx.spawn(async move |weak, cx| {
                                                let res = cx
                                                    .background_executor()
                                                    .spawn(async move {
                                                        let sent = orchestrator_runtime::telemetry::sharing::submit_bug_report(&req)?;
                                                        if also_flush_tel {
                                                            let _ = orchestrator_runtime::telemetry::sharing::upload_if_due(&features, true);
                                                        }
                                                        Ok::<usize, String>(sent)
                                                    })
                                                    .await;
                                                let _ = weak.update(cx, |this, cx| {
                                                    this.bug_sending = false;
                                                    match res {
                                                        Ok(bytes) => {
                                                            this.bug_sent_ok = true;
                                                            this.bug_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                                format!("Report sent directly to support ({bytes} B · secrets redacted).")
                                                            } else {
                                                                format!("Reporte enviado directo a soporte ({bytes} B · secretos redactados).")
                                                            });
                                                        }
                                                        Err(err) => {
                                                            this.bug_sent_ok = false;
                                                            this.bug_notice = Some(err);
                                                        }
                                                    }
                                                    cx.notify();
                                                });
                                            })
                                            .detach();
                                        }))
                                }),
                        ),
                )
                .into_any_element();
        }

        // ── Tab 1: Incidents ─────────────────────────────────────────────────
        column = column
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
                            .label(if self.bug_group_dupes {
                                crate::i18n::t("Grouped", "Agrupados")
                            } else {
                                crate::i18n::t("Ungrouped", "Sin agrupar")
                            })
                            .tooltip(crate::i18n::t(
                                "Group identical repeated errors with ×N counter",
                                "Agrupar errores idénticos repetidos con contador ×N",
                            ))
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
                                        if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                            format!(
                                                "{} error(s) · click any card to expand",
                                                filtered_entries.len()
                                            )
                                        } else {
                                            format!(
                                                "{} error(es) · clic en cada tarjeta para expandir",
                                                filtered_entries.len()
                                            )
                                        }
                                    } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                        format!(
                                            "{} groups ({} events) · click to expand",
                                            grouped.len(),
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
                                    .font_family(crate::theme::SHORTCUT_FONT)
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .child(if cfg!(target_os = "macos") {
                                        crate::i18n::t(
                                            "Secrets automatically redacted · ⌘⇧E opens this panel.",
                                            "Secretos redactados automáticamente · ⌘⇧E abre este panel.",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "Secrets automatically redacted · Ctrl+Shift+E opens this panel.",
                                            "Secretos redactados automáticamente · Ctrl+Shift+E abre este panel.",
                                        )
                                    }),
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
                                    .label(crate::i18n::t("Analyze with AI", "Analizar con IA"))
                                    .tooltip(crate::i18n::t(
                                        "Inserts the compact report into the composer to diagnose it",
                                        "Inserta el reporte compacto en el compositor para diagnosticarlo",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let prompt = if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                            format!(
                                                "Analyze these errors captured by Cockpit, identify the root cause, and propose a fix:\n\n{rep_ai}"
                                            )
                                        } else {
                                            format!(
                                                "Analiza estos errores capturados por Cockpit, identifica la causa raíz y propón la corrección:\n\n{rep_ai}"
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
                                Button::new("bug-toggle-all")
                                    .xsmall()
                                    .ghost()
                                    .icon(if all_expanded {
                                        LucideIconName::ChevronUp
                                    } else {
                                        LucideIconName::ChevronDown
                                    })
                                    .label(if all_expanded {
                                        crate::i18n::t("Collapse all", "Colapsar todo")
                                    } else {
                                        crate::i18n::t("Expand all", "Expandir todo")
                                    })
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
                                    .icon(if self.bug_copied {
                                        LucideIconName::Check
                                    } else {
                                        LucideIconName::Copy
                                    })
                                    .label(if self.bug_copied {
                                        crate::i18n::t("Copied", "Copiado")
                                    } else {
                                        crate::i18n::t("Copy compact", "Copiar compacto")
                                    })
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
                                    .label(crate::i18n::t("Clear", "Limpiar"))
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
                                                this.bug_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                    format!("Could not clear history: {error}")
                                                } else {
                                                    format!("No se pudo limpiar el historial: {error}")
                                                });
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
                    .p(ui_px(2.))
                    .gap(ui_px(2.))
                    .flex_wrap()
                    .rounded(crate::theme::radius::control())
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
                            .py(ui_px(3.5))
                            .rounded(crate::theme::radius::compact())
                            .cursor_pointer()
                            .text_size(ui_px(11.))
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
            );

        if grouped.is_empty() {
            return column.child(
                div()
                    .w_full()
                    .py_6()
                    .text_center()
                    .text_xs()
                    .text_color(muted)
                    .child(if query.is_empty() {
                        crate::i18n::t("No errors recorded in this category.", "Sin errores registrados en esta categoría.")
                    } else {
                        crate::i18n::t("No errors match the search filter.", "Sin errores que coincidan con el filtro de búsqueda.")
                    }),
            ).into_any_element();
        }

        let hover_bg = row_hover;

        for (ix, (entry, repeat_count)) in grouped.into_iter().enumerate() {
            column = column.child(self.render_bug_entry_card(ix, entry, repeat_count, is_dark, muted, hover_bg, cx));
        }
        column.into_any_element()
    }
}
