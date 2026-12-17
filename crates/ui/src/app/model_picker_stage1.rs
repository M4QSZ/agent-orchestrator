//! Etapa 1 del selector avanzado de modelos: tarjeta activa y barra de esfuerzo.

use crate::readability::ui_px;
use super::*;

pub(in crate::app) fn picker_chevron(icon: LucideIconName, color: gpui::Hsla) -> gpui::AnyElement {
    h_flex().size(ui_px(24.)).flex_shrink_0().items_center().justify_center()
        .child(Icon::new(icon).size(ui_px(14.)).text_color(color))
        .into_any_element()
}

pub(in crate::app) fn coordinator_toggle<V: 'static>(
    view: Entity<AgentCockpitApp>,
    cx: &mut Context<V>,
) -> gpui::AnyElement {
    let enabled = view.read(cx).coordinating();
    let pal = crate::theme::current_palette();
    let muted = cx.theme().muted_foreground;
    let track = if enabled { cx.theme().primary } else { muted };
    let detail = if enabled {
        crate::i18n::t("Can delegate to subagents", "Puede delegar en subagentes")
    } else {
        crate::i18n::t("Selected model only", "Solo el modelo seleccionado")
    };
    h_flex()
        .id("effort-coordinator-toggle")
        .role(gpui::Role::Button)
        .focusable().tab_stop(true)
        .aria_label(format!("{} · {detail}", crate::i18n::t("Coordinator", "Coordinador")))
        .aria_toggled(if enabled { gpui::Toggled::True } else { gpui::Toggled::False })
        .focus_visible(move |s| s.bg(pal.pill_active_bg))
        .w_full().flex_shrink_0().items_center().justify_between()
        .gap_2().px_2().py_1p5().rounded(crate::theme::radius::control())
        .cursor_pointer().hover(move |s| s.bg(pal.row_hover))
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.stop_propagation();
            view.update(cx, |app, cx| {
                app.set_composer_mode(None, false, !app.coordinating(), app.current_effort());
                cx.notify();
            });
            cx.notify();
        }))
        .child(v_flex().flex_1().min_w_0()
            .child(div().text_size(ui_px(12.)).font_weight(gpui::FontWeight::MEDIUM)
                .child(crate::i18n::t("Coordinator", "Coordinador")))
            .child(div().text_size(ui_px(10.5)).text_color(muted).child(detail)))
        .child(h_flex().flex_shrink_0().items_center().gap_1p5()
            .child(div().text_size(ui_px(11.)).text_color(track).child(if enabled {
                crate::i18n::t("On", "Sí")
            } else {
                crate::i18n::t("Off", "No")
            }))
            .child(h_flex().w(ui_px(32.)).h(ui_px(18.)).p(ui_px(2.)).rounded_full().bg(track)
                .items_center().when(enabled, |row| row.justify_end())
                .child(div().size(ui_px(14.)).rounded_full().bg(cx.theme().background))))
        .into_any_element()
}

