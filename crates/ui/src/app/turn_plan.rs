//! Renderizado del plan de tareas por turno y cálculo de margen del compositor.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_turn_task_plan(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        turn_id: usize,
        plan: &orchestrator_core::TaskPlan,
        _is_active: bool,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};

        let (done, total) = plan.leaf_counts();
        let all_done = total > 0 && done == total;
        let pct = if total > 0 {
            ((done as f32) / (total as f32)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let border = if is_dark { rgba(0xffffff16) } else { rgba(0x00000014) };
        let bar_fill = if is_dark { rgba(0xececf1c8) } else { rgba(0x18181bc8) };
        let track_bg = if is_dark { rgba(0xffffff14) } else { rgba(0x00000012) };
        let guide_color = if is_dark { rgba(0xffffff14) } else { rgba(0x00000014) };
        let title = plan
            .title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Lista de tareas")
            .to_string();
        let active_label = plan.active_task_label();

        fn render_nodes(
            nodes: &[TaskNode],
            depth: usize,
            turn_id: usize,
            fg: gpui::Hsla,
            muted: gpui::Hsla,
            guide_color: gpui::Rgba,
            is_dark: bool,
        ) -> Vec<gpui::AnyElement> {
            let mut out = Vec::with_capacity(nodes.len());
            let active_bg = if is_dark { rgba(0xffffff08) } else { rgba(0x00000005) };
            let pill_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000b) };
            let pill_bd = if is_dark { rgba(0xffffff1c) } else { rgba(0x00000016) };
            for (ix, node) in nodes.iter().enumerate() {
                let is_parent = !node.children.is_empty();
                let is_done = node.status == TaskStatus::Completed;
                let is_in_progress = node.status == TaskStatus::InProgress;
                let is_reopened = node.status == TaskStatus::Reopened;
                let row_key = gpui::SharedString::from(format!(
                    "task-row-{turn_id}-{depth}-{ix}-{}",
                    node.id
                ));
                let badge: gpui::AnyElement = match node.status {
                    TaskStatus::Completed => div()
                        .size(px(15.))
                        .flex_shrink_0()
                        .rounded(px(4.5))
                        .bg(if is_dark { rgba(0xffffff16) } else { rgba(0x00000010) })
                        .border_1()
                        .border_color(if is_dark { rgba(0xffffff22) } else { rgba(0x0000001a) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(LucideIconName::Check)
                                .size(px(9.5))
                                .text_color(gpui::Hsla { alpha: 0.78, ..fg }),
                        )
                        .into_any_element(),
                    TaskStatus::InProgress => div()
                        .size(px(15.))
                        .flex_shrink_0()
                        .rounded_full()
                        .border_1()
                        .border_color(if is_dark { rgba(0xffffff6e) } else { rgba(0x00000055) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().size(px(5.)).rounded_full().bg(fg))
                        .into_any_element(),
                    TaskStatus::Blocked => div()
                        .size(px(15.))
                        .flex_shrink_0()
                        .rounded(px(4.5))
                        .border_1()
                        .border_color(if is_dark { rgba(0xffffff38) } else { rgba(0x00000030) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(9.))
                        .text_color(muted)
                        .child("—")
                        .into_any_element(),
                    TaskStatus::Reopened => div()
                        .size(px(15.))
                        .flex_shrink_0()
                        .rounded(px(4.5))
                        .border_1()
                        .border_color(if is_dark { rgba(0xffffff52) } else { rgba(0x00000044) })
                        .bg(if is_dark { rgba(0xffffff18) } else { rgba(0x00000010) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(9.5))
                        .text_color(fg)
                        .child("↺")
                        .into_any_element(),
                    TaskStatus::Pending => div()
                        .size(px(15.))
                        .flex_shrink_0()
                        .rounded(px(4.5))
                        .border_1()
                        .border_color(if is_dark {
                            rgba(0xffffff2c)
                        } else {
                            rgba(0x00000028)
                        })
                        .into_any_element(),
                };

                let label_color = if is_done {
                    gpui::Hsla { alpha: 0.62, ..muted }
                } else if is_in_progress || is_reopened {
                    fg
                } else {
                    gpui::Hsla { alpha: 0.86, ..fg }
                };

                let sub_counts = is_parent.then(|| TaskPlan::node_leaf_counts(node));
                let row = h_flex()
                    .id(row_key)
                    .w_full()
                    .items_start()
                    .gap_2()
                    .px_2()
                    .py(px(4.5))
                    .rounded(px(8.))
                    .when((is_in_progress || is_reopened) && !is_parent, |r| r.bg(active_bg))
                    .child(div().pt(px(1.)).child(badge))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(label_color)
                            .when(is_done, |d| d.line_through())
                            .when(is_parent || is_in_progress || is_reopened, |d| {
                                d.font_weight(gpui::FontWeight::MEDIUM)
                            })
                            .whitespace_normal()
                            .child(node.title.clone()),
                    )
                    .when_some(sub_counts, |r, (sd, st)| {
                        r.child(
                            div()
                                .flex_shrink_0()
                                .px_1p5()
                                .py(px(1.))
                                .rounded_full()
                                .bg(pill_bg)
                                .text_size(px(10.))
                                .text_color(muted)
                                .child(format!("{sd}/{st}")),
                        )
                    })
                    .when(
                        !is_parent && (is_in_progress || is_reopened),
                        |r| {
                            r.child(
                                div()
                                    .flex_shrink_0()
                                    .px_1p5()
                                    .py(px(1.))
                                    .rounded_full()
                                    .bg(pill_bg)
                                    .border_1()
                                    .border_color(pill_bd)
                                    .text_size(px(9.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(gpui::Hsla { alpha: 0.84, ..fg })
                                    .child(if is_reopened { "Reabierto" } else { "En curso" }),
                            )
                        },
                    );

                if is_parent {
                    let children_els = render_nodes(
                        &node.children,
                        depth + 1,
                        turn_id,
                        fg,
                        muted,
                        guide_color,
                        is_dark,
                    );
                    out.push(
                        v_flex()
                            .w_full()
                            .gap_0p5()
                            .child(row)
                            .child(
                                v_flex()
                                    .w_full()
                                    .ml(px(9.))
                                    .pl_3()
                                    .border_l_1()
                                    .border_color(guide_color)
                                    .gap_0p5()
                                    .children(children_els),
                            )
                            .into_any_element(),
                    );
                } else {
                    out.push(row.into_any_element());
                }
            }
            out
        }

        let items = render_nodes(
            &plan.tasks,
            0,
            turn_id,
            fg,
            muted,
            guide_color,
            is_dark,
        );

        v_flex()
            .w_full()
            .p_2p5()
            .gap_1p5()
            .rounded_xl()
            .border_1()
            .border_color(border)
            .bg(cx.theme().sidebar)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Icon::new(if all_done {
                                    LucideIconName::Check
                                } else {
                                    LucideIconName::List
                                })
                                .size(px(12.5))
                                .text_color(if all_done {
                                    gpui::Hsla { alpha: 0.85, ..fg }
                                } else {
                                    muted
                                }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .truncate()
                                    .child(title),
                            )
                            .when_some(active_label.filter(|_| !all_done), |h, active| {
                                h.child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(10.5))
                                        .text_color(muted)
                                        .child(format!("· {active}")),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(if all_done {
                                        gpui::Hsla { alpha: 0.82, ..fg }
                                    } else {
                                        muted
                                    })
                                    .child(format!("{done}/{total}")),
                            )
                            .child(
                                div()
                                    .w(px(56.))
                                    .h(px(3.))
                                    .rounded_full()
                                    .bg(track_bg)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(px(56. * pct))
                                            .rounded_full()
                                            .bg(bar_fill),
                                    ),
                            )
                            .child(
                                Button::new(("collapse-tasks-card", turn_id))
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::ChevronUp)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(th) =
                                            this.threads.iter_mut().find(|t| t.id == thread_id)
                                            && let Some(tu) = th.turns.get_mut(turn_ix)
                                        {
                                            tu.show_tasks = false;
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(v_flex().w_full().gap(px(2.)).children(items))
            .into_any_element()
    }

    /// Dynamic bottom padding helper (retained for tests/fallback; main chat dock now reserves flex space directly).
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
        let active_is_general = is_general_chat_dir(&thread.working_dir);
        let live_procs = self
            .active_processes
            .iter()
            .filter(|p| {
                if let Some(ref ptid) = p.thread_id {
                    ptid == &tid_str
                } else if active_is_general {
                    false
                } else {
                    p.cwd.as_deref().is_some_and(|c| {
                        orchestrator_runtime::resource_guard::path_within_workspace(
                            c,
                            &thread.working_dir,
                        )
                    })
                }
            })
            .count();
        let live_timers = self
            .agent_timers
            .iter()
            .filter(|t| t.thread_id == "active" || t.thread_id == tid_str)
            .count();
        let live_rows = if live_procs == 1 && live_timers == 1 {
            1
        } else {
            (live_procs + live_timers).min(4)
        };
        if live_rows > 0 {
            h += 14.0 + (live_rows as f32) * 28.0;
        }
        if thread.compact_pending
            || thread
                .turns
                .last()
                .is_some_and(|t| t.status_reason.as_deref() == Some("Interrumpido al apagarse"))
        {
            h += 38.0;
        }
        h
    }

}
