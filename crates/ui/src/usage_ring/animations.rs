//! Animaciones vectoriales GPU aisladas en vistas GPUI independientes y anillo de cuota.
// cockpit-size: Shared phase-aligned animation ticker, isolated SVG micro-views, and tiny-skia ring rasterizers share one cache lifecycle.
//!
//! Cada animación (`orbital_arc` y `thinking_ripple`) vive dentro de un `Entity<IsolatedAnimView>`
//! retenido por `ElementId` con propiedades compartidas en `Rc<Cell<AnimKind>>` (cero lectura de
//! entidad desde la vista padre):
//! - `window.request_animation_frame()` marca sucia **solo** la micro-vista de 14–16px, nunca
//!   `AgentCockpitApp`, evitando re-renderizar toda la app 60–144 veces/s.
//! - La fase usa reloj monotónico `Instant` continuo (cero salto/pausa al completar cada vuelta).
//! - El arco usa SVG y la onda usa círculos GPUI con un núcleo visible al reducir movimiento.

use crate::readability::ui_px;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, ColorExt as _, Context, Element, ElementId, Entity,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels,
    Render, RenderImage, Styled, Transformation, Window, div, percentage, rgba, svg,
};

use super::tooltip::remaining_color;

// Cadencias adaptativas por clase de micro-animación + circuit-breaker en runtime.
const CIRCUIT_BREAKER_DEGRADED_MS: u64 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum AnimCadence {
    /// Hover / scrubbing interactivo (~60 FPS).
    Interactive = 16,
    /// Spinners orbitales, ripples, barras de voz/audio y hover líquido (~30 FPS).
    Smooth = 33,
    /// Indicadores ambientales pequeños (12–16 px) en sidebar y pulsos en segundo plano (~20 FPS).
    Ambient = 50,
}

static ANIM_CIRCUIT_BREAKER_FLOOR_MS: AtomicU64 = AtomicU64::new(0);

/// Activa o desactiva la degradación de emergencia del ticker de animaciones (~12.5 FPS).
pub(crate) fn set_anim_circuit_breaker(tripped: bool) {
    let floor = if tripped {
        CIRCUIT_BREAKER_DEGRADED_MS
    } else {
        0
    };
    ANIM_CIRCUIT_BREAKER_FLOOR_MS.store(floor, Ordering::Relaxed);
}

pub(crate) fn is_anim_circuit_breaker_active() -> bool {
    ANIM_CIRCUIT_BREAKER_FLOOR_MS.load(Ordering::Relaxed) > 0
}

pub(crate) fn effective_anim_interval_ms(cadence: AnimCadence) -> u64 {
    (cadence as u64).max(ANIM_CIRCUIT_BREAKER_FLOOR_MS.load(Ordering::Relaxed))
}

/// Estado puro del circuit-breaker de jank UI (2 ventanas calientes -> degrada; 1 sana -> recupera).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct UiJankCircuitBreaker {
    hot_streak: u8,
    tripped: bool,
}

impl UiJankCircuitBreaker {
    pub(crate) const HOT_REDRAWS_10S: u32 = 350;
    pub(crate) const RUNAWAY_REDRAWS_10S: u32 = 900;
    pub(crate) const HOT_SLOW_FRAMES: u32 = 5;
    pub(crate) const HEALTHY_REDRAWS_10S: u32 = 650;
    pub(crate) const HEALTHY_SLOW_FRAMES: u32 = 1;

    /// Evalúa una ventana de 10 s y devuelve `Some(true)` al dispararse o `Some(false)` al recuperarse.
    /// No penaliza animaciones interactivas sanas a 60 FPS cuando `slow_frames` es 0.
    pub(crate) fn record_window(&mut self, redraws_10s: u32, slow_frames: u32) -> Option<bool> {
        let hot = slow_frames > Self::HOT_SLOW_FRAMES
            || (redraws_10s > Self::HOT_REDRAWS_10S && slow_frames >= 2)
            || redraws_10s > Self::RUNAWAY_REDRAWS_10S;
        let healthy =
            redraws_10s <= Self::HEALTHY_REDRAWS_10S && slow_frames <= Self::HEALTHY_SLOW_FRAMES;
        if hot {
            self.hot_streak = self.hot_streak.saturating_add(1);
            if self.hot_streak >= 2 && !self.tripped {
                self.tripped = true;
                return Some(true);
            }
        } else if healthy {
            self.hot_streak = 0;
            if self.tripped {
                self.tripped = false;
                return Some(false);
            }
        } else {
            self.hot_streak = 0;
        }
        None
    }

