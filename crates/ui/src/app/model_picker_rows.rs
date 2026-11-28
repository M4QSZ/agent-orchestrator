//! Filas y grupos de modelos con cuotas, insignias y hover cards en el selector avanzado.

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

pub(in crate::app) fn render_model_picker_col<V: 'static>(
    ctx: &ModelColCtx<'_, V>,
    heading: &'static str,
    subtitle: &'static str,
    icon_slug: &'static str,
    brand_color: gpui::Rgba,
    items: Vec<(usize, ActiveModel)>,
    pop_cx: &mut Context<V>,
) -> impl IntoElement {
    let ModelColCtx {
        view,
        selected_ix,
        auto_mode,
        model_tips,
        telemetry_snap,
        is_dark,
        muted,
        fg,
        hairline,
        hairline_strong,
        surface_subtle,
        surface_elevated,
        hover_bg,
        rail_bg,
        dismiss,
    } = ctx;
    let selected_ix = *selected_ix;
    let auto_mode = *auto_mode;
    let is_dark = *is_dark;
    let muted = *muted;
    let fg = *fg;
    let hairline = *hairline;
    let hairline_strong = *hairline_strong;
    let surface_subtle = *surface_subtle;
    let surface_elevated = *surface_elevated;
    let hover_bg = *hover_bg;
    let rail_bg = *rail_bg;
    let dismiss = *dismiss;
    let _ = (hairline, surface_subtle);
    let tint = |c: gpui::Rgba, a: f32| gpui::Rgba { alpha: a, ..c };
                let render_model_btn = |ix: usize, m: ActiveModel, group_rem: Option<f32>| {
                    let is_sel = !auto_mode && Some(ix) == selected_ix;
                    let v = (*view).clone();
                    let _ = &model_tips;
                    let m_for_card = m.clone();
                    let tel_for_card = telemetry_snap[kind_slot(m.kind)].clone().unwrap_or_default();
                    let is_free = router::classify_cost_tier(m.kind, &m.id, m.is_free_hint)
                        == router::CostTier::Free;
                    let (tier_txt, specialty_line, _) =
                        model_specialty_profile(m.kind, &m.id, &m.label, m.is_free_hint);
                    let (tier_fg, _) = tier_badge_colors(tier_txt, is_dark);
                    let brand_hint = format!("{} {}", m.id, m.label);
                    let brand_color =
                        crate::usage_ring::brand_accent_for_model(m.kind, &brand_hint, is_dark);
                    let rem_pct = AgentCockpitApp::model_remaining_pct(&telemetry_snap, m.kind, &m.id);
                    // Only show per-row % if a model is critically low (<35%) and differs from the group header quota
                    let distinct_rem = rem_pct.filter(|r| {
                        *r < 35.
                            && group_rem
                                .map(|g| (g - *r).abs() >= 1.0)
                                .unwrap_or(true)
                    });
                    let free_col = if is_dark { rgb(0x4ade80) } else { rgb(0x15803d) };
                    h_flex()
                        .id(("pick-model", ix))
                        .w_full()
                        .px_2p5()
                        .py(px(6.5))
                        .rounded(px(9.))
                        .border_1()
                        .border_color(if is_sel {
                            hairline_strong
                        } else {
                            rgba(0x00000000)
                        })
                        .bg(if is_sel {
                            surface_elevated
                        } else {
                            rgba(0x00000000)
                        })
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .cursor_pointer()
                        .tooltip(move |w, cx| make_model_hover_card(m_for_card.clone(), tel_for_card.clone(), w, cx))
                        .when(!is_sel, |d| d.hover(move |s| s.bg(hover_bg)))
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            v.update(cx, |this, cx| {
                                this.model_picker_browse = false;
                                this.set_model_selection(Some(ix), false, None);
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
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .size(px(20.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(crate::usage_ring::provider_mark_for_model(
                                            m.kind,
                                            &brand_hint,
                                            brand_color,
                                            18.,
                                        )),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(1.))
                                        .child(
                                            div()
                                                .text_size(px(12.))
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
                                                .text_size(px(9.5))
                                                .text_color(muted)
                                                .truncate()
                                                .child(specialty_line),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(1.5))
                                        .rounded_full()
                                        .bg(tint(tier_fg, if is_dark { 0.11 } else { 0.08 }))
                                        .text_size(px(9.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(tier_fg)
                                        .child(tier_txt),
                                )
                                .when(is_free, |row| {
                                    row.child(
                                        div()
                                            .px_1p5()
                                            .py(px(1.5))
                                            .rounded_full()
                                            .bg(tint(free_col, 0.12))
                                            .text_size(px(9.))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(free_col)
                                            .child("$0"),
                                    )
                                })
                                .when_some(distinct_rem, |row, rem| {
                                    row.child(
                                        div()
                                            .text_size(px(9.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(crate::usage_ring::remaining_color(rem))
                                            .child(format!("{rem:.0}%")),
                                    )
                                })
                                .when(is_sel, |row| {
                                    row.child(
                                        Icon::new(LucideIconName::Check)
                                            .size(px(13.))
                                            .text_color(fg),
                                    )
                                }),
                        )
                };

                let render_col = |heading: &'static str,
                                  _subtitle: &'static str,
                                  icon_slug: &'static str,
                                  brand_color: gpui::Rgba,
                                  items: Vec<(usize, ActiveModel)>| {
                    let count_in_group = items.len();
                    let measured: Vec<f32> = items
                        .iter()
                        .filter_map(|(_, m)| AgentCockpitApp::model_remaining_pct(&telemetry_snap, m.kind, &m.id))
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
                        .gap_0p5()
                        .child(
                            h_flex()
                                .w_full()
                                .px_1p5()
                                .pt_1p5()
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
                                            12.5,
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(9.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(muted)
                                                .child(heading.to_uppercase()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(9.))
                                                .text_color(muted)
                                                .opacity(0.6)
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
                                                    .w(px(28.))
                                                    .h(px(3.5))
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
                                                    .text_size(px(9.5))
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
                                .map(|(ix, m)| render_model_btn(ix, m, group_rem)),
                        )
                };
    render_col(heading, subtitle, icon_slug, brand_color, items)
}
