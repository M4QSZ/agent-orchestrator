//! Renderizado compacto de la lista de tareas dentro del turno y resolución de secuencia.

use crate::readability::ui_px;
use super::turn_plan_nodes::render_task_nodes;
use super::*;

#[derive(Clone, Copy)]
pub(in crate::app) struct ResolvedTurnPlan<'a> {
    pub(in crate::app) plan: &'a orchestrator_core::TaskPlan,
    pub(in crate::app) expanded: bool,
    pub(in crate::app) uses_thread_plan: bool,
    pub(in crate::app) is_last_assistant: bool,
}

/// Temporary progress for engines without tool support. Never merge these
/// rows into a user plan or mark the actual request complete on process exit.
pub(in crate::app) fn live_progress(working: bool, responding: bool) -> orchestrator_core::TaskPlan {
    use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};
    let phase = if responding { 2 } else { usize::from(working) };
    let labels = [
        crate::i18n::t("Review the request", "Revisar la solicitud"),
        crate::i18n::t("Work on the request", "Trabajar en la solicitud"),
        crate::i18n::t("Prepare the reply", "Preparar la respuesta"),
    ];
    TaskPlan {
        title: None,
        tasks: labels.into_iter().enumerate()
            .filter(|(i, _)| *i != 1 || working)
            .map(|(i, label)| TaskNode {
                id: format!("live-{i}"),
                title: label.into(),
                status: match i.cmp(&phase) {
                    std::cmp::Ordering::Less => TaskStatus::Completed,
                    std::cmp::Ordering::Equal => TaskStatus::InProgress,
                    std::cmp::Ordering::Greater => TaskStatus::Pending,
                },
                active_label: None,
                blocked_by: Vec::new(),
                children: Vec::new(),
            }).collect(),
    }
}

/// Pure helper that decides whether a turn inherits the thread's living `action_plan`.
pub(in crate::app) fn should_inherit_thread_plan(
    has_own_plan: bool,
    is_last_assistant: bool,
    thread_plan_done: usize,
    thread_plan_total: usize,
    thread_plan_reopened: usize,
    any_turn_has_plan: bool,
) -> bool {
    if has_own_plan || !is_last_assistant || thread_plan_total == 0 {
        return false;
    }
    thread_plan_done < thread_plan_total || thread_plan_reopened > 0 || !any_turn_has_plan
}

/// Forwards compact checklist progress to Cluster's local bridge when linked.
pub(in crate::app) fn sync_plan_with_cluster(
    cluster_task_id: Option<u64>,
    plan: &orchestrator_core::TaskPlan,
) {
    let Some(task_id) = cluster_task_id.or_else(|| {
        std::env::var("COCKPIT_CLUSTER_TASK_ID")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
    }) else {
        return;
    };
    let checklist = orchestrator_runtime::mcp_server::format_plan_compact_checklist(plan);
    orchestrator_runtime::mcp_server::sync_checklist_to_cluster_async(task_id, checklist);
}

impl AgentCockpitApp {
    pub(in crate::app) fn resolve_turn_plan(
        thread: &ChatThread,
        turn_ix: usize,
    ) -> Option<ResolvedTurnPlan<'_>> {
        let turn = thread.turns.get(turn_ix)?;
        if turn.is_user {
            return None;
        }
        let last_assistant_ix = thread.turns.iter().rposition(|t| !t.is_user);
        let is_last_assistant = last_assistant_ix == Some(turn_ix);

        if let Some(own) = turn.task_plan.as_ref().filter(|p| !p.is_empty()) {
            return Some(ResolvedTurnPlan {
                plan: own,
                expanded: turn.show_tasks,
                uses_thread_plan: false,
                is_last_assistant,
            });
        }

        let thread_plan = thread.action_plan.as_ref().filter(|p| !p.is_empty())?;
        let (done, total) = thread_plan.leaf_counts();
        let reopened = thread_plan.reopened_labels().len();
        let any_turn_has_plan = thread
            .turns
            .iter()
            .any(|t| t.task_plan.as_ref().is_some_and(|p| !p.is_empty()));

