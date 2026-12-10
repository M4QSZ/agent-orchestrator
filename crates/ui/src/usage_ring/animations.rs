//! Animaciones vectoriales GPU aisladas en vistas GPUI independientes y anillo de cuota.
//!
//! Cada animación (`orbital_arc` y `thinking_ripple`) vive dentro de un `Entity<IsolatedAnimView>`
//! retenido por `ElementId` con propiedades compartidas en `Rc<Cell<AnimSpec>>` (cero lectura de
//! entidad desde la vista padre):
//! - `window.request_animation_frame()` marca sucia **solo** la micro-vista de 14–16px, nunca
//!   `AgentCockpitApp`, evitando re-renderizar toda la app 60–144 veces/s.
//! - La fase usa reloj monotónico `Instant` continuo (cero salto/pausa al completar cada vuelta).
//! - Todos los trazos y ondas usan SVGs cacheados en atlas + matrices GPU (`Transformation::rotate`
//!   y `Transformation::scale`), eliminando el salto entero de píxeles y el pase MSAA por frame.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Element, ElementId, Entity,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels,
    Render, Styled, Transformation, Window, div, percentage, px, rgba, size as gpui_size, svg,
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
    tick_scheduled: bool,
}

impl Render for IsolatedAnimView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paused = !window.is_window_active()
            || cx.reduce_motion()
            || crate::tray::is_hidden_in_tray();
        let elapsed_secs = if paused {
            0.0
        } else {
            // Cap micro-animations to ~12 FPS (84ms) and pause completely when unfocused/tray
            // so macOS CAMetalLayer + Liquid Glass don't burn battery compositing full windows.
            if !self.tick_scheduled {
                self.tick_scheduled = true;
                cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(84))
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        this.tick_scheduled = false;
                        if !crate::tray::is_hidden_in_tray() {
                            cx.notify();
                        }
                    });
                })
                .detach();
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
                    .size(px(size))
                    .child(
                        div().absolute().inset_0().child(
                            svg()
                                .size(px(size))
                                .data(crate::assets::ORBITAL_TRACK_SVG)
                                .text_color(track),
                        ),
                    )
                    .child(
                        div().absolute().inset_0().child(
                            svg()
                                .size(px(size))
                                .data(crate::assets::ORBITAL_ARC_SVG)
                                .text_color(color)
                                .with_transformation(Transformation::rotate(percentage(phase))),
                        ),
                    )
                    .into_any_element()
            }
            AnimKind::ThinkingRipple { color } => {
                let size = 16.0_f32;
                let phase = ((elapsed_secs / 1.75) % 1.0) as f32;
                let breath = 0.5 + 0.5 * (phase * std::f32::consts::TAU).sin();
                let core_scale = 0.88 + 0.22 * breath;
                let core_alpha = 0.62 + 0.38 * breath;

                div()
                    .relative()
                    .flex_shrink_0()
                    .size(px(size))
                    .children([0.0_f32, 0.5_f32].into_iter().map(move |offset| {
                        let t = (phase + offset) % 1.0;
                        // Expansión continua subpíxel en GPU (sin redondeo entero de layout).
                        let ease = 1.0 - (1.0 - t) * (1.0 - t);
                        let scale = 0.28 + 0.72 * ease;
                        // Envolvente suave: nace sin "pop" en t=0 y se disuelve limpio en t=1.
                        let fade_in = (t * 4.0).min(1.0);
                        let fade_out = (1.0 - t) * (1.0 - t);
                        let alpha = fade_in * fade_out * 0.78;
                        let ring_col = Hsla {
                            alpha: color.alpha * alpha,
                            ..color
                        };
                        div().absolute().inset_0().child(
                            svg()
                                .size(px(size))
                                .data(crate::assets::THINKING_RING_SVG)
                                .text_color(ring_col)
                                .with_transformation(Transformation::scale(gpui_size(
                                    scale, scale,
                                ))),
                        )
                    }))
                    .child(
                        div().absolute().inset_0().child(
                            svg()
                                .size(px(size))
                                .data(crate::assets::THINKING_DOT_SVG)
                                .text_color(Hsla {
                                    alpha: color.alpha * core_alpha,
                                    ..color
                                })
                                .with_transformation(Transformation::scale(gpui_size(
                                    core_scale, core_scale,
                                ))),
                        ),
                    )
                    .into_any_element()
            }
            AnimKind::SidebarEqBars { color } => {
                let delta = ((elapsed_secs / 1.2) % 1.0) as f32;
                div()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .h(px(12.))
                    .items_center()
                    .gap(px(1.5))
                    .children([0usize, 1, 2].into_iter().map(move |b_ix| {
                        let wave = if paused {
                            [0.45_f32, 0.85, 0.60][b_ix]
                        } else {
                            let t = (delta + b_ix as f32 * 0.33) * std::f32::consts::TAU;
                            0.5 + 0.5 * t.sin()
                        };
                        div()
                            .w(px(2.))
                            .h(px(3.5 + 7.5 * wave))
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
                    let entity = cx.new(|_| IsolatedAnimView {
                        spec: shared_for_view,
                        tick_scheduled: false,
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
