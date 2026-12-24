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
        .child(h_flex().flex_shrink_0().w(ui_px(32.)).h(ui_px(18.)).p(ui_px(2.)).rounded_full().bg(track)
            .items_center().when(enabled, |row| row.justify_end())
            .child(div().size(ui_px(14.)).rounded_full().bg(cx.theme().background)))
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
            "Use two tools instead of the full catalog in the next chat.",
            "Reduce el catálogo a dos herramientas en el próximo chat.",
        )
    } else {
        crate::i18n::t(
            "Full Cockpit MCP tool catalog",
            "Catálogo completo de herramientas de Cockpit",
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
        .child(h_flex().flex_shrink_0().w(ui_px(32.)).h(ui_px(18.)).p(ui_px(2.)).rounded_full().bg(track)
            .items_center().when(enabled, |row| row.justify_end())
            .child(div().size(ui_px(14.)).rounded_full().bg(cx.theme().background)))
        .into_any_element()
}

pub(in crate::app) fn mcp_toggle<V: 'static>(
    cloud: bool,
    view: Entity<AgentCockpitApp>,
    cx: &mut Context<V>,
) -> gpui::AnyElement {
    let app = view.read(cx);
    let enabled = if cloud { app.cloud_no_mcp } else { app.lean_mcp };
    let pal = crate::theme::current_palette();
    let muted = cx.theme().muted_foreground;
    let track = if enabled { cx.theme().primary } else { muted };
    let (id, title, detail) = if cloud {
        ("effort-cloud-toggle", crate::i18n::t("Cloud without MCP", "Nube sin MCP"),
         crate::i18n::t("Disable bridges, browser and PC control for this session.", "Desactiva puentes, navegador y control del PC en esta sesión."))
    } else {
        ("effort-lean-mcp-toggle", crate::i18n::t("Lean MCP", "MCP ligero"),
         crate::i18n::t("Load fewer tools by default. Projects can override this.", "Carga menos herramientas por defecto. El proyecto puede cambiarlo."))
    };
    h_flex()
        .id(id)
        .role(gpui::Role::Button)
        .focusable().tab_stop(true)
        .aria_label(format!("{title} · {detail}"))
        .aria_toggled(if enabled { gpui::Toggled::True } else { gpui::Toggled::False })
        .focus_visible(move |s| s.bg(pal.pill_active_bg))
        .w_full().flex_shrink_0().items_center().justify_between()
        .gap_2().px_2().py_1p5().rounded(crate::theme::radius::control())
        .cursor_pointer().hover(move |s| s.bg(pal.row_hover))
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.stop_propagation();
            view.update(cx, |app, cx| {
                if cloud {
                    app.cloud_no_mcp = !app.cloud_no_mcp;
                } else {
                    app.lean_mcp = !app.lean_mcp;
                    app.save_workspace_snapshot();
                }
                cx.notify();
            });
            cx.notify();
        }))
        .child(v_flex().flex_1().min_w_0()
            .child(div().text_size(ui_px(12.)).font_weight(gpui::FontWeight::MEDIUM)
                .child(title))
            .child(div().text_size(ui_px(10.5)).text_color(muted).child(detail)))
        .child(h_flex().flex_shrink_0().w(ui_px(32.)).h(ui_px(18.)).p(ui_px(2.)).rounded_full().bg(track)
            .items_center().when(enabled, |row| row.justify_end())
            .child(div().size(ui_px(14.)).rounded_full().bg(cx.theme().background)))
        .into_any_element()
}