    pub(crate) fn is_tripped(self) -> bool {
        self.tripped
    }
}

pub(crate) fn shared_anim_elapsed_secs() -> f64 {
    anim_epoch().elapsed().as_secs_f64()
}

static NEXT_ANIM_VIEW_ID: AtomicU64 = AtomicU64::new(1);

fn anim_epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Computes milliseconds remaining until the next aligned 60 FPS phase boundary relative to
/// `anim_epoch()`, always returning a value in `1..=interval_ms`.
fn next_aligned_tick_delay_ms(elapsed_ms: u64, interval_ms: u64) -> u64 {
    if interval_ms == 0 {
        return 1;
    }
    let rem = elapsed_ms % interval_ms;
    if rem == 0 {
        interval_ms
    } else {
        interval_ms - rem
    }
}

pub(crate) fn next_shared_anim_id() -> u64 {
    NEXT_ANIM_VIEW_ID.fetch_add(1, Ordering::Relaxed)
}

struct AnimSubscriber {
    label: &'static str,
    cadence: AnimCadence,
    last_fired_ms: u64,
    notify: Box<dyn Fn(&mut App) -> bool>,
}

#[derive(Default)]
struct SharedAnimTicker {
    subscribers: HashMap<u64, AnimSubscriber>,
    running: bool,
}

thread_local! {
    static SHARED_ANIM_TICKER: RefCell<SharedAnimTicker> =
        RefCell::new(SharedAnimTicker::default());
}

/// Resume qué vistas están suscritas al ticker compartido (diagnóstico para el circuit-breaker).
pub(crate) fn active_anim_subscriber_summary() -> String {
    SHARED_ANIM_TICKER.with(|cell| {
        let ticker = cell.borrow();
        if ticker.subscribers.is_empty() {
            return "none".to_string();
        }
        let mut counts: std::collections::BTreeMap<&'static str, usize> =
            std::collections::BTreeMap::new();
        for sub in ticker.subscribers.values() {
            *counts.entry(sub.label).or_insert(0) += 1;
        }
        counts
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", ")
    })
}