        if should_inherit_thread_plan(false, is_last_assistant, done, total, reopened, any_turn_has_plan) {
            Some(ResolvedTurnPlan {
                plan: thread_plan,
                expanded: !thread.action_plan_collapsed,
                uses_thread_plan: true,
                is_last_assistant,
            })
        } else {
            None
        }
    }

    /// Compact half-width clean task card (no internal divider, no 46px bar, sober glyphs).
    pub(in crate::app) fn render_turn_task_plan_section(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        turn_id: usize,
        resolved: ResolvedTurnPlan<'_>,
        header_hover: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};

        let plan = resolved.plan;
        let expanded = resolved.expanded;
        let uses_thread_plan = resolved.uses_thread_plan;
        let is_last_assistant = resolved.is_last_assistant;

        let (done, total) = plan.leaf_counts();
        let reopened_count = plan.reopened_labels().len();
        let all_done = total > 0 && done == total && reopened_count == 0;
        let has_parts = plan.tasks.iter().any(|n| !n.children.is_empty());
        let multi_parts = plan.tasks.iter().filter(|n| !n.children.is_empty()).count() >= 2;
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;

        let parts_progress_label: Option<String> = if has_parts {
            let total_parts = plan.tasks.len();
            let done_parts = plan.tasks.iter().filter(|n| {
                let (sd, st) = TaskPlan::node_leaf_counts(n);
                st > 0 && sd == st
            }).count();
            let active_part = plan.tasks.iter()
                .position(|n| matches!(n.status, TaskStatus::InProgress | TaskStatus::Reopened))
                .or_else(|| plan.tasks.iter().position(|n| {
                    let (sd, st) = TaskPlan::node_leaf_counts(n);
                    sd < st
                }))
                .map(|ix| ix + 1)
                .unwrap_or(total_parts);
            if done_parts == total_parts {
                Some(if is_en { format!("{done_parts}/{total_parts} parts") } else { format!("{done_parts}/{total_parts} partes") })
            } else if is_en {
                Some(format!("Part {active_part}/{total_parts}"))
            } else {
                Some(format!("Parte {active_part}/{total_parts}"))
            }
        } else {
            None
        };

        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let ok_col: gpui::Hsla = gpui::rgb_to_hsla(pal.ok);
        let (card_bg, card_border) = super::turn_failure_card::turn_card_chrome(pal);

        let title = plan.title.as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| crate::i18n::t("Task list", "Lista de tareas"))
            .to_string();
        let active_label = plan.active_task_label();
        let collapsed_hint: Option<String> = if expanded {
            None
        } else if let Some(act) = active_label {
            Some(clip_chars(&act, 42))
        } else if all_done {
            Some(crate::i18n::t("Completed", "Completado").to_string())
        } else {
            let rem = total.saturating_sub(done);
            Some(if is_en { format!("{rem} left") } else { format!("{rem} pendiente{}", if rem == 1 { "" } else { "s" }) })
        };

        let first_open_part_id = if multi_parts {
            plan.tasks.iter()
                .find(|n| matches!(n.status, TaskStatus::InProgress | TaskStatus::Reopened))
                .or_else(|| plan.tasks.iter().find(|n| {
                    let (sd, st) = TaskPlan::node_leaf_counts(n);
                    sd < st
                }))
                .map(|n| n.id.clone())
        } else {
            None
        };

        let is_part_expanded = |node: &TaskNode| -> bool {
            let default_open = !multi_parts
                || matches!(node.status, TaskStatus::InProgress | TaskStatus::Reopened)
                || first_open_part_id.as_deref() == Some(node.id.as_str());
            let toggled = self.toggled_plan_parts.contains(&(thread_id, node.id.clone()));
            if toggled { !default_open } else { default_open }
        };

        let toggle_tip = if expanded {
            crate::i18n::t("Collapse task list", "Minimizar lista de tareas")
        } else {
            crate::i18n::t("Expand task list", "Expandir lista de tareas")
        };

        v_flex()
            .w_full()
            .max_w(ui_px(440.))
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .border_1()
            .border_color(card_border)
            .bg(card_bg)
            .overflow_hidden()
            .child(
                h_flex()
                    .id(("turn-plan-hdr", turn_id))
                    .w_full()
                    .px_3()
                    .py_2()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(header_hover))
                    .tooltip(move |w, cx| make_wrapped_tooltip(toggle_tip.into(), w, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut save = false;
                        if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id) {
                            if uses_thread_plan {
                                th.action_plan_collapsed = !th.action_plan_collapsed;
                                save = true;
                            } else if let Some(tu) = th.turns.get_mut(turn_ix) {
                                tu.show_tasks = !tu.show_tasks;
                                if is_last_assistant {
                                    th.action_plan_collapsed = !tu.show_tasks;
                                    save = true;
                                }
                            }
                        }
                        if save {
                            this.save_workspace_snapshot();
                        }
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .max_w(ui_px(220.))
                                    .truncate()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(title),
                            )
                            .when_some(collapsed_hint, |row, hint| {
                                row.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .child(format!("· {hint}")),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_2()
                            .when(reopened_count > 0 && expanded, |r| {
                                r.child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(format!("{reopened_count} ↺")),
                                )
                            })
                            .when_some(parts_progress_label, |r, p_lbl| {
                                r.child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(if all_done { ok_col } else { primary })
                                        .child(p_lbl),
                                )
                            })
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(if all_done { ok_col } else { muted })
                                    .child(format!("{done}/{total}")),
                            )
                            .child(
                                Icon::new(if expanded {
                                    LucideIconName::ChevronUp
                                } else {
                                    LucideIconName::ChevronDown
                                })
                                .size(ui_px(12.))
                                .text_color(muted),
                            ),
                    ),
            )
            .when(expanded, |section| {
                let items = render_task_nodes(
                    &plan.tasks, 0, thread_id, turn_id, fg, muted, primary, ok_col,
                    header_hover, pal, &is_part_expanded, cx,
                );
                let body = v_flex().w_full().flex_shrink_0().gap(ui_px(2.)).children(items);
                if total > 8 {
                    section
                        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .id(("turn-plan-scroll", turn_id))
                                .w_full()
                                .max_h(ui_px(268.))
                                .overflow_y_scroll()
                                .px_1p5()
                                .pb_2()
                                .child(body),
                        )
                } else {
                    section.child(div().w_full().px_1p5().pb_2().child(body))
                }
            })
            .into_any_element()
    }

    #[allow(dead_code)]
    pub(in crate::app) fn composer_dock_clearance(&self, thread: &ChatThread) -> f32 {
        let mut h = 152.0_f32;
        if !self.attachments.is_empty() || !self.code_quotes.is_empty() {
            h += 54.0;
        }
        if !thread.queued_prompts.is_empty() {
            h += 42.0 + (thread.queued_prompts.len().min(3) as f32) * 34.0;
        }
        let tid_str = thread.id.to_string();
        let live_timers = self.agent_timers.iter().filter(|t| t.thread_id == tid_str).count();
        if live_timers > 0 {
            h += 14.0 + (live_timers.min(4) as f32) * 28.0;
        }
        if thread.compact_pending
            || thread.turns.last().is_some_and(|t| t.status_reason.as_deref() == Some("Interrumpido al apagarse"))
        {
            h += 38.0;
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::{live_progress, should_inherit_thread_plan};

    #[test]
    fn progress_stays_active_until_a_real_plan_or_reply_arrives() {
        for (work, reply, counts) in [
            (false, false, (0, 2)), (true, false, (1, 3)),
            (false, true, (1, 2)), (true, true, (2, 3)),
        ] {
            let plan = live_progress(work, reply);
            assert_eq!(plan.leaf_counts(), counts);
            assert!(plan.active_task_label().is_some());
        }
    }

    #[test]
    fn latest_turn_inherits_unfinished_thread_plan() {
        assert!(should_inherit_thread_plan(false, true, 3, 5, 0, true));
        assert!(should_inherit_thread_plan(false, true, 5, 5, 1, true));
    }

    #[test]
    fn latest_turn_skips_already_completed_plan_when_history_has_it() {
        assert!(!should_inherit_thread_plan(false, true, 5, 5, 0, true));
    }

    #[test]
    fn latest_turn_shows_restored_plan_if_no_turn_snapshot_exists() {
        assert!(should_inherit_thread_plan(false, true, 5, 5, 0, false));
    }

    #[test]
    fn non_latest_or_own_plan_turn_never_inherits() {
        assert!(!should_inherit_thread_plan(false, false, 2, 5, 0, true));
        assert!(!should_inherit_thread_plan(true, true, 2, 5, 0, true));
        assert!(!should_inherit_thread_plan(false, true, 0, 0, 0, false));
    }
}