pub(in crate::app) fn persistent_mode_toggle<V: 'static>(
    view: Entity<AgentCockpitApp>,
    cx: &mut Context<V>,
) -> gpui::AnyElement {
    let enabled = view.read(cx).current_persistent_mode();
    let pal = crate::theme::current_palette();
    let muted = cx.theme().muted_foreground;
    let track = if enabled { cx.theme().primary } else { muted };
    let detail = if enabled {
        crate::i18n::t(
            "Keeps going until the task is complete (this chat)",
            "Continúa solo hasta completar la tarea (este chat)",
        )
    } else {
        crate::i18n::t(
            "One turn per message (this chat)",
            "Un turno por mensaje (este chat)",
        )
    };
    h_flex()
        .id("effort-persistent-toggle")
        .role(gpui::Role::Button)
        .focusable().tab_stop(true)
        .aria_label(format!("{} · {detail}", crate::i18n::t("Persistent mode", "Modo persistente")))
        .aria_toggled(if enabled { gpui::Toggled::True } else { gpui::Toggled::False })
        .focus_visible(move |s| s.bg(pal.pill_active_bg))
        .w_full().flex_shrink_0().items_center().justify_between()
        .gap_2().px_2().py_1p5().rounded(crate::theme::radius::control())
        .cursor_pointer().hover(move |s| s.bg(pal.row_hover))
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.stop_propagation();
            view.update(cx, |app, cx| {
                app.toggle_current_persistent_mode(cx);
            });
            cx.notify();
        }))
        .child(v_flex().flex_1().min_w_0()
            .child(div().text_size(ui_px(12.)).font_weight(gpui::FontWeight::MEDIUM)
                .child(crate::i18n::t("Persistent mode", "Modo persistente")))
            .child(div().text_size(ui_px(10.5)).text_color(muted).child(detail)))
        .child(h_flex().flex_shrink_0().w(ui_px(32.)).h(ui_px(18.)).p(ui_px(2.)).rounded_full().bg(track)
            .items_center().when(enabled, |row| row.justify_end())
            .child(div().size(ui_px(14.)).rounded_full().bg(cx.theme().background)))
        .into_any_element()
}

