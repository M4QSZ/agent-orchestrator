//! Animaciones vectoriales GPU aisladas en vistas GPUI independientes y anillo de cuota.
//!
//! Cada animación (`orbital_arc` y `thinking_ripple`) vive dentro de un `Entity<IsolatedAnimView>`
//! retenido por `ElementId` con propiedades compartidas en `Rc<Cell<AnimSpec>>` (cero lectura de
//! entidad desde la vista padre):
//! - `window.request_animation_frame()` marca sucia **solo** la micro-vista de 14–16px, nunca
//!   `AgentCockpitApp`, evitando re-renderizar toda la app 60–144 veces/s.
//! - La fase usa reloj monotónico `Instant` continuo (cero salto/pausa al completar cada vuelta).
//! - El arco usa SVG y la onda usa círculos GPUI con un núcleo visible al reducir movimiento.

use crate::readability::ui_px;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, ColorExt as _, Context, Element, ElementId, Entity,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels,
    Render, Styled, Task, Transformation, Window, div, percentage, rgba, svg,
};

use super::tooltip::remaining_color;

fn anim_epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

#[derive(Clone, Copy, PartialEq)]
enum AnimKind {
    OrbitalArc { size: f32, color: Hsla, is_dark: bool },
    ThinkingRipple { color: Hsla },
    SidebarEqBars { color: Hsla },
}

struct IsolatedAnimView {
    spec: Rc<Cell<AnimKind>>,
    tick_task: Option<Task<()>>,
}

impl Render for IsolatedAnimView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paused = !window.is_window_active()
            || cx.reduce_motion()
            || crate::tray::is_hidden_in_tray();
        let elapsed_secs = if paused {
            self.tick_task = None;
            0.0
        } else {
            // Self-throttled spinner cadence (30 FPS across orbital/ripple/EQ) so high-refresh
            // 180/240Hz monitors stay native for interactive UI without full-window repaint storms.
            let interval_ms = match self.spec.get() {
                AnimKind::OrbitalArc { .. }
                | AnimKind::ThinkingRipple { .. }
                | AnimKind::SidebarEqBars { .. } => 33,
            };
            if self.tick_task.is_none() {
                self.tick_task = Some(cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(interval_ms))
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        this.tick_task = None;
                        cx.notify();
                    });
                }));
            }
            anim_epoch().elapsed().as_secs_f64()
        };

        match self.spec.get() {
            AnimKind::OrbitalArc {
                size,
                color,
                is_dark,
            } => {
                let track = if is_dark {
                    rgba(0xffffff22)
                } else {
                    rgba(0x0000001a)
                };
                let phase = ((elapsed_secs / 0.82) % 1.0) as f32;
                div()
                    .relative()
                    .flex_shrink_0()
                    .size(ui_px(size))
                    .child(
                        div().absolute().inset_0().child(
                            svg()
                                .size(ui_px(size))
                                .path("ui/orbital-track.svg")
                                .text_color(track),
                        ),
                    )
                    .child(
                        div().absolute().inset_0().child(
                            svg()
                                .size(ui_px(size))
                                .path("ui/orbital-arc.svg")
                                .text_color(color)
                                .with_transformation(Transformation::rotate(percentage(phase))),
                        ),
                    )
                    .into_any_element()
            }
            AnimKind::ThinkingRipple { color } => {
                let phase = (elapsed_secs / 1.4).fract() as f32;
                div()
                    .size(ui_px(16.))
                    .flex_shrink_0()
                    .flex()
                    .relative()
                    .items_center()
                    .justify_center()
                    .children([0.0, 0.5].into_iter().map(move |offset| {
                        let wave = (phase + offset).fract();
                        let diameter = 6.0 + 10.0 * wave;
                        let inset = ui_px((16.0 - diameter) / 2.0);
                        div()
                            .absolute()
                            .top(inset)
                            .left(inset)
                            .size(ui_px(diameter))
                            .rounded_full()
                            .border_1()
                            .border_color(color.opacity(1.0 - wave))
                    }))
                    .child(div().size(ui_px(5.)).rounded_full().bg(color))
                    .into_any_element()
            }
            AnimKind::SidebarEqBars { color } => {
                let delta = ((elapsed_secs / 1.2) % 1.0) as f32;
                div()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .h(ui_px(12.))
                    .items_center()
                    .gap(ui_px(1.5))
                    .children([0usize, 1, 2].into_iter().map(move |b_ix| {
                        let wave = if paused {
                            [0.45_f32, 0.85, 0.60][b_ix]
                        } else {
                            let t = (delta + b_ix as f32 * 0.33) * std::f32::consts::TAU;
                            0.5 + 0.5 * t.sin()
                        };
                        div()
                            .w(ui_px(2.))
                            .h(ui_px(3.5 + 7.5 * wave))
                            .rounded_full()
                            .bg(color)
                            .opacity(0.4 + 0.6 * wave)
                    }))
                    .into_any_element()
            }
        }
    }
}

