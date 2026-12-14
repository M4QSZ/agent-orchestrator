//! Franja acoplada de procesos de terminal activos y temporizadores de agente.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_continuity_live_block(
        &self,
        visible_procs: Vec<&orchestrator_runtime::resource_guard::ActiveTerminalProcess>,
        visible_timers: Vec<orchestrator_runtime::timers::AgentTimer>,
        is_dark: bool,
        muted: gpui::Hsla,
        hairline: gpui::Rgba,
        live_strip_bg: gpui::Rgba,
        badge_bg: gpui::Rgba,
        badge_border: gpui::Rgba,
        stop_hover_bg: gpui::Rgba,
        stop_glyph_col: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let _ = is_dark;
            let fg = cx.theme().foreground;
            let now = chrono::Utc::now().timestamp();
            let fmt_dur = |secs: i64| -> String {
                let s = secs.max(0);
                let h = s / 3600;
                let m = (s % 3600) / 60;
                let rem_s = s % 60;
                if h > 0 {
                    format!("{h}h {m:02}m")
                } else if m > 0 {
                    format!("{m}m {rem_s:02}s")
                } else {
                    format!("{rem_s}s")
                }
            };

            let render_proc_group =
                |ix: usize, proc_item: &orchestrator_runtime::resource_guard::ActiveTerminalProcess, cx: &mut Context<Self>| {
                    let is_queued = matches!(
                        proc_item.source,
                        orchestrator_runtime::resource_guard::TerminalProcessSource::QueuedJob {
                            queued: true,
                            ..
                        }
                    );
                    let badge_text = if is_queued {
                        crate::i18n::t("Queued", "En cola").to_string()
                    } else {
                        fmt_dur(now.saturating_sub(proc_item.started_at))
                    };
                    let proc_key = proc_item.key.clone();
                    let proc_source = proc_item.source.clone();
                    let selected = proc_item.clone();
                    let tip_text = {
                        let mut parts = vec![proc_item.command.clone()];
                        if let Some(pid) = proc_item.pid {
                            parts.push(format!("PID {pid}"));
                        }
                        if let Some(cwd) = &proc_item.cwd {
                            parts.push(cwd.to_string_lossy().to_string());
                        }
                        parts.push(
                            crate::i18n::t(
                                "Click to open Terminal panel on the right",
                                "Clic para abrir la Terminal en el panel derecho",
                            )
                            .to_string(),
                        );
                        parts.join("\n")
                    };
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            h_flex()
                                .id(("active-proc-info", ix))
                                .flex_1()
                                .min_w_0()
                                .px_1()
                                .py(ui_px(2.))
                                .rounded(crate::theme::radius::compact())
                                .gap_1p5()
                                .items_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(stop_hover_bg))
                                .tooltip(move |window, cx| {
                                    make_wrapped_tooltip(tip_text.clone().into(), window, cx)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.show_process_output(selected.clone(), cx);
                                }))
                                .child(
                                    Icon::new(LucideIconName::SquareTerminal)
                                        .size(ui_px(12.))
                                        .text_color(muted),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .px(ui_px(5.))
                                        .py(ui_px(1.))
                                        .rounded(crate::theme::radius::compact())
                                        .bg(badge_bg)
                                        .border_1()
                                        .border_color(badge_border)
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(10.))
                                        .text_color(fg)
                                        .child(badge_text),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(11.))
                                        .text_color(gpui::Hsla { alpha: 0.86, ..fg })
                                        .truncate()
                                        .child(proc_item.label.clone()),
                                ),
                        )
                        .child(
                            div()
                                .id(("stop-active-proc", ix))
                                .flex_shrink_0()
                                .size(ui_px(20.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(stop_hover_bg))
                                .tooltip(|window, cx| {
                                    make_wrapped_tooltip(
                                        crate::i18n::t("Stop this process", "Detener este proceso").into(),
                                        window,
                                        cx,
                                    )
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let owner = this.active_thread.map(|id| id.to_string());
                                    if !this.active_processes.iter().any(|p| p.key == proc_key && p.thread_id == owner) { return; }
                                    let src = proc_source.clone();
                                    let key = proc_key.clone();
                                    this.active_processes.retain(|p| p.key != key);
                                    cx.background_executor()
                                        .spawn(async move {
                                            let _ = orchestrator_runtime::resource_guard::stop_terminal_process(&src, owner.as_deref());
                                        })
                                        .detach();
                                    cx.notify();
                                }))
                                .child(
                                    gpui::canvas(
                                        |_, _, _| (),
                                        move |bounds, _, window, _| {
                                            let sq = ui_px(6.);
                                            let rect = gpui::Bounds::centered_at(
                                                bounds.center(),
                                                gpui::size(sq, sq),
                                            );
                                            window.paint_quad(
                                                gpui::PaintQuad::new(rect)
                                                    .background(stop_glyph_col)
                                                    .corner_radii(ui_px(1.5)),
                                            );
                                        },
                                    )
                                    .size_full(),
                                ),
                        )
                };

            let render_timer_group =
                |ix: usize, timer: orchestrator_runtime::timers::AgentTimer, compact: bool, cx: &mut Context<Self>| {
                    let rem_str = fmt_dur(timer.fire_at - now);
                    let tid_cancel = timer.id.clone();
                    let tip_prompt = format!(
                        "{}: {}\n{}",
                        crate::i18n::t("Timer", "Temporizador"),
                        timer.label,
                        timer.prompt
                    );
                    h_flex()
                        .when(!compact, |r| r.flex_1())
                        .when(compact, |r| r.flex_shrink_0().max_w(ui_px(230.)))
                        .min_w_0()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            h_flex()
                                .id(("active-timer-info", ix))
                                .flex_1()
                                .min_w_0()
                                .gap_1p5()
                                .items_center()
                                .tooltip(move |window, cx| {
                                    make_wrapped_tooltip(tip_prompt.clone().into(), window, cx)
                                })
                                .child(
                                    Icon::new(LucideIconName::Clock)
                                        .size(ui_px(12.))
                                        .text_color(muted),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .px(ui_px(5.))
                                        .py(ui_px(1.))
                                        .rounded(crate::theme::radius::compact())
                                        .bg(badge_bg)
                                        .border_1()
                                        .border_color(badge_border)
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(10.))
                                        .text_color(fg)
                                        .child(rem_str),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(ui_px(11.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(gpui::Hsla { alpha: 0.86, ..fg })
                                        .truncate()
                                        .child(timer.label),
                                ),
                        )
                        .child(
                            div()
                                .id(("stop-agent-timer", ix))
                                .flex_shrink_0()
                                .size(ui_px(19.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(stop_hover_bg))
                                .tooltip(|window, cx| {
                                    make_wrapped_tooltip(
                                        crate::i18n::t("Cancel this timer", "Cancelar este timer").into(),
                                        window,
                                        cx,
                                    )
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let Some(owner) = this.active_thread.map(|id| id.to_string()) else { return; };
                                    if !matches!(orchestrator_runtime::timers::cancel_owned_timer(&tid_cancel, &owner), Ok(true)) { return; }
                                    this.agent_timers.retain(|t| t.id != tid_cancel);
                                    cx.notify();
                                }))
                                .child(
                                    Icon::new(LucideIconName::Close)
                                        .size(ui_px(10.))
                                        .text_color(muted),
                                ),
                        )
                };

            let mut live_block = v_flex()
                .id("continuity-live-scroll")
                .w_full()
                .min_w_0()
                .max_h(ui_px(164.))
                .overflow_y_scroll()
                .rounded_tl(crate::theme::radius::surface_inner())
                .rounded_tr(crate::theme::radius::surface_inner())
                .bg(live_strip_bg)
                .px_2p5()
                .py(ui_px(5.));

            if visible_procs.len() == 1 && visible_timers.len() == 1 {
                live_block = live_block.child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .child(render_proc_group(0, visible_procs[0], cx))
                        .child(div().w(px(1.)).h(ui_px(12.)).flex_shrink_0().bg(hairline))
                        .child(render_timer_group(0, visible_timers[0].clone(), true, cx)),
                );
            } else {
                let mut row_count = 0usize;
                for (ix, proc_item) in visible_procs.into_iter().enumerate() {
                    live_block = live_block.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .py(ui_px(2.))
                            .when(row_count > 0, |r| r.border_t_1().border_color(hairline).pt(ui_px(4.)).mt(ui_px(2.)))
                            .child(render_proc_group(ix, proc_item, cx)),
                    );
                    row_count += 1;
                }
                for (ix, timer) in visible_timers.into_iter().enumerate() {
                    live_block = live_block.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .py(ui_px(2.))
                            .when(row_count > 0, |r| r.border_t_1().border_color(hairline).pt(ui_px(4.)).mt(ui_px(2.)))
                            .child(render_timer_group(ix, timer, false, cx)),
                    );
                    row_count += 1;
                }
            }

        live_block
    }
}
