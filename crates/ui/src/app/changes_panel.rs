//! Panel lateral de cambios Git y visor de diffs línea por línea.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_changes_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme_pal = crate::theme::current_palette();
        let is_dark = theme_pal.is_dark;
        let glass_active = theme_pal.glass && !theme_pal.high_contrast;
        let muted = cx.theme().muted_foreground;
        let border = if glass_active {
            gpui::rgb_to_hsla(theme_pal.hairline)
        } else {
            cx.theme().border
        };
        let card_bg = if glass_active {
            theme_pal.glass_panel_card_bg()
        } else {
            theme_pal.row_hover
        };
        let inline_diff_bg = if glass_active {
            theme_pal.glass_panel_card_bg()
        } else {
            theme_pal.glass_card_bg()
        };
        let add_col = gpui::rgb_to_hsla(theme_pal.ok);
        let del_col = gpui::rgb_to_hsla(theme_pal.err);
        let hunk_col = gpui::rgb_to_hsla(theme_pal.sel);

        let all_files = &self.diff_files;
        let ws_root = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        let ws_root_norm = ws_root
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_ascii_lowercase();
        let normalize_for_match = |raw: &str| -> String {
            let s = raw.replace('\\', "/");
            if !ws_root_norm.is_empty()
                && let Some(rest) = strip_prefix_case_insensitive(&s, &ws_root_norm)
            {
                rest.trim_start_matches('/').to_lowercase()
            } else {
                s.to_lowercase().trim_start_matches("./").to_string()
            }
        };
        let mut session_paths: HashSet<String> = HashSet::new();
        if let Some(th) = self.active_thread_ref() {
            for tu in &th.turns {
                for mf in &tu.modified_files {
                    let norm = normalize_for_match(&mf.path);
                    if !norm.is_empty() {
                        session_paths.insert(norm);
                    }
                }
            }
        }
        let session_files: Vec<&DiffFileEntry> = all_files
            .iter()
            .filter(|e| {
                let norm = normalize_for_match(&e.path);
                session_paths.contains(&norm)
                    || session_paths.iter().any(|sp| norm.ends_with(sp) || sp.ends_with(&norm))
            })
            .collect();
        let show_all = self.diff_show_all_repo;
        let files: Vec<&DiffFileEntry> = if show_all {
            all_files.iter().collect()
        } else {
            session_files.clone()
        };
        let session_count = session_files.len();
        let all_count = all_files.len();
        let selected_name = self.selected_change_file.clone().filter(|sel| {
            show_all || files.iter().any(|f| &f.path == sel)
        });
        let file_loading = self.diff_file_loading;
        let truncated = self.diff_selected_truncated;
        let status_note = self.diff_status_note.clone();

        let pal = floating_palette(is_dark);
        let panel_close = || {
            Button::new("changes-close-panel")
                .xsmall()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t("Back to panels menu", "Volver a paneles y herramientas"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.right_panel_changes_open = false;
                    this.right_panel_menu_open = true;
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
                    .w_full()
                    .h(ui_px(36.))
                    .flex_shrink_0()
                    .px_3()
                    .when(win_ctrl_pad > 0.0, |row| row.pr(ui_px(win_ctrl_pad)))
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .min_w_0()
                            .overflow_hidden()
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(LucideIconName::FileText).size(ui_px(13.5)).text_color(muted))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(format!("{} ({})", crate::i18n::t("Changes", "Cambios"), files.len())),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_0p5()
                            .child(
                                Button::new("changes-audit-2nd-btn")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::Sparkles)
                                    .loading(self.diff_review_running)
                                    .disabled(self.diff_review_running)
                                    .label(crate::i18n::t("Audit", "Auditar"))
                                    .tooltip(crate::i18n::t(
                                        "Audit diff with an independent 2nd agent (Read-Only + RADAR)",
                                        "Auditar el diff con un 2º agente independiente (Read-Only + RADAR)",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.run_second_agent_diff_review(cx);
                                    })),
                            )
                            .child(
                                Button::new("changes-publish-pr-btn")
                                    .xsmall()
                                    .outline()
                                    .label("PR")
                                    .tooltip(crate::i18n::t(
                                        "Open Git Publish: Staged/Unstaged, Commit, Push & Draft PR",
                                        "Abrir Git Publish: Staged/Unstaged, Commit, Push y Draft PR",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_git_publish_modal(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("changes-refresh-panel")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .tooltip(crate::i18n::t("Refresh Git changes", "Actualizar cambios Git"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_changes_diff(cx);
                                    })),
                            )
                            .child(
                                Button::new("changes-to-account")
                                    .xsmall()
                                    .ghost()
                                    .label(crate::i18n::t("Account", "Cuenta"))
                                    .tooltip(crate::i18n::t("Back to Account & Quotas", "Volver a Cuenta y Cuotas"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.right_panel_changes_open = false;
                                        cx.notify();
                                    })),
                            )
                            .child(panel_close())
                            .map(Self::drawer_actions),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .px_2p5()
                    .pb_1p5()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("changes-scope-session")
                            .xsmall()
                            .when(!show_all, |b| b.secondary())
                            .when(show_all, |b| b.ghost())
                            .label(format!("{} ({session_count})", crate::i18n::t("This session", "Esta sesión")))
                            .tooltip(crate::i18n::t(
                                "Show only files modified in this chat",
                                "Mostrar solo archivos modificados en este chat",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.diff_show_all_repo = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("changes-scope-all")
                            .xsmall()
                            .when(show_all && !self.diff_multibuffer_mode, |b| b.secondary())
                            .when(!show_all || self.diff_multibuffer_mode, |b| b.ghost())
                            .label(format!("{} ({all_count})", crate::i18n::t("All repo", "Todo el repo")))
                            .tooltip(crate::i18n::t(
                                "Show all pending Git changes in the repository",
                                "Mostrar todos los cambios Git pendientes del repositorio",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.diff_multibuffer_mode = false;
                                this.diff_show_all_repo = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("changes-scope-multibuffer")
                            .xsmall()
                            .when(self.diff_multibuffer_mode, |b| b.secondary())
                            .when(!self.diff_multibuffer_mode, |b| b.ghost())
                            .label("Multibuffer")
                            .tooltip(crate::i18n::t(
                                "View all modified hunks in a single scroll (accept/discard per block)",
                                "Ver todos los hunks modificados en un solo scroll (aceptar/descartar por bloque)",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.diff_multibuffer_mode = !this.diff_multibuffer_mode;
                                if this.diff_multibuffer_mode {
                                    this.refresh_multibuffer_hunks(cx);
                                }
                                cx.notify();
                            })),
                    ),
            )
            .when_some(
                self.render_second_agent_review_card(is_dark, muted, border, cx),
                |root, card| root.child(card),
            )
            .when(!self.diff_line_comments.is_empty(), |root| {
                let n = self.diff_line_comments.len();
                root.child(
                    h_flex()
                        .mx_2p5()
                        .mb_1p5()
                        .px_2p5()
                        .py_1p5()
                        .rounded(crate::theme::radius::control())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(card_bg)
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(ui_px(10.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                    format!("{n} inline note(s) ready for review")
                                } else {
                                    format!("{n} nota(s) inline listas para revisión")
                                }),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("changes-sticky-clear-comments")
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Clear", "Limpiar"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.diff_line_comments.clear();
                                            this.diff_comment_target = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("changes-sticky-send-review")
                                        .xsmall()
                                        .primary()
                                        .label(format!("{} ({n})", crate::i18n::t("Send", "Enviar")))
                                        .tooltip(crate::i18n::t(
                                            "Send all inline comments in 1 turn to the agent",
                                            "Enviar todos los comentarios inline en 1 turno al agente",
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.send_diff_review(window, cx);
                                        })),
                                ),
                        ),
                )
            })
            .when(self.diff_multibuffer_mode, |root| {
                let hunks = self.diff_multibuffer_hunks.clone();
                let ws_mb = ws_root.clone();
                root.child(
                    v_flex()
                        .id("changes-multibuffer-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_2p5()
                        .gap_2()
                        .when(hunks.is_empty(), |col| {
                            col.child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(crate::i18n::t(
                                        "No uncommitted hunks for Multibuffer Review.",
                                        "Sin hunks sin commitear para Multibuffer Review.",
                                    )),
                            )
                        })
                        .children(hunks.into_iter().enumerate().map(|(h_ix, h)| {
                            let h_file = h.file.clone();
                            let h_hdr = h.header.clone();
                            let h_body = h.body_lines.clone();
                            let h_root = ws_mb.clone();
                            v_flex()
                                .id(("mb-hunk-card", h_ix))
                                .w_full()
                                .p_2()
                                .gap_1()
                                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(border)
                                .bg(card_bg)
                                .child(
                                    h_flex()
                                        .w_full()
                                        .justify_between()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .child(format!(
                                                    "{} (+{}/-{})",
                                                    h.file, h.additions, h.deletions
                                                )),
                                        )
                                        .child(
                                            Button::new(("mb-discard-hunk", h_ix))
                                                .xsmall()
                                                .ghost()
                                                .label(crate::i18n::t("Discard", "Descartar"))
                                                .on_click(cx.listener(move |_this, _, _, cx| {
                                                    let f = h_file.clone();
                                                    let hdr = h_hdr.clone();
                                                    let body = h_body.clone();
                                                    let root = h_root.clone();
                                                    cx.spawn(async move |weak, cx| {
                                                        let res = cx
                                                            .background_executor()
                                                            .spawn(async move {
                                                                orchestrator_runtime::worktree::discard_diff_hunk(
                                                                    &root, &f, &hdr, &body,
                                                                )
                                                            })
                                                            .await;
                                                        let _ = weak.update(cx, |this, cx| {
                                                            if let Err(e) = res {
                                                                this.diff_status_note = Some(e);
                                                            }
                                                            this.refresh_multibuffer_hunks(cx);
                                                            this.refresh_changes_diff(cx);
                                                        });
                                                    })
                                                    .detach();
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(10.))
                                        .text_color(hunk_col)
                                        .child(h.header.clone()),
                                )
                                .children(h.body_lines.into_iter().take(40).map(|ln| {
                                    let col_ln = if ln.starts_with('+') {
                                        add_col
                                    } else if ln.starts_with('-') {
                                        del_col
                                    } else {
                                        muted
                                    };
                                    div()
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(10.))
                                        .text_color(col_ln)
                                        .whitespace_normal()
                                        .child(ln)
                                }))
                        })),
                )
            })
            .when(!self.diff_multibuffer_mode, |root| root.child(
                v_flex()
                    .id("changes-panel-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_2p5()
                    .gap_2p5()
                    .when(self.diff_loading, |col| {
                        col.child(div().text_xs().text_color(muted).child(crate::i18n::t("Loading changes…", "Cargando cambios…")))
                    })
                    .when(!self.diff_loading && files.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .p_3()
                                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(border)
                                .bg(card_bg)
                                .gap_1p5()
                                .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).child(
                                    if !show_all && all_count > 0 {
                                        crate::i18n::t(
                                            "No files modified in this session",
                                            "Sin archivos modificados en esta sesión",
                                        )
                                    } else {
                                        crate::i18n::t("No pending changes", "Sin cambios pendientes")
                                    },
                                ))
                                .child(div().text_size(ui_px(11.)).text_color(muted).child(
                                    if !show_all && all_count > 0 {
                                        if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                            format!("There are {all_count} file(s) with changes elsewhere in the repo.")
                                        } else {
                                            format!("Hay {all_count} archivo(s) con cambios en otras partes del repo.")
                                        }
                                    } else {
                                        status_note.unwrap_or_else(|| {
                                            crate::i18n::t(
                                                "Modified project files will appear here.",
                                                "Cuando se modifiquen archivos del proyecto aparecerán aquí.",
                                            )
                                            .into()
                                        })
                                    },
                                ))
                                .when(!show_all && all_count > 0, |card| {
                                    card.child(
                                        Button::new("changes-empty-show-all")
                                            .xsmall()
                                            .secondary()
                                            .label(format!("{} ({all_count})", crate::i18n::t("View all repo", "Ver todo el repo")))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.diff_show_all_repo = true;
                                                cx.notify();
                                            })),
                                    )
                                }),
                        )
                    })
                    .when(!self.diff_loading && !files.is_empty(), |col| {
                        let visible_files = files.iter().copied().take(80);
                        let hidden_files = files.len().saturating_sub(80);
                        let ws_for_rows = ws_root.clone();
                        let ws_for_sel = ws_root.clone();
                        col.child(
                            v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(muted)
                                        .child(if hidden_files > 0 {
                                            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                format!("MODIFIED FILES (80 of {})", files.len())
                                            } else {
                                                format!("ARCHIVOS MODIFICADOS (80 de {})", files.len())
                                            }
                                        } else if !show_all {
                                            crate::i18n::t("FILES IN THIS SESSION", "ARCHIVOS DE ESTA SESIÓN").to_string()
                                        } else {
                                            crate::i18n::t("MODIFIED FILES", "ARCHIVOS MODIFICADOS").to_string()
                                        }),
                                )
                                .children(visible_files.enumerate().map(|(ix, entry)| {
                                    let name = &entry.path;
                                    let is_sel = selected_name.as_deref() == Some(name.as_str());
                                    let pick = name.clone();
                                    let seen_key = name.clone();
                                    let cite_path = name.clone();
                                    let open_path = if Path::new(name).is_absolute() {
                                        PathBuf::from(name)
                                    } else {
                                        ws_for_rows.join(name)
                                    };
                                    let copy_path_val = open_path.to_string_lossy().to_string();
                                    let is_viewed = self.diff_viewed_files.contains(name);
                                    let adds = entry.adds;
                                    let dels = entry.dels;
                                    let is_binary = entry.is_binary;
                                    let short = short_file_label(name);

                                    let row_header = h_flex()
                                        .id(("change-file-row", ix))
                                        .w_full()
                                        .px_2()
                                        .py_1()
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(if is_sel { cx.theme().primary } else { border })
                                        .when(is_sel, |d| d.bg(pal.row_active))
                                        .when(!is_sel, |d| d.bg(card_bg))
                                        .cursor_pointer()
                                        .items_center()
                                        .justify_between()
                                        .gap_1()
                                        .tooltip({
                                            let full = name.clone();
                                            move |w, cx| make_wrapped_tooltip(full.clone(), w, cx)
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if this.selected_change_file.as_deref() == Some(pick.as_str()) {
                                                this.selected_change_file = None;
                                                cx.notify();
                                            } else {
                                                this.selected_change_file = Some(pick.clone());
                                                this.diff_selected_limit = 140;
                                                this.load_selected_change_file_diff(pick.clone(), cx);
                                            }
                                        }))
                                        .child(
                                            Icon::new(if is_sel {
                                                LucideIconName::ChevronDown
                                            } else {
                                                LucideIconName::ChevronRight
                                            })
                                            .size(ui_px(11.))
                                            .text_color(muted),
                                        )
                                        .child(
                                            Button::new(("diff-viewed-chk", ix))
                                                .xsmall()
                                                .ghost()
                                                .label(if is_viewed { "✓" } else { "○" })
                                                .tooltip(if is_viewed {
                                                    crate::i18n::t("Mark file as pending", "Marcar archivo como pendiente")
                                                } else {
                                                    crate::i18n::t("Mark file as ✓ Viewed", "Marcar archivo como ✓ Visto")
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    if !this.diff_viewed_files.remove(&seen_key) {
                                                        this.diff_viewed_files.insert(seen_key.clone());
                                                    }
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_xs()
                                                .text_color(if is_viewed { muted } else { cx.theme().foreground })
                                                .font_weight(if is_sel { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::NORMAL })
                                                .truncate()
                                                .child(short),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_0p5()
                                                .text_size(ui_px(10.))
                                                .when(is_binary, |r| r.child(div().text_color(muted).child("bin")))
                                                .when(!is_binary && adds > 0, |r| r.child(div().text_color(add_col).child(format!("+{adds}"))))
                                                .when(!is_binary && dels > 0, |r| r.child(div().text_color(del_col).child(format!("-{dels}"))))
                                                .child(
                                                    Button::new(("diff-cite-file", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::MessageSquarePlus)
                                                        .tooltip(crate::i18n::t("Cite file in chat", "Citar archivo en el chat"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            cx.stop_propagation();
                                                            this.add_code_quote(&format!("{cite_path}:L1-L40"), cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("diff-open-file", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::ExternalLink)
                                                        .tooltip(crate::i18n::t("Open file in external editor", "Abrir archivo en editor externo"))
                                                        .on_click(move |_, _, cx| {
                                                            cx.stop_propagation();
                                                            open_path_in_system(&open_path);
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                                        .child(
                                                            Clipboard::new(("diff-copy-path", ix))
                                                                .xsmall()
                                                                .tooltip(crate::i18n::t("Copy file path", "Copiar ruta del archivo"))
                                                                .value(copy_path_val),
                                                        ),
                                                ),
                                        );

                                    let inline_diff = if is_sel {
                                        let sel_name = name.clone();
                                        let active_target = self.diff_comment_target.clone();
                                        let sel_for_lines = sel_name.clone();
                                        let sel_for_more = sel_name.clone();
                                        let sel_open = if Path::new(&sel_name).is_absolute() {
                                            PathBuf::from(&sel_name)
                                        } else {
                                            ws_for_sel.join(&sel_name)
                                        };
                                        let sel_copy_path = sel_open.to_string_lossy().to_string();
                                        let sel_cite = sel_name.clone();
                                        let first_changed_ln = self
                                            .diff_selected_lines
                                            .iter()
                                            .find(|l| matches!(l.kind, 1 | 2))
                                            .and_then(|l| l.line_no)
                                            .unwrap_or(1);
                                        Some(
                                            v_flex()
                                                .w_full()
                                                .mt_1()
                                                .mb_1p5()
                                                .p_2()
                                                .gap_0p5()
                                                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                                .border_1()
                                                .border_color(border)
                                                .bg(inline_diff_bg)
                                                .child(
                                                    h_flex()
                                                        .pb_1p5()
                                                        .justify_between()
                                                        .items_center()
                                                        .gap_1()
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .text_size(ui_px(10.))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(muted)
                                                                .truncate()
                                                                .child(sel_name),
                                                        )
                                                        .child(
                                                            h_flex()
                                                                .flex_shrink_0()
                                                                .items_center()
                                                                .gap_0p5()
                                                                .child(
                                                                    Button::new("diff-sel-split-toggle")
                                                                        .xsmall()
                                                                        .when(self.diff_split_view, |b| b.secondary())
                                                                        .when(!self.diff_split_view, |b| b.ghost())
                                                                        .label(if self.diff_split_view { "Split" } else { "Unif." })
                                                                        .tooltip(crate::i18n::t(
                                                                            "Toggle Unified / Side-by-side diff",
                                                                            "Alternar diff Unificado / Lado a lado",
                                                                        ))
                                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                                            this.diff_split_view = !this.diff_split_view;
                                                                            cx.notify();
                                                                        })),
                                                                )
                                                                .child(
                                                                    Button::new("diff-sel-cite-btn")
                                                                        .xsmall()
                                                                        .ghost()
                                                                        .icon(LucideIconName::MessageSquarePlus)
                                                                        .tooltip(crate::i18n::t("Cite this file in chat", "Citar este archivo en el chat"))
                                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                                            let start = first_changed_ln.saturating_sub(5).max(1);
                                                                            let end = first_changed_ln.saturating_add(25);
                                                                            this.add_code_quote(&format!("{sel_cite}:L{start}-L{end}"), cx);
                                                                        })),
                                                                )
                                                                .child(
                                                                    Button::new("diff-sel-editor-btn")
                                                                        .xsmall()
                                                                        .ghost()
                                                                        .icon(LucideIconName::Pencil)
                                                                        .label(format!(":L{first_changed_ln}"))
                                                                        .tooltip(crate::i18n::t(
                                                                            "Open in external editor at the modified line",
                                                                            "Abrir en editor externo en la línea modificada",
                                                                        ))
                                                                        .on_click({
                                                                            let p = sel_open.clone();
                                                                            move |_, _, _| {
                                                                                open_path_in_editor_at_line(&p, first_changed_ln);
                                                                            }
                                                                        }),
                                                                )
                                                                .child(
                                                                    Button::new("diff-sel-open-btn")
                                                                        .xsmall()
                                                                        .ghost()
                                                                        .icon(LucideIconName::ExternalLink)
                                                                        .tooltip(crate::i18n::t("Open file", "Abrir archivo"))
                                                                        .on_click(move |_, _, _| {
                                                                            open_path_in_system(&sel_open);
                                                                        }),
                                                                )
                                                                .child(
                                                                    Clipboard::new("diff-sel-copy-path")
                                                                        .xsmall()
                                                                        .tooltip(crate::i18n::t("Copy file path", "Copiar ruta del archivo"))
                                                                        .value(sel_copy_path),
                                                                )
                                                                .child(
                                                                    Button::new("diff-sel-close-inline")
                                                                        .xsmall()
                                                                        .ghost()
                                                                        .icon(LucideIconName::Close)
                                                                        .tooltip(crate::i18n::t("Collapse diff", "Contraer diff"))
                                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                                            this.selected_change_file = None;
                                                                            cx.notify();
                                                                        })),
                                                                ),
                                                        ),
                                                )
                                                .child(self.render_selected_diff_lines(
                                                    sel_for_lines,
                                                    sel_for_more,
                                                    ws_for_sel.clone(),
                                                    active_target,
                                                    file_loading,
                                                    truncated,
                                                    is_dark,
                                                    muted,
                                                    border,
                                                    card_bg,
                                                    add_col,
                                                    del_col,
                                                    hunk_col,
                                                    cx,
                                                )),
                                        )
                                    } else {
                                        None
                                    };

                                    v_flex()
                                        .w_full()
                                        .child(row_header)
                                        .when_some(inline_diff, |wrap, diff_el| wrap.child(diff_el))
                                })),
                        )
                    }),
            ))
    }

}
