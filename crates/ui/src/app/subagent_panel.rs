//! Panel lateral de inspección detallada de subagentes delegados.

use crate::readability::ui_px;
use super::*;

pub(in crate::app) fn normalize_subagent_rel_path(raw: &str, ws_root_norm: &str) -> String {
    let norm = raw
        .trim()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string();
    if !ws_root_norm.is_empty()
        && let Some(rest) = strip_prefix_case_insensitive(&norm, ws_root_norm)
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return rest.trim_start_matches('/').to_string();
    }
    norm.trim_start_matches("./").to_string()
}

pub(in crate::app) fn dedup_subagent_files(files: &[String], ws_root_norm: &str) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let mut out = Vec::new();
    for raw in files.iter().rev() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let rel = normalize_subagent_rel_path(trimmed, ws_root_norm);
        if rel.is_empty() {
            continue;
        }
        if seen.insert(rel.to_lowercase()) {
            out.push(rel);
            if out.len() >= 40 {
                break;
            }
        }
    }
    out
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_subagent_panel(
        &self,
        session: &orchestrator_runtime::coordination::ActiveSession,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let running = !matches!(session.status.as_str(), "Listo" | "Interrumpido" | "Error");
        let is_error = matches!(session.status.as_str(), "Interrumpido" | "Error");
        let end = if running { chrono::Utc::now().timestamp() } else { session.heartbeat_at };
        let secs = (end - session.started_at).max(0);
        let sub_kind = Self::subagent_engine_kind(&session.engine, &session.model);
        let brand_rgb = crate::usage_ring::brand_accent_for_model(sub_kind, &session.model, is_dark);
        let badge_bg = if is_dark { rgba(0xffffff0b) } else { rgba(0x00000008) };
        let badge_border = if is_dark { rgba(0xffffff16) } else { rgba(0x00000014) };
        let (status_bg, status_fg) = if running {
            (
                if is_dark { rgba(0xffffff12) } else { rgba(0x0000000c) },
                if is_dark { rgb(0xe4e4e7) } else { rgb(0x27272a) },
            )
        } else if is_error {
            (rgba(0xef444420), rgb(0xef4444))
        } else {
            (
                if is_dark { rgba(0xffffff0a) } else { rgba(0x00000007) },
                if is_dark { rgb(0xa1a1aa) } else { rgb(0x52525b) },
            )
        };
        let section = |title: &'static str| {
            div().pt_2().text_size(ui_px(11.)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(muted).child(title)
        };
        let row = |label: &'static str, value: String| {
            h_flex()
                .gap_2()
                .child(div().w(ui_px(64.)).flex_none().text_xs().text_color(muted).child(label))
                .child(div().flex_1().min_w_0().truncate().text_xs().child(value))
        };
        let step_skip = session.activity.len().saturating_sub(60);
        let step_total = session.activity.len().saturating_sub(step_skip);
        let theme_bg = cx.theme().background;
        let theme_fg = cx.theme().foreground;
        let peer_sessions: Vec<_> = self
            .delegated
            .iter()
            .filter(|s| s.thread_id == session.thread_id)
            .cloned()
            .collect();
        let theme_pal = crate::theme::current_palette();
        let ws_root_norm = session
            .working_dir
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches("//?/")
            .trim_end_matches('/')
            .to_string();
        let render_file_card = |title: &'static str,
                                id_prefix: &'static str,
                                files: Vec<String>,
                                is_modified: bool,
                                cx: &mut Context<Self>| {
            let count = files.len();
            let copy_all = files.join("\n");
            let first_file = files.first().cloned();
            let card_border = theme_pal.border;
            let _row_divider = theme_pal.hairline;
            let row_hover = theme_pal.row_hover;
            let hdr_bg = theme_pal.pill_bg;
            let count_bg = theme_pal.pill_active_bg;
            let ok_col = theme_pal.ok;
            v_flex()
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .border_1()
                .border_color(card_border)
                .bg(if is_dark { gpui::Hsla { alpha: 0.9, ..cx.theme().sidebar } } else { cx.theme().sidebar })
                .overflow_hidden()
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .flex_shrink_0()
                        .px_3()
                        .py_1p5()
                        .rounded_tl(crate::theme::radius::surface_inner())
                        .rounded_tr(crate::theme::radius::surface_inner())
                        .bg(hdr_bg)
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Icon::new(LucideIconName::FileText)
                                        .size(ui_px(12.))
                                        .flex_shrink_0()
                                        .text_color(if is_modified { gpui::rgb_to_hsla(ok_col) } else { muted }),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme_fg)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py(ui_px(0.5))
                                        .rounded_full()
                                        .bg(count_bg)
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(muted)
                                        .child(count.to_string()),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .when(is_modified, |r| {
                                    r.child(
                                        Button::new((id_prefix, 9998usize))
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::PanelRightOpen)
                                            .label(crate::i18n::t("Review", "Revisar"))
                                            .tooltip(crate::i18n::t(
                                                "Open code review panel on the right",
                                                "Abrir panel de code review a la derecha",
                                            ))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_file_in_changes_panel(first_file.clone(), cx);
                                            })),
                                    )
                                })
                                .child(
                                    Clipboard::new((id_prefix, 9999usize))
                                        .xsmall()
                                        .tooltip(crate::i18n::t("Copy file list", "Copiar lista de archivos"))
                                        .value(copy_all),
                                ),
                        ),
                )
                .child(
                    div()
                        .id((id_prefix, 9996usize))
                        .w_full()
                        .max_h(ui_px(280.))
                        .overflow_y_scroll()
                        .child(
                            v_flex()
                                .w_full()
                                .min_w_0()
                                .flex_shrink_0()
                                .children(files.into_iter().enumerate().map(|(ix, raw_path)| {
                                let target_file = raw_path.clone();
                                let rel_path = normalize_subagent_rel_path(&raw_path, &ws_root_norm);
                                let file_name = Path::new(&rel_path)
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| short_file_label(&raw_path));
                                let parent_dir = rel_path
                                    .rsplit_once('/')
                                    .map(|(dir, _)| compact_display_dir(dir))
                                    .filter(|s| !s.is_empty());
                                let tip_text = if is_modified {
                                    format!("{rel_path}\n{}", crate::i18n::t("Click to review diff", "Clic para revisar diff"))
                                } else {
                                    rel_path.clone()
                                };
                                let is_last = ix + 1 == count;
                                let rel_copy = rel_path.clone();
                                v_flex()
                                    .w_full()
                                    .when(ix > 0, |r| r.mt(ui_px(1.)))
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .px_3()
                                            .py_1p5()
                                            .when(is_last, |r| r.rounded_bl(crate::theme::radius::surface_inner()).rounded_br(crate::theme::radius::surface_inner()))
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .hover(move |s| s.bg(row_hover))
                                            .child(
                                                h_flex()
                                                    .id((id_prefix, ix))
                                                    .flex_1()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .tooltip(move |w, cx| make_wrapped_tooltip(tip_text.clone(), w, cx))
                                                    .when(is_modified, |r| {
                                                        r.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                                            this.open_file_in_changes_panel(Some(target_file.clone()), cx);
                                                        }))
                                                    })
                                                    .child(
                                                        Icon::new(LucideIconName::FileText)
                                                            .size(ui_px(12.))
                                                            .text_color(gpui::Hsla { alpha: 0.65, ..muted }),
                                                    )
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .flex_shrink_0()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(theme_fg)
                                                            .child(file_name),
                                                    )
                                                    .when_some(parent_dir, |r, dir_s| {
                                                        r.child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_size(ui_px(11.))
                                                                .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                                                .child(dir_s),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                Clipboard::new((id_prefix, ix + 1000))
                                                    .xsmall()
                                                    .tooltip(crate::i18n::t("Copy path", "Copiar ruta"))
                                                    .value(rel_copy),
                                            ),
                                    )
                                    })),
                        ),
                )
        };
        let mod_files = dedup_subagent_files(&session.modified_files, &ws_root_norm);
        let rev_files = dedup_subagent_files(&session.active_files, &ws_root_norm);
        let mod_card = (!mod_files.is_empty()).then(|| {
            render_file_card(
                crate::i18n::t("Modified files", "Archivos modificados"),
                "sub-mod-file",
                mod_files,
                true,
                cx,
            )
        });
        let rev_card = (!rev_files.is_empty()).then(|| {
            render_file_card(
                crate::i18n::t("Reviewed files", "Archivos revisados"),
                "sub-read-file",
                rev_files,
                false,
                cx,
            )
        });

        let pal = floating_palette(is_dark);
        let panel_close = || {
            Button::new("subagent-panel-back")
                .xsmall()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t("Back to panels menu", "Volver a paneles y herramientas"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_active_subagent_view(None);
                    this.set_right_panel_mode(state::RightPanelMode::Menu);
                    this.right_panel_tab_seq = this.right_panel_tab_seq.wrapping_add(1);
                    cx.notify();
                }))
        };
        let win_ctrl_pad = self.right_panel_win_ctrl_pad();

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .px_3()
                    .when(win_ctrl_pad > 0.0, |row| row.pr(ui_px(win_ctrl_pad)))
                    .py_2p5()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .min_w_0()
                            .overflow_hidden()
                            .gap_2()
                            .items_center()
                            .min_w_0()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(ui_px(22.))
                                    .rounded(crate::theme::radius::compact())
                                    .bg(badge_bg)
                                    .border_1()
                                    .border_color(badge_border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(crate::usage_ring::provider_mark_for_model(
                                        sub_kind,
                                        &session.model,
                                        brand_rgb,
                                        13.,
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(format!("{} · {}", crate::i18n::t("Subagent", "Subagente"), session.model)),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(
                                Clipboard::new("subagent-report-copy")
                                    .xsmall()
                                    .tooltip(crate::i18n::t("Copy subagent report", "Copiar reporte del subagente"))
                                    .value(format_subagent_session_report(session)),
                            )
                            .child(panel_close())
                            .map(Self::drawer_actions),
                    ),
            )
            .when(peer_sessions.len() > 1, |panel| {
                let sel_bd = gpui::rgb_to_hsla(if is_dark { rgba(0xffffff42) } else { rgba(0x00000038) });
                let sel_bg = gpui::rgb_to_hsla(if is_dark { rgba(0xffffff12) } else { rgba(0x0000000a) });
                panel.child(
                    h_flex()
                        .w_full()
                        .flex_shrink_0()
                        .px_2p5()
                        .pb_1p5()
                        .gap_1()
                        .flex_wrap()
                        .children(peer_sessions.iter().enumerate().map(|(ix, ps)| {
                            let is_sel = ps.run_id == session.run_id;
                            let pk = Self::subagent_engine_kind(&ps.engine, &ps.model);
                            let p_rgb = crate::usage_ring::brand_accent_for_model(pk, &ps.model, is_dark);
                            let p_running = !matches!(ps.status.as_str(), "Listo" | "Interrumpido" | "Error");
                            let rid = ps.run_id.clone();
                            let short_m = ps.model.rsplit('/').next().unwrap_or(&ps.model);
                            let tab_label = format!("#{} · {}", ix + 1, clip_chars(short_m, 14));
                            let tab_tip = orchestrator_runtime::coordination::clean_subagent_title(&ps.title);
                            h_flex()
                                .id(("sub-tab-pill", ix))
                                .items_center()
                                .gap_1()
                                .px_2()
                                .py(ui_px(3.))
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .border_color(if is_sel { sel_bd } else { border })
                                .bg(if is_sel { sel_bg } else { theme_bg })
                                .cursor_pointer()
                                .tooltip(move |w, cx| make_wrapped_tooltip(tab_tip.clone(), w, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_active_subagent_view(Some(rid.clone()));
                                    cx.notify();
                                }))
                                .child(crate::usage_ring::provider_mark_for_model(pk, &ps.model, p_rgb, 11.))
                                .child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .font_weight(if is_sel {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(if is_sel { theme_fg } else { muted })
                                        .child(tab_label),
                                )
                                .when(p_running, |r| {
                                    r.child(crate::usage_ring::orbital_arc(
                                        ("sub-tab-arc", ix),
                                        11.,
                                        theme_fg,
                                        is_dark,
                                    ))
                                })
                        })),
                )
            })
            .child({
                let clean_title = orchestrator_runtime::coordination::clean_subagent_title(&session.title);
                let result_preview = session.result_preview.clone();
                div()
                    .id("subagent-panel-scroll")
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .p_3()
                            .gap_2p5()
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_start()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme_fg)
                                            .whitespace_normal()
                                            .child(clean_title),
                                    )
                                    .child(
                                        h_flex()
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap_1()
                                            .px_2()
                                            .py(ui_px(2.))
                                            .rounded_full()
                                            .bg(status_bg)
                                            .when(running, |r| {
                                                r.child(crate::usage_ring::orbital_arc(
                                                    "sub-panel-arc",
                                                    11.,
                                                    gpui::rgb_to_hsla(status_fg),
                                                    is_dark,
                                                ))
                                            })
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(status_fg)
                                                    .child(format!("{} · {}s", session.status, secs)),
                                            ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .w_full()
                                    .flex_shrink_0()
                                    .gap_1()
                                    .px_2p5()
                                    .py_2()
                                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .bg(crate::theme::current_palette().glass_card_bg())
                                    .child(row(crate::i18n::t("Engine", "Motor"), format!("{} · {}", session.engine, session.model)))
                                    .child(row(
                                        "Tokens",
                                        format!(
                                            "{} in / {} out",
                                            fmt_tokens(session.input_tokens),
                                            fmt_tokens(session.output_tokens)
                                        ),
                                    ))
                                    .child(row(crate::i18n::t("Folder", "Carpeta"), short_file_label(&session.working_dir.to_string_lossy()))),
                            )
                            .child(section(crate::i18n::t("Live activity", "Actividad en vivo")))
                            .when(session.activity.is_empty(), |c| {
                                c.child(div().text_xs().text_color(muted).child(crate::i18n::t(
                                    "No activity recorded yet.",
                                    "Sin actividad registrada todavía.",
                                )))
                            })
                            .when(!session.activity.is_empty(), |c| {
                                c.child(
                                    v_flex()
                                        .w_full()
                                        .flex_shrink_0()
                                        .p_1p5()
                                        .gap(ui_px(2.))
                                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .bg(crate::theme::current_palette().glass_card_bg())
                                        .children(session.activity.iter().skip(step_skip).enumerate().map(|(idx, a)| {
                                            let is_last = idx + 1 == step_total;
                                            let (label, summary) = Self::split_activity_step(a);
                                            Self::render_unified_step_row(
                                                step_skip + idx + 1,
                                                running && is_last,
                                                is_error && is_last,
                                                label,
                                                summary,
                                                is_dark,
                                                cx.theme().foreground,
                                                muted,
                                                cx.theme().primary,
                                            )
                                        })),
                                )
                            })
                            .when_some(result_preview, |c, preview| {
                                c.child(section(crate::i18n::t("Result", "Resultado"))).child(
                                    div()
                                        .w_full()
                                        .flex_shrink_0()
                                        .px_2p5()
                                        .py_2()
                                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .bg(crate::theme::current_palette().glass_card_bg())
                                        .text_xs()
                                        .text_color(gpui::Hsla { alpha: 0.88, ..theme_fg })
                                        .whitespace_normal()
                                        .child(preview),
                                )
                            })
                            .when_some(mod_card, |c, card| c.child(card))
                            .when_some(rev_card, |c, card| c.child(card)),
                    )
            })
    }

    pub(in crate::app) fn has_other_right_panel_open(&self) -> bool {
        self.right_panel_menu_open
            || self.right_panel_terminal_open
            || self.right_panel_preview_open
            || self.right_panel_roblox_open
            || self.right_panel_changes_open
            || self.right_panel_media_open
    }

    pub(in crate::app) fn active_subagent_session(
        &self,
    ) -> Option<&orchestrator_runtime::coordination::ActiveSession> {
        if self.project_hub_dir.is_some() {
            return None;
        }
        let active_tid = self.active_thread?.to_string();
        let run_id = self.subagent_view.as_deref()?;
        let session = self.subagent_cache.get(run_id)?;
        (session.thread_id == active_tid).then_some(session)
    }

    pub(in crate::app) fn set_active_subagent_view(&mut self, run_id: Option<String>) {
        self.subagent_view = run_id.clone();
        if let Some(tid) = self.active_thread {
            match run_id {
                Some(rid) => {
                    self.subagent_views.insert(tid, rid);
                }
                None => {
                    self.subagent_views.remove(&tid);
                }
            }
        }
    }

    pub(in crate::app) fn switch_subagent_owner(&mut self) {
        let prev_tid = self.rendered_thread;
        let retain_prev = prev_tid
            .is_some_and(|id| self.threads.iter().any(|t| t.id == id && !t.is_trashed()));
        let other_panel_open = self.has_other_right_panel_open();
        let (next_view, next_open) = resolve_subagent_panel_switch(
            prev_tid,
            self.active_thread,
            retain_prev,
            self.project_hub_dir.is_some(),
            self.right_panel_open,
            other_panel_open,
            self.subagent_view.as_deref(),
            &mut self.subagent_views,
            &self.subagent_cache,
        );
        self.subagent_view = next_view;
        self.right_panel_open = next_open;
    }

    pub(in crate::app) fn sync_subagent_panel_visibility(&mut self) {
        if !self.has_other_right_panel_open()
            && self.subagent_view.is_some()
            && self.active_subagent_session().is_none()
        {
            self.subagent_view = None;
            if self.right_panel_open {
                self.right_panel_open = false;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn resolve_subagent_panel_switch(
    prev_tid: Option<ThreadId>,
    next_tid: Option<ThreadId>,
    retain_prev: bool,
    hub_active: bool,
    right_panel_open: bool,
    other_panel_open: bool,
    current_view: Option<&str>,
    saved_views: &mut HashMap<ThreadId, String>,
    cache: &HashMap<String, orchestrator_runtime::coordination::ActiveSession>,
) -> (Option<String>, bool) {
    let was_viewing_subagent = right_panel_open && !other_panel_open && current_view.is_some();

    if let Some(prev) = prev_tid {
        if retain_prev && was_viewing_subagent {
            if let Some(rid) = current_view
                && cache
                    .get(rid)
                    .is_some_and(|s| s.thread_id == prev.to_string())
            {
                saved_views.insert(prev, rid.to_string());
            }
        } else {
            saved_views.remove(&prev);
        }
    }

    if let Some(next) = next_tid
        && !hub_active
        && !other_panel_open
        && let Some(saved_rid) = saved_views.get(&next).cloned()
        && cache
            .get(&saved_rid)
            .is_some_and(|s| s.thread_id == next.to_string())
    {
        return (Some(saved_rid), true);
    }

    let next_open = if was_viewing_subagent {
        false
    } else {
        right_panel_open
    };
    (None, next_open)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestrator_runtime::coordination::ActiveSession;

    fn mock_session(run_id: &str, thread_id: ThreadId) -> ActiveSession {
        ActiveSession {
            run_id: run_id.to_string(),
            thread_id: thread_id.to_string(),
            parent_run: None,
            pid: 1,
            engine: "Codex".to_string(),
            model: "gpt-5".to_string(),
            working_dir: PathBuf::from("."),
            title: "Task".to_string(),
            status: "Trabajando".to_string(),
            active_files: Vec::new(),
            modified_files: Vec::new(),
            activity: Vec::new(),
            input_tokens: 0,
            output_tokens: 0,
            result_preview: None,
            started_at: 100,
            heartbeat_at: 105,
        }
    }

    #[test]
    fn switching_to_chat_without_subagents_closes_subagent_panel() {
        let chat_a = ThreadId::new();
        let chat_b = ThreadId::new();
        let mut cache = HashMap::new();
        cache.insert("run-a".to_string(), mock_session("run-a", chat_a));
        let mut saved = HashMap::new();

        let (view, open) = resolve_subagent_panel_switch(
            Some(chat_a),
            Some(chat_b),
            true,
            false,
            true,
            false,
            Some("run-a"),
            &mut saved,
            &cache,
        );
        assert_eq!(view, None);
        assert!(!open);
        assert_eq!(saved.get(&chat_a).map(String::as_str), Some("run-a"));

        // Returning to chat_a restores its subagent panel.
        let (view_back, open_back) = resolve_subagent_panel_switch(
            Some(chat_b),
            Some(chat_a),
            true,
            false,
            open,
            false,
            view.as_deref(),
            &mut saved,
            &cache,
        );
        assert_eq!(view_back.as_deref(), Some("run-a"));
        assert!(open_back);
    }

    #[test]
    fn switching_between_chats_shows_each_chats_own_subagent() {
        let chat_a = ThreadId::new();
        let chat_b = ThreadId::new();
        let mut cache = HashMap::new();
        cache.insert("run-a".to_string(), mock_session("run-a", chat_a));
        cache.insert("run-b".to_string(), mock_session("run-b", chat_b));
        let mut saved = HashMap::new();
        saved.insert(chat_b, "run-b".to_string());

        let (view, open) = resolve_subagent_panel_switch(
            Some(chat_a),
            Some(chat_b),
            true,
            false,
            true,
            false,
            Some("run-a"),
            &mut saved,
            &cache,
        );
        assert_eq!(view.as_deref(), Some("run-b"));
        assert!(open);
        assert_eq!(saved.get(&chat_a).map(String::as_str), Some("run-a"));
    }

    #[test]
    fn switching_never_closes_other_right_panels_or_leaks_across_hub() {
        let chat_a = ThreadId::new();
        let chat_b = ThreadId::new();
        let mut cache = HashMap::new();
        cache.insert("run-a".to_string(), mock_session("run-a", chat_a));
        let mut saved = HashMap::new();
        saved.insert(chat_a, "run-a".to_string());

        // Other panel open (e.g. terminal/changes) stays open and is not replaced by subagent.
        let (view, open) = resolve_subagent_panel_switch(
            Some(chat_b),
            Some(chat_a),
            true,
            false,
            true,
            true,
            None,
            &mut saved,
            &cache,
        );
        assert_eq!(view, None);
        assert!(open);

        // Project hub never displays a chat's subagent panel.
        let (hub_view, hub_open) = resolve_subagent_panel_switch(
            Some(chat_a),
            Some(chat_a),
            true,
            true,
            true,
            false,
            Some("run-a"),
            &mut saved,
            &cache,
        );
        assert_eq!(hub_view, None);
        assert!(!hub_open);
    }
}
