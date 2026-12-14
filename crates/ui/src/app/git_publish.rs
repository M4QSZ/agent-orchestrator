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
                    Ok::<_, String>((entries, draft))
                })
                .await;
            let _ = cx.update_window(win_handle, |_, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.git_publish_busy = false;
                    match res {
                        Ok((entries, draft)) => {
                            this.git_publish_entries = entries;
                            this.git_publish_branch = draft.branch.clone();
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
        let surface = modal_surface_bg(is_dark);
        let pal = crate::theme::current_palette();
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
        let draft_pr = self.git_publish_draft_pr;
        let busy = self.git_publish_busy;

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
                            .child(format!(
                                "Rama actual: {} → base: {}",
                                if self.git_publish_branch.is_empty() {
                                    "—"
                                } else {
                                    &self.git_publish_branch
                                },
                                if self.git_publish_base.is_empty() {
                                    "main"
                                } else {
                                    &self.git_publish_base
                                },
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
                        .bg(float_pal.pill_bg)
                        .text_xs()
                        .text_color(fg)
                        .child(note),
                )
            })
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface()).rounded_smoothing_ios()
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
                                            .label(if draft_pr { "Crear Draft PR" } else { "Crear PR" })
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
    }
}
