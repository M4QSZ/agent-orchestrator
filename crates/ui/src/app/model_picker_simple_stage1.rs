//! Etapa 1 del selector de IA en Modo Simple: tarjeta activa y deslizador de ritmo en 3 niveles.

use crate::readability::ui_px;
use super::*;

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn render_simple_picker_stage1<V: 'static>(
    view: Entity<AgentCockpitApp>,
    view_browse: Entity<AgentCockpitApp>,
    cur_m: ActiveModel,
    selected_ix: Option<usize>,
    auto_mode: bool,
    auto_preview: Option<(AgentKind, String, String)>,
    pace_ix: usize,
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
    free_col: gpui::Rgba,
    pop_w: gpui::Pixels,
    pop_max_h: gpui::Pixels,
    dismiss: fn(&mut V, &mut Window, &mut Context<V>),
    pop_cx: &mut Context<V>,
) -> gpui::AnyElement {
    let _ = (hairline_strong, surface_subtle, surface_elevated);
    let (pinned_ais, pinned_total, model_notice) = {
        let app = view.read(pop_cx);
        (
            app.pinned_models_resolved(),
            app.pinned_ai_keys.len(),
            app.model_notice.clone(),
        )
    };
    let tint = |c: gpui::Rgba, a: f32| gpui::Rgba { alpha: a, ..c };
    let _ = &tint;
    let friendly_provider = |m: &ActiveModel| -> &'static str {
        match m.kind {
            AgentKind::ClaudeCode => "Claude",
            AgentKind::CodexCli => "ChatGPT / Codex",
            AgentKind::Antigravity => "Google Gemini",
            AgentKind::OpenCode => {
                if m.id.starts_with("github-copilot/") { "GitHub Copilot" }
                else if m.id.starts_with("openrouter/") { crate::i18n::t("OpenRouter (free)", "OpenRouter (gratis)") }
                else { crate::i18n::t("Free AI", "IA gratis") }
            }
        }
    };
                let cur_brand_hint = format!("{} {}", cur_m.id, cur_m.label);
                let cur_brand = crate::usage_ring::brand_accent_for_model(
                    cur_m.kind,
                    &cur_brand_hint,
                    is_dark,
                );
                let cur_rem = if auto_mode {
                    None
                } else {
                    AgentCockpitApp::model_remaining_pct(&telemetry_snap, cur_m.kind, &cur_m.id)
                };
                let hero_title = if auto_mode {
                    crate::i18n::t("Automatic", "Automático").to_string()
                } else {
                    compact_model_label(cur_m.kind, &cur_m.label)
                };
                let hero_sub = if auto_mode {
                    match &auto_preview {
                        Some((_, _, lbl)) => {
                            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                format!("Will use {lbl} · auto subagents")
                            } else {
                                format!("Usará {lbl} · subagentes auto")
                            }
                        }
                        None => crate::i18n::t(
                            "Picks the best AI and subagents for you",
                            "Elige la mejor IA y subagentes por ti",
                        )
                        .into(),
                    }
                } else {
                    friendly_provider(&cur_m).to_string()
                };

                let pace_steps: [(&'static str, &'static str); 3] = [
                    (
                        crate::i18n::t("Fast", "Rápido"),
                        crate::i18n::t(
                            "Direct, speedy answers for simple questions",
                            "Respuestas directas y veloces para preguntas simples",
                        ),
                    ),
                    (
                        crate::i18n::t("Balanced", "Equilibrado"),
                        crate::i18n::t(
                            "The best balance between speed and quality",
                            "El mejor balance entre velocidad y calidad",
                        ),
                    ),
                    (
                        crate::i18n::t("Deep", "Profundo"),
                        crate::i18n::t(
                            "Thinks deeply about hard tasks",
                            "Piensa a fondo en tareas difíciles",
                        ),
                    ),
                ];
                let fill_frac = ((pace_ix + 1) as f32 / 3.0).clamp(0.0, 1.0);
                let pal = crate::theme::current_palette();
                let primary = pop_cx.theme().primary;
                let fill_bg = gpui::Hsla {
                    alpha: if pal.high_contrast {
                        if pace_ix == 0 { 0.24 } else { 0.36 }
                    } else if pace_ix == 0 {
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

                let v_pinned = view.clone();
                v_flex()
                    .id("simple-stage1-scroll")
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
                            "simple-stage1-pinned-ai",
                            "simple-stage1-unpin-ai",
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
                        h_flex()
                            .id("simple-model-stage-drilldown")
                            .w_full()
                            .px_2()
                            .py_1p5()
                            .rounded(crate::theme::radius::control())
                            .items_center()
                            .justify_between()
                            .gap_2p5()
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .tooltip(|w, cx| {
                                make_wrapped_tooltip(
                                    crate::i18n::t("Choose among your connected AIs", "Elegir entre tus IAs conectadas").into(),
                                    w,
                                    cx,
                                )
                            })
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
                                            .child(if auto_mode {
                                                if let Some((ak, aid, albl)) = &auto_preview {
                                                    let ahint = format!("{aid} {albl}");
                                                    let acol = crate::usage_ring::brand_accent_for_model(
                                                        *ak,
                                                        &ahint,
                                                        is_dark,
                                                    );
                                                    crate::usage_ring::provider_mark_for_model(
                                                        *ak,
                                                        &ahint,
                                                        acol,
                                                        21.,
                                                    )
                                                } else {
                                                    Icon::new(LucideIconName::Sparkles)
                                                        .size(ui_px(18.))
                                                        .text_color(free_col)
                                                        .into_any_element()
                                                }
                                            } else {
                                                crate::usage_ring::provider_mark_for_model(
                                                    cur_m.kind,
                                                    &cur_brand_hint,
                                                    cur_brand,
                                                    22.,
                                                )
                                                .into_any_element()
                                            }),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(ui_px(1.))
                                            .child(
                                                div()
                                                    .text_size(ui_px(13.))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .truncate()
                                                    .child(hero_title),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.5))
                                                    .text_color(muted)
                                                    .truncate()
                                                    .child(hero_sub),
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
                    .when(auto_mode || !cur_m.efforts.is_empty(), |col| col.child(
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
                                    .child(
                                        div()
                                            .text_size(ui_px(10.))
                                            .text_color(muted)
                                            .child(pace_steps[pace_ix].0),
                                    ),
                            )
                            .child(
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
                                                    .children(pace_steps.into_iter().enumerate().map(|(s_ix, (lbl, tip))| {
                                                        let is_cur = s_ix == pace_ix;
                                                        let is_filled = s_ix < pace_ix;
                                                        let vs_down = view.clone();
                                                        let vs_drag = view.clone();
                                                        div()
                                                            .id(("simple-pace-stop", s_ix))
                                                            .flex_1()
                                                            .h_full()
                                                            .rounded_full()
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .when(!is_cur, |seg| seg.hover(move |s| s.bg(hover_bg)))
                                                            .tooltip(move |w, cx| {
                                                                make_wrapped_tooltip(format!("{lbl} — {tip}"), w, cx)
                                                            })
                                                            .on_mouse_down(MouseButton::Left, pop_cx.listener(move |_, _, _, cx| {
                                                                cx.stop_propagation();
                                                                vs_down.update(cx, |this, cx| {
                                                                    if this.simple_pace_index() != s_ix {
                                                                        this.set_simple_pace(s_ix);
                                                                        cx.notify();
                                                                    }
                                                                });
                                                            }))
                                                            .on_mouse_move(pop_cx.listener(move |_, ev: &gpui::MouseMoveEvent, _, cx| {
                                                                if ev.pressed_button == Some(MouseButton::Left) {
                                                                    vs_drag.update(cx, |this, cx| {
                                                                        if this.simple_pace_index() != s_ix {
                                                                            this.set_simple_pace(s_ix);
                                                                            cx.notify();
                                                                        }
                                                                    });
                                                                }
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
                    ))
                    .when(!auto_mode && cur_m.efforts.is_empty(), |col| col.child(
                        div().px_2().py_1p5().text_size(ui_px(10.5)).text_color(muted)
                            .child(crate::i18n::t("Fixed effort", "Esfuerzo fijo")),
                    ))
                    .child(coordinator_toggle(view, pop_cx))
                    .into_any_element()
}