/// Registers any GPUI view entity on the single shared phase-aligned animation ticker with an
/// explicit diagnostic label and adaptive cadence (`Interactive`, `Smooth`, or `Ambient`).
pub(crate) fn subscribe_shared_anim_entity_with<T: 'static>(
    id: u64,
    label: &'static str,
    cadence: AnimCadence,
    cx: &mut Context<T>,
) {
    let weak = cx.weak_entity();
    let now_ms = anim_epoch().elapsed().as_millis() as u64;
    let should_spawn = SHARED_ANIM_TICKER.with(|cell| {
        let mut ticker = cell.borrow_mut();
        if let Some(existing) = ticker.subscribers.get_mut(&id) {
            existing.label = label;
            existing.cadence = cadence;
        } else {
            ticker.subscribers.insert(
                id,
                AnimSubscriber {
                    label,
                    cadence,
                    last_fired_ms: now_ms,
                    notify: Box::new(move |app: &mut App| {
                        if let Some(entity) = weak.upgrade() {
                            entity.update(app, |_, cx| cx.notify());
                            true
                        } else {
                            false
                        }
                    }),
                },
            );
        }
        if ticker.running {
            false
        } else {
            ticker.running = true;
            true
        }
    });
    if should_spawn {
        cx.spawn(async move |_weak, cx| {
            loop {
                let tick_interval_ms = SHARED_ANIM_TICKER.with(|cell| {
                    let ticker = cell.borrow();
                    ticker
                        .subscribers
                        .values()
                        .map(|s| effective_anim_interval_ms(s.cadence))
                        .min()
                        .unwrap_or(effective_anim_interval_ms(AnimCadence::Ambient))
                });
                let delay_ms = next_aligned_tick_delay_ms(
                    anim_epoch().elapsed().as_millis() as u64,
                    tick_interval_ms,
                );
                cx.background_executor()
                    .timer(Duration::from_millis(delay_ms))
                    .await;
                let keep_running = cx.update(|app| {
                    let fire_now_ms = anim_epoch().elapsed().as_millis() as u64;
                    let due_ids: Vec<u64> = SHARED_ANIM_TICKER.with(|cell| {
                        let mut ticker = cell.borrow_mut();
                        if ticker.subscribers.is_empty() {
                            ticker.running = false;
                            return Vec::new();
                        }
                        ticker
                            .subscribers
                            .iter()
                            .filter(|(_, sub)| {
                                fire_now_ms.saturating_sub(sub.last_fired_ms) + 2
                                    >= effective_anim_interval_ms(sub.cadence)
                            })
                            .map(|(&id, _)| id)
                            .collect()
                    });
                    if due_ids.is_empty() {
                        return SHARED_ANIM_TICKER.with(|cell| {
                            let mut ticker = cell.borrow_mut();
                            if ticker.subscribers.is_empty() {
                                ticker.running = false;
                                false
                            } else {
                                true
                            }
                        });
                    }
                    // Extract due subscribers before invoking `entity.update` so re-entrant
                    // subscribe/unsubscribe calls inside render/drop never borrow-conflict.
                    let mut batch: Vec<(u64, AnimSubscriber)> = Vec::with_capacity(due_ids.len());
                    SHARED_ANIM_TICKER.with(|cell| {
                        let mut ticker = cell.borrow_mut();
                        for id in due_ids {
                            if let Some(sub) = ticker.subscribers.remove(&id) {
                                batch.push((id, sub));
                            }
                        }
                    });
                    let mut alive: Vec<(u64, AnimSubscriber)> = Vec::with_capacity(batch.len());
                    for (id, mut sub) in batch {
                        sub.last_fired_ms = fire_now_ms;
                        if (sub.notify)(app) {
                            alive.push((id, sub));
                        }
                    }
                    SHARED_ANIM_TICKER.with(|cell| {
                        let mut ticker = cell.borrow_mut();
                        for (id, sub) in alive {
                            ticker.subscribers.entry(id).or_insert(sub);
                        }
                        if ticker.subscribers.is_empty() {
                            ticker.running = false;
                            false
                        } else {
                            true
                        }
                    })
                });
                if !keep_running {
                    break;
                }
            }
        })
        .detach();
    }
}