pub(in crate::app) fn codemode_toggle<V: 'static>(
    view: Entity<AgentCockpitApp>,
    cx: &mut Context<V>,
) -> gpui::AnyElement {
    let enabled = view.read(cx).is_codemode_enabled();
    let pal = crate::theme::current_palette();
    let muted = cx.theme().muted_foreground;
    let track = if enabled { cx.theme().primary } else { muted };
    let detail = if enabled {
        crate::i18n::t(
            "2-tool Cockpit MCP (-90% tokens · next chat)",
            "MCP Cockpit en 2 tools (-90% tokens · próx. chat)",
        )
    } else {
        crate::i18n::t(
            "Full Cockpit MCP tool catalog",
            "Catálogo completo de tools Cockpit",
        )
    };
    h_flex()
        .id("effort-codemode-toggle")
        .role(gpui::Role::Button)
        .focusable().tab_stop(true)
        .aria_label(format!("Code Mode · {detail}"))
        .aria_toggled(if enabled { gpui::Toggled::True } else { gpui::Toggled::False })
        .focus_visible(move |s| s.bg(pal.pill_active_bg))
        .w_full().flex_shrink_0().items_center().justify_between()
        .gap_2().px_2().py_1p5().rounded(crate::theme::radius::control())
        .cursor_pointer().hover(move |s| s.bg(pal.row_hover))
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.stop_propagation();
            view.update(cx, |app, cx| {
                app.toggle_codemode(cx);
            });
            cx.notify();
        }))
        .child(v_flex().flex_1().min_w_0()
            .child(div().text_size(ui_px(12.)).font_weight(gpui::FontWeight::MEDIUM)
                .child("Code Mode"))
            .child(div().text_size(ui_px(10.5)).text_color(muted).child(detail)))
        .child(h_flex().flex_shrink_0().items_center().gap_1p5()
            .child(div().text_size(ui_px(11.)).text_color(track).child(if enabled {
                crate::i18n::t("On", "Sí")
            } else {
                crate::i18n::t("Off", "No")
            }))
            .child(h_flex().w(ui_px(32.)).h(ui_px(18.)).p(ui_px(2.)).rounded_full().bg(track)
                .items_center().when(enabled, |row| row.justify_end())
                .child(div().size(ui_px(14.)).rounded_full().bg(cx.theme().background))))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn render_model_picker_stage1<V: 'static>(
    view: Entity<AgentCockpitApp>,
    view_browse: Entity<AgentCockpitApp>,
    cur_m: ActiveModel,
    selected_ix: Option<usize>,
    auto_mode: bool,
    pop_effort: Option<&'static str>,
    telemetry_snap: &[Option<accounts::AccountTelemetry>; 4],
    is_dark: bool,
    muted: gpui::Hsla,
    fg: gpui::Hsla,
    hairline: gpui::Rgba,
    hairline_strong: gpui::Rgba,
    surface_subtle: gpui::Rgba,
    surface_elevated: gpui::Rgba,
    hover_bg: gpui::Rgba,
    cc_track_bg: gpui::Rgba,
    pop_w: gpui::Pixels,
    pop_max_h: gpui::Pixels,
    dismiss: fn(&mut V, &mut Window, &mut Context<V>),
    pop_cx: &mut Context<V>,
) -> gpui::AnyElement {
    let _ = (hairline_strong, surface_elevated);
    let (pinned_ais, pinned_total, model_notice) = {
        let app = view.read(pop_cx);
        (
            app.pinned_models_resolved(),
            app.pinned_ai_keys.len(),
            app.model_notice.clone(),
        )
    };
                    let cur_brand_hint = format!("{} {}", cur_m.id, cur_m.label);
                    let cur_brand = crate::usage_ring::brand_accent_for_model(
                        cur_m.kind,
                        &cur_brand_hint,
                        is_dark,
                    );
                    let cur_rem = AgentCockpitApp::model_remaining_pct(&telemetry_snap, cur_m.kind, &cur_m.id);
                    let provider_name = match cur_m.kind {
                        AgentKind::ClaudeCode => "Claude Code",
                        AgentKind::CodexCli => "Codex CLI",
                        AgentKind::Antigravity => "Antigravity",
                        AgentKind::OpenCode => "OpenCode",
                    };

                    let mut steps: Vec<(Option<&'static str>, &'static str, &'static str)> = vec![
                        (None, "Auto", crate::i18n::t("Model's default level", "Nivel por defecto del modelo")),
                    ];
                    for (key, short, desc) in [
                        ("low", crate::i18n::t("Low", "Bajo"), crate::i18n::t("Fast and economical", "Rápido y económico")),
                        ("medium", "Med", crate::i18n::t("Balance of speed and quality", "Equilibrio velocidad y calidad")),
                        ("high", crate::i18n::t("High", "Alto"), crate::i18n::t("Thinks deeper on complex problems", "Piensa más en problemas complejos")),
                        ("xhigh", "XHigh", crate::i18n::t("Extended deep reasoning", "Razonamiento profundo extendido")),
                        ("max", crate::i18n::t("Max", "Máx"), crate::i18n::t("Maximum depth available", "Máxima profundidad disponible")),
                        ("ultra", "Ultra", crate::i18n::t("Maximum reasoning", "Razonamiento máximo")),
                    ] {
                        if cur_m.efforts.iter().any(|e| e == key) {
                            steps.push((Some(key), short, desc));
                        }
                    }
                    let has_efforts = steps.len() > 1;
                    let active_ix = steps
                        .iter()
                        .position(|(v, _, _)| *v == pop_effort)
                        .unwrap_or(0);
                    let count = steps.len().max(1);
                    let fill_frac = ((active_ix + 1) as f32 / count as f32).clamp(0.0, 1.0);
                    let v_reset = view.clone();

                    let v_pinned = view.clone();
                    v_flex()
                        .id("model-stage1-scroll")
                        .w(pop_w)
                        .max_h(pop_max_h)
                        .overflow_y_scroll()
                        .p(ui_px(2.))
                        .gap_2p5()
                        .when_some(model_notice, |col, notice| {
                            col.child(render_model_notice_pill(notice, is_dark, hairline, fg))
                        })
                        .when(!pinned_ais.is_empty(), |col| {
                            col.child(render_pinned_ais_section(
                                v_pinned,
                                pinned_ais,
                                pinned_total,
                                selected_ix,
                                auto_mode,
                                "stage1-pinned-ai",
                                "stage1-unpin-ai",
                                is_dark,
                                muted,
                                fg,
                                hairline,
                                hover_bg,
                                dismiss,
                                pop_cx,
                            ))
                        })
                        .child(
                            // Borderless hero row -> drills into Stage 2 model list
                            h_flex()
                                .id("model-stage-drilldown")
                                .w_full()
                                .px_2()
                                .py_1p5()
                                .rounded(crate::theme::radius::control())
                                .items_center()
                                .justify_between()
                                .gap_2p5()
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .tooltip(|w, cx| make_wrapped_tooltip(crate::i18n::t("Change model", "Cambiar modelo").into(), w, cx))
                                .on_click(pop_cx.listener(move |_, _, _, cx| {
                                    view_browse.update(cx, |this, cx| {
                                        this.model_picker_browse = true;
                                        cx.notify();
                                    });
                                }))
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .size(ui_px(24.))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(crate::usage_ring::provider_mark_for_model(
                                                    cur_m.kind,
                                                    &cur_brand_hint,
                                                    cur_brand,
                                                    22.,
                                                )),
                                        )
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap(ui_px(1.))
                                                .child(
                                                    div()
                                                        .text_size(ui_px(13.))
                                                        .line_height(ui_px(17.))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(fg)
                                                        .truncate()
                                                        .child(compact_model_label(cur_m.kind, &cur_m.label)),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.5))
                                                        .line_height(ui_px(14.))
                                                        .text_color(muted)
                                                        .truncate()
                                                        .child(provider_name),
                                                ),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1p5()
                                        .when_some(cur_rem, |row, rem| {
                                            let r_col = crate::usage_ring::remaining_color(rem);
                                            row.child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1()
                                                    .child(div().size(ui_px(5.)).rounded_full().bg(r_col))
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(10.5))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(r_col)
                                                            .child(format!("{rem:.0}%")),
                                                    ),
                                            )
                                        })
                                        .child(picker_chevron(LucideIconName::ChevronRight, muted)),
                                ),
                        )
                        .when(has_efforts, |col| {
                            let pal = crate::theme::current_palette();
                            let primary = pop_cx.theme().primary;
                            let fill_bg = gpui::Hsla {
                                alpha: if pal.high_contrast {
                                    if active_ix == 0 { 0.24 } else { 0.36 }
                                } else if active_ix == 0 {
                                    if is_dark { 0.14 } else { 0.11 }
                                } else if is_dark {
                                    0.22
                                } else {
                                    0.17
                                },
                                ..primary
                            };
                            let fill_edge = gpui::Hsla {
                                alpha: if pal.high_contrast { 0.85 } else { 0.55 },
                                ..primary
                            };
                            let dot_filled = gpui::Hsla { alpha: 0.72, ..primary };
                            let dot_empty = gpui::rgb_to_hsla(pal.border);
                            let is_full = active_ix + 1 >= count;
                            col.child(
                                v_flex()
                                    .w_full()
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .px_2().h(ui_px(24.))
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.5))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(muted)
                                                    .child(crate::i18n::t("Effort", "Esfuerzo")),
                                            )
                                            .when(pop_effort.is_some(), |hdr| {
                                                hdr.child(
                                                    div()
                                                        .id("stage1-effort-reset")
                                                        .flex_shrink_0().size(ui_px(24.))
                                                        .rounded_full()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .cursor_pointer()
                                                        .hover(move |s| s.bg(hover_bg))
                                                        .tooltip(|w, cx| make_wrapped_tooltip(crate::i18n::t("Reset to Auto", "Restablecer a Auto").into(), w, cx))
                                                        .on_click(pop_cx.listener(move |_, _, _, cx| {
                                                            v_reset.update(cx, |this, cx| {
                                                                this.set_model_selection(None, this.automatic_model(), None);
                                                                cx.notify();
                                                            });
                                                            cx.notify();
                                                        }))
                                                        .child(Icon::new(LucideIconName::RefreshCw).size(ui_px(10.5)).text_color(muted)),
                                                )
                                            }),
                                    )
                                    .child(
                                        // Select a level only on the clicked stop. Pointer motion is not a selection.
                                        // only shows the active stop's name; inactive stops show subtle dots.
                                        div()
                                            .relative()
                                            .w_full()
                                            .h(ui_px(36.))
                                            .rounded(crate::theme::radius::control())
                                            .bg(cc_track_bg)
                                            .border_1()
                                            .border_color(hairline)
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .absolute()
                                                    .top_0()
                                                    .bottom_0()
                                                    .left_0()
                                                    .w(gpui::relative(fill_frac))
                                                    .rounded(crate::theme::radius::control())
                                                    .bg(fill_bg)
                                                    .when(!is_full, |d| d.border_r_1().border_color(fill_edge)),
                                            )
                                            .child(
                                                h_flex()
                                                    .relative()
                                                    .size_full()
                                                    .items_center()
                                                    .children(steps.into_iter().enumerate().map(|(s_ix, (val, lbl, tip))| {
                                                        let is_cur = s_ix == active_ix;
                                                        let is_filled = s_ix < active_ix;
                                                        let vs_down = view.clone();
                                                        let stop_id = val.unwrap_or("auto");
                                                        div()
                                                            .id(gpui::SharedString::from(format!("stage1-effort-{stop_id}")))
                                                            .flex_1()
                                                            .h_full()
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .when(!is_cur, |seg| seg.hover(move |s| s.bg(hover_bg)))
                                                            .tooltip(move |w, cx| {
                                                                make_wrapped_tooltip(format!("{} {lbl}. {tip}", crate::i18n::t("Select", "Seleccionar")), w, cx)
                                                            })
                                                            .on_click(pop_cx.listener(move |_, _, _, cx| {
                                                                cx.stop_propagation();
                                                                vs_down.update(cx, |this, cx| {
                                                                    if this.current_effort() != val {
                                                                        this.set_model_selection(None, this.automatic_model(), val);
                                                                        cx.notify();
                                                                    }
                                                                });
                                                                cx.notify();
                                                            }))
                                                            .child(if is_cur {
                                                                div()
                                                                    .text_size(ui_px(11.5))
                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                    .text_color(fg)
                                                                    .child(lbl)
                                                                    .into_any_element()
                                                            } else {
                                                                div()
                                                                    .size(ui_px(3.5))
                                                                    .rounded_full()
                                                                    .bg(if is_filled { dot_filled } else { dot_empty })
                                                                    .into_any_element()
                                                            })
                                                    })),
                                            ),
                                    ),
                            )
                        })
                        .when(!has_efforts, |col| {
                            col.child(
                                div()
                                    .w_full()
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded(crate::theme::radius::control())
                                    .bg(surface_subtle)
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .child(crate::i18n::t("Fixed effort · Click above to choose another model", "Esfuerzo fijo · Clic arriba para elegir otro modelo")),
                            )
                        })
                        .child(coordinator_toggle(view.clone(), pop_cx))
                        .child(codemode_toggle(view, pop_cx))
                        .into_any_element()
}
