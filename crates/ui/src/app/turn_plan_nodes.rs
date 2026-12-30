//! Renderizado sobrio de nodos y glifos para la tarjeta de Lista de tareas.

use crate::readability::ui_px;
use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};

use super::*;

fn render_active_dot(primary: gpui::Hsla) -> gpui::AnyElement {
    let halo_col = gpui::Hsla { alpha: 0.20, ..primary };
    div()
        .size(ui_px(15.))
        .flex_shrink_0()
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let center = bounds.center();
                    let halo = gpui::Bounds::centered_at(center, gpui::size(ui_px(13.), ui_px(13.)));
                    let core = gpui::Bounds::centered_at(center, gpui::size(ui_px(7.), ui_px(7.)));
                    window.paint_quad(
                        gpui::PaintQuad::new(halo)
                            .corner_radii(ui_px(6.5))
                            .background(halo_col),
                    );
                    window.paint_quad(
                        gpui::PaintQuad::new(core)
                            .corner_radii(ui_px(3.5))
                            .background(primary),
                    );
                },
            )
            .size_full(),
        )
        .into_any_element()
}

fn render_leaf_badge(
    status: TaskStatus,
    primary: gpui::Hsla,
    ok_col: gpui::Hsla,
    muted: gpui::Hsla,
    fg: gpui::Hsla,
    pal: crate::theme::ActivePalette,
) -> gpui::AnyElement {
    match status {
        TaskStatus::Completed => div()
            .size(ui_px(15.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(Icon::new(LucideIconName::Check).size(ui_px(11.)).text_color(ok_col))
            .into_any_element(),
        TaskStatus::InProgress => render_active_dot(primary),
        TaskStatus::Reopened => div()
            .size(ui_px(15.))
            .flex_shrink_0()
            .rounded_full()
            .bg(pal.pill_active_bg)
            .border_1()
            .border_color(pal.row_active_border)
            .flex()
            .items_center()
            .justify_center()
            .text_size(ui_px(9.5))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(fg)
            .child("↺")
            .into_any_element(),
        TaskStatus::Blocked => div()
            .size(ui_px(15.))
            .flex_shrink_0()
            .rounded_full()
            .border_1()
            .border_color(gpui::Hsla { alpha: 0.55, ..muted })
            .flex()
            .items_center()
            .justify_center()
            .text_size(ui_px(9.))
            .text_color(muted)
            .child("—")
            .into_any_element(),
        TaskStatus::Pending => div()
            .size(ui_px(15.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(ui_px(12.))
                    .rounded_full()
                    .border_1()
                    .border_color(gpui::Hsla {
                        alpha: if pal.high_contrast { 0.80 } else { 0.50 },
                        ..muted
                    }),
            )
            .into_any_element(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_task_nodes(
    nodes: &[TaskNode],
    depth: usize,
    thread_id: ThreadId,
    turn_id: usize,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
    primary: gpui::Hsla,
    ok_col: gpui::Hsla,
    header_hover: gpui::Rgba,
    pal: crate::theme::ActivePalette,
    is_open: &dyn Fn(&TaskNode) -> bool,
    cx: &mut Context<AgentCockpitApp>,
) -> Vec<gpui::AnyElement> {
    let mut out = Vec::with_capacity(nodes.len());
    for (ix, node) in nodes.iter().enumerate() {
        if !node.children.is_empty() {
            let (sd, st) = TaskPlan::node_leaf_counts(node);
            let part_done = st > 0 && sd == st;
            let part_active = matches!(node.status, TaskStatus::InProgress | TaskStatus::Reopened);
            let part_open = is_open(node);
            let part_id = node.id.clone();
            let part_key = gpui::SharedString::from(format!("task-part-{turn_id}-{depth}-{ix}-{}", node.id));
            let part_badge = render_leaf_badge(
                if part_done { TaskStatus::Completed } else { node.status },
                primary,
                ok_col,
                muted,
                fg,
                pal,
            );
            let children_els = if part_open {
                render_task_nodes(
                    &node.children, depth + 1, thread_id, turn_id, fg, muted, primary, ok_col,
                    header_hover, pal, is_open, cx,
                )
            } else {
                Vec::new()
            };
            out.push(
                v_flex()
                    .w_full()
                    .gap(ui_px(2.))
                    .child(
                        h_flex()
                            .id(part_key)
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_2()
                            .py(ui_px(4.5))
                            .rounded(crate::theme::radius::compact())
                            .when(part_active, |r| {
                                r.bg(gpui::Hsla {
                                    alpha: if pal.high_contrast { 0.14 } else { 0.06 },
                                    ..primary
                                })
                            })
                            .cursor_pointer()
                            .hover(move |s| s.bg(header_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let key = (thread_id, part_id.clone());
                                if !this.toggled_plan_parts.remove(&key) {
                                    this.toggled_plan_parts.insert(key);
                                }
                                cx.notify();
                            }))
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .child(part_badge)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(if part_active {
                                                fg
                                            } else if part_done {
                                                gpui::Hsla { alpha: 0.70, ..muted }
                                            } else {
                                                gpui::Hsla { alpha: 0.80, ..fg }
                                            })
                                            .child(node.title.clone()),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .text_color(if part_done { ok_col } else { muted })
                                            .child(format!("{sd}/{st}")),
                                    )
                                    .child(
                                        Icon::new(if part_open {
                                            LucideIconName::ChevronUp
                                        } else {
                                            LucideIconName::ChevronDown
                                        })
                                        .size(ui_px(11.))
                                        .text_color(muted),
                                    ),
                            ),
                    )
                    .when(part_open && !children_els.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .ml(ui_px(8.))
                                .pl_2p5()
                                .border_l_1()
                                .border_color(if part_active {
                                    gpui::Hsla { alpha: 0.35, ..primary }
                                } else {
                                    gpui::rgb_to_hsla(pal.hairline)
                                })
                                .gap(ui_px(2.))
                                .children(children_els),
                        )
                    })
                    .into_any_element(),
            );
            continue;
        }

        let is_done = node.status == TaskStatus::Completed;
        let is_in_progress = node.status == TaskStatus::InProgress;
        let is_reopened = node.status == TaskStatus::Reopened;
        let row_key = gpui::SharedString::from(format!("task-row-{turn_id}-{depth}-{ix}-{}", node.id));
        let badge = render_leaf_badge(node.status, primary, ok_col, muted, fg, pal);
        let label_color = if is_done {
            gpui::Hsla { alpha: 0.72, ..muted }
        } else if is_in_progress || is_reopened {
            fg
        } else {
            gpui::Hsla { alpha: 0.78, ..fg }
        };

        out.push(
            h_flex()
                .id(row_key)
                .w_full()
                .items_start()
                .gap_2()
                .px_2()
                .py(ui_px(4.5))
                .rounded(crate::theme::radius::compact())
                .when(is_reopened, |r| {
                    r.bg(pal.row_active).border_1().border_color(pal.row_active_border)
                })
                .when(is_in_progress, |r| {
                    r.bg(gpui::Hsla {
                        alpha: if pal.high_contrast { 0.16 } else if pal.is_dark { 0.065 } else { 0.06 },
                        ..primary
                    })
                })
                .child(div().pt(ui_px(1.)).child(badge))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(label_color)
                        .when(is_in_progress || is_reopened, |d| d.font_weight(gpui::FontWeight::MEDIUM))
                        .whitespace_normal()
                        .child(node.title.clone()),
                )
                .when(is_reopened, |r| {
                    r.child(
                        div()
                            .flex_shrink_0()
                            .pt(ui_px(1.))
                            .text_size(ui_px(10.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(gpui::Hsla { alpha: 0.85, ..fg })
                            .child(crate::i18n::t("Reopened", "Reabierto")),
                    )
                })
                .into_any_element(),
        );
    }
    out
}