/// Removes a subscriber from the shared animation ticker (used on pause, hide, or drop).
pub(crate) fn unsubscribe_shared_anim(id: u64) {
    let _ = SHARED_ANIM_TICKER.try_with(|cell| {
        if let Ok(mut ticker) = cell.try_borrow_mut() {
            ticker.subscribers.remove(&id);
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum AnimKind {
    OrbitalArc { size: f32, color: Hsla, is_dark: bool },
    ThinkingRipple { size: f32, color: Hsla },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ThinkingRippleRing {
    pub diameter: f32,
    pub inset: f32,
    pub alpha: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ThinkingRippleMetrics {
    pub core_size: f32,
    pub rings: [ThinkingRippleRing; 2],
}

pub(super) fn thinking_ripple_metrics(
    size: f32,
    elapsed_secs: f64,
    paused: bool,
) -> ThinkingRippleMetrics {
    let phase = if paused {
        0.35_f32
    } else {
        (elapsed_secs / 1.4).fract() as f32
    };
    let ring = |offset: f32| {
        let wave = (phase + offset).fract();
        let diameter = size * (0.375 + 0.625 * wave);
        ThinkingRippleRing {
            diameter,
            inset: (size - diameter) * 0.5,
            alpha: (1.0 - wave).clamp(0.0, 1.0),
        }
    };
    ThinkingRippleMetrics {
        core_size: size * (5.0 / 16.0),
        rings: [ring(0.0), ring(0.5)],
    }
}

struct IsolatedAnimView {
    id: u64,
    spec: Rc<Cell<AnimKind>>,
}

impl Drop for IsolatedAnimView {
    fn drop(&mut self) {
        unsubscribe_shared_anim(self.id);
    }
}

impl Render for IsolatedAnimView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let spec = self.spec.get();
        let paused = !window.is_window_active()
            || cx.reduce_motion()
            || crate::tray::is_hidden_in_tray();
        let elapsed_secs = if paused {
            unsubscribe_shared_anim(self.id);
            0.0
        } else {
            let (label, cadence) = match spec {
                AnimKind::OrbitalArc { .. } => ("orbital_arc", AnimCadence::Smooth),
                AnimKind::ThinkingRipple { .. } => ("thinking_ripple", AnimCadence::Smooth),
            };
            subscribe_shared_anim_entity_with(self.id, label, cadence, cx);
            anim_epoch().elapsed().as_secs_f64()
        };

        match spec {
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
            AnimKind::ThinkingRipple { size, color } => {
                let m = thinking_ripple_metrics(size, elapsed_secs, paused);
                div()
                    .size(ui_px(size))
                    .flex_shrink_0()
                    .flex()
                    .relative()
                    .items_center()
                    .justify_center()
                    .children(m.rings.into_iter().map(move |ring| {
                        let inset = ui_px(ring.inset);
                        div()
                            .absolute()
                            .top(inset)
                            .left(inset)
                            .size(ui_px(ring.diameter))
                            .rounded_full()
                            .border_1()
                            .border_color(color.opacity(ring.alpha))
                    }))
                    .child(div().size(ui_px(m.core_size)).rounded_full().bg(color))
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
                            id: NEXT_ANIM_VIEW_ID.fetch_add(1, Ordering::Relaxed),
                            spec: shared_for_view,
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
#[allow(dead_code)]
pub fn thinking_ripple(id_seed: usize, color: Hsla) -> AnyElement {
    thinking_ripple_sized(("think-rip", id_seed), 16.0, color)
}

/// Variación dimensionable de `thinking_ripple` (comparte fase y ticker GPU en Windows/macOS/Linux).
fn thinking_ripple_sized(id: impl Into<ElementId>, size: f32, color: Hsla) -> AnyElement {
    IsolatedAnimElement {
        id: id.into(),
        spec: AnimKind::ThinkingRipple { size, color },
    }
    .into_any_element()
}

/// Ondas concéntricas de pensamiento para hilos/carpetas activas en la barra lateral (14 px).
pub fn sidebar_thinking_ripple(id: impl Into<ElementId>, color: Hsla) -> AnyElement {
    thinking_ripple_sized(id, 14.0, color)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct RingCacheKey {
    pixels: u32,
    size_tenths: u16,
    outer_pct: Option<u16>,
    inner_pct: Option<u16>,
    outer_color: u32,
    outer_track: u32,
    inner_color: u32,
    inner_track: u32,
    dual: bool,
}

fn rgba_to_u32(c: gpui::Rgba) -> u32 {
    let r = (c.red.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.green.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.blue.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (c.alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 24) | (g << 16) | (b << 8) | a
}

fn ts_color(c: gpui::Rgba) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba(
        c.red.clamp(0.0, 1.0),
        c.green.clamp(0.0, 1.0),
        c.blue.clamp(0.0, 1.0),
        c.alpha.clamp(0.0, 1.0),
    )
    .unwrap_or(tiny_skia::Color::TRANSPARENT)
}

fn stroke_arc(
    pixmap: &mut tiny_skia::Pixmap,
    cx: f32,
    cy: f32,
    radius: f32,
    width: f32,
    fraction: f32,
    color: gpui::Rgba,
    round_caps: bool,
) {
    if radius <= 0.1 || width <= 0.1 || fraction <= 0.0 || color.alpha <= 0.001 {
        return;
    }
    let mut paint = tiny_skia::Paint::default();
    paint.anti_alias = true;
    paint.set_color(ts_color(color));
    let stroke = tiny_skia::Stroke {
        width,
        line_cap: if round_caps && fraction < 0.995 {
            tiny_skia::LineCap::Round
        } else {
            tiny_skia::LineCap::Butt
        },
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    let path = if fraction >= 0.995 {
        tiny_skia::PathBuilder::from_circle(cx, cy, radius)
    } else {
        let mut pb = tiny_skia::PathBuilder::new();
        let segs = ((96.0 * fraction).ceil() as usize).max(6);
        for step in 0..=segs {
            let angle = -std::f32::consts::FRAC_PI_2
                + std::f32::consts::TAU * fraction * step as f32 / segs as f32;
            let x = cx + radius * angle.cos();
            let y = cy + radius * angle.sin();
            if step == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        pb.finish()
    };
    if let Some(path) = path {
        pixmap.stroke_path(&path, &paint, &stroke, tiny_skia::Transform::identity(), None);
    }
}

fn pixmap_to_render_image(pixmap: &tiny_skia::Pixmap) -> Arc<RenderImage> {
    let w = pixmap.width();
    let h = pixmap.height();
    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        let p = pixmap.pixel(x, y).unwrap().demultiply();
        // GPUI RenderImage expects straight-alpha BGRA bytes.
        image::Rgba([p.blue(), p.green(), p.red(), p.alpha()])
    });
    Arc::new(RenderImage::new(vec![image::Frame::new(img)]))
}

pub(super) fn rasterize_quota_rings_image(
    daily_5h_remaining: Option<f32>,
    weekly_remaining: Option<f32>,
    size: f32,
    pixels: u32,
    fg: gpui::Rgba,
    warn: gpui::Rgba,
    err: gpui::Rgba,
) -> Arc<RenderImage> {
    let pixels = pixels.clamp(12, 128);
    let px_f = pixels as f32;
    let scale = px_f / size.max(1.0);
    let cx = px_f * 0.5;
    let cy = px_f * 0.5;
    let pad = (1.25_f32).max(1.0 * scale);
    let outer_stroke = ((size * 0.13).clamp(2.0, 3.0) * scale).max(1.8);
    let outer_radius = (cx - outer_stroke * 0.5 - pad).max(2.0);
    let inner_stroke = ((size * 0.11).clamp(1.7, 2.5) * scale).max(1.5);
    let gap = ((size * 0.085).max(1.3) * scale).max(1.25);
    let inner_radius = (outer_radius - outer_stroke * 0.5 - inner_stroke * 0.5 - gap).max(1.6);

    let ring_ink = |pct: f32, healthy_alpha: f32| -> gpui::Rgba {
        let clamped = pct.clamp(0.0, 100.0);
        if clamped < 15.0 {
            err
        } else if clamped < 30.0 {
            warn
        } else {
            gpui::Rgba { alpha: healthy_alpha, ..fg }
        }
    };

    let mut pixmap = tiny_skia::Pixmap::new(pixels, pixels).expect("valid quota ring pixmap");
    match (daily_5h_remaining, weekly_remaining) {
        (Some(daily), Some(weekly)) => {
            let d = daily.clamp(0.0, 100.0);
            let w = weekly.clamp(0.0, 100.0);
            stroke_arc(&mut pixmap, cx, cy, outer_radius, outer_stroke, 1.0, gpui::Rgba { alpha: 0.16, ..fg }, false);
            if d > 0.0 {
                stroke_arc(&mut pixmap, cx, cy, outer_radius, outer_stroke, d / 100.0, ring_ink(d, 0.94), true);
            }
            stroke_arc(&mut pixmap, cx, cy, inner_radius, inner_stroke, 1.0, gpui::Rgba { alpha: 0.12, ..fg }, false);
            if w > 0.0 {
                stroke_arc(&mut pixmap, cx, cy, inner_radius, inner_stroke, w / 100.0, ring_ink(w, 0.56), true);
            }
        }
        (None, Some(weekly)) => {
            let w = weekly.clamp(0.0, 100.0);
            stroke_arc(&mut pixmap, cx, cy, outer_radius, outer_stroke, 1.0, gpui::Rgba { alpha: 0.16, ..fg }, false);
            if w > 0.0 {
                stroke_arc(&mut pixmap, cx, cy, outer_radius, outer_stroke, w / 100.0, ring_ink(w, 0.92), true);
            }
        }
        (Some(daily), None) => {
            let d = daily.clamp(0.0, 100.0);
            stroke_arc(&mut pixmap, cx, cy, outer_radius, outer_stroke, 1.0, gpui::Rgba { alpha: 0.16, ..fg }, false);
            if d > 0.0 {
                stroke_arc(&mut pixmap, cx, cy, outer_radius, outer_stroke, d / 100.0, ring_ink(d, 0.94), true);
            }
        }
        (None, None) => {
            stroke_arc(&mut pixmap, cx, cy, outer_radius, outer_stroke, 1.0, gpui::Rgba { alpha: 0.22, ..fg }, false);
        }
    }
    pixmap_to_render_image(&pixmap)
}

fn cached_ring_image(key: RingCacheKey, build: impl FnOnce() -> Arc<RenderImage>) -> Arc<RenderImage> {
    static CACHE: LazyLock<Mutex<HashMap<RingCacheKey, Arc<RenderImage>>>> =
        LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hit) = cache.get(&key) {
        return Arc::clone(hit);
    }
    if cache.len() >= 48 {
        for (_, old) in cache.drain() {
            crate::thumb_cache::queue_gpu_drop(old);
        }
    }
    let img = build();
    cache.insert(key, Arc::clone(&img));
    img
}

/// Anillo circular compacto que representa el porcentaje de cuota restante (`0..=100`).
pub fn mini_ring(remaining_pct: Option<f32>, size: f32) -> gpui::Div {
    div().flex_shrink_0().size(ui_px(size)).child(
        gpui::canvas(
            move |bounds, window, _| {
                let pal = crate::theme::current_palette();
                let track = pal.border;
                let pct_q = remaining_pct.map(|p| (p.clamp(0.0, 100.0) * 2.0).round() as u16);
                let fill = remaining_pct
                    .map(|p| remaining_color(p.clamp(0.0, 100.0)))
                    .unwrap_or(track);
                let px_side = (f32::from(bounds.size.width).max(f32::from(ui_px(size)))
                    * window.scale_factor())
                    .round()
                    .clamp(12.0, 128.0) as u32;
                let key = RingCacheKey {
                    pixels: px_side,
                    size_tenths: (size * 10.0).round() as u16,
                    outer_pct: pct_q,
                    inner_pct: None,
                    outer_color: rgba_to_u32(fill),
                    outer_track: rgba_to_u32(track),
                    inner_color: 0,
                    inner_track: 0,
                    dual: false,
                };
                cached_ring_image(key, || {
                    let px_f = px_side as f32;
                    let scale = px_f / size.max(1.0);
                    let cx = px_f * 0.5;
                    let pad = (1.0_f32).max(0.8 * scale);
                    let stroke = (2.0 * scale).max(1.6);
                    let radius = (cx - stroke * 0.5 - pad).max(1.6);
                    let mut pixmap = tiny_skia::Pixmap::new(px_side, px_side)
                        .expect("valid mini ring pixmap");
                    stroke_arc(&mut pixmap, cx, cx, radius, stroke, 1.0, track, false);
                    if let Some(pct) = remaining_pct {
                        let clamped = pct.clamp(0.0, 100.0);
                        if clamped > 0.0 {
                            stroke_arc(&mut pixmap, cx, cx, radius, stroke, clamped / 100.0, fill, true);
                        }
                    }
                    pixmap_to_render_image(&pixmap)
                })
            },
            |bounds, img, window, _| {
                let _ = window.paint_image(bounds, bounds, Default::default(), 0.0, img, 0, false);
            },
        )
        .size_full(),
    )
}

/// Indicador concéntrico de cuota (anillo exterior = ventana diaria / 5h, anillo interior = semanal 7d).
/// Si no existe ventana diaria/5h, renderiza únicamente el anillo semanal en el radio exterior.
#[allow(dead_code)]
pub fn quota_rings(
    daily_5h_remaining: Option<f32>,
    weekly_remaining: Option<f32>,
    size: f32,
) -> gpui::Div {
    div().flex_shrink_0().size(ui_px(size)).child(
        gpui::canvas(
            move |bounds, window, _| {
                let pal = crate::theme::current_palette();
                let fg = pal.fg;
                let warn = pal.warn;
                let err = pal.err;
                let px_side = (f32::from(bounds.size.width).max(f32::from(ui_px(size)))
                    * window.scale_factor())
                    .round()
                    .clamp(12.0, 128.0) as u32;
                let quant = |opt: Option<f32>| opt.map(|p| (p.clamp(0.0, 100.0) * 2.0).round() as u16);
                let key = RingCacheKey {
                    pixels: px_side,
                    size_tenths: (size * 10.0).round() as u16,
                    outer_pct: quant(daily_5h_remaining),
                    inner_pct: quant(weekly_remaining),
                    outer_color: rgba_to_u32(fg),
                    outer_track: rgba_to_u32(warn),
                    inner_color: rgba_to_u32(err),
                    inner_track: 0,
                    dual: true,
                };
                cached_ring_image(key, || {
                    rasterize_quota_rings_image(
                        daily_5h_remaining,
                        weekly_remaining,
                        size,
                        px_side,
                        fg,
                        warn,
                        err,
                    )
                })
            },
            |bounds, img, window, _| {
                let _ = window.paint_image(bounds, bounds, Default::default(), 0.0, img, 0, false);
            },
        )
        .size_full(),
    )
}
