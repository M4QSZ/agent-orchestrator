//! Modal Git Publish 2.0 (Staged/Unstaged/Untracked, Commit/Push/Draft PR desde cualquier rama)
//! y carga del modo Multibuffer Review para el panel de cambios.

use crate::readability::ui_px;
use super::*;
use orchestrator_runtime::worktree::{self, GitFileSection};

impl AgentCockpitApp {
    pub(in crate::app) fn open_git_publish_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal_standalone = true;
        self.active_modal = Some(ActiveModal::GitPublish);
        self.refresh_git_publish_state(true, window, cx);
        cx.notify();
    }

    pub(in crate::app) fn refresh_git_publish_state(
        &mut self,
        regenerate_draft: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        self.git_publish_busy = true;
        self.git_publish_notice = Some(crate::i18n::t("Checking Git status…", "Analizando estado Git…").into());
        cx.notify();
        let win_handle = window.window_handle();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let entries = worktree::list_partitioned_status(&dir)?;
                    let draft = worktree::draft_commit_and_pr_from_diff(&dir)?;
                    let branches = worktree::list_local_branches(&dir).unwrap_or_default();
                    let local_hist =
                        orchestrator_runtime::local_history::list_recent_files(Some(&dir), 12);
                    Ok::<_, String>((entries, draft, branches, local_hist))
                })
                .await;
            let _ = cx.update_window(win_handle, |_, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.git_publish_busy = false;
                    match res {
                        Ok((entries, draft, branches, local_hist)) => {
                            this.git_publish_entries = entries;
                            this.git_publish_branch = draft.branch.clone();
                            this.git_publish_branches = branches;
                            this.local_history_entries = local_hist;
                            this.git_publish_base = draft.base_branch.clone();
                            if regenerate_draft {
                                this.git_publish_title
                                    .update(cx, |i, cx| i.set_value(draft.title, window, cx));
                                this.git_publish_body
                                    .update(cx, |i, cx| i.set_value(draft.body, window, cx));
                            }
                            this.git_publish_notice = None;
                        }
                        Err(e) => {
                            this.git_publish_entries.clear();
                            this.git_publish_branches.clear();
                            this.local_history_entries =
                                orchestrator_runtime::local_history::list_recent_files(
                                    Some(&this.working_dir),
                                    12,
                                );
                            this.git_publish_notice = Some(e);
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    pub(in crate::app) fn refresh_multibuffer_hunks(&mut self, cx: &mut Context<Self>) {
        let dir = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { worktree::load_multibuffer_hunks(&dir, 48) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                match res {
                    Ok(hunks) => this.diff_multibuffer_hunks = hunks,
                    Err(e) => this.diff_status_note = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn render_git_publish_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let float_pal = floating_palette(is_dark);
        let pal = crate::theme::current_palette();
        let glass_active = pal.glass && !pal.high_contrast;
        let surface = if glass_active {
            pal.glass_panel_card_bg()
        } else {
            modal_surface_bg(is_dark)
        };
        let notice_bg = if glass_active {
            pal.glass_panel_card_bg()
        } else {
            float_pal.pill_bg
        };
        let add_col = gpui::rgb_to_hsla(pal.ok);
        let del_col = gpui::rgb_to_hsla(pal.err);
        let dir = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());

        let staged: Vec<_> = self
            .git_publish_entries
            .iter()
            .filter(|e| e.section == GitFileSection::Staged)
            .cloned()
            .collect();
        let unstaged: Vec<_> = self
            .git_publish_entries
            .iter()
            .filter(|e| e.section == GitFileSection::Unstaged)
            .cloned()
            .collect();
        let untracked: Vec<_> = self
            .git_publish_entries
            .iter()
            .filter(|e| e.section == GitFileSection::Untracked)
            .cloned()
            .collect();

        let render_section = |title: &'static str,
                              items: Vec<worktree::GitStatusEntry>,
                              is_staged: bool,
                              dir_ref: PathBuf,
                              cx: &mut Context<Self>| {
            v_flex()
                .w_full()
                .gap_1p5()
                .child(modal_section_label(format!("{title} ({})", items.len()), muted))
                .when(items.is_empty(), |col| {
                    col.child(div().text_xs().text_color(muted).child(crate::i18n::t("No files in this section.", "Sin archivos en esta sección.")))
                })
                .children(items.into_iter().enumerate().map(|(ix, entry)| {
                    let path_act = entry.path.clone();
                    let dir_act = dir_ref.clone();
                    h_flex()
                        .id(("gpub-row", (if is_staged { 10_000 } else { 0 }) + ix))
                        .w_full()
                        .px_3()
                        .py_1p5()
                        .rounded(crate::theme::radius::control())
                        .bg(surface)
                        .border_1()
                        .border_color(float_pal.hairline)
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
                                    div()
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(10.5))
                                        .text_color(muted)
                                        .child(format!("[{}]", entry.status_code)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .text_color(fg)
                                        .child(entry.path.clone()),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1p5()
                                .when(entry.additions > 0, |r| {
                                    r.child(
                                        div()
                                            .text_size(ui_px(10.))
                                            .text_color(add_col)
                                            .child(format!("+{}", entry.additions)),
                                    )
                                })
                                .when(entry.deletions > 0, |r| {
                                    r.child(
                                        div()
                                            .text_size(ui_px(10.))
                                            .text_color(del_col)
                                            .child(format!("-{}", entry.deletions)),
                                    )
                                })
                                .child(
                                    Button::new((if is_staged { "gpub-unstage" } else { "gpub-stage" }, ix))
                                        .xsmall()
                                        .outline()
                                        .label(if is_staged { "Unstage" } else { "+ Stage" })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let p = path_act.clone();
                                            let d = dir_act.clone();
                                            let res = if is_staged {
                                                worktree::unstage_file(&d, &p)
                                            } else {
                                                worktree::stage_file(&d, &p)
                                            };
                                            if let Err(e) = res {
                                                this.git_publish_notice = Some(e);
                                                cx.notify();
                                            } else {
                                                this.refresh_git_publish_state(false, window, cx);
                                            }
                                        })),
                                ),
                        )
                }))
        };

        let dir_stage_all = dir.clone();
        let dir_commit = dir.clone();
        let dir_push = dir.clone();
        let dir_pr = dir.clone();
        let dir_new_branch = dir.clone();
        let dir_branches = dir.clone();
        let draft_pr = self.git_publish_draft_pr;
        let busy = self.git_publish_busy;
        let is_dirty = !self.git_publish_entries.is_empty();
        let warn_col = gpui::rgb_to_hsla(pal.warn);
        let current_branch_str = if self.git_publish_branch.is_empty() {
            "—".to_string()
        } else {
            self.git_publish_branch.clone()
        };
        let base_branch_str = if self.git_publish_base.is_empty() {
            "main".to_string()
        } else {
            self.git_publish_base.clone()
        };
        let branches_list = self.git_publish_branches.clone();
        let local_hist_list = self.local_history_entries.clone();
        let ws_prefix = dir.to_string_lossy().replace('\\', "/");

        v_flex()
            .w_full()
            .gap_3()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::format_text!(
                                "Current branch: {current_branch_str} → base: {base_branch_str}",
                                "Rama actual: {current_branch_str} → base: {base_branch_str}",
                            )),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                Button::new("gpub-stage-all")
                                    .xsmall()
                                    .outline()
                                    .disabled(busy)
                                    .label(crate::i18n::t("Stage all", "Stage todo"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Err(e) = worktree::stage_all(&dir_stage_all) {
                                            this.git_publish_notice = Some(e);
                                            cx.notify();
                                        } else {
                                            this.refresh_git_publish_state(false, window, cx);
                                        }
                                    })),
                            )
                            .child(
                                Button::new("gpub-regen-draft")
                                    .xsmall()
                                    .ghost()
                                    .disabled(busy)
                                    .label(crate::i18n::t("Draft $0", "Borrador $0"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.refresh_git_publish_state(true, window, cx);
                                    })),
                            ),
                    ),
            )
            .when_some(self.git_publish_notice.clone(), |col, note| {
                col.child(
                    div()
                        .w_full()
                        .px_3()
                        .py_2()
                        .rounded(crate::theme::radius::control())
                        .border_1()
                        .border_color(float_pal.hairline)
                        .bg(notice_bg)
                        .text_xs()
                        .text_color(fg)
                        .child(note),
                )
            })
            // ── Git Branch Switcher & Creator ──
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(surface)
                    .border_1()
                    .border_color(float_pal.hairline)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(crate::i18n::t("Local branches", "Ramas locales")),
                            )
                            .when(is_dirty, |r| {
                                r.child(
                                    div()
                                        .px_2()
                                        .py(ui_px(1.5))
                                        .rounded_full()
                                        .bg(float_pal.pill_bg)
                                        .border_1()
                                        .border_color(warn_col.opacity(0.45))
                                        .text_size(ui_px(10.))
                                        .text_color(warn_col)
                                        .child(crate::i18n::t(
                                            "Uncommitted changes — commit or stash if checkout conflicts",
                                            "Cambios sin commit — haz commit o stash si cambiar de rama choca",
                                        )),
                                )
                            }),
                    )
                    .when(!branches_list.is_empty(), |col| {
                        col.child(
                            h_flex()
                                .w_full()
                                .flex_wrap()
                                .gap_1p5()
                                .children(branches_list.into_iter().enumerate().map(|(ix, br)| {
                                    let is_cur = br == self.git_publish_branch;
                                    let br_target = br.clone();
                                    let d_switch = dir_branches.clone();
                                    Button::new(("gpub-branch-pill", ix))
                                        .xsmall()
                                        .rounded_full()
                                        .when(is_cur, |b| b.primary())
                                        .when(!is_cur, |b| b.outline())
                                        .disabled(busy || is_cur)
                                        .label(if is_cur {
                                            format!("● {br}")
                                        } else {
                                            br
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let target = br_target.clone();
                                            let d = d_switch.clone();
                                            this.git_publish_busy = true;
                                            this.git_publish_notice = Some(crate::i18n::format_text!(
                                                "Switching to branch `{target}`…",
                                                "Cambiando a la rama `{target}`…",
                                            ));
                                            cx.notify();
                                            let wh = window.window_handle();
                                            cx.spawn(async move |weak, cx| {
                                                let res = cx
                                                    .background_executor()
                                                    .spawn(async move {
                                                        worktree::checkout_branch(&d, &target)
                                                    })
                                                    .await;
                                                let _ = cx.update_window(wh, |_, window, cx| {
                                                    let _ = weak.update(cx, |this, cx| {
                                                        this.git_publish_busy = false;
                                                        match res {
                                                            Ok(switched) => {
                                                                this.git_publish_notice = Some(crate::i18n::format_text!(
                                                                    "Switched to branch `{switched}`.",
                                                                    "Cambiaste a la rama `{switched}`.",
                                                                ));
                                                                this.refresh_git_publish_state(false, window, cx);
                                                                this.refresh_changes_diff(cx);
                                                            }
                                                            Err(e) => {
                                                                this.git_publish_notice = Some(if is_dirty {
                                                                    crate::i18n::format_text!(
                                                                        "Could not switch branch with uncommitted changes: {e}",
                                                                        "No se pudo cambiar de rama con cambios sin commit: {e}",
                                                                    )
                                                                } else {
                                                                    e
                                                                });
                                                                cx.notify();
                                                            }
                                                        }
                                                    });
                                                });
                                            })
                                            .detach();
                                        }))
                                })),
                        )
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(Input::new(&self.git_new_branch_input)))
                            .child(
                                Button::new("gpub-create-branch-btn")
                                    .small()
                                    .outline()
                                    .disabled(busy)
                                    .label(crate::i18n::t("New branch", "Nueva rama"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let name = this.git_new_branch_input.read(cx).value().trim().to_string();
                                        if name.is_empty() {
                                            this.git_publish_notice = Some(
                                                crate::i18n::t(
                                                    "Enter a branch name first.",
                                                    "Escribe un nombre para la nueva rama primero.",
                                                )
                                                .into(),
                                            );
                                            cx.notify();
                                            return;
                                        }
                                        let d = dir_new_branch.clone();
                                        this.git_publish_busy = true;
                                        this.git_publish_notice = Some(crate::i18n::format_text!(
                                            "Creating branch `{name}`…",
                                            "Creando rama `{name}`…",
                                        ));
                                        cx.notify();
                                        let wh = window.window_handle();
                                        cx.spawn(async move |weak, cx| {
                                            let res = cx
                                                .background_executor()
                                                .spawn(async move {
                                                    worktree::create_and_checkout_branch(&d, &name)
                                                })
                                                .await;
                                            let _ = cx.update_window(wh, |_, window, cx| {
                                                let _ = weak.update(cx, |this, cx| {
                                                    this.git_publish_busy = false;
                                                    match res {
                                                        Ok(created) => {
                                                            this.git_new_branch_input.update(cx, |i, cx| {
                                                                i.set_value("", window, cx);
                                                            });
                                                            this.git_publish_notice = Some(crate::i18n::format_text!(
                                                                "Created and switched to `{created}`.",
                                                                "Rama `{created}` creada y activa.",
                                                            ));
                                                            this.refresh_git_publish_state(false, window, cx);
                                                        }
                                                        Err(e) => {
                                                            this.git_publish_notice = Some(e);
                                                            cx.notify();
                                                        }
                                                    }
                                                });
                                            });
                                        })
                                        .detach();
                                    })),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(surface)
                    .border_1()
                    .border_color(float_pal.hairline)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(crate::i18n::t("Commit / PR title", "Título Commit / PR")),
                    )
                    .child(Input::new(&self.git_publish_title))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(crate::i18n::t("PR description (editable)", "Descripción PR (editable)")),
                    )
                    .child(div().h(ui_px(86.)).child(Textarea::new(&self.git_publish_body)))
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .pt_1()
                            .gap_2()
                            .child(
                                Button::new("gpub-draft-toggle")
                                    .xsmall()
                                    .when(draft_pr, |b| b.secondary())
                                    .when(!draft_pr, |b| b.ghost())
                                    .label(if draft_pr { "✓ Draft PR" } else { "○ Draft PR" })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.git_publish_draft_pr = !this.git_publish_draft_pr;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .child(
                                        Button::new("gpub-commit-only")
                                            .small()
                                            .outline()
                                            .disabled(busy)
                                            .label("Commit")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                let msg = this.git_publish_title.read(cx).value().to_string();
                                                let d = dir_commit.clone();
                                                this.git_publish_busy = true;
                                                this.git_publish_notice = Some(crate::i18n::t("Creating commit…", "Creando commit…").into());
                                                cx.notify();
                                                let wh = window.window_handle();
                                                cx.spawn(async move |weak, cx| {
                                                    let res = cx.background_executor().spawn(async move {
                                                        worktree::commit_and_push(&d, &msg, true, false)
                                                    }).await;
                                                    let _ = cx.update_window(wh, |_, window, cx| {
                                                        let _ = weak.update(cx, |this, cx| {
                                                            this.git_publish_busy = false;
                                                            match res {
                                                                Ok(m) => {
                                                                    this.git_publish_notice = Some(m);
                                                                    this.refresh_git_publish_state(false, window, cx);
                                                                    this.refresh_changes_diff(cx);
                                                                }
                                                                Err(e) => {
                                                                    this.git_publish_notice = Some(e);
                                                                    cx.notify();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }).detach();
                                            })),
                                    )
                                    .child(
                                        Button::new("gpub-commit-push")
                                            .small()
                                            .secondary()
                                            .disabled(busy)
                                            .label(crate::i18n::t("Commit & Push", "Commit y push"))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                let msg = this.git_publish_title.read(cx).value().to_string();
                                                let d = dir_push.clone();
                                                this.git_publish_busy = true;
                                                this.git_publish_notice = Some(crate::i18n::t("Committing and pushing…", "Haciendo commit y push…").into());
                                                cx.notify();
                                                let wh = window.window_handle();
                                                cx.spawn(async move |weak, cx| {
                                                    let res = cx.background_executor().spawn(async move {
                                                        worktree::commit_and_push(&d, &msg, true, true)
                                                    }).await;
                                                    let _ = cx.update_window(wh, |_, window, cx| {
                                                        let _ = weak.update(cx, |this, cx| {
                                                            this.git_publish_busy = false;
                                                            match res {
                                                                Ok(m) => {
                                                                    this.git_publish_notice = Some(m);
                                                                    this.refresh_git_publish_state(false, window, cx);
                                                                    this.refresh_changes_diff(cx);
                                                                }
                                                                Err(e) => {
                                                                    this.git_publish_notice = Some(e);
                                                                    cx.notify();
                                                                }
                                                            }
                                                        });
                                                    });
                                                }).detach();
                                            })),
                                    )
                                    .child(
                                        Button::new("gpub-create-pr")
                                            .small()
                                            .primary()
                                            .disabled(busy)
                                            .label(if draft_pr {
                                                crate::i18n::t("Create Draft PR", "Crear Draft PR")
                                            } else {
                                                crate::i18n::t("Create PR", "Crear PR")
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let title = this.git_publish_title.read(cx).value().to_string();
                                                let body = this.git_publish_body.read(cx).value().to_string();
                                                let base = this.git_publish_base.clone();
                                                let d = dir_pr.clone();
                                                let is_draft = this.git_publish_draft_pr;
                                                this.git_publish_busy = true;
                                                this.git_publish_notice = Some(crate::i18n::t("Publishing the branch and opening a pull request with gh…", "Publicando rama y creando PR con gh…").into());
                                                cx.notify();
                                                cx.spawn(async move |weak, cx| {
                                                    let res = cx.background_executor().spawn(async move {
                                                        worktree::create_pr_from_any_branch(
                                                            &d,
                                                            &title,
                                                            &body,
                                                            Some(&base),
                                                            is_draft,
                                                        )
                                                    }).await;
                                                    let _ = weak.update(cx, |this, cx| {
                                                        this.git_publish_busy = false;
                                                        this.git_publish_notice = Some(match res {
                                                            Ok(url) => crate::i18n::format_text!("Pull request published · {url}", "PR publicado: {url}"),
                                                            Err(e) => e,
                                                        });
                                                        cx.notify();
                                                    });
                                                }).detach();
                                            })),
                                    ),
                            ),
                    ),
            )
            .child(render_section("STAGED", staged, true, dir.clone(), cx))
            .child(render_section("UNSTAGED", unstaged, false, dir.clone(), cx))
            .child(render_section("UNTRACKED", untracked, false, dir, cx))
            // ── Local 3-Version Rolling File History (outside Git) ──
            .child(
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .pt_2()
                    .child(modal_section_label(
                        format!(
                            "{} ({})",
                            crate::i18n::t(
                                "LOCAL 3-VERSION HISTORY (OUTSIDE GIT)",
                                "3 VERSIONES LOCALES (FUERA DE GIT)"
                            ),
                            local_hist_list.len()
                        ),
                        muted,
                    ))
                    .when(local_hist_list.is_empty(), |col| {
                        col.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(crate::i18n::t(
                                    "No local snapshots yet. Cockpit automatically keeps up to 3 pre-edit versions per edited file.",
                                    "Aún no hay instantáneas locales. Cockpit guarda hasta 3 versiones previas por archivo editado.",
                                )),
                        )
                    })
                    .children(local_hist_list.into_iter().enumerate().map(|(file_ix, hist)| {
                        let norm_p = hist.original_path.replace('\\', "/");
                        let rel_label = norm_p
                            .strip_prefix(&ws_prefix)
                            .map(|s| s.trim_start_matches('/').to_string())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| hist.original_path.clone());
                        let orig_path = PathBuf::from(&hist.original_path);
                        v_flex()
                            .id(("gpub-lh-file", file_ix))
                            .w_full()
                            .px_3()
                            .py_2()
                            .gap_1p5()
                            .rounded(crate::theme::radius::control())
                            .bg(surface)
                            .border_1()
                            .border_color(float_pal.hairline)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .truncate()
                                    .child(rel_label.clone()),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .flex_wrap()
                                    .gap_1p5()
                                    .children(hist.versions.into_iter().enumerate().map(|(ver_ix, ver)| {
                                        let target_path = orig_path.clone();
                                        let label_name = rel_label.clone();
                                        let ts_str = chrono::DateTime::from_timestamp(ver.timestamp, 0)
                                            .map(|dt| {
                                                dt.with_timezone(&chrono::Local)
                                                    .format("%H:%M:%S")
                                                    .to_string()
                                            })
                                            .unwrap_or_else(|| "—".into());
                                        let kb = if ver.size_bytes >= 1024 {
                                            format!("{:.1} KB", ver.size_bytes as f64 / 1024.0)
                                        } else {
                                            format!("{} B", ver.size_bytes)
                                        };
                                        Button::new(("gpub-lh-restore", file_ix * 10 + ver_ix))
                                            .xsmall()
                                            .outline()
                                            .rounded_full()
                                            .label(format!(
                                                "{} v{} · {ts_str} ({kb})",
                                                crate::i18n::t("Restore", "Restaurar"),
                                                ver_ix + 1
                                            ))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                match orchestrator_runtime::local_history::restore_version(
                                                    &target_path,
                                                    ver_ix,
                                                ) {
                                                    Ok(_) => {
                                                        this.git_publish_notice = Some(crate::i18n::format_text!(
                                                            "Restored `{label_name}` (v{} · {ts_str}).",
                                                            "Restaurado `{label_name}` (v{} · {ts_str}).",
                                                            ver_ix + 1
                                                        ));
                                                        this.refresh_git_publish_state(false, window, cx);
                                                        this.refresh_changes_diff(cx);
                                                    }
                                                    Err(e) => {
                                                        this.git_publish_notice = Some(e);
                                                        cx.notify();
                                                    }
                                                }
                                            }))
                                    })),
                            )
                    })),
            )
    }
}
