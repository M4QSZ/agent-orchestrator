//! Filas y grupos de modelos con cuotas, insignias y hover cards en el selector avanzado.

use crate::readability::ui_px;
use super::*;

pub(in crate::app) fn render_model_notice_pill(
    notice: String,
    is_dark: bool,
    hairline: gpui::Rgba,
    fg: gpui::Hsla,
) -> gpui::AnyElement {
    h_flex()
        .w_full()
        .px_2()
        .py_1()
        .gap_1p5()
        .rounded(crate::theme::radius::control())
        .bg(if is_dark { rgba(0xf59e0b1a) } else { rgba(0xf59e0b1c) })
        .border_1()
        .border_color(hairline)
        .items_center()
        .child(
            Icon::new(LucideIconName::TriangleAlert)
                .size(ui_px(11.5))
                .text_color(crate::theme::current_palette().warn),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(ui_px(10.5))
                .line_height(ui_px(14.))
                .text_color(fg)
                .child(notice),
        )
        .into_any_element()
}

pub(in crate::app) fn render_pin_toggle_button<V: 'static>(
    view: Entity<AgentCockpitApp>,
    id_prefix: &'static str,
    ix: usize,
    model: ActiveModel,
    is_pinned: bool,
    pinned_count: usize,
    is_dark: bool,
    muted: gpui::Hsla,
    fg: gpui::Hsla,
    hover_bg: gpui::Rgba,
    pop_cx: &Context<V>,
) -> impl IntoElement + use<V> {
    let pal = crate::theme::current_palette();
    let primary = pop_cx.theme().primary;
    let limit = orchestrator_runtime::pinned_ais::FAVORITE_AI_PIN_LIMIT;
    let tip: String = if is_pinned {
        crate::i18n::t("Unpin favorite AI", "Quitar de favoritas").to_string()
    } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
        format!("Pin favorite AI ({pinned_count}/{limit})")
    } else {
        format!("Fijar IA favorita ({pinned_count}/{limit})")
    };
    let aria = tip.clone();
    let bg_col = if is_pinned {
        gpui::Hsla {
            alpha: if pal.high_contrast {
                0.24
            } else if is_dark {
                0.18
            } else {
                0.14
            },
            ..primary
        }
    } else {
        gpui::Hsla {
            alpha: 0.0,
            ..primary
        }
    };
    let border_col = if is_pinned && pal.high_contrast {
        gpui::Hsla {
            alpha: 0.85,
            ..primary
        }
    } else {
        gpui::Hsla {
            alpha: 0.0,
            ..primary
        }
    };
    let icon_col = if is_pinned {
        primary
    } else if pal.high_contrast {
        muted
    } else {
        gpui::Hsla {
            alpha: 0.52,
            ..muted
        }
    };
    cockpit_button::keyboard_button(div().id((id_prefix, ix)), aria)
        .aria_toggled(is_pinned.into())
        .flex_shrink_0()
        .min_w(ui_px(24.))
        .min_h(ui_px(24.))
        .size(ui_px(24.))
        .rounded_full()
        .border_1()
        .border_color(border_col)
        .bg(bg_col)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(icon_col)
        .hover(move |s| {
            s.bg(hover_bg)
                .text_color(if is_pinned { primary } else { fg })
        })
        .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(pop_cx.listener(move |_, _, _, cx| {
            cx.stop_propagation();
            view.update(cx, |this, cx| {
                let _ = this.toggle_pinned_model(&model, cx);
            });
            cx.notify();
        }))
        .child(Icon::new(LucideIconName::Pin).size(ui_px(11.5)))
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn render_pinned_ais_section<V: 'static>(
    view: Entity<AgentCockpitApp>,
    pinned: Vec<(usize, ActiveModel)>,
    pinned_total: usize,
    selected_ix: Option<usize>,
    auto_mode: bool,
    chip_id_prefix: &'static str,
    unpin_id_prefix: &'static str,
    is_dark: bool,
    muted: gpui::Hsla,
    fg: gpui::Hsla,
    hairline: gpui::Rgba,
    hover_bg: gpui::Rgba,
    dismiss: fn(&mut V, &mut Window, &mut Context<V>),
    pop_cx: &Context<V>,
) -> gpui::AnyElement {
    let pal = crate::theme::current_palette();
    let primary = pop_cx.theme().primary;
    let limit = orchestrator_runtime::pinned_ais::FAVORITE_AI_PIN_LIMIT;
    let header_title = if crate::i18n::current() == crate::i18n::UiLanguage::En {
        format!("Pinned AIs · {pinned_total}/{limit}")
    } else {
        format!("IAs favoritas · {pinned_total}/{limit}")
    };
    let sel_bg = gpui::Hsla {
        alpha: if pal.high_contrast {
            0.24
        } else if is_dark {
            0.16
        } else {
            0.12
        },
        ..primary
    };
    let sel_border = gpui::Hsla {
        alpha: if pal.high_contrast { 0.85 } else { 0.36 },
        ..primary
    };
    let pill_bg = pal.pill_bg;

    v_flex()
        .w_full()
        .pb_1p5()
        .border_b_1()
        .border_color(hairline)
        .gap_1()
        .child(
            h_flex()
                .w_full()
                .px_2()
                .pt_0p5()
                .items_center()
                .gap_1p5()
                .child(
                    Icon::new(LucideIconName::Pin)
                        .size(ui_px(10.5))
                        .text_color(primary),
                )
                .child(
                    div()
                        .text_size(ui_px(10.))
                        .line_height(ui_px(13.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(muted)
                        .child(header_title),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .px_1()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .children(pinned.into_iter().map(|(ix, m)| {
                    let is_sel = !auto_mode && Some(ix) == selected_ix;
                    let brand_hint = format!("{} {}", m.id, m.label);
                    let brand_color =
                        crate::usage_ring::brand_accent_for_model(m.kind, &brand_hint, is_dark);
                    let short_lbl = compact_model_label(m.kind, &m.label);
                    let chip_tip = if crate::i18n::current() == crate::i18n::UiLanguage::En {
                        format!(
                            "{} · {}\nClick to switch immediately",
                            m.label,
                            m.kind.display_name()
                        )
                    } else {
                        format!(
                            "{} · {}\nClic para cambiar al instante",
                            m.label,
                            m.kind.display_name()
                        )
                    };
                    let unpin_tip: String =
                        crate::i18n::t("Unpin favorite AI", "Quitar de favoritas").to_string();
                    let unpin_aria = format!("{unpin_tip}: {}", m.label);
                    let v_pick = view.clone();
                    let v_unpin = view.clone();
                    let m_unpin = m.clone();

                    h_flex()
                        .id((chip_id_prefix, ix))
                        .min_h(ui_px(26.))
                        .pl_2()
                        .pr_1()
                        .py(ui_px(2.))
                        .rounded_full()
                        .border_1()
                        .border_color(if is_sel {
                            sel_border
                        } else {
                            gpui::rgb_to_hsla(hairline)
                        })
                        .bg(if is_sel {
                            sel_bg
                        } else {
                            gpui::rgb_to_hsla(pill_bg)
                        })
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .when(!is_sel, |d| d.hover(move |s| s.bg(hover_bg)))
                        .tooltip(move |w, cx| make_wrapped_tooltip(chip_tip.clone(), w, cx))
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            v_pick.update(cx, |this, cx| {
                                this.select_pinned_model(ix, cx);
                            });
                            dismiss(pop, window, cx);
                        }))
                        .child(crate::usage_ring::provider_mark_for_model(
                            m.kind,
                            &brand_hint,
                            brand_color,
                            12.5,
                        ))
                        .child(
                            div()
                                .max_w(ui_px(108.))
                                .text_size(ui_px(11.))
                                .line_height(ui_px(14.))
                                .font_weight(if is_sel {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::MEDIUM
                                })
                                .text_color(fg)
                                .truncate()
                                .child(short_lbl),
                        )
                        .when(is_sel, |chip| {
                            chip.child(
                                Icon::new(LucideIconName::Check)
                                    .size(ui_px(11.))
                                    .text_color(primary),
                            )
                        })
                        .child(
                            cockpit_button::keyboard_button(
                                div().id((unpin_id_prefix, ix)),
                                unpin_aria,
                            )
                            .flex_shrink_0()
                            .min_w(ui_px(18.))
                            .min_h(ui_px(18.))
                            .size(ui_px(18.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(muted)
                            .hover(move |s| s.bg(hover_bg).text_color(fg))
                            .tooltip(move |w, cx| make_wrapped_tooltip(unpin_tip.clone(), w, cx))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(pop_cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                v_unpin.update(cx, |this, cx| {
                                    let _ = this.toggle_pinned_model(&m_unpin, cx);
                                });
                                cx.notify();
                            }))
                            .child(Icon::new(LucideIconName::Close).size(ui_px(9.5))),
                        )
                })),
        )
        .into_any_element()
}

