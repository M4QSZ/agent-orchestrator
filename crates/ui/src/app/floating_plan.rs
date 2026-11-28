//! Panel flotante acoplado del plan de tareas activo del hilo.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_floating_plan_panel(&self, vp_w: f32, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};

        if self.simple_mode || self.active_modal.is_some() || self.right_panel_open {
            return None;
        }
        let thread = self.active_thread_ref()?;
        let thread_id = thread.id;
        let plan = thread.action_plan.as_ref().filter(|p| !p.is_empty())?.clone();
        let collapsed = thread.action_plan_collapsed;
        let (done, total) = plan.leaf_counts();
        if total == 0 {
            return None;
        }
        let pct = ((done as f32) / (total as f32)).clamp(0.0, 1.0);
        let reopened_count = plan.reopened_labels().len();
        let active_label = plan.active_task_label();
        let title = plan
            .title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Plan de acción")
            .to_string();

        let pal = crate::theme::current_palette();
        let is_dark = pal.is_dark;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let card_bg = pal.card;
        let card_border = pal.border;
        let hover_bg = pal.popover;
        let pill_shadow = vec![
            gpui::BoxShadow::new(
                px(0.),
                px(12.),
                gpui::hsla(0., 0., 0., if is_dark { 0.44 } else { 0.12 }),
            )
            .blur_radius(px(16.))
            .spread_radius(px(-2.)),
            gpui::BoxShadow::new(
                px(0.),
                px(2.),
                gpui::hsla(0., 0., 0., if is_dark { 0.28 } else { 0.06 }),
            )
            .blur_radius(px(5.))
            .spread_radius(px(-1.)),
        ];

        if collapsed {
            return Some(
                h_flex()
                    .id("floating-plan-pill")
                    .occlude()
                    .absolute()
                    .top(px(46.))
                    .right(px(18.))
                    .px_3()
                    .py_1p5()
                    .gap_2()
                    .items_center()
                    .rounded_full()
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    .shadow(pill_shadow)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .tooltip(|w, cx| make_wrapped_tooltip("Mostrar plan de acción".into(), w, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id) {
                            th.action_plan_collapsed = false;
                            this.save_workspace_snapshot();
                            cx.notify();
                        }
                    }))
                    .child(Icon::new(LucideIconName::List).size(px(12.)).text_color(muted))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(gpui::Hsla { alpha: 0.85, ..fg })
                            .child(if reopened_count > 0 {
                                format!("Plan · {done}/{total} · {reopened_count} ↺")
                            } else {
                                format!("Plan · {done}/{total}")
                            }),
                    )
                    .into_any_element(),
            );
        }

        let track_bg = pal.row_active;
        let fill_bg = cx.theme().primary;
        let status_summary = if reopened_count > 0 {
            match active_label {
                Some(act) => format!(
                    "{reopened_count} reabierta{} · {}",
                    if reopened_count > 1 { "s" } else { "" },
                    clip_chars(&act, 28)
                ),
                None => format!(
                    "{reopened_count} reabierta{}",
                    if reopened_count > 1 { "s" } else { "" }
                ),
            }
        } else if let Some(act) = active_label {
            format!("En curso · {}", clip_chars(&act, 32))
        } else if done == total {
            "Completado".to_string()
        } else {
            format!("{} pendiente{}", total - done, if total - done == 1 { "" } else { "s" })
        };

        fn render_floating_nodes(
            nodes: &[TaskNode],
            depth: usize,
            fg: gpui::Hsla,
            muted: gpui::Hsla,
            is_dark: bool,
        ) -> Vec<gpui::AnyElement> {
            let mut out = Vec::with_capacity(nodes.len());
            let reopened_bg = if is_dark { rgba(0xffffff0b) } else { rgba(0x00000007) };
            let reopened_bd = if is_dark { rgba(0xffffff22) } else { rgba(0x0000001e) };
            let active_bg = if is_dark { rgba(0xffffff07) } else { rgba(0x00000005) };
            let badge_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000c) };
            let badge_bd = if is_dark { rgba(0xffffff18) } else { rgba(0x00000014) };

            for (ix, node) in nodes.iter().enumerate() {
                let is_parent = !node.children.is_empty();
                if is_parent {
                    let (sd, st) = TaskPlan::node_leaf_counts(node);
                    let children_els = render_floating_nodes(
                        &node.children,
                        depth + 1,
                        fg,
                        muted,
                        is_dark,
                    );
                    out.push(
                        v_flex()
                            .w_full()
                            .gap(px(2.))
                            .pt(if ix > 0 { px(6.) } else { px(0.) })
                            .child(
                                h_flex()
                                    .w_full()
                                    .px_2()
                                    .pb(px(2.))
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(10.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                            .child(node.title.to_uppercase()),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(10.))
                                            .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                                            .child(format!("{sd}/{st}")),
                                    ),
                            )
                            .children(children_els)
                            .into_any_element(),
                    );
                    continue;
                }

                let row_key = gpui::SharedString::from(format!("fp-row-{depth}-{ix}-{}", node.id));
                let chk: gpui::AnyElement = match node.status {
                    TaskStatus::Completed => div()
                        .size(px(15.))
                        .flex_shrink_0()
                        .rounded(px(4.5))
                        .bg(if is_dark { rgba(0xffffff18) } else { rgba(0x00000012) })
                        .border_1()
                        .border_color(if is_dark { rgba(0xffffff24) } else { rgba(0x0000001c) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(LucideIconName::Check)
                                .size(px(9.5))
                                .text_color(gpui::Hsla { alpha: 0.78, ..fg }),
                        )
                        .into_any_element(),
                    TaskStatus::Reopened => div()
                        .size(px(15.))
                        .flex_shrink_0()
                        .rounded(px(4.5))
                        .bg(if is_dark { rgba(0xffffff1c) } else { rgba(0x00000014) })
                        .border_1()
                        .border_color(if is_dark { rgba(0xffffff52) } else { rgba(0x00000044) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(9.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child("↺")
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
                    TaskStatus::Pending => div()
                        .size(px(15.))
                        .flex_shrink_0()
                        .rounded(px(4.5))
                        .border_1()
                        .border_color(if is_dark { rgba(0xffffff2c) } else { rgba(0x00000028) })
                        .into_any_element(),
                };

                let is_done = node.status == TaskStatus::Completed;
                let is_reopened = node.status == TaskStatus::Reopened;
                let is_active = node.status == TaskStatus::InProgress;

                out.push(
                    h_flex()
                        .id(row_key)
                        .w_full()
                        .items_start()
                        .gap_2()
                        .px_2()
                        .py(px(5.5))
                        .rounded(px(9.))
                        .border_1()
                        .border_color(if is_reopened {
                            reopened_bd
                        } else {
                            rgba(0x00000000)
                        })
                        .when(is_reopened, |r| r.bg(reopened_bg))
                        .when(is_active, |r| r.bg(active_bg))
                        .child(div().pt(px(1.)).child(chk))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .w_full()
                                        .text_xs()
                                        .whitespace_normal()
                                        .when(is_done, |d| d.line_through())
                                        .when(is_reopened || is_active, |d| {
                                            d.font_weight(gpui::FontWeight::MEDIUM)
                                        })
                                        .text_color(if is_done {
                                            gpui::Hsla { alpha: 0.62, ..muted }
                                        } else if is_reopened || is_active {
                                            fg
                                        } else {
                                            gpui::Hsla { alpha: 0.86, ..fg }
                                        })
                                        .child(node.title.clone()),
                                )
                                .when(is_reopened || is_active, |col| {
                                    col.child(
                                        div()
                                            .px_1p5()
                                            .py(px(1.))
                                            .rounded_full()
                                            .bg(badge_bg)
                                            .border_1()
                                            .border_color(badge_bd)
                                            .text_size(px(9.5))
                                            .text_color(gpui::Hsla { alpha: 0.82, ..fg })
                                            .child(if is_reopened {
                                                "Reabierto"
                                            } else {
                                                "En curso"
                                            }),
                                    )
                                }),
                        )
                        .into_any_element(),
                );
            }
            out
        }

        let list_items = render_floating_nodes(
            &plan.tasks,
            0,
            fg,
            muted,
            is_dark,
        );

        Some(
            v_flex()
                .id("floating-plan-stack")
                .occlude()
                .absolute()
                .top(px(46.))
                .right(px(18.))
                .w(px(if vp_w < 1180. { 244. } else { 288. }))
                .gap(px(8.))
                // FLOATING CARD 1: Ultra-minimal monochrome progress summary (no extra UI buttons)
                .child(
                    v_flex()
                        .w_full()
                        .px_3()
                        .py_2p5()
                        .gap_2()
                        .rounded(px(15.))
                        .bg(card_bg)
                        .border_1()
                        .border_color(card_border)
                        .shadow(pill_shadow.clone())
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
                                        .child(Icon::new(LucideIconName::List).size(px(12.5)).text_color(muted))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(title),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(muted)
                                                .child(format!("{done}/{total}")),
                                        )
                                        .child(
                                            Button::new("collapse-floating-plan")
                                                .xsmall()
                                                .ghost()
                                                .icon(LucideIconName::Minimize)
                                                .tooltip("Minimizar a pill")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id) {
                                                        th.action_plan_collapsed = true;
                                                        this.save_workspace_snapshot();
                                                        cx.notify();
                                                    }
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(3.))
                                .rounded_full()
                                .bg(track_bg)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(pct))
                                        .rounded_full()
                                        .bg(fill_bg),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .truncate()
                                .text_size(px(10.5))
                                .text_color(muted)
                                .child(status_summary),
                        ),
                )
                // FLOATING CARD 2: Calm monochrome checklist (AI-driven, read-only)
                .child(
                    v_flex()
                        .w_full()
                        .max_h(px(460.))
                        .rounded(px(15.))
                        .bg(card_bg)
                        .border_1()
                        .border_color(card_border)
                        .shadow(pill_shadow)
                        .overflow_hidden()
                        .child(
                            div()
                                .id("floating-plan-scroll")
                                .w_full()
                                .max_h(px(460.))
                                .overflow_y_scroll()
                                .p_2()
                                .child(v_flex().w_full().gap(px(2.)).children(list_items)),
                        ),
                )
                .into_any_element(),
        )
    }

}
