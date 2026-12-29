//! Interactive circular pet nest rendered in the assistant chat header and
//! empty welcome hero (launch leap, vacant nest, beckoning return, arrival bounce).

use super::art;
use super::portal::{self, NEST_ARRIVE_MS, NEST_LAUNCH_MS, NestPhase};
use crate::app::make_wrapped_tooltip;
use crate::readability::ui_px;
use gpui::*;
use gpui_kit::{assets::IconName, component::Icon};
use std::f32::consts::PI;
use std::time::Duration;

pub(in crate::app) struct NestRenderConfig<'a> {
    pub id: &'static str,
    pub profile_id: u64,
    pub pet_id: &'a str,
    pub pet_pose: Option<&'static str>,
    pub monochrome: bool,
    pub side: f32,
    pub halo_outer: f32,
    pub halo_inner: f32,
    pub primary: Hsla,
    pub secondary: Hsla,
    pub is_dark: bool,
    pub is_out: bool,
    pub pet_tip: &'static str,
}

/// Renders the circular pet nest: live pet when docked, hop-out animation on launch,
/// clean vacant perch while on screen, beckoning pulse on return, and springy landing bounce.
pub(in crate::app) fn render_pet_nest(
    cfg: NestRenderConfig<'_>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let profile_id = cfg.profile_id;
    let phase = portal::nest_phase(profile_id, cfg.is_out, cx.reduce_motion(), cx);
    let vacant = matches!(phase, NestPhase::Out | NestPhase::Returning(_));
    let outer_bg = if vacant {
        cfg.primary.opacity(if cfg.is_dark { 0.08 } else { 0.06 })
    } else {
        cfg.primary.opacity(if cfg.is_dark { 0.12 } else { 0.11 })
    };
    let outer_border = if vacant {
        cfg.primary.opacity(if cfg.is_dark { 0.44 } else { 0.36 })
    } else {
        cfg.primary.opacity(if cfg.is_dark { 0.24 } else { 0.20 })
    };
    let hover_bg = cfg.primary.opacity(if cfg.is_dark { 0.20 } else { 0.16 });
    let hover_border = cfg.primary.opacity(0.68);
    let inner_bg = cfg.secondary.opacity(if vacant {
        if cfg.is_dark { 0.06 } else { 0.05 }
    } else if cfg.is_dark {
        0.14
    } else {
        0.13
    });

    let tracker = canvas(
        |_, _, _| (),
        move |bounds, _, w, cx| {
            portal::record_nest(profile_id, w.window_handle(), bounds, cx);
        },
    )
    .absolute()
    .inset_0();

    let inner_content: AnyElement = match phase {
        NestPhase::Docked => art::tracking_with_pose(cfg.pet_id, cfg.pet_pose, cfg.monochrome, cfg.side),
        NestPhase::Launching(seq) => {
            let pet_el = art::tracking_with_pose(cfg.pet_id, Some("hop-sync"), cfg.monochrome, cfg.side);
            let ring_col = cfg.primary;
            let outer_sz = cfg.halo_inner;
            div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_full()
                        .border_2()
                        .border_color(ring_col)
                        .with_animation(
                            ("pet-nest-launch-ring", seq),
                            Animation::new(Duration::from_millis(NEST_LAUNCH_MS)),
                            move |el, t| {
                                let grow = ui_px(t * 14.0);
                                el.opacity((1.0 - t).powi(2) * 0.75)
                                    .size(ui_px(outer_sz) + grow)
                                    .ml(-grow * 0.5)
                                    .mt(-grow * 0.5)
                            },
                        ),
                )
                .child(
                    div()
                        .child(pet_el)
                        .with_animation(
                            ("pet-nest-launch-pet", seq),
                            Animation::new(Duration::from_millis(NEST_LAUNCH_MS)),
                            |el, t| {
                                let (y, alpha) = if t < 0.22 {
                                    let p = t / 0.22;
                                    (4.5 * (p * PI).sin(), 1.0)
                                } else {
                                    let p = (t - 0.22) / 0.78;
                                    let ease = 1.0 - (1.0 - p).powi(3);
                                    (-28.0 * ease, (1.0 - ease).clamp(0.0, 1.0))
                                };
                                el.relative().top(ui_px(y)).opacity(alpha)
                            },
                        ),
                )
                .into_any_element()
        }
        NestPhase::Out => {
            let icon_sz = (cfg.side * 0.30).clamp(16., 24.);
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(IconName::Monitor)
                        .size(ui_px(icon_sz))
                        .text_color(cfg.primary.opacity(0.72)),
                )
                .into_any_element()
        }
        NestPhase::Returning(seq) => {
            let icon_sz = (cfg.side * 0.30).clamp(16., 24.);
            let ring_col = cfg.primary;
            div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_full()
                        .border_2()
                        .border_color(ring_col)
                        .with_animation(
                            ("pet-nest-beckon", seq),
                            Animation::new(Duration::from_millis(420)).repeat(),
                            |el, t| el.opacity(0.25 + 0.55 * (t * PI).sin()),
                        ),
                )
                .child(
                    Icon::new(IconName::ArrowDown)
                        .size(ui_px(icon_sz))
                        .text_color(cfg.primary.opacity(0.90)),
                )
                .into_any_element()
        }
        NestPhase::Arriving(seq) => {
            let pet_el = art::tracking_with_pose(cfg.pet_id, Some("pet"), cfg.monochrome, cfg.side);
            let ring_col = cfg.primary;
            div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_full()
                        .border_2()
                        .border_color(ring_col)
                        .with_animation(
                            ("pet-nest-arrive-ring", seq),
                            Animation::new(Duration::from_millis(NEST_ARRIVE_MS)),
                            |el, t| el.opacity((1.0 - t).powi(2) * 0.65),
                        ),
                )
                .child(
                    div()
                        .child(pet_el)
                        .with_animation(
                            ("pet-nest-arrive-pet", seq),
                            Animation::new(Duration::from_millis(NEST_ARRIVE_MS)),
                            |el, t| {
                                let drop = -22.0 * (1.0 - t).powi(3)
                                    + 5.5 * (t * PI * 2.0).sin() * (1.0 - t);
                                let alpha = (t / 0.25).clamp(0.18, 1.0);
                                el.relative().top(ui_px(drop)).opacity(alpha)
                            },
                        ),
                )
                .into_any_element()
        }
    };

    div()
        .id(cfg.id)
        .relative()
        .cursor_pointer()
        .aria_label(cfg.pet_tip)
        .tooltip(move |window, cx| make_wrapped_tooltip(cfg.pet_tip.into(), window, cx))
        .on_click(on_click)
        .size(ui_px(cfg.halo_outer))
        .flex_shrink_0()
        .rounded_full()
        .bg(outer_bg)
        .border_1()
        .border_color(outer_border)
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .flex()
        .items_center()
        .justify_center()
        .child(tracker)
        .child(
            div()
                .relative()
                .size(ui_px(cfg.halo_inner))
                .rounded_full()
                .bg(inner_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(inner_content),
        )
}
