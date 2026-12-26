//! Cajón inferior de inspección y fusión de diffs de Git worktrees aislados.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn refresh_active_worktree_diff(&mut self, cx: &mut Context<Self>) {
        let Some(wt) = self
            .active_thread_ref()
            .and_then(|t| t.worktree.as_ref())
            .cloned()
        else {
            return;
        };
        let target_path = wt.worktree_path.clone();
        let base_branch = wt.base_branch.clone();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::worktree::diff_summary(&target_path, &base_branch)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this
                    .active_thread_ref()
                    .and_then(|t| t.worktree.as_ref())
                    .is_some_and(|cur| cur.worktree_path == wt.worktree_path)
                {
                    match res {
                        Ok(sum) => {
                            this.worktree_diff_summary = Some(sum);
                            this.worktree_status_msg = None;
                        }
                        Err(e) => {
                            this.worktree_status_msg = Some(format!(
                                "{}: {e}",
                                crate::i18n::t("Diff error", "Error diff")
                            ));
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn render_worktree_diff_drawer(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !self.worktree_diff_open {
            return None;
        }
        let wt = self.active_thread_ref()?.worktree.clone()?;
        let summary = self.worktree_diff_summary.clone();
        let notice = self.worktree_status_msg.clone();
        let border = cx.theme().border;
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let wt_merge = wt.clone();
        let wt_pr = wt.clone();
        let wt_clean = wt.clone();
        let title_for_pr = self
            .active_thread_ref()
            .map(|t| t.title.clone())
            .unwrap_or_else(|| wt.branch.clone());

        let file_rows: Vec<gpui::AnyElement> = summary
            .as_ref()
            .map(|s| {
                s.files
                    .iter()
                    .take(40)
                    .map(|f| {
                        h_flex()
                            .w_full()
                            .justify_between()
                            .px_2()
                            .py_1()
                            .rounded(crate::theme::radius::micro())
                            .border_b_1()
                            .border_color(border)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(fg)
                                    .child(format!("[{}] {}", f.status, f.path)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("+{} / -{}", f.additions, f.deletions)),
                            )
                            .into_any_element()
                    })
                    .collect()
            })
            .unwrap_or_default();

        let excerpt = summary
            .as_ref()
            .map(|s| s.diff_excerpt.clone())
            .unwrap_or_default();
        let totals_label = summary
            .as_ref()
            .map(|s| {
                format!(
                    "{} {} · +{} / -{}",
                    s.files.len(),
                    crate::i18n::t("files", "archivos"),
                    s.total_additions,
                    s.total_deletions
                )
            })
            .unwrap_or_else(|| crate::i18n::t("No changes detected", "Sin cambios detectados").into());

        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let glass_active = theme_pal.glass && !theme_pal.high_contrast;
        let drawer_bg = theme_pal.glass_hub_modal_bg();
        let surface_bg = if glass_active {
            theme_pal.glass_panel_card_bg()
        } else {
            modal_surface_bg(is_dark)
        };
        let notice_bg = if glass_active {
            theme_pal.glass_panel_card_bg()
        } else {
            pal.pill_bg
        };
        let row_hover = pal.row_hover;

        Some(
            div()
                .id("worktree-diff-drawer")
                .occlude()
                .absolute()
                .top(ui_px(46.))
                .right(ui_px(16.))
                .bottom(ui_px(16.))
                .w(ui_px(460.))
                .max_w(ui_px(460.))
                .rounded(crate::theme::radius::panel())
                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .when(glass_active, |d| d.backdrop_blur(px(18.)))
                .bg(drawer_bg)
                .border_1()
                .border_color(pal.border)
                .shadow(floating_card_shadow(is_dark, true))
                .overflow_hidden()
                .flex()
                .flex_col()
                .p_4()
                .gap_2p5()
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(format!("Worktree · {}", wt.branch)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(format!("Base: {} · {}", wt.base_branch, totals_label)),
                                ),
                        )
                        .child(
                            div()
                                .id("wt-drawer-close")
                                .size(ui_px(26.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(row_hover))
                                .tooltip(|w, cx| {
                                    make_wrapped_tooltip(
                                        crate::i18n::t("Close", "Cerrar").into(),
                                        w,
                                        cx,
                                    )
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.worktree_diff_open = false;
                                    cx.notify();
                                }))
                                .child(Icon::new(LucideIconName::Close).size(ui_px(13.5)).text_color(muted)),
                        ),
                )
                .child(
                    h_flex()
                        .gap_1p5()
                        .flex_wrap()
                        .child(
                            Button::new("wt-refresh-btn")
                                .xsmall()
                                .ghost()
                                .label(crate::i18n::t("Refresh", "Actualizar"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_active_worktree_diff(cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("wt-gate-btn")
                                .xsmall()
                                .secondary()
                                .label(crate::i18n::t("Verify gate", "Verificar gate"))
                                .tooltip(crate::i18n::t(
                                    "Runs cargo check / tsc / npm build / pytest in the worktree before merging",
                                    "Ejecuta cargo check / tsc / npm build / pytest en el worktree antes de mezclar",
                                ))
                                .on_click(cx.listener({
                                    let wt_gate_path = wt.worktree_path.clone();
                                    move |this, _, _, cx| {
                                        this.worktree_status_msg = Some(
                                            crate::i18n::t("Running quality gate…", "Ejecutando quality gate…").into(),
                                        );
                                        cx.notify();
                                        let path = wt_gate_path.clone();
                                        cx.spawn(async move |weak, cx| {
                                            let res = cx
                                                .background_executor()
                                                .spawn(async move {
                                                    orchestrator_runtime::worktree::run_quality_gate(&path)
                                                })
                                                .await;
                                            let _ = weak.update(cx, |this, cx| {
                                                this.worktree_status_msg = Some(match res {
                                                    Ok(msg) => msg,
                                                    Err(err) => err,
                                                });
                                                cx.notify();
                                            });
                                        })
                                        .detach();
                                    }
                                })),
                        )
                        .child(
                            Button::new("wt-merge-btn")
                                .xsmall()
                                .primary()
                                .label(crate::i18n::t("Merge into base branch", "Merge a rama base"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.worktree_status_msg = Some(
                                        crate::i18n::t("Merging into base branch…", "Mezclando en rama base…").into(),
                                    );
                                    cx.notify();
                                    let wt_bg = wt_merge.clone();
                                    cx.spawn(async move |weak, cx| {
                                        let res = cx
                                            .background_executor()
                                            .spawn(async move {
                                                orchestrator_runtime::worktree::merge_into_base(&wt_bg)
                                            })
                                            .await;
                                        let _ = weak.update(cx, |this, cx| {
                                            match res {
                                                Ok(msg) => this.worktree_status_msg = Some(msg),
                                                Err(e) => {
                                                    this.worktree_status_msg = Some(format!(
                                                        "{}: {e}",
                                                        crate::i18n::t("Merge error", "Error merge")
                                                    ))
                                                }
                                            }
                                            this.refresh_active_worktree_diff(cx);
                                            cx.notify();
                                        });
                                    })
                                    .detach();
                                })),
                        )
                        .child(
                            Button::new("wt-pr-btn")
                                .xsmall()
                                .secondary()
                                .label(crate::i18n::t("Create PR (gh)", "Crear PR (gh)"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.worktree_status_msg = Some(
                                        crate::i18n::t("Creating PR with gh…", "Creando PR con gh…").into(),
                                    );
                                    cx.notify();
                                    let wt_bg = wt_pr.clone();
                                    let title_bg = title_for_pr.clone();
                                    cx.spawn(async move |weak, cx| {
                                        let res = cx
                                            .background_executor()
                                            .spawn(async move {
                                                orchestrator_runtime::worktree::create_pr_with_gh(&wt_bg, &title_bg)
                                            })
                                            .await;
                                        let _ = weak.update(cx, |this, cx| {
                                            match res {
                                                Ok(url) => {
                                                    this.worktree_status_msg = Some(format!(
                                                        "{}: {url}",
                                                        crate::i18n::t("PR created", "PR creado")
                                                    ))
                                                }
                                                Err(e) => {
                                                    this.worktree_status_msg = Some(format!(
                                                        "{}: {e}",
                                                        crate::i18n::t("PR error", "Error PR")
                                                    ))
                                                }
                                            }
                                            cx.notify();
                                        });
                                    })
                                    .detach();
                                })),
                        )
                        .child(
                            Button::new("wt-clean-btn")
                                .xsmall()
                                .danger()
                                .label(crate::i18n::t("Clean up worktree", "Limpiar worktree"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.worktree_status_msg = Some(
                                        crate::i18n::t("Removing worktree…", "Eliminando worktree…").into(),
                                    );
                                    cx.notify();
                                    let wt_bg = wt_clean.clone();
                                    let target_tid = this.active_thread;
                                    cx.spawn(async move |weak, cx| {
                                        let repo_root = wt_bg.repo_root.clone();
                                        cx.background_executor()
                                            .spawn(async move {
                                                let _ = orchestrator_runtime::worktree::remove_worktree(&wt_bg, false);
                                            })
                                            .await;
                                        let _ = weak.update(cx, |this, cx| {
                                            if let Some(tid) = target_tid
                                                && let Some(th) = this.threads.iter_mut().find(|t| t.id == tid)
                                            {
                                                th.working_dir = repo_root;
                                                th.worktree = None;
                                            }
                                            this.worktree_diff_open = false;
                                            this.worktree_diff_summary = None;
                                            this.worktree_status_msg = Some(
                                                crate::i18n::t("Worktree removed.", "Worktree eliminado.").into(),
                                            );
                                            this.save_workspace_snapshot();
                                            cx.notify();
                                        });
                                    })
                                    .detach();
                                })),
                        ),
                )
                .when_some(notice, |d, msg| {
                    d.child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .rounded(crate::theme::radius::control())
                            .bg(notice_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .text_xs()
                            .text_color(fg)
                            .child(msg),
                    )
                })
                .child(
                    v_flex()
                        .id("wt-files-scroll")
                        .max_h(ui_px(180.))
                        .overflow_y_scroll()
                        .children(file_rows),
                )
                .child(
                    div()
                        .id("wt-diff-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_2p5()
                        .rounded(crate::theme::radius::control())
                        .bg(surface_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .text_size(ui_px(11.))
                        .font_family(crate::theme::MONO_FONT)
                        .text_color(muted)
                        .child(if excerpt.is_empty() {
                            crate::i18n::t(
                                "No differences in the worktree yet.",
                                "Sin diferencias en el worktree todavía.",
                            )
                            .to_string()
                        } else {
                            excerpt
                        }),
                )
                .into_any_element(),
        )
    }
}