struct IsolatedAnimSlot {
    entity: Entity<IsolatedAnimView>,
    spec: Rc<Cell<AnimKind>>,
}

struct IsolatedAnimElement {
    id: ElementId,
    spec: AnimKind,
}

impl IntoElement for IsolatedAnimElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for IsolatedAnimElement {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let spec = self.spec;
        window.with_element_state::<IsolatedAnimSlot, _>(global_id.unwrap(), |existing, window| {
            let slot = match existing {
                Some(slot) => {
                    // Actualiza props en memoria sin tocar la entidad GPUI -> cero dependencia
                    // de la vista padre sobre los frames del spinner.
                    slot.spec.set(spec);
                    slot
                }
                None => {
                    let shared = Rc::new(Cell::new(spec));
                    let shared_for_view = shared.clone();
                    let entity = cx.new(|cx| {
                        cx.observe_window_activation(window, |_, _, cx| cx.notify()).detach();
                        IsolatedAnimView {
                            spec: shared_for_view,
                            tick_task: None,
                        }
                    });
                    IsolatedAnimSlot {
                        entity,
                        spec: shared,
                    }
                }
            };
            let mut child = slot.entity.clone().into_any_element();
            let layout_id = child.request_layout(window, cx);
            ((layout_id, child), slot)
        })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        child: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        child: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        child.paint(window, cx);
    }
}

/// Arco orbital fino en rotación continua sobre una pista sutil (reemplaza spinners clásicos).
///
/// Corre en su propia micro-vista GPUI aislada para mantener 60–240 Hz constantes sin
/// re-renderizar `AgentCockpitApp` ni engancharse al completar cada vuelta.
pub fn orbital_arc(
    id: impl Into<ElementId>,
    size: f32,
    color: Hsla,
    is_dark: bool,
) -> AnyElement {
    IsolatedAnimElement {
        id: id.into(),
        spec: AnimKind::OrbitalArc {
            size,
            color,
            is_dark,
        },
    }
    .into_any_element()
}

/// Animación concéntrica suave en GPU para el estado "Pensando…" del agente.
pub fn thinking_ripple(id_seed: usize, color: Hsla) -> AnyElement {
    IsolatedAnimElement {
        id: ("think-rip", id_seed).into(),
        spec: AnimKind::ThinkingRipple { color },
    }
    .into_any_element()
}

/// Ecualizador de 3 barras aislado para hilos/carpetas en ejecución (pausa automáticamente sin foco).
pub fn sidebar_eq_bars(id: impl Into<ElementId>, color: Hsla) -> AnyElement {
    IsolatedAnimElement {
        id: id.into(),
        spec: AnimKind::SidebarEqBars { color },
    }
    .into_any_element()
}

