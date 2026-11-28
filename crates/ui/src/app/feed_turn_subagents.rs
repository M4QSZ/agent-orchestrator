//! Pila desplegable de subagentes delegados por turno dentro del feed principal.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_feed_turn_subagents(
        &self,
        turn: &ChatTurn,
        delegated: Vec<&orchestrator_runtime::coordination::ActiveSession>,
        is_dark: bool,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let col = v_flex().w_full().min_w_0();
                                    let turn_id = turn.id;
                                    let stack_expanded = self.expanded_subagent_stacks.contains(&turn_id);
                                    let sub_total = delegated.len();
                                    let running_n = delegated
                                        .iter()
                                        .filter(|s| !matches!(s.status.as_str(), "Listo" | "Interrumpido" | "Error"))
                                        .count();
                                    let error_n = delegated
                                        .iter()
                                        .filter(|s| matches!(s.status.as_str(), "Interrumpido" | "Error"))
                                        .count();
                                    let total_in: u64 = delegated.iter().map(|s| s.input_tokens).sum();
                                    let total_out: u64 = delegated.iter().map(|s| s.output_tokens).sum();
                                    let total_mods: usize = delegated.iter().map(|s| s.modified_files.len()).sum();
                                    let any_running = running_n > 0;
                                    let any_error = error_n > 0;
                                    let (pill_bg, pill_fg, status_label) = if any_running {
                                        (
                                            if is_dark { rgba(0xffffff12) } else { rgba(0x0000000c) },
                                            if is_dark { rgb(0xe4e4e7) } else { rgb(0x27272a) },
                                            if sub_total == 1 {
                                                delegated[0].status.clone()
                                            } else {
                                                format!("{running_n}/{sub_total} activos")
                                            },
                                        )
                                    } else if any_error {
                                        (
                                            rgba(0xef444420),
                                            rgb(0xef4444),
                                            if sub_total == 1 {
                                                delegated[0].status.clone()
                                            } else {
                                                format!("{error_n} con error")
                                            },
                                        )
                                    } else {
                                        (
                                            if is_dark { rgba(0xffffff0c) } else { rgba(0x00000008) },
                                            if is_dark { rgb(0xa1a1aa) } else { rgb(0x52525b) },
                                            if sub_total == 1 {
                                                "Listo".to_string()
                                            } else {
                                                format!("{sub_total} listos")
                                            },
                                        )
                                    };
                                    let stack_title = if sub_total == 1 {
                                        delegated[0].model.rsplit('/').next().unwrap_or(&delegated[0].model).to_string()
                                    } else {
                                        format!("{sub_total} subagentes")
                                    };
                                    let mods_summary = if total_mods == 0 {
                                        String::new()
                                    } else {
                                        format!(" · {total_mods} editados")
                                    };
                                    let border = cx.theme().border;
                                    let ring_bg = cx.theme().sidebar;
                                    let logo_bg = if is_dark { rgba(0x1f2430ff) } else { rgba(0xf3f4f6ff) };
                                    let logo_border = border;
                                    let any_selected = delegated.iter().any(|s| {
                                        self.subagent_view.as_deref() == Some(s.run_id.as_str())
                                            && self.right_panel_open
                                    });

                                    col.child(
                                        v_flex()
                                            .w_full()
                                            .gap_1p5()
                                            .child(
                                                // Sleek monochrome inline stacked subagent bar
                                                h_flex()
                                                    .id(gpui::SharedString::from(format!("subagent-stack-{turn_id}")))
                                                    .overflow_hidden()
                                                    .w_full()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .rounded_xl()
                                                    .border_1()
                                                    .border_color(if any_selected {
                                                        gpui::rgb_to_hsla(if is_dark { rgba(0xffffff38) } else { rgba(0x00000030) })
                                                    } else {
                                                        border
                                                    })
                                                    .bg(ring_bg)
                                                    .px_2p5()
                                                    .py_1p5()
                                                    .cursor_pointer()
                                                    .hover(|style| style.bg(cx.theme().accent))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        if !this.expanded_subagent_stacks.remove(&turn_id) {
                                                            this.expanded_subagent_stacks.insert(turn_id);
                                                        }
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        h_flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .min_w_0()
                                                            .child(
                                                                h_flex()
                                                                    .flex_shrink_0()
                                                                    .items_center()
                                                                    .children(delegated.iter().enumerate().map(|(ix, session)| {
                                                                        let rid = session.run_id.clone();
                                                                        let s_kind = Self::subagent_engine_kind(&session.engine, &session.model);
                                                                        let s_brand = crate::usage_ring::brand_accent_for_model(s_kind, &session.model, is_dark);
                                                                        let s_selected = self.subagent_view.as_deref() == Some(rid.as_str()) && self.right_panel_open;
                                                                        div()
                                                                            .id(gpui::SharedString::from(format!("subagent-logo-{turn_id}-{rid}")))
                                                                            .flex_shrink_0()
                                                                            .when(ix > 0, |d| d.ml(px(-7.)))
                                                                            .size(px(24.))
                                                                            .rounded_full()
                                                                            .bg(logo_bg)
                                                                            .border_2()
                                                                            .border_color(if s_selected {
                                                                                gpui::rgb_to_hsla(if is_dark { rgba(0xffffff55) } else { rgba(0x00000044) })
                                                                            } else {
                                                                                logo_border
                                                                            })
                                                                            .flex()
                                                                            .items_center()
                                                                            .justify_center()
                                                                            .cursor_pointer()
                                                                            .hover(move |s| s.border_color(if is_dark { rgba(0xffffff55) } else { rgba(0x00000044) }))
                                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                                cx.stop_propagation();
                                                                                this.right_panel_changes_open = false;
                                                                                this.right_panel_media_open = false;
                                                                                this.subagent_view = Some(rid.clone());
                                                                                this.right_panel_open = true;
                                                                                cx.notify();
                                                                            }))
                                                                            .child(crate::usage_ring::provider_mark_for_model(
                                                                                s_kind,
                                                                                &session.model,
                                                                                s_brand,
                                                                                13.,
                                                                            ))
                                                                    })),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                                    .truncate()
                                                                    .child(stack_title),
                                                            )
                                                            .child(
                                                                h_flex()
                                                                    .flex_shrink_0()
                                                                    .items_center()
                                                                    .gap_1()
                                                                    .px_1p5()
                                                                    .py(px(1.))
                                                                    .rounded_full()
                                                                    .bg(pill_bg)
                                                                    .when(any_running, |r| {
                                                                        r.child(crate::usage_ring::orbital_arc(
                                                                            ("sub-stack-arc", turn_id),
                                                                            11.,
                                                                            gpui::rgb_to_hsla(pill_fg),
                                                                            is_dark,
                                                                        ))
                                                                    })
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(10.))
                                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                                            .text_color(pill_fg)
                                                                            .child(status_label),
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .flex_shrink_0()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .text_size(px(10.))
                                                            .text_color(muted)
                                                            .child(format!(
                                                                "{} in / {} out{mods_summary}",
                                                                fmt_tokens(total_in),
                                                                fmt_tokens(total_out)
                                                            ))
                                                            .child(
                                                                Icon::new(if stack_expanded {
                                                                    LucideIconName::ChevronUp
                                                                } else {
                                                                    LucideIconName::ChevronDown
                                                                })
                                                                .size(px(13.))
                                                                .text_color(muted),
                                                            ),
                                                    ),
                                            )
                                            .when(stack_expanded, |stack_box| {
                                                stack_box.children(delegated.iter().enumerate().map(|(s_ix, session)| {
                                                    let run_id = session.run_id.clone();
                                                    let sub_running = !matches!(session.status.as_str(), "Listo" | "Interrumpido" | "Error");
                                                    let sub_error = matches!(session.status.as_str(), "Interrumpido" | "Error");
                                                    let sub_kind = Self::subagent_engine_kind(&session.engine, &session.model);
                                                    let sub_brand = crate::usage_ring::brand_accent_for_model(sub_kind, &session.model, is_dark);
                                                    let sub_badge_bg = if is_dark { rgba(0xffffff0b) } else { rgba(0x00000008) };
                                                    let sub_badge_border = if is_dark { rgba(0xffffff16) } else { rgba(0x00000014) };
                                                    let (c_pill_bg, c_pill_fg) = if sub_running {
                                                        (
                                                            if is_dark { rgba(0xffffff12) } else { rgba(0x0000000c) },
                                                            if is_dark { rgb(0xe4e4e7) } else { rgb(0x27272a) },
                                                        )
                                                    } else if sub_error {
                                                        (rgba(0xef444420), rgb(0xef4444))
                                                    } else {
                                                        (
                                                            if is_dark { rgba(0xffffff0c) } else { rgba(0x00000008) },
                                                            if is_dark { rgb(0xa1a1aa) } else { rgb(0x52525b) },
                                                        )
                                                    };
                                                    let mod_note = if session.modified_files.is_empty() {
                                                        String::new()
                                                    } else {
                                                        format!(" · {} editados", session.modified_files.len())
                                                    };
                                                    let short_sub_model = session
                                                        .model
                                                        .rsplit('/')
                                                        .next()
                                                        .unwrap_or(&session.model)
                                                        .to_string();
                                                    let tail_skip = session.activity.len().saturating_sub(4);
                                                    let tail_total = session.activity.len().saturating_sub(tail_skip);
                                                    v_flex()
                                                        .id(gpui::SharedString::from(format!("subagent-row-{run_id}")))
                                                        .w_full()
                                                        .gap_1()
                                                        .rounded_xl()
                                                        .border_1()
                                                        .border_color(border)
                                                        .bg(cx.theme().sidebar)
                                                        .px_2p5()
                                                        .py_2()
                                                        .cursor_pointer()
                                                        .hover(|style| style.bg(cx.theme().accent))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.right_panel_changes_open = false;
                                                            this.right_panel_media_open = false;
                                                            this.subagent_view = Some(run_id.clone());
                                                            this.right_panel_open = true;
                                                            cx.notify();
                                                        }))
                                                        .child(
                                                            h_flex()
                                                                .w_full()
                                                                .justify_between()
                                                                .items_center()
                                                                .gap_2()
                                                                .text_xs()
                                                                .child(
                                                                    h_flex()
                                                                        .items_center()
                                                                        .gap_2()
                                                                        .min_w_0()
                                                                        .child(
                                                                            div()
                                                                                .flex_shrink_0()
                                                                                .size(px(22.))
                                                                                .rounded_md()
                                                                                .bg(sub_badge_bg)
                                                                                .border_1()
                                                                                .border_color(sub_badge_border)
                                                                                .flex()
                                                                                .items_center()
                                                                                .justify_center()
                                                                                .child(crate::usage_ring::provider_mark_for_model(
                                                                                    sub_kind,
                                                                                    &session.model,
                                                                                    sub_brand,
                                                                                    13.,
                                                                                )),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                                .truncate()
                                                                                .child(short_sub_model),
                                                                        )
                                                                        .child(
                                                                            h_flex()
                                                                                .flex_shrink_0()
                                                                                .items_center()
                                                                                .gap_1()
                                                                                .px_1p5()
                                                                                .py(px(1.))
                                                                                .rounded_full()
                                                                                .bg(c_pill_bg)
                                                                                .when(sub_running, |r| {
                                                                                    r.child(crate::usage_ring::orbital_arc(
                                                                                        ("sub-card-arc", turn_id.wrapping_mul(32).wrapping_add(s_ix)),
                                                                                        11.,
                                                                                        gpui::rgb_to_hsla(c_pill_fg),
                                                                                        is_dark,
                                                                                    ))
                                                                                })
                                                                                .child(
                                                                                    div()
                                                                                        .text_size(px(10.))
                                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                                        .text_color(c_pill_fg)
                                                                                        .child(session.status.clone()),
                                                                                ),
                                                                        ),
                                                                )
                                                                .child(
                                                                    h_flex()
                                                                        .flex_shrink_0()
                                                                        .items_center()
                                                                        .gap_1p5()
                                                                        .text_size(px(10.))
                                                                        .text_color(muted)
                                                                        .child(format!(
                                                                            "{}{} · {} / {}",
                                                                            session.engine,
                                                                            mod_note,
                                                                            fmt_tokens(session.input_tokens),
                                                                            fmt_tokens(session.output_tokens)
                                                                        ))
                                                                        .child(div().font_weight(gpui::FontWeight::MEDIUM).child("Detalle ›")),
                                                                ),
                                                        )
                                                        .when(tail_total > 0, |card| {
                                                            card.child(
                                                                v_flex()
                                                                    .w_full()
                                                                    .pt_1()
                                                                    .border_t_1()
                                                                    .border_color(if is_dark { rgba(0xffffff10) } else { rgba(0x0000000e) })
                                                                    .gap(px(2.))
                                                                    .children(session.activity.iter().skip(tail_skip).enumerate().map(|(idx, act)| {
                                                                        let is_last = idx + 1 == tail_total;
                                                                        let (label, summary) = Self::split_activity_step(act);
                                                                        Self::render_unified_step_row(
                                                                            tail_skip + idx + 1,
                                                                            sub_running && is_last,
                                                                            sub_error && is_last,
                                                                            label,
                                                                            summary,
                                                                            is_dark,
                                                                            cx.theme().foreground,
                                                                            muted,
                                                                        )
                                                                    })),
                                                            )
                                                        })
                                                }))
                                            }),
                                    )
    }
}
