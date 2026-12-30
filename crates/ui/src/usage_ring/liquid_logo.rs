//! Indicador de cuota en vivo con relleno líquido dentro del isotipo de Cockpit.
// cockpit-size: Area-calibrated Cockpit glyph rasterizer, wave cache, and GPUI view share tightly coupled geometry constants.
//!
//! Usa una micro-vista GPUI (`LiquidLogoView`) estática en reposo (0 FPS en idle) y animada
//! al pasar el cursor encima mediante el ticker compartido (caché acotada por fase cuantizada).

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Element, ElementId, Entity,
    GlobalElementId, InspectorElementId, InteractiveElement as _, IntoElement, LayoutId,
    ParentElement, Pixels, Render, RenderImage, StatefulInteractiveElement as _, Styled, Window,
    div,
};

use crate::readability::ui_px;

use super::animations::{
    AnimCadence, next_shared_anim_id, shared_anim_elapsed_secs, subscribe_shared_anim_entity_with,
    unsubscribe_shared_anim,
};

const WAVE_LOOP_FRAMES: u8 = 32;
const HOVER_PERIOD_SECS: f64 = 1.4;

#[derive(Clone, Copy, PartialEq)]
struct LiquidSpec {
    daily_5h: Option<f32>,
    weekly: Option<f32>,
    size: f32,
}

