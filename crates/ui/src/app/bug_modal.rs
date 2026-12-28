// cockpit-size: El modal de errores comparte estado de filtrado, agrupación, crash.log y reporte en un solo flujo GPUI.
//! Modal del visor de errores, búsqueda en vivo, agrupación de repetidos, crash.log y exportación.

use crate::readability::ui_px;
use gpui_kit::component::WindowExt as _;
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
        let muted = cx.theme().muted_foreground;
        let tile_bg = modal_tile_bg(is_dark);
        let lang = self.ui_language;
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
            format!(
                "{} ({})",
                crate::i18n::tr(lang, "Auto", "Auto"),
                self.current_model().label
            )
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
        let active_tab = self.bugs_modal_tab;

        let all_cats = [
            (None, crate::i18n::tr(lang, "All", "Todos")),
            (Some(Category::Delegation), crate::i18n::tr(lang, "Delegation", "Delegación")),
            (Some(Category::Permission), crate::i18n::tr(lang, "Permissions", "Permisos")),
            (Some(Category::Supabase), "Supabase"),
            (Some(Category::Agent), crate::i18n::tr(lang, "Agent", "Agente")),
        ];

        let project_name = self
            .current_project()
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.current_project().display().to_string());

        let mut column = v_flex()
            .w_full()
            .min_w_0()
            .gap_3p5()
            // Compact status strip (single clean row, zero tokens)
            .child(
                h_flex()
                    .id("diag-now")
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(settings_status_text(
                        format!("{} · {} · {}", self.mode_label(), project_name, model_now),
                        if self.bug_logs.is_empty() { theme_pal.ok } else { theme_pal.warn },
                        muted,
                    ))
                    .child(
                        div()
                            .font_family(crate::theme::SHORTCUT_FONT)
                            .text_size(ui_px(10.5))
                            .text_color(muted)
                            .child(if cfg!(target_os = "macos") { "⌘⇧E" } else { "Ctrl+Shift+E" }),
                    ),
            )
            // Segmented tabs + Inbox action
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        settings_segmented_shell(is_dark).children(
                            BugsModalTab::ALL.into_iter().enumerate().map(|(ix, tab)| {
                                let sel = active_tab == tab;
                                let lbl = tab.label(lang);
                                settings_segment(("bugs-modal-tab", ix), sel, lbl, is_dark, fg, muted)
                                    .child(lbl)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.bugs_modal_tab = tab;
                                        cx.notify();
                                    }))
                            }),
                        ),
                    )
                    .child(self.inbox_button(cx)),
            )
            .when_some(self.bug_notice.clone(), |col, notice| {
                col.child(settings_status_text(
                    notice,
                    if self.bug_sent_ok { theme_pal.ok } else { theme_pal.err },
                    if self.bug_sent_ok { fg } else { cx.theme().danger },
                ))
            });

        if active_tab == BugsModalTab::Diagnostics {
            let crash_section = v_flex()
                .w_full()
                .p_3()
                .gap_2()
                .rounded(crate::theme::radius::surface())
                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .map(|g| settings_section(g, tile_bg, pal.hairline))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(modal_section_label(
                            crate::i18n::tr(lang, "CRASH LOG", "REGISTRO DE CRASH (CRASH.LOG)"),
                            muted,
                        ))
                        .when_some(crash_info.as_ref(), |row, (_, crash_full)| {
                            row.child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Clipboard::new("copy-crash-log")
                                            .xsmall()
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Copy last backtrace",
                                                "Copiar último backtrace",
                                            ))
                                            .value(crash_full.clone()),
                                    )
                                    .child(
                                        settings_danger_button(
                                            "clear-crash-log",
                                            crate::i18n::tr(lang, "Clear", "Limpiar"),
                                            is_dark,
                                        )
                                        .on_click(cx.listener(|_, _, window, cx| {
                                            let view = cx.entity().downgrade();
                                            let desc = crate::i18n::tr(
                                                crate::i18n::current(),
                                                "Delete the local crash.log file? This cannot be undone.",
                                                "¿Borrar el archivo local crash.log? Esta acción no se puede deshacer.",
                                            );
                                            window.open_alert_dialog(cx, move |dialog, _, _| {
                                                let v = view.clone();
                                                dialog
                                                    .confirm()
                                                    .title(crate::i18n::t("Clear crash.log", "Limpiar crash.log"))
                                                    .child(div().text_xs().whitespace_normal().child(desc))
                                                    .on_ok(move |_, _, cx| {
                                                        let _ = v.update(cx, |this, cx| {
                                                            let p = orchestrator_runtime::skills::app_data_dir().join("crash.log");
                                                            let _ = std::fs::remove_file(p);
                                                            this.bug_notice = Some(
                                                                crate::i18n::t("crash.log cleared.", "crash.log limpiado.").into(),
                                                            );
                                                            this.bug_sent_ok = true;
                                                            cx.notify();
                                                        });
                                                        true
                                                    })
                                            });
                                        })),
                                    ),
                            )
                        }),
                )
                .child(match crash_info {
                    Some((crash_preview, _)) => div()
                        .w_full()
                        .p_2p5()
                        .rounded(crate::theme::radius::control())
                        .bg(if is_dark { rgba(0x00000033) } else { rgba(0x0000000a) })
                        .font_family(crate::theme::MONO_FONT)
                        .text_size(ui_px(10.5))
                        .text_color(fg)
                        .whitespace_normal()
                        .child(crash_preview)
                        .into_any_element(),
                    None => settings_status_text(
                        crate::i18n::tr(lang, "No crashes recorded.", "Sin cierres inesperados registrados."),
                        theme_pal.ok,
                        muted,
                    )
                    .into_any_element(),
                });

            let send_section = v_flex()
                .w_full()
                .p_3()
                .gap_2p5()
                .rounded(crate::theme::radius::surface())
                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .map(|g| settings_section(g, tile_bg, pal.hairline))
                .child(modal_section_label(
                    crate::i18n::tr(lang, "SEND DIAGNOSTIC REPORT", "ENVIAR REPORTE A SOPORTE"),
                    muted,
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .whitespace_normal()
                        .child(crate::i18n::tr(
                            lang,
                            "Secrets and keys are redacted automatically before uploading.",
                            "Las claves y secretos se redactan automáticamente antes de enviar.",
                        )),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&self.bug_note_input).small()))
                        .child({
                            let rep = report_for_send.clone();
                            let crash_log = crash_full_for_send.clone();
                            let meta = first_entry_meta.clone();
                            let eng_fallback = engine_for_send.clone();
                            let mod_fallback = model_for_send.clone();
                            Button::new("bug-send-supabase")
                                .small()
                                .primary()
                                .rounded_full()
                                .icon(if self.bug_sent_ok {
                                    LucideIconName::Check
                                } else {
                                    LucideIconName::Send
                                })
                                .loading(self.bug_sending)
                                .disabled(self.bug_sending)
                                .label(if self.bug_sending {
                                    crate::i18n::tr(lang, "Sending…", "Enviando…")
                                } else if self.bug_sent_ok {
                                    crate::i18n::tr(lang, "Sent", "Enviado")
                                } else {
                                    crate::i18n::tr(lang, "Send report", "Enviar reporte")
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let note = this.bug_note_input.read(cx).value().trim().to_string();
                                    let (engine, model, category, summary) =
                                        meta.clone().unwrap_or_else(|| {
                                            (eng_fallback.clone(), mod_fallback.clone(), "user".into(), String::new())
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
                                    let also_flush_tel = this.privacy_config.share_crash_reports;
                                    this.bug_sending = true;
                                    this.bug_sent_ok = false;
                                    this.bug_notice = None;
                                    this.bug_note_input.update(cx, |i, cx| i.set_value("", window, cx));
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
                                                        format!("Report sent to support ({bytes} B · secrets redacted).")
                                                    } else {
                                                        format!("Reporte enviado a soporte ({bytes} B · secretos redactados).")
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
                );

            return column.child(crash_section).child(send_section).into_any_element();
        }

        // ── Tab 1: Incidents ─────────────────────────────────────────────────
        let visible_ids: Vec<usize> = grouped.iter().map(|(e, _)| e.id).collect();
        column = column
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(Input::new(&self.bug_search_input).small()))
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_size(ui_px(11.5))
                                            .text_color(muted)
                                            .child(crate::i18n::tr(lang, "Group", "Agrupar")),
                                    )
                                    .child(
                                        settings_switch(
                                            "bug-group-toggle",
                                            self.bug_group_dupes,
                                            crate::i18n::tr(lang, "Group duplicates", "Agrupar repetidos"),
                                            is_dark,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.bug_group_dupes = !this.bug_group_dupes;
                                            cx.notify();
                                        })),
                                    ),
                            ),
                    )
                    .child(
                        h_flex().w_full().flex_wrap().child(
                            settings_segmented_shell(is_dark).flex_wrap().children(
                                all_cats.into_iter().enumerate().map(|(ix, (cat_opt, label))| {
                                    let count = match cat_opt {
                                        None => self.bug_logs.len(),
                                        Some(cat) => self.bug_logs.iter().filter(|e| e.diag.category == cat).count(),
                                    };
                                    let active = self.bug_filter == cat_opt;
                                    let text = format!("{label} ({count})");
                                    settings_segment(("bug-filter-pill", ix), active, text.clone(), is_dark, fg, muted)
                                        .child(text)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.bug_filter = cat_opt;
                                            this.bug_copied = false;
                                            cx.notify();
                                        }))
                                }),
                            ),
                        ),
                    )
                    .when(!filtered_entries.is_empty(), |sec| {
                        let rep = copy_report.clone();
                        let rep_ai = copy_report.clone();
                        sec.child(
                            h_flex()
                                .w_full()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .pt_1()
                                .border_t_1()
                                .border_color(pal.hairline)
                                .child(
                                    div()
                                        .text_size(ui_px(11.5))
                                        .text_color(muted)
                                        .child(if grouped.len() == filtered_entries.len() {
                                            format!(
                                                "{} {}",
                                                filtered_entries.len(),
                                                crate::i18n::tr(lang, "error(s)", "error(es)")
                                            )
                                        } else {
                                            format!(
                                                "{} {} ({})",
                                                grouped.len(),
                                                crate::i18n::tr(lang, "groups", "grupos"),
                                                filtered_entries.len(),
                                            )
                                        }),
                                )
                                .child(
                                    h_flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            settings_soft_button(
                                                "bug-ask-ai-all",
                                                crate::i18n::tr(lang, "Analyze with AI", "Analizar con IA"),
                                                is_dark,
                                                fg,
                                            )
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                let prompt = if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                    format!("Analyze these errors captured by Cockpit, identify the root cause, and propose a fix:\n\n{rep_ai}")
                                                } else {
                                                    format!("Analiza estos errores capturados por Cockpit, identifica la causa raíz y propón la corrección:\n\n{rep_ai}")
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
                                            settings_soft_button(
                                                "bug-toggle-all",
                                                if all_expanded {
                                                    crate::i18n::tr(lang, "Collapse", "Colapsar")
                                                } else {
                                                    crate::i18n::tr(lang, "Expand", "Expandir")
                                                },
                                                is_dark,
                                                fg,
                                            )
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
                                            settings_soft_button(
                                                "bug-copy-all",
                                                if self.bug_copied {
                                                    crate::i18n::tr(lang, "Copied", "Copiado")
                                                } else {
                                                    crate::i18n::tr(lang, "Copy", "Copiar")
                                                },
                                                is_dark,
                                                fg,
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(rep.clone()));
                                                this.bug_copied = true;
                                                this.bug_copied_id = None;
                                                cx.notify();
                                            })),
                                        )
                                        .child(
                                            settings_danger_button(
                                                "bug-clear-all",
                                                crate::i18n::tr(lang, "Clear", "Limpiar"),
                                                is_dark,
                                            )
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
                                                            "{}: {error}",
                                                            crate::i18n::tr(
                                                                this.ui_language,
                                                                "Could not clear history",
                                                                "No se pudo limpiar el historial",
                                                            )
                                                        ));
                                                    }
                                                }
                                                cx.notify();
                                            })),
                                        ),
                                ),
                        )
                    }),
            );

        if grouped.is_empty() {
            return column
                .child(
                    v_flex()
                        .w_full()
                        .py_8()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Icon::new(LucideIconName::Check)
                                .size(ui_px(18.))
                                .text_color(gpui::rgb_to_hsla(theme_pal.ok)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(if query.is_empty() {
                                    crate::i18n::tr(
                                        lang,
                                        "No errors recorded in this category.",
                                        "Sin errores registrados en esta categoría.",
                                    )
                                } else {
                                    crate::i18n::tr(
                                        lang,
                                        "No errors match the search filter.",
                                        "Sin errores que coincidan con el filtro.",
                                    )
                                }),
                        ),
                )
                .into_any_element();
        }

        let hover_bg = pal.row_hover;
        for (ix, (entry, repeat_count)) in grouped.into_iter().enumerate() {
            column = column.child(self.render_bug_entry_card(ix, entry, repeat_count, is_dark, muted, hover_bg, cx));
        }
        column.into_any_element()
    }
}