pub(in crate::app) fn speed_tier_selector<V: 'static>(
    view: Entity<AgentCockpitApp>,
    kind: AgentKind,
    is_dark: bool,
    muted: gpui::Hsla,
    fg: gpui::Hsla,
    hairline: gpui::Rgba,
    hover_bg: gpui::Rgba,
    cc_track_bg: gpui::Rgba,
    cx: &mut Context<V>,
) -> Option<gpui::AnyElement> {
    let supported = routing::supported_speed_tiers(kind);
    if supported.is_empty() {
        return None;
    }
    let current = view.read(cx).current_speed_tier();
    let pal = crate::theme::current_palette();
    let primary = cx.theme().primary;
    let mut options: Vec<(Option<&'static str>, &'static str, &'static str)> = vec![(
        None,
        crate::i18n::t("Normal", "Normal"),
        crate::i18n::t("Standard speed and normal quota usage", "Velocidad estándar y consumo normal"),
    )];
    for &(key, en, es) in supported {
        let tip = match key {
            "ultrafast" => crate::i18n::t(
                "Maximum token speed (service_tier=ultrafast · higher quota usage)",
                "Velocidad máxima de tokens (service_tier=ultrafast · mayor consumo de cuota)",
            ),
            _ => crate::i18n::t(
                "Faster responses (Fast mode · higher quota usage)",
                "Respuestas más rápidas (modo Rápido · mayor consumo de cuota)",
            ),
        };
        options.push((Some(key), crate::i18n::t(en, es), tip));
    }
    let active_bg = gpui::Hsla {
        alpha: if pal.high_contrast {
            0.34
        } else if is_dark {
            0.22
        } else {
            0.16
        },
        ..primary
    };
    let active_edge = gpui::Hsla {
        alpha: if pal.high_contrast { 0.85 } else { 0.50 },
        ..primary
    };
    Some(
        v_flex()
            .w_full()
            .gap_1()
            .child(
                h_flex()
                    .w_full()
                    .px_2()
                    .h(ui_px(22.))
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(ui_px(10.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(crate::i18n::t("Speed", "Velocidad")),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .h(ui_px(34.))
                    .p(ui_px(2.5))
                    .gap(ui_px(2.))
                    .rounded_full()
                    .bg(cc_track_bg)
                    .border_1()
                    .border_color(hairline)
                    .items_center()
                    .children(options.into_iter().map(|(val, lbl, tip)| {
                        let is_cur = current == val;
                        let v_click = view.clone();
                        let seg_id = val.unwrap_or("normal");
                        h_flex()
                            .id(gpui::SharedString::from(format!("stage1-speed-{seg_id}")))
                            .flex_1()
                            .h_full()
                            .gap_1()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .when(is_cur, |d| {
                                d.bg(active_bg).border_1().border_color(active_edge)
                            })
                            .when(!is_cur, |d| d.hover(move |s| s.bg(hover_bg)))
                            .tooltip(move |w, cx| make_wrapped_tooltip(tip.into(), w, cx))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                v_click.update(cx, |this, cx| {
                                    if this.current_speed_tier() != val {
                                        this.set_speed_tier(val);
                                        cx.notify();
                                    }
                                });
                                cx.notify();
                            }))
                            .when(val.is_some(), |row| {
                                row.child(
                                    Icon::new(LucideIconName::Zap)
                                        .size(ui_px(11.5))
                                        .text_color(if is_cur { primary } else { muted }),
                                )
                            })
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .font_weight(if is_cur {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .text_color(if is_cur { fg } else { muted })
                                    .truncate()
                                    .child(lbl),
                            )
                    })),
            )
            .into_any_element(),
    )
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

                    let mut steps: Vec<(Option<&'static str>, &'static str, String)> = Vec::new();
                    for tier in orchestrator_runtime::router::EFFORT_TIERS {
                        let include = match tier.key {
                            None => true,
                            Some(k) => cur_m.efforts.iter().any(|e| e == k),
                        };
                        if include {
                            let lbl = crate::i18n::t(tier.label_en, tier.label_es);
                            let pros = crate::i18n::t(tier.pros_en, tier.pros_es);
                            let cons = crate::i18n::t(tier.cons_en, tier.cons_es);
                            let best = crate::i18n::t(tier.best_for_en, tier.best_for_es);
                            let tip = format!(
                                "{lbl}\n+ {}: {pros}\n- {}: {cons}\n• {}: {best}",
                                crate::i18n::t("Pros", "Pros"),
                                crate::i18n::t("Cons", "Contras"),
                                crate::i18n::t("Best for", "Ideal para"),
                            );
                            steps.push((tier.key, lbl, tip));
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
                                        this.model_picker_options = false;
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
                                            .w_full()
                                            .h(ui_px(36.))
                                            .p(ui_px(2.5))
                                            .rounded_full()
                                            .bg(cc_track_bg)
                                            .border_1()
                                            .border_color(hairline)
                                            .child(
                                                div()
                                                    .relative()
                                                    .size_full()
                                                    .rounded_full()
                                                    .overflow_hidden()
                                                    .child(
                                                        div()
                                                            .absolute()
                                                            .top_0()
                                                            .bottom_0()
                                                            .left_0()
                                                            .w(gpui::relative(fill_frac))
                                                            .rounded_full()
                                                            .bg(fill_bg)
                                                            .border_1()
                                                            .border_color(fill_edge),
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
                                                                    .rounded_full()
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .cursor_pointer()
                                                                    .when(!is_cur, |seg| seg.hover(move |s| s.bg(hover_bg)))
                                                                    .tooltip(move |w, cx| {
                                                                        make_wrapped_tooltip(tip.clone(), w, cx)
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
                        .when(view.read(pop_cx).spaces.current().mode.is_programming(), |col| col.child({
                            let (active_toggles, total_toggles, speed_badge): (usize, usize, Option<&'static str>) = {
                                let app = view.read(pop_cx);
                                // Mismos interruptores que pinta `render_model_picker_options`.
                                let toggles = [
                                    app.coordinating(),
                                    app.current_persistent_mode(),
                                    app.is_codemode_enabled(),
                                    app.lean_mcp,
                                    app.cloud_no_mcp,
                                ];
                                let speed = app.current_speed_tier().and_then(|tier| {
                                    routing::supported_speed_tiers(cur_m.kind)
                                        .iter()
                                        .find(|&&(k, _, _)| k == tier)
                                        .map(|&(_, en, es)| crate::i18n::t(en, es))
                                });
                                (toggles.iter().filter(|on| **on).count(), toggles.len(), speed)
                            };
                            let primary = pop_cx.theme().primary;
                            let v_opts = view.clone();
                            h_flex()
                                .id("stage1-options-drilldown")
                                .w_full()
                                .px_2()
                                .py_1p5()
                                .rounded(crate::theme::radius::control())
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .tooltip(|w, cx| {
                                    make_wrapped_tooltip(
                                        crate::i18n::t(
                                            "Speed, coordination, persistence and MCP",
                                            "Velocidad, coordinación, persistencia y MCP",
                                        )
                                        .into(),
                                        w,
                                        cx,
                                    )
                                })
                                .on_click(pop_cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    v_opts.update(cx, |this, cx| {
                                        this.model_picker_options = true;
                                        this.model_picker_browse = false;
                                        cx.notify();
                                    });
                                }))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_2p5()
                                        // Misma caja que el logo del modelo para que quede alineado.
                                        .child(picker_chevron(LucideIconName::SlidersHorizontal, muted))
                                        .child(
                                            div()
                                                .text_size(ui_px(12.))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(fg)
                                                .child(crate::i18n::t("Options", "Opciones")),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1p5()
                                        .when_some(speed_badge, |row, lbl| {
                                            row.child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_0p5()
                                                    .px_1p5()
                                                    .py(ui_px(1.))
                                                    .rounded_full()
                                                    .bg(surface_subtle)
                                                    .child(
                                                        Icon::new(LucideIconName::Zap)
                                                            .size(ui_px(10.))
                                                            .text_color(primary),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(10.))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(primary)
                                                            .child(lbl),
                                                    ),
                                            )
                                        })
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                    format!("{active_toggles} of {total_toggles} on")
                                                } else {
                                                    format!("{active_toggles} de {total_toggles} activas")
                                                }),
                                        )
                                        .child(picker_chevron(LucideIconName::ChevronRight, muted)),
                                )
                        }))
                        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn render_model_picker_options<V: 'static>(
    view: Entity<AgentCockpitApp>,
    kind: AgentKind,
    is_dark: bool,
    muted: gpui::Hsla,
    fg: gpui::Hsla,
    hairline: gpui::Rgba,
    hover_bg: gpui::Rgba,
    cc_track_bg: gpui::Rgba,
    pop_w: gpui::Pixels,
    pop_max_h: gpui::Pixels,
    pop_cx: &mut Context<V>,
) -> gpui::AnyElement {
    let view_back = view.clone();
    v_flex()
        .id("model-options-scroll")
        .w(pop_w)
        .max_h(pop_max_h)
        .overflow_y_scroll()
        .p(ui_px(2.))
        .gap_2()
        .child(
            h_flex()
                .w_full()
                .items_center()
                .gap_1p5()
                .px_1()
                .pb_0p5()
                .child(
                    div()
                        .id("model-options-back")
                        .flex_shrink_0()
                        .size(ui_px(24.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(muted)
                        .hover(move |s| s.bg(hover_bg).text_color(fg))
                        .tooltip(|w, cx| {
                            make_wrapped_tooltip(
                                crate::i18n::t("Back to model settings", "Volver a ajustes del modelo").into(),
                                w,
                                cx,
                            )
                        })
                        .on_click(pop_cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            view_back.update(cx, |this, cx| {
                                this.model_picker_options = false;
                                cx.notify();
                            });
                        }))
                        .child(Icon::new(LucideIconName::ChevronLeft).size(ui_px(14.))),
                )
                .child(
                    div()
                        .text_size(ui_px(12.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(crate::i18n::t("Options", "Opciones")),
                ),
        )
        .child(div().w_full().h(ui_px(1.)).bg(hairline))
        .child(
            v_flex()
                .w_full()
                .gap_1()
                .child(menu_section_header(
                    crate::i18n::t("EXECUTION", "EJECUCIÓN"),
                    muted,
                ))
                .when_some(
                    speed_tier_selector(
                        view.clone(),
                        kind,
                        is_dark,
                        muted,
                        fg,
                        hairline,
                        hover_bg,
                        cc_track_bg,
                        pop_cx,
                    ),
                    |col, bar| col.child(bar),
                )
                .child(coordinator_toggle(view.clone(), pop_cx))
                .child(persistent_mode_toggle(view.clone(), pop_cx)),
        )
        .child(div().w_full().h(ui_px(1.)).bg(hairline))
        .child(
            v_flex()
                .w_full()
                .gap_1()
                .child(menu_section_header(
                    crate::i18n::t("TOOLS & MCP", "HERRAMIENTAS Y MCP"),
                    muted,
                ))
                .child(codemode_toggle(view.clone(), pop_cx))
                .child(mcp_toggle(false, view.clone(), pop_cx))
                .child(mcp_toggle(true, view, pop_cx)),
        )
        .into_any_element()
}