impl LiquidSpec {
    fn has_fluid_surface(self) -> bool {
        let moving = |p: f32| {
            let c = p.clamp(0.0, 100.0);
            c > 0.5 && c < 99.5
        };
        match (self.daily_5h, self.weekly) {
            (Some(d), Some(w)) => moving(d) || moving(w),
            (Some(p), None) | (None, Some(p)) => moving(p),
            (None, None) => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct LiquidCacheKey {
    pixels: u32,
    daily_5h_q: Option<u16>,
    weekly_q: Option<u16>,
    phase_step: u8,
    hovered: bool,
    fg: u32,
    warn: u32,
    err: u32,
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

fn build_top_stroke_path() -> tiny_skia::Path {
    let mut pb = tiny_skia::PathBuilder::new();
    // Trazo superior (cuota de horas / 5h): M8 8 H44 L56 20 H20 V36 L8 24 Z (y ∈ [8, 36])
    pb.move_to(8.0, 8.0);
    pb.line_to(44.0, 8.0);
    pb.line_to(56.0, 20.0);
    pb.line_to(20.0, 20.0);
    pb.line_to(20.0, 36.0);
    pb.line_to(8.0, 24.0);
    pb.close();
    pb.finish().expect("valid cockpit top stroke path")
}

fn build_bottom_stroke_path() -> tiny_skia::Path {
    let mut pb = tiny_skia::PathBuilder::new();
    // Trazo inferior (cuota de días / 7d): M56 56 H20 L8 44 H44 V28 L56 40 Z (y ∈ [28, 56])
    pb.move_to(56.0, 56.0);
    pb.line_to(20.0, 56.0);
    pb.line_to(8.0, 44.0);
    pb.line_to(44.0, 44.0);
    pb.line_to(44.0, 28.0);
    pb.line_to(56.0, 40.0);
    pb.close();
    pb.finish().expect("valid cockpit bottom stroke path")
}

fn build_cockpit_mark_path() -> tiny_skia::Path {
    let mut pb = tiny_skia::PathBuilder::new();
    // Trazo superior: M8 8 H44 L56 20 H20 V36 L8 24 Z
    pb.move_to(8.0, 8.0);
    pb.line_to(44.0, 8.0);
    pb.line_to(56.0, 20.0);
    pb.line_to(20.0, 20.0);
    pb.line_to(20.0, 36.0);
    pb.line_to(8.0, 24.0);
    pb.close();

    // Trazo inferior: M56 56 H20 L8 44 H44 V28 L56 40 Z
    pb.move_to(56.0, 56.0);
    pb.line_to(20.0, 56.0);
    pb.line_to(8.0, 44.0);
    pb.line_to(44.0, 44.0);
    pb.line_to(44.0, 28.0);
    pb.line_to(56.0, 40.0);
    pb.close();

    pb.finish().expect("valid cockpit mark path")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LiquidRegion {
    TopStroke,
    BottomStroke,
    FullMark,
}

/// Área exacta del trazo superior (`M8 8 H44 L56 20 H20 V36 L8 24 Z`) por debajo de `y`.
fn area_below_top_stroke(y: f32) -> f32 {
    if y >= 36.0 {
        0.0
    } else if y >= 24.0 {
        let h = 36.0 - y;
        0.5 * h * h
    } else if y >= 20.0 {
        72.0 + 12.0 * (24.0 - y)
    } else if y >= 8.0 {
        let d = 20.0 - y;
        120.0 + 48.0 * d - 0.5 * d * d
    } else {
        624.0
    }
}

/// Área exacta del trazo inferior (rotación 180° del superior alrededor de (32, 32)) por debajo de `y`.
fn area_below_bottom_stroke(y: f32) -> f32 {
    624.0 - area_below_top_stroke(64.0 - y)
}

/// Devuelve la coordenada `level_y` calibrada por área real del polígono (abajo → arriba),
/// de modo que `50%` rellena exactamente la mitad del área visible del trazo o isotipo.
pub(super) fn area_calibrated_level_y(region: LiquidRegion, frac: f32) -> f32 {
    let f = frac.clamp(0.0, 1.0);
    let (y_top, y_bottom, total_area) = match region {
        LiquidRegion::TopStroke => (8.0_f32, 36.0_f32, 624.0_f32),
        LiquidRegion::BottomStroke => (28.0_f32, 56.0_f32, 624.0_f32),
        LiquidRegion::FullMark => (8.0_f32, 56.0_f32, 1248.0_f32),
    };
    if f <= 0.0 {
        return y_bottom;
    }
    if f >= 1.0 {
        return y_top;
    }
    let target = f * total_area;
    let mut lo = y_top;
    let mut hi = y_bottom;
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        let area = match region {
            LiquidRegion::TopStroke => area_below_top_stroke(mid),
            LiquidRegion::BottomStroke => area_below_bottom_stroke(mid),
            LiquidRegion::FullMark => area_below_top_stroke(mid) + area_below_bottom_stroke(mid),
        };
        // `area` decrece monotónicamente al subir `y` (hacia abajo en SVG).
        if area > target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn build_wave_path(
    level_y: f32,
    bottom_y: f32,
    amplitude: f32,
    phase_rad: f32,
    tilt: f32,
) -> tiny_skia::Path {
    let mut pb = tiny_skia::PathBuilder::new();
    let samples = 24usize;
    let x_start = 4.0_f32;
    let x_end = 60.0_f32;
    for i in 0..=samples {
        let t = i as f32 / samples as f32;
        let x = x_start + (x_end - x_start) * t;
        let slope = (t - 0.5) * tilt;
        let y = level_y + slope + amplitude * (t * std::f32::consts::TAU + phase_rad).sin();
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.line_to(x_end, bottom_y + 8.0);
    pb.line_to(x_start, bottom_y + 8.0);
    pb.close();
    pb.finish().expect("valid liquid wave path")
}

fn build_wave_surface_path(
    level_y: f32,
    amplitude: f32,
    phase_rad: f32,
    tilt: f32,
) -> tiny_skia::Path {
    let mut pb = tiny_skia::PathBuilder::new();
    let samples = 24usize;
    let x_start = 4.0_f32;
    let x_end = 60.0_f32;
    for i in 0..=samples {
        let t = i as f32 / samples as f32;
        let x = x_start + (x_end - x_start) * t;
        let slope = (t - 0.5) * tilt;
        let y = level_y + slope + amplitude * (t * std::f32::consts::TAU + phase_rad).sin();
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.finish().expect("valid liquid wave surface path")
}

#[allow(clippy::too_many_arguments)]
fn paint_liquid_in_path(
    pixmap: &mut tiny_skia::Pixmap,
    clip_path: &tiny_skia::Path,
    region: LiquidRegion,
    y_top: f32,
    y_bottom: f32,
    raw_pct: f32,
    phase_rad: f32,
    slosh: f32,
    transform: tiny_skia::Transform,
    fg: gpui::Rgba,
    warn: gpui::Rgba,
    err: gpui::Rgba,
) {
    let clamped = raw_pct.clamp(0.0, 100.0);
    if clamped <= 0.0 {
        return;
    }

    let pixels = pixmap.width();
    let mut mask = tiny_skia::Mask::new(pixels, pixels).expect("valid liquid logo mask");
    mask.fill_path(clip_path, tiny_skia::FillRule::Winding, true, transform);

    let base_ink = if clamped < 15.0 {
        err
    } else if clamped < 30.0 {
        warn
    } else {
        fg
    };

    let span = (y_bottom - y_top).max(1.0);
    let span_scale = (span / 48.0).clamp(0.65, 1.0);
    let frac = clamped / 100.0;
    let level_y = area_calibrated_level_y(region, frac);
    // Atenuamos la amplitud en los extremos (0% y 100%) para que vacío/lleno sean limpios.
    let edge_damp = (frac * 5.0).min(1.0) * ((1.0 - frac) * 5.0).min(1.0);
    let amp_front = (1.6 + slosh * 1.5) * span_scale * edge_damp;
    let amp_back = (1.2 + slosh * 1.1) * span_scale * edge_damp;
    let tilt = slosh * 2.6 * span_scale * edge_damp * phase_rad.sin();

    if amp_back > 0.05 {
        let back_wave = build_wave_path(
            level_y - 0.5 * span_scale * edge_damp,
            y_bottom,
            amp_back,
            -phase_rad + 1.9,
            -tilt * 0.6,
        );
        let mut back_paint = tiny_skia::Paint::default();
        back_paint.anti_alias = true;
        back_paint.set_color(ts_color(gpui::Rgba {
            alpha: 0.38,
            ..base_ink
        }));
        pixmap.fill_path(
            &back_wave,
            &back_paint,
            tiny_skia::FillRule::Winding,
            transform,
            Some(&mask),
        );
    }

    let front_wave = build_wave_path(level_y, y_bottom, amp_front, phase_rad, tilt);
    let mut front_paint = tiny_skia::Paint::default();
    front_paint.anti_alias = true;
    front_paint.set_color(ts_color(gpui::Rgba {
        alpha: 0.88,
        ..base_ink
    }));
    pixmap.fill_path(
        &front_wave,
        &front_paint,
        tiny_skia::FillRule::Winding,
        transform,
        Some(&mask),
    );

    // Menisco sutil en el límite de la superficie para leer el porcentaje exacto incluso a 1x.
    if clamped > 0.5 && clamped < 99.5 {
        let surface_path = build_wave_surface_path(level_y, amp_front, phase_rad, tilt);
        let luma = 0.2126 * base_ink.red + 0.7152 * base_ink.green + 0.0722 * base_ink.blue;
        let meniscus_ink = if luma > 0.45 {
            gpui::Rgba::new(
                (base_ink.red + 0.22).min(1.0),
                (base_ink.green + 0.22).min(1.0),
                (base_ink.blue + 0.22).min(1.0),
                1.0,
            )
        } else {
            gpui::Rgba {
                alpha: 1.0,
                ..base_ink
            }
        };
        let mut meniscus_paint = tiny_skia::Paint::default();
        meniscus_paint.anti_alias = true;
        meniscus_paint.set_color(ts_color(meniscus_ink));
        let stroke = tiny_skia::Stroke {
            width: 1.8,
            ..tiny_skia::Stroke::default()
        };
        pixmap.stroke_path(
            &surface_path,
            &meniscus_paint,
            &stroke,
            transform,
            Some(&mask),
        );
    }
}

/// Rasteriza el isotipo de Cockpit con relleno líquido animado:
/// - Con dos cuotas (`daily_5h` y `weekly`): trazo superior = horas (`5h`), trazo inferior = días (`7d`).
/// - Con una sola cuota: el isotipo completo se llena como un único nivel líquido.
#[allow(clippy::too_many_arguments)]
pub(super) fn rasterize_liquid_logo_image(
    daily_5h: Option<f32>,
    weekly: Option<f32>,
    phase_norm: f32,
    slosh: f32,
    pixels: u32,
    fg: gpui::Rgba,
    warn: gpui::Rgba,
    err: gpui::Rgba,
) -> Arc<RenderImage> {
    let pixels = pixels.clamp(12, 128);
    let scale = pixels as f32 / 64.0;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    let mark_path = build_cockpit_mark_path();
    let has_any = daily_5h.is_some() || weekly.is_some();

    let mut pixmap = tiny_skia::Pixmap::new(pixels, pixels).expect("valid liquid logo pixmap");

    // 1. Silueta base (track translúcido para que el logo siempre se distinga entero).
    let mut track_paint = tiny_skia::Paint::default();
    track_paint.anti_alias = true;
    let track_alpha = if has_any { 0.22 } else { 0.28 };
    track_paint.set_color(ts_color(gpui::Rgba {
        alpha: track_alpha,
        ..fg
    }));
    pixmap.fill_path(
        &mark_path,
        &track_paint,
        tiny_skia::FillRule::Winding,
        transform,
        None,
    );

    // 2. Relleno líquido recortado con máscara antialias.
    let phase_rad = phase_norm * std::f32::consts::TAU;
    match (daily_5h, weekly) {
        (Some(d), Some(w)) => {
            // Trazo superior = horas (5h), y ∈ [8.0, 36.0].
            let top_path = build_top_stroke_path();
            paint_liquid_in_path(
                &mut pixmap,
                &top_path,
                LiquidRegion::TopStroke,
                8.0,
                36.0,
                d,
                phase_rad,
                slosh,
                transform,
                fg,
                warn,
                err,
            );
            // Trazo inferior = días (7d), y ∈ [28.0, 56.0] (desfase ligero para ola orgánica).
            let bottom_path = build_bottom_stroke_path();
            paint_liquid_in_path(
                &mut pixmap,
                &bottom_path,
                LiquidRegion::BottomStroke,
                28.0,
                56.0,
                w,
                phase_rad + 1.15,
                slosh,
                transform,
                fg,
                warn,
                err,
            );
        }
        (Some(single), None) | (None, Some(single)) => {
            // Una sola cuota: llena el isotipo completo de abajo hacia arriba (y ∈ [8.0, 56.0]).
            paint_liquid_in_path(
                &mut pixmap,
                &mark_path,
                LiquidRegion::FullMark,
                8.0,
                56.0,
                single,
                phase_rad,
                slosh,
                transform,
                fg,
                warn,
                err,
            );
        }
        (None, None) => {}
    }

    let w = pixmap.width();
    let h = pixmap.height();
    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        let p = pixmap.pixel(x, y).unwrap().demultiply();
        image::Rgba([p.blue(), p.green(), p.red(), p.alpha()])
    });
    Arc::new(RenderImage::new(vec![image::Frame::new(img)]))
}

fn cached_liquid_image(
    key: LiquidCacheKey,
    build: impl FnOnce() -> Arc<RenderImage>,
) -> Arc<RenderImage> {
    static CACHE: LazyLock<Mutex<HashMap<LiquidCacheKey, Arc<RenderImage>>>> =
        LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hit) = cache.get(&key) {
        return Arc::clone(hit);
    }
    if cache.len() >= 64 {
        for (_, old) in cache.drain() {
            crate::thumb_cache::queue_gpu_drop(old);
        }
    }
    let img = build();
    cache.insert(key, Arc::clone(&img));
    img
}

struct LiquidLogoView {
    id: u64,
    spec: Rc<Cell<LiquidSpec>>,
    hovered: bool,
}

impl Drop for LiquidLogoView {
    fn drop(&mut self) {
        unsubscribe_shared_anim(self.id);
    }
}

impl Render for LiquidLogoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let spec = self.spec.get();
        let has_fluid_surface = spec.has_fluid_surface();
        // Animar la ola líquida SOLO bajo hover: el logo vive siempre montado en el footer
        // lateral, y suscribirlo al ticker en reposo fuerza re-renders raíz continuos porque
        // GPUI propaga las dependencias de entidades hijas al island de `AgentCockpitApp`.
        let animating = self.hovered
            && has_fluid_surface
            && window.is_window_active()
            && !cx.reduce_motion()
            && !crate::tray::is_hidden_in_tray();
        let hovered = animating;

        let phase_step = if !animating {
            unsubscribe_shared_anim(self.id);
            0
        } else {
            subscribe_shared_anim_entity_with(self.id, "liquid_logo", AnimCadence::Smooth, cx);
            let phase = (shared_anim_elapsed_secs() / HOVER_PERIOD_SECS).fract() as f32;
            ((phase * WAVE_LOOP_FRAMES as f32).floor() as u8) % WAVE_LOOP_FRAMES
        };
        let phase_norm = phase_step as f32 / WAVE_LOOP_FRAMES as f32;
        let slosh = if hovered { 1.0 } else { 0.0 };
        let size = spec.size;
        let daily_5h = spec.daily_5h;
        let weekly = spec.weekly;

        div()
            .id(("cockpit-liquid-quota-inner", self.id as usize))
            .flex_shrink_0()
            .size(ui_px(size))
            .on_hover(cx.listener(|this, &is_hovered, _, cx| {
                if this.hovered != is_hovered {
                    this.hovered = is_hovered;
                    cx.notify();
                }
            }))
            .child(
                gpui::canvas(
                    move |bounds, window, _| {
                        let pal = crate::theme::current_palette();
                        let px_side = (f32::from(bounds.size.width)
                            .max(f32::from(ui_px(size)))
                            * window.scale_factor())
                        .round()
                        .clamp(12.0, 128.0) as u32;
                        let quant = |p: Option<f32>| p.map(|v| (v.clamp(0.0, 100.0) * 2.0).round() as u16);
                        let key = LiquidCacheKey {
                            pixels: px_side,
                            daily_5h_q: quant(daily_5h),
                            weekly_q: quant(weekly),
                            phase_step,
                            hovered,
                            fg: rgba_to_u32(pal.fg),
                            warn: rgba_to_u32(pal.warn),
                            err: rgba_to_u32(pal.err),
                        };
                        cached_liquid_image(key, || {
                            rasterize_liquid_logo_image(
                                daily_5h,
                                weekly,
                                phase_norm,
                                slosh,
                                px_side,
                                pal.fg,
                                pal.warn,
                                pal.err,
                            )
                        })
                    },
                    |bounds, img, window, _| {
                        let _ = window.paint_image(
                            bounds,
                            bounds,
                            Default::default(),
                            0.0,
                            img,
                            0,
                            false,
                        );
                    },
                )
                .size_full(),
            )
    }
}

struct LiquidLogoSlot {
    entity: Entity<LiquidLogoView>,
    spec: Rc<Cell<LiquidSpec>>,
}

struct LiquidLogoElement {
    id: ElementId,
    spec: LiquidSpec,
}

impl IntoElement for LiquidLogoElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for LiquidLogoElement {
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
        window.with_element_state::<LiquidLogoSlot, _>(global_id.unwrap(), |existing, window| {
            let slot = match existing {
                Some(slot) => {
                    slot.spec.set(spec);
                    slot
                }
                None => {
                    let shared = Rc::new(Cell::new(spec));
                    let shared_view = Rc::clone(&shared);
                    let id = next_shared_anim_id();
                    let entity = cx.new(|_| LiquidLogoView {
                        id,
                        spec: shared_view,
                        hovered: false,
                    });
                    LiquidLogoSlot {
                        entity,
                        spec: shared,
                    }
                }
            };
            let mut el = slot.entity.clone().into_any_element();
            let layout_id = el.request_layout(window, cx);
            ((layout_id, el), slot)
        })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        el: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        el.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        el: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        el.paint(window, cx);
    }
}

/// Isotipo de Cockpit con nivel líquido animado:
/// - Con `5h` y `7d`: trazo superior = horas (`5h`), trazo inferior = días (`7d`).
/// - Con una sola cuota: todo el isotipo se llena como un solo contenedor.
pub fn cockpit_liquid_quota(
    id: impl Into<ElementId>,
    daily_5h_remaining: Option<f32>,
    weekly_remaining: Option<f32>,
    size: f32,
) -> impl IntoElement {
    LiquidLogoElement {
        id: id.into(),
        spec: LiquidSpec {
            daily_5h: daily_5h_remaining,
            weekly: weekly_remaining,
            size,
        },
    }
}
