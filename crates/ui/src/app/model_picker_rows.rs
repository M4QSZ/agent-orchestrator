//! Filas y grupos de modelos con cuotas, insignias y hover cards en el selector avanzado.

use crate::readability::ui_px;
use super::*;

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
    let _ = ctx.model_tips;
    let m_for_card = m.clone();
    let compatible_effort = ctx.view.read(pop_cx).current_effort()
        .filter(|e| m.efforts.iter().any(|s| s.as_str() == *e));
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
                }),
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