/// Anillo circular compacto que representa el porcentaje de cuota restante (`0..=100`).
pub fn mini_ring(remaining_pct: Option<f32>, size: f32) -> gpui::Div {
    div().flex_shrink_0().size(ui_px(size)).child(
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
                    let mut path = gpui::PathBuilder::stroke(ui_px(2.2));
                    for step in 0..=48 {
                        let angle = -std::f32::consts::FRAC_PI_2
                            + std::f32::consts::TAU * fraction * step as f32 / 48.;
                        let point = gpui::point(
                            bounds.origin.x + ui_px(half + radius * angle.cos()),
                            bounds.origin.y + ui_px(half + radius * angle.sin()),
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

/// Indicador concéntrico de cuota (anillo exterior = ventana diaria / 5h, anillo interior = semanal 7d).
/// Si no existe ventana diaria/5h, renderiza únicamente el anillo semanal en el radio exterior.
pub fn quota_rings(
    daily_5h_remaining: Option<f32>,
    weekly_remaining: Option<f32>,
    size: f32,
) -> gpui::Div {
    div().flex_shrink_0().size(ui_px(size)).child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let pal = crate::theme::current_palette();
                let fg = pal.fg;
                let half = size * 0.5;
                let outer_stroke = (size * 0.135).clamp(2.2, 3.2);
                let outer_radius = (half - outer_stroke * 0.5 - 0.5).max(2.0);
                let inner_stroke = (size * 0.115).clamp(1.9, 2.7);
                let gap = (size * 0.085).max(1.4);
                let inner_radius = (outer_radius - outer_stroke * 0.5 - inner_stroke * 0.5 - gap).max(1.8);

                let paint_ring = |window: &mut Window,
                                  radius: f32,
                                  stroke: f32,
                                  pct: Option<f32>,
                                  track_alpha: f32,
                                  healthy_alpha: f32| {
                    let track_ink = gpui::Rgba { alpha: track_alpha, ..fg };
                    let mut layers: Vec<(f32, gpui::Rgba)> = vec![(1.0, track_ink)];
                    if let Some(rem) = pct {
                        let clamped = rem.clamp(0.0, 100.0);
                        if clamped > 0.0 {
                            let ink = if clamped < 15.0 {
                                pal.err
                            } else if clamped < 30.0 {
                                pal.warn
                            } else {
                                gpui::Rgba { alpha: healthy_alpha, ..fg }
                            };
                            layers.push((clamped / 100.0, ink));
                        }
                    }
                    const STEPS: usize = 64;
                    for (fraction, ink) in layers {
                        let mut path = gpui::PathBuilder::stroke(ui_px(stroke));
                        let segs = ((STEPS as f32 * fraction).ceil() as usize).max(2);
                        for step in 0..=segs {
                            let angle = -std::f32::consts::FRAC_PI_2
                                + std::f32::consts::TAU * fraction * step as f32 / segs as f32;
                            let point = gpui::point(
                                bounds.origin.x + ui_px(half + radius * angle.cos()),
                                bounds.origin.y + ui_px(half + radius * angle.sin()),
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
                };

                match (daily_5h_remaining, weekly_remaining) {
                    (Some(daily), Some(weekly)) => {
                        // Outer: 5h / daily quota (bright). Inner: weekly quota (softer concentric ring).
                        paint_ring(window, outer_radius, outer_stroke, Some(daily), 0.16, 0.94);
                        paint_ring(window, inner_radius, inner_stroke, Some(weekly), 0.12, 0.56);
                    }
                    (None, Some(weekly)) => {
                        // No daily/5h quota: display only the single weekly ring.
                        paint_ring(window, outer_radius, outer_stroke, Some(weekly), 0.16, 0.92);
                    }
                    (Some(daily), None) => {
                        paint_ring(window, outer_radius, outer_stroke, Some(daily), 0.16, 0.94);
                    }
                    (None, None) => {
                        paint_ring(window, outer_radius, outer_stroke, None, 0.22, 0.92);
                    }
                }
            },
        )
        .size_full(),
    )
}
