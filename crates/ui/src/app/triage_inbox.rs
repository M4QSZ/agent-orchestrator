// cockpit-size: Las filas de clasificación y presets comparten acciones sobre el hilo activo y foco GPUI.
//! Bandeja Triage (Inbox) para múltiples chats en paralelo + selector de Presets 1-clic (Pro y Modo Simple).

use crate::readability::ui_px;
use super::*;

// Keep the persisted marker stable when the display language changes.
fn attention_summary(text: &str, finished: &str) -> String {
    clip_chars(if text == "Terminó" { finished } else { text }, 140)
}

#[cfg(test)]
mod attention_tests {
    #[test]
    fn finished_marker_follows_language_without_rewriting_details() {
        use super::attention_summary;
        assert_eq!(attention_summary("Terminó", "Finished"), "Finished");
        assert_eq!(attention_summary("Terminó", "Terminó"), "Terminó");
        assert_eq!(attention_summary("Terminó la tarea", "Finished"), "Terminó la tarea");
        assert_eq!(attention_summary("Error", "Finished"), "Error");
    }
}

impl AgentCockpitApp {
    /// Descarta el aviso de atención / error actual de un chat (hasta que ocurra un nuevo turno).
    pub(in crate::app) fn dismiss_attention_thread(&mut self, tid: ThreadId, cx: &mut Context<Self>) {
        if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
            th.needs_attention = None;
            th.attention_dismissed_turns = Some(th.turns.len());
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    /// Descarta todos los avisos de atención activos en el sidebar / Triage Inbox.
    pub(in crate::app) fn dismiss_all_attention(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        for th in &mut self.threads {
            let last_ai = th.turns.iter().rev().find(|t| !t.is_user);
            let is_err = last_ai.is_some_and(|t| {
                t.status == AgentStatus::Error || t.error_text.is_some()
            });
            if th.needs_attention.is_some() || is_err {
                th.needs_attention = None;
                th.attention_dismissed_turns = Some(th.turns.len());
                changed = true;
            }
        }
        if changed {
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    /// Cuenta chats que requieren atención inmediata (error, aviso de atención o diff listo).
    #[allow(dead_code)]
    pub(in crate::app) fn triage_attention_count(&self) -> usize {
        self.threads
            .iter()
            .filter(|t| {
                let dismissed_cur = t.attention_dismissed_turns == Some(t.turns.len());
                t.needs_attention.is_some()
                    || (!dismissed_cur
                        && t.turns
                            .last()
                            .is_some_and(|tu| !tu.is_user && (tu.error_text.is_some() || tu.status == AgentStatus::Error)))
            })
            .count()
    }

    pub(in crate::app) fn render_triage_inbox_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let float_pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let row_hover = float_pal.row_hover;
        let pal = crate::theme::current_palette();
        let err_col = pal.err;
        let ok_col = pal.ok;
        let warn_col = pal.warn;

        struct TriageItem {
            tid: ThreadId,
            title: String,
            project: String,
            status_tag: String,
            summary: String,
            priority: u8, // 0=error, 1=attention, 2=diff ready, 3=running/queued
            has_diff: bool,
        }

        let mut items: Vec<TriageItem> = Vec::new();
        for th in &self.threads {
            let proj = th
                .working_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| th.working_dir.display().to_string());
            let last_ai = th.turns.iter().rev().find(|t| !t.is_user);
            let dismissed_cur = th.attention_dismissed_turns == Some(th.turns.len());
            let is_err = !dismissed_cur
                && last_ai.is_some_and(|t| t.status == AgentStatus::Error || t.error_text.is_some());
            let mod_count: usize = th.turns.iter().map(|t| t.modified_files.len()).sum();
            let running = th.is_running();
            let queued = th.queued_prompts.len();

            if is_err {
                let err_snip = last_ai
                    .and_then(|t| t.error_text.as_deref())
                    .unwrap_or(crate::i18n::t("Error on last turn", "Error en último turno"));
                items.push(TriageItem {
                    tid: th.id,
                    title: th.title.clone(),
                    project: proj,
                    status_tag: "Error".into(),
                    summary: clip_chars(err_snip, 140),
                    priority: 0,
                    has_diff: mod_count > 0,
                });
            } else if let Some(ref attn) = th.needs_attention {
                items.push(TriageItem {
                    tid: th.id,
                    title: th.title.clone(),
                    project: proj,
                    status_tag: crate::i18n::t("Attention", "Atención").into(),
                    summary: attention_summary(attn, crate::i18n::t("Finished", "Terminó")),
                    priority: 1,
                    has_diff: mod_count > 0,
                });
            } else if !running && mod_count > 0 {
                items.push(TriageItem {
                    tid: th.id,
                    title: th.title.clone(),
                    project: proj,
                    status_tag: format!("{} ({mod_count})", crate::i18n::t("Diff ready", "Diff listo")),
                    summary: format!(
                        "{} · {} {}",
                        th.last_model_label,
                        th.turns.len(),
                        crate::i18n::t("turns", "turnos")
                    ),
                    priority: 2,
                    has_diff: true,
                });
            } else if running || queued > 0 {
                items.push(TriageItem {
                    tid: th.id,
                    title: th.title.clone(),
                    project: proj,
                    status_tag: if running {
                        crate::i18n::t("Running", "En curso").into()
                    } else {
                        format!("{queued} {}", crate::i18n::t("queued", "en fila"))
                    },
                    summary: th.last_model_label.clone(),
                    priority: 3,
                    has_diff: mod_count > 0,
                });
            }
        }
        items.sort_by_key(|i| i.priority);

        v_flex()
            .w_full()
            .gap_2p5()
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(if items.is_empty() {
                        crate::i18n::t(
                            "All clear: no chats with errors, pending approvals, or unreviewed diffs.",
                            "Todo limpio: ningún chat con errores, aprobaciones pendientes ni diffs sin revisar.",
                        )
                        .into()
                    } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
                        format!(
                            "{} thread(s) in triage · click to jump straight to the chat or open its Diff.",
                            items.len()
                        )
                    } else {
                        format!(
                            "{} hilo(s) en triage · clic para saltar directo al chat o abrir su Diff.",
                            items.len()
                        )
                    }),
            )
            .children(items.into_iter().enumerate().map(|(ix, item)| {
                let tid = item.tid;
                let tid_diff = item.tid;
                let dot_col = match item.priority {
                    0 => err_col,
                    1 => warn_col,
                    2 => ok_col,
                    _ => if is_dark { rgb(0x8e8e98) } else { rgb(0x71717a) },
                };
                h_flex()
                    .id(("triage-row", ix))
                    .w_full()
                    .px_3()
                    .py_2p5()
                    .rounded(crate::theme::radius::control())
                    .map(|row| settings_section(row, surface, float_pal.hairline))
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover).border_color(float_pal.border))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_modal = None;
                        this.switch_to_thread(tid, window, cx);
                    }))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap_1()
                                            .px_2()
                                            .py(ui_px(1.5))
                                            .rounded_full()
                                            .bg(float_pal.pill_bg)
                                            .child(status_dot(dot_col))
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(fg)
                                                    .child(item.status_tag),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(item.title),
                                    )
                                    .child(menu_pill_badge(item.project, false, false, is_dark, fg, muted)),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .truncate()
                                    .child(item.summary),
                            ),
                    )
                    .when(item.has_diff, |row| {
                        row.child(
                            Button::new(("triage-diff-btn", ix))
                                .xsmall()
                                .outline()
                                .label("Diff")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.active_modal = None;
                                    this.switch_to_thread(tid_diff, window, cx);
                                    this.open_changes_diff(cx);
                                })),
                        )
                    })
            }))
    }

    pub(in crate::app) fn apply_preset_profile(
        &mut self,
        preset: &orchestrator_runtime::presets::PresetProfile,
        cx: &mut Context<Self>,
    ) {
        self.active_preset_id = Some(preset.id.clone());
        self.active_preset_instructions = (!preset.system_instructions.trim().is_empty())
            .then(|| preset.system_instructions.clone());
        let eff = match preset.effort.as_str() {
            "low" => Some("low"),
            "medium" => Some("medium"),
            "high" => Some("high"),
            _ => None,
        };
        if let Some(ref model_id) = preset.preferred_model
            && let Some(ix) = self
                .available_models()
                .iter()
                .position(|m| m.id.eq_ignore_ascii_case(model_id))
        {
            self.set_model_selection(Some(ix), false, eff);
        } else {
            self.set_model_selection(None, self.automatic_model(), eff);
        }
        self.command_result(
            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                format!(
                    "Active preset: {} (effort: {}, mode: {}).",
                    preset.name, preset.effort, preset.mode
                )
            } else {
                format!(
                    "Preset activo: {} (esfuerzo: {}, modo: {}).",
                    preset.name, preset.effort, preset.mode
                )
            },
            cx,
        );
    }

    pub(in crate::app) fn render_presets_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let float_pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let row_hover = float_pal.row_hover;
        let proj = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        let list = orchestrator_runtime::presets::list_presets(Some(&proj), None);
        let active_id = self.active_preset_id.clone();

        v_flex()
            .w_full()
            .gap_2p5()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::t(
                                "1-click presets (model, effort, and instructions).",
                                "Presets 1-clic (modelo, esfuerzo e instrucciones).",
                            )),
                    )
                    .when(active_id.is_some(), |hdr| {
                        hdr.child(
                            Button::new("preset-clear-btn")
                                .xsmall()
                                .ghost()
                                .label(crate::i18n::t("Clear preset", "Quitar preset"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_preset_id = None;
                                    this.active_preset_instructions = None;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .children(list.into_iter().enumerate().map(|(ix, preset)| {
                let is_active = active_id.as_deref() == Some(preset.id.as_str());
                let p_apply = preset.clone();
                h_flex()
                    .id(("preset-card", ix))
                    .w_full()
                    .px_3()
                    .py_2p5()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|row| settings_section(row, surface, float_pal.hairline))
                    .when(is_active, |row| {
                        row.bg(float_pal.row_active).border_color(float_pal.row_active_border)
                    })
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover).border_color(float_pal.border))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_preset_profile(&p_apply, cx);
                        this.active_modal = None;
                        cx.notify();
                    }))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(preset.name.clone()),
                                    )
                                    .child(menu_pill_badge(
                                        format!("{} · {}", preset.mode, preset.effort),
                                        false,
                                        false,
                                        is_dark,
                                        fg,
                                        muted,
                                    )),
                            )
                            .child(div().text_size(ui_px(11.)).text_color(muted).child(preset.description.clone())),
                    )
                    .child(menu_pill_badge(
                        if is_active {
                            crate::i18n::t("Active", "Activo")
                        } else {
                            crate::i18n::t("Apply", "Aplicar")
                        },
                        is_active,
                        true,
                        is_dark,
                        fg,
                        muted,
                    ))
            }))
    }
}
