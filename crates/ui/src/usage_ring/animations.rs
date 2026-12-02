//! Animaciones vectoriales GPUI y anillo compacto de porcentaje restante.

use std::time::Duration;

use gpui::{Animation, AnimationExt as _, IntoElement, ParentElement, Styled, div, px, rgba};

use super::tooltip::remaining_color;

/// Arco orbital fino en rotación continua sobre una pista sutil (reemplaza spinners clásicos).
pub fn orbital_arc(
    id: impl Into<gpui::ElementId>,
    size: f32,
    color: gpui::Hsla,
    is_dark: bool,
) -> gpui::AnyElement {
    let track = if is_dark {
        rgba(0xffffff20)
    } else {
        rgba(0x00000018)
    };
    let stroke_w = (size * 0.135).clamp(1.4, 1.9);
    div()
        .flex_shrink_0()
        .size(px(size))
        .with_animation(
            id,
            Animation::new(Duration::from_millis(820))
                .repeat_synced()
                .with_max_fps(24.),
            move |container, delta| {
                let start_angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * delta;
                let sweep = std::f32::consts::TAU * 0.34;
                container.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let half = size * 0.5;
                            let radius = (half - stroke_w).max(1.5);
                            let mut track_path = gpui::PathBuilder::stroke(px(stroke_w));
                            for step in 0..=28 {
                                let a = std::f32::consts::TAU * step as f32 / 28.;
                                let pt = gpui::point(
                                    bounds.origin.x + px(half + radius * a.cos()),
                                    bounds.origin.y + px(half + radius * a.sin()),
                                );
                                if step == 0 {
                                    track_path.move_to(pt);
                                } else {
                                    track_path.line_to(pt);
                                }
                            }
                            if let Ok(built) = track_path.build() {
                                window.paint_path(built, track);
                            }
                            let mut arc_path = gpui::PathBuilder::stroke(px(stroke_w));
                            for step in 0..=16 {
                                let a = start_angle + sweep * step as f32 / 16.;
                                let pt = gpui::point(
                                    bounds.origin.x + px(half + radius * a.cos()),
                                    bounds.origin.y + px(half + radius * a.sin()),
                                );
                                if step == 0 {
                                    arc_path.move_to(pt);
                                } else {
                                    arc_path.line_to(pt);
                                }
                            }
                            if let Ok(built) = arc_path.build() {
                                window.paint_path(built, color);
                            }
                        },
                    )
                    .size_full(),
                )
            },
        )
        .into_any_element()
}

/// Animación concéntrica suave para el estado "Pensando…" del agente.
pub fn thinking_ripple(id_seed: usize, color: gpui::Hsla) -> gpui::AnyElement {
    let size = 16.0_f32;
    div()
        .relative()
        .flex_shrink_0()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .with_animation(
            ("think-rip", id_seed),
            Animation::new(Duration::from_millis(1800))
                .repeat_synced()
                .with_max_fps(14.),
            move |container, delta| {
                let wave = 0.5 + 0.5 * (delta * std::f32::consts::TAU).sin();
                container
                    .children([0usize, 1].into_iter().map(move |ring_ix| {
                        let t = (delta + ring_ix as f32 * 0.5) % 1.0;
                        let d = 4.5 + 11.0 * t;
                        let alpha = (1.0 - t) * (1.0 - t) * 0.72;
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(color)
                                    .size(px(d))
                                    .opacity(alpha),
                            )
                    }))
                    .child(
                        div()
                            .size(px(4.5))
                            .rounded_full()
                            .bg(color)
                            .opacity(0.55 + 0.45 * wave),
                    )
            },
        )
        .into_any_element()
}

/// Anillo circular compacto que representa el porcentaje de cuota restante (`0..=100`).
pub fn mini_ring(remaining_pct: Option<f32>, size: f32) -> gpui::Div {
    div().flex_shrink_0().size(px(size)).child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let half = size * 0.5;
                let radius = (half - 1.5).max(1.0);
                let pal = crate::theme::current_palette();
                let mut arcs: Vec<(f32, gpui::Rgba)> = vec![(1.0, pal.border)];
                if let Some(pct) = remaining_pct {
                    let clamped = pct.clamp(0., 100.);
                    let color = remaining_color(clamped);
                    if clamped > 0. {
                        arcs.push((clamped / 100., color));
                    }
                }
                for (fraction, ink) in arcs {
                    let mut path = gpui::PathBuilder::stroke(px(2.2));
                    for step in 0..=48 {
                        let angle = -std::f32::consts::FRAC_PI_2
                            + std::f32::consts::TAU * fraction * step as f32 / 48.;
                        let point = gpui::point(
                            bounds.origin.x + px(half + radius * angle.cos()),
                            bounds.origin.y + px(half + radius * angle.sin()),
                        );
                        if step == 0 {
                            path.move_to(point);
                        } else {
                            path.line_to(point);
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, ink);
                    }
                }
            },
        )
        .size_full(),
    )
}