pub(in crate::app) struct ModelColCtx<'a, V: 'static> {
    pub(in crate::app) view: &'a Entity<AgentCockpitApp>,
    pub(in crate::app) selected_ix: Option<usize>,
    pub(in crate::app) auto_mode: bool,
    pub(in crate::app) model_tips: &'a [String],
    pub(in crate::app) telemetry_snap: &'a [Option<accounts::AccountTelemetry>; 4],
    pub(in crate::app) is_dark: bool,
    pub(in crate::app) muted: gpui::Hsla,
    pub(in crate::app) fg: gpui::Hsla,
    pub(in crate::app) hairline: gpui::Rgba,
    pub(in crate::app) hairline_strong: gpui::Rgba,
    pub(in crate::app) surface_subtle: gpui::Rgba,
    pub(in crate::app) surface_elevated: gpui::Rgba,
    pub(in crate::app) hover_bg: gpui::Rgba,
    pub(in crate::app) rail_bg: gpui::Rgba,
    pub(in crate::app) dismiss: fn(&mut V, &mut Window, &mut Context<V>),
}

pub(in crate::app) fn render_model_picker_row<V: 'static>(
    ctx: &ModelColCtx<'_, V>,
    ix: usize,
    m: ActiveModel,
    group_rem: Option<f32>,
    id_prefix: &'static str,
    pop_cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let selected_ix = ctx.selected_ix;
    let auto_mode = ctx.auto_mode;
    let is_dark = ctx.is_dark;
    let muted = ctx.muted;
    let fg = ctx.fg;
    let hover_bg = ctx.hover_bg;
    let dismiss = ctx.dismiss;
    let pal = crate::theme::current_palette();
    let primary = pop_cx.theme().primary;
    let sel_bg = gpui::Hsla {
        alpha: if pal.high_contrast { 0.22 } else if is_dark { 0.13 } else { 0.10 },
        ..primary
    };
    let sel_border = gpui::Hsla {
        alpha: if pal.high_contrast { 0.85 } else { 0.0 },
        ..primary
    };
    let transparent = gpui::Hsla { alpha: 0.0, ..primary };

    let is_sel = !auto_mode && Some(ix) == selected_ix;
    let v = (*ctx.view).clone();
    let v_pin = (*ctx.view).clone();
    let _ = ctx.model_tips;
    let m_for_card = m.clone();
    let m_for_pin = m.clone();
    let (compatible_effort, is_pinned, pinned_count) = {
        let app = ctx.view.read(pop_cx);
        let eff = app
            .current_effort()
            .filter(|e| m.efforts.iter().any(|s| s.as_str() == *e));
        (eff, app.is_model_pinned(&m), app.pinned_ai_keys.len())
    };
    let pin_id_prefix = if id_prefix == "pick-model-cur" {
        "pin-model-cur"
    } else {
        "pin-model-row"
    };
    let tel_for_card = ctx.telemetry_snap[kind_slot(m.kind)].clone().unwrap_or_default();
    let is_free = router::classify_cost_tier(m.kind, &m.id, m.is_free_hint)
        == router::CostTier::Free;
    let (tier_txt, specialty_line, _) =
        model_specialty_profile(m.kind, &m.id, &m.label, m.is_free_hint);
    let (tier_fg, _) = tier_badge_colors(tier_txt, is_dark);
    let is_top_tier = matches!(tier_txt, "S+" | "S");
    let tier_color: gpui::Hsla = if pal.high_contrast {
        if is_top_tier { gpui::rgb_to_hsla(tier_fg) } else { fg }
    } else if is_top_tier {
        gpui::Hsla { alpha: 0.90, ..gpui::rgb_to_hsla(tier_fg) }
    } else {
        gpui::Hsla { alpha: 0.62, ..muted }
    };
    let brand_hint = format!("{} {}", m.id, m.label);
    let brand_color =
        crate::usage_ring::brand_accent_for_model(m.kind, &brand_hint, is_dark);
    let rem_pct = AgentCockpitApp::model_remaining_pct(ctx.telemetry_snap, m.kind, &m.id);
    // Only show per-row % if a model is critically low (<35%) and differs from the group header quota
    let distinct_rem = rem_pct.filter(|r| {
        *r < 35.
            && group_rem
                .map(|g| (g - *r).abs() >= 1.0)
                .unwrap_or(true)
    });
    let free_col = pal.ok;
    let free_bg = crate::theme::rgba_with_alpha(
        pal.ok_hex,
        if pal.high_contrast { 0.22 } else { 0.13 },
    );

    h_flex()
        .id((id_prefix, ix))
        .w_full()
        .px_2()
        .py(ui_px(5.5))
        .rounded(crate::theme::radius::control())
        .border_1()
        .border_color(if is_sel { sel_border } else { transparent })
        .bg(if is_sel { sel_bg } else { transparent })
        .items_center()
        .justify_between()
        .gap_2()
        .cursor_pointer()
        .tooltip(move |w, cx| make_model_hover_card(m_for_card.clone(), tel_for_card.clone(), w, cx))
        .when(!is_sel, |d| d.hover(move |s| s.bg(hover_bg)))
        .on_click(pop_cx.listener(move |pop, _, window, cx| {
            v.update(cx, |this, cx| {
                this.model_picker_browse = false;
                this.set_model_selection(Some(ix), false, compatible_effort);
                cx.notify();
            });
            dismiss(pop, window, cx);
        }))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_2()
                .when(is_sel, |row| {
                    row.child(
                        div()
                            .flex_shrink_0()
                            .w(ui_px(3.))
                            .h(ui_px(16.))
                            .rounded_full()
                            .bg(primary),
                    )
                })
                .child(
                    div()
                        .flex_shrink_0()
                        .size(ui_px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(crate::usage_ring::provider_mark_for_model(
                            m.kind,
                            &brand_hint,
                            brand_color,
                            16.,
                        )),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(ui_px(1.))
                        .child(
                            div()
                                .text_size(ui_px(12.))
                                .line_height(ui_px(16.))
                                .font_weight(if is_sel {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::MEDIUM
                                })
                                .text_color(fg)
                                .truncate()
                                .child(m.label),
                        )
                        .child(
                            div()
                                .text_size(ui_px(10.))
                                .line_height(ui_px(13.5))
                                .text_color(if pal.high_contrast {
                                    muted
                                } else {
                                    gpui::Hsla { alpha: 0.78, ..muted }
                                })
                                .truncate()
                                .child(specialty_line),
                        ),
                ),
        )
        .child(
            h_flex()
                .flex_shrink_0()
                .items_center()
                .gap_1p5()
                .when(is_free, |row| {
                    row.child(
                        div()
                            .px_1p5()
                            .py(ui_px(1.))
                            .rounded_full()
                            .bg(free_bg)
                            .when(pal.high_contrast, |b| b.border_1().border_color(pal.border))
                            .text_size(ui_px(9.))
                            .line_height(ui_px(12.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(free_col)
                            .child("$0"),
                    )
                })
                .when_some(distinct_rem, |row, rem| {
                    row.child(
                        div()
                            .font_family(crate::theme::MONO_FONT)
                            .text_size(ui_px(9.5))
                            .line_height(ui_px(13.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(crate::usage_ring::remaining_color(rem))
                            .child(format!("{rem:.0}%")),
                    )
                })
                .child(
                    div()
                        .font_family(crate::theme::MONO_FONT)
                        .text_size(ui_px(9.5))
                        .line_height(ui_px(13.))
                        .font_weight(if is_top_tier {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(tier_color)
                        .child(tier_txt),
                )
                .when(is_sel, |row| {
                    row.child(
                        Icon::new(LucideIconName::Check)
                            .size(ui_px(13.))
                            .text_color(primary),
                    )
                })
                .child(render_pin_toggle_button(
                    v_pin,
                    pin_id_prefix,
                    ix,
                    m_for_pin,
                    is_pinned,
                    pinned_count,
                    is_dark,
                    muted,
                    fg,
                    hover_bg,
                    pop_cx,
                )),
        )
}

pub(in crate::app) fn render_model_picker_col<V: 'static>(
    ctx: &ModelColCtx<'_, V>,
    heading: &'static str,
    _subtitle: &'static str,
    icon_slug: &'static str,
    brand_color: gpui::Rgba,
    items: Vec<(usize, ActiveModel)>,
    pop_cx: &mut Context<V>,
) -> impl IntoElement {
    let muted = ctx.muted;
    let rail_bg = ctx.rail_bg;
    let _ = (ctx.hairline, ctx.hairline_strong, ctx.surface_subtle, ctx.surface_elevated);
    let count_in_group = items.len();
    let measured: Vec<f32> = items
        .iter()
        .filter_map(|(_, m)| AgentCockpitApp::model_remaining_pct(ctx.telemetry_snap, m.kind, &m.id))
        .collect();
    // Always show the group's primary/general quota in the header (dominant bucket, tie -> higher %).
    let group_rem: Option<f32> = if measured.is_empty() {
        None
    } else {
        let mut counts: std::collections::HashMap<i32, (usize, f32)> =
            std::collections::HashMap::new();
        for r in measured {
            let key = r.round() as i32;
            let entry = counts.entry(key).or_insert((0, r));
            entry.0 += 1;
        }
        counts
            .into_iter()
            .max_by_key(|(k, (cnt, _))| (*cnt, *k))
            .map(|(_, (_, r))| r)
    };
    v_flex()
        .w_full()
        .gap(ui_px(1.))
        .child(
            h_flex()
                .w_full()
                .px_2()
                .pt_2()
                .pb_0p5()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(crate::usage_ring::provider_mark_by_slug(
                            icon_slug,
                            brand_color,
                            11.5,
                        ))
                        .child(
                            div()
                                .text_size(ui_px(9.5))
                                .line_height(ui_px(13.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(muted)
                                .child(heading.to_uppercase()),
                        )
                        .child(
                            div()
                                .text_size(ui_px(9.))
                                .line_height(ui_px(13.))
                                .text_color(muted)
                                .opacity(0.55)
                                .child(format!("{count_in_group}")),
                        ),
                )
                .when_some(group_rem, |hdr, rem| {
                    let r_col = crate::usage_ring::remaining_color(rem);
                    hdr.child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .w(ui_px(26.))
                                    .h(ui_px(3.))
                                    .rounded_full()
                                    .bg(rail_bg)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative((rem / 100.).clamp(0., 1.)))
                                            .rounded_full()
                                            .bg(r_col),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(crate::theme::MONO_FONT)
                                    .text_size(ui_px(9.5))
                                    .line_height(ui_px(13.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(r_col)
                                    .child(format!("{rem:.0}%")),
                            ),
                    )
                }),
        )
        .children(
            items
                .into_iter()
                .map(|(ix, m)| render_model_picker_row(ctx, ix, m, group_rem, "pick-model", pop_cx)),
        )
}
