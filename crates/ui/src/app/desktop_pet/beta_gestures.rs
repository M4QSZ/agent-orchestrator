//! Procedural motion, cursor-tracking parallax, and expressive gesture props
//! for `BetaDesign` (Flat Geometric Glyphs & Dark Glass + Neon) — 1:1 parity with Classic.

use super::beta_raster::BetaDesign;
use std::f32::consts::TAU;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    FilterQuality, Rect, Stroke, Transform,
};

const SIDE: u32 = 128;

fn tint(rgb: u32, amount: f32) -> Color {
    let shift = |s: u32| {
        let v = ((rgb >> s) & 0xff) as f32 / 255.0;
        let out = if amount >= 0.0 {
            v + (1.0 - v) * amount
        } else {
            v * (1.0 + amount)
        };
        out.clamp(0.0, 1.0)
    };
    Color::from_rgba(shift(16), shift(8), shift(0), 1.0).unwrap_or(Color::WHITE)
}

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Path {
    PathBuilder::from_oval(Rect::from_xywh(x - rx, y - ry, rx * 2.0, ry * 2.0).unwrap()).unwrap()
}

fn fill(canvas: &mut Pixmap, path: &Path, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    canvas.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn stroke_round(canvas: &mut Pixmap, path: &Path, color: Color, width: f32) {
    let mut paint = Paint::default();
    paint.set_color(color);
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    canvas.stroke_path(path, &paint, &stroke, Transform::identity(), None);
}

fn dot(canvas: &mut Pixmap, x: f32, y: f32, r: f32, color: Color) {
    if r > 0.2 {
        fill(canvas, &oval(x, y, r, r), color);
    }
}

fn spark(canvas: &mut Pixmap, x: f32, y: f32, r: f32, col: Color, core: Color) {
    if r <= 0.5 {
        return;
    }
    let mut p = PathBuilder::new();
    p.move_to(x, y - r);
    for (u, v) in [
        (0.24, -0.24),
        (0.84, 0.0),
        (0.24, 0.24),
        (0.0, 1.0),
        (-0.24, 0.24),
        (-0.84, 0.0),
        (-0.24, -0.24),
    ] {
        p.line_to(x + u * r, y + v * r);
    }
    p.close();
    if let Some(path) = p.finish() {
        fill(canvas, &path, col);
        dot(canvas, x, y, r * 0.20, core);
    }
}

fn mini_heart(canvas: &mut Pixmap, x: f32, y: f32, s: f32) {
    let mut heart = PathBuilder::new();
    heart.move_to(x, y + 10.0 * s);
    heart.cubic_to(x - 24.0 * s, y - 5.0 * s, x - 5.0 * s, y - 14.0 * s, x, y - 5.0 * s);
    heart.cubic_to(x + 5.0 * s, y - 14.0 * s, x + 24.0 * s, y - 5.0 * s, x, y + 10.0 * s);
    if let Some(path) = heart.finish() {
        fill(canvas, &path, Color::from_rgba8(255, 105, 148, 255));
    }
}

fn paw(canvas: &mut Pixmap, x: f32, y: f32, rx: f32, ry: f32, shade: Color, accent: Color) {
    fill(canvas, &oval(x, y, rx, ry), shade);
    fill(canvas, &oval(x, y - 1.0, (rx - 1.2).max(1.0), (ry - 1.2).max(1.0)), accent);
}

fn arc(canvas: &mut Pixmap, x: f32, y: f32, half_w: f32, bend: f32, width: f32, color: Color) {
    let mut p = PathBuilder::new();
    p.move_to(x - half_w, y);
    p.quad_to(x, y + bend, x + half_w, y);
    if let Some(path) = p.finish() {
        stroke_round(canvas, &path, color, width);
    }
}

pub(super) fn uses_gesture_baseline(pose: &str) -> bool {
    matches!(
        pose,
        "done"
            | "pet"
            | "permission"
            | "thinking"
            | "dizzy"
            | "greet"
            | "hop-sync"
            | "curious"
            | "coding"
            | "creative"
            | "basic"
    )
}

/// Applies expressive body transform (including cursor-tracking head parallax &
/// gentle idle breathing) and paints animated gesture props matching Classic pets.
pub(super) fn animate_and_decorate(
    design: BetaDesign,
    pose: &str,
    look: usize,
    frame: usize,
    count: usize,
    src: Pixmap,
) -> Pixmap {
    let phase = frame as f32 / count.max(1) as f32;
    let (wave, stride) = (phase * TAU).sin_cos();
    let step = wave.abs();
    let idle_pose = matches!(pose, "idle" | "portrait") || pose.starts_with("look-");

    // Subtle cursor-tracking parallax & organic breathing on idle/look-* poses!
    let (deg, dx, dy, sy, scale) = if pose == "paused" {
        return src;
    } else if idle_pose {
        let lx = (look % 3) as f32 - 1.0;
        let ly = ((look / 3) % 3) as f32 - 1.0;
        let breath = [0.0, 0.012, 0.022, 0.012, 0.016, 0.0][frame % 6];
        (
            lx * 3.2,
            lx * 2.2,
            ly * 1.8 - breath * 36.0,
            1.0 + breath * 0.85,
            0.96,
        )
    } else {
        let has_props = matches!(
            pose,
            "done"
                | "thinking"
                | "permission"
                | "error"
                | "greet"
                | "hop-sync"
                | "curious"
                | "coding"
                | "creative"
                | "basic"
                | "sleep"
                | "eat"
                | "pet"
                | "dizzy"
        );
        let sc = if has_props { 0.84 } else { 0.90 };
        let (deg, dx, dy, sy) = match pose {
            "walk" => (4.2 * stride, 0.0, -step * 5.0, 1.0 - step * 0.04),
            "climb" => (5.2 * stride, 1.0, -step * 3.5, 1.0 + step * 0.03),
            "drag" => (8.0 * wave, 0.0, -2.0 - stride * 2.2, 1.05),
            "eat" => (3.0 * wave, 0.0, 0.0, 0.96 + 0.04 * stride),
            "pet" => (-5.0 + wave * 3.2, 0.0, -2.5 - 2.2 * wave, 0.96),
            "thinking" => (3.0 * wave, 0.0, -2.5 + 1.8 * stride, 1.0 - 0.02 * wave),
            "permission" => (3.5 * wave, 0.0, -(1.0 - stride) * 3.2, 1.0),
            "error" => (
                0.0,
                if frame < 6 { 4.2 * (frame as f32 * 2.4).sin() } else { 0.0 },
                0.0,
                0.97,
            ),
            "done" => (3.5 * wave, 0.0, -10.5 * (1.0 - stride).max(0.0) * 0.5, 1.0 - 0.045 * stride),
            "greet" => (-4.2 + 3.2 * wave, -2.2, -step * 5.0, 1.0 - 0.025 * step),
            "hop-sync" => (2.8 * wave, 0.0, -9.5 * step, 1.0 + 0.045 * wave),
            "curious" => (7.0 + 2.2 * wave, 1.8, -1.6 * step, 1.0),
            "coding" => (-1.8 * wave, 0.0, -1.4 * (1.0 - stride), 0.99 + 0.015 * stride),
            "creative" => (3.5 * wave, 0.0, -3.2 * step, 1.0 + 0.02 * wave),
            "basic" => (2.5 * wave, 0.0, -2.6 * step, 1.0 - 0.02 * step),
            "dizzy" => (8.0 * wave, stride * 3.2, -1.8 + 1.5 * stride, 1.0),
            "sleep" => (1.8 * wave, 0.0, 1.8, 0.96 - 0.025 * stride),
            _ => (0.0, 0.0, 0.0, 1.0),
        };
        (deg, dx, dy, sy, sc)
    };

    let mut out = Pixmap::new(SIDE, SIDE).unwrap();
    let xform = Transform::from_translate(-64.0, -64.0)
        .post_scale(scale / sy.sqrt(), scale * sy)
        .post_rotate(deg)
        .post_translate(64.0 + dx, 64.0 + dy);
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
    out.draw_pixmap(0, 0, src.as_ref(), &paint, xform, None);

    let color = design.color();
    let accent = tint(color, 0.24);
    let shade = match design {
        BetaDesign::Glass(_) => Color::from_rgba8(18, 22, 26, 255),
        BetaDesign::Flat(_) => tint(color, -0.26),
    };
    let highlight = tint(color, 0.72);
    let lift = (-dy).max(0.0);

    if matches!(pose, "walk" | "climb") {
        let reach = if pose == "climb" { 12.0 } else { 8.5 };
        for dir in [-1.0_f32, 1.0] {
            paw(
                &mut out,
                64.0 + dir * (11.0 + reach * stride),
                114.0 - (dir * wave).max(0.0) * 8.0,
                8.5,
                4.8,
                shade,
                accent,
            );
        }
        if pose == "climb" {
            paw(&mut out, 96.0 + stride * 10.0, 108.0 - 5.0 * wave, 6.5, 5.5, shade, accent);
        }
        return out;
    }

    match pose {
        "greet" => {
            paw(&mut out, 105.0 + 5.5 * wave, 63.0 + 7.5 * stride, 7.5, 9.0, shade, accent);
            arc(&mut out, 107.0 + 4.0 * wave, 45.0 + 7.5 * stride, 6.5, -5.5, 2.8, accent);
            mini_heart(&mut out, 96.0 + 3.0 * wave, 26.0 - phase * 11.0, 0.72);
            spark(&mut out, 22.0, 36.0 - 4.0 * step, 6.0 + 2.5 * wave, Color::from_rgba8(255, 203, 67, 255), highlight);
        }
        "hop-sync" => {
            paw(&mut out, 24.0, 86.0 - lift, 5.8, 6.8, shade, accent);
            paw(&mut out, 104.0, 86.0 - lift, 5.8, 6.8, shade, accent);
            spark(&mut out, 22.0, 34.0 - lift * 0.5, 6.5 + 2.5 * wave, accent, highlight);
            spark(&mut out, 106.0, 30.0 - lift * 0.5, 7.5 - 2.0 * wave, Color::from_rgba8(255, 203, 67, 255), highlight);
        }
        "curious" => {
            spark(&mut out, 106.0, 26.0 - 3.0 * step, 6.5 + 2.0 * wave, accent, highlight);
            dot(&mut out, 95.0, 38.0 - 2.0 * stride, 2.8, highlight);
        }
        "coding" => {
            let (bx, by) = (102.0, 22.0 - 2.5 * wave);
            let mut left = PathBuilder::new();
            left.move_to(bx - 7.0, by - 5.0);
            left.line_to(bx - 12.0, by);
            left.line_to(bx - 7.0, by + 5.0);
            if let Some(p) = left.finish() { stroke_round(&mut out, &p, accent, 2.8); }
            let mut right = PathBuilder::new();
            right.move_to(bx + 7.0, by - 5.0);
            right.line_to(bx + 12.0, by);
            right.line_to(bx + 7.0, by + 5.0);
            if let Some(p) = right.finish() { stroke_round(&mut out, &p, accent, 2.8); }
            let mut slash = PathBuilder::new();
            slash.move_to(bx + 2.0, by - 6.0);
            slash.line_to(bx - 2.0, by + 6.0);
            if let Some(p) = slash.finish() { stroke_round(&mut out, &p, accent, 2.8); }
        }
        "creative" => {
            spark(&mut out, 20.0, 34.0 - 4.0 * wave, 6.5 + 2.5 * stride, Color::from_rgba8(245, 107, 168, 255), highlight);
            spark(&mut out, 108.0, 24.0 + 3.0 * stride, 8.0 - 2.0 * wave, Color::from_rgba8(255, 203, 67, 255), highlight);
            spark(&mut out, 104.0, 56.0 - 3.0 * wave, 5.0 + 2.0 * wave, Color::from_rgba8(21, 183, 245, 255), highlight);
        }
        "basic" => {
            spark(&mut out, 104.0, 28.0 - 3.0 * step, 6.5 + 2.0 * wave, accent, highlight);
        }
        "sleep" => {
            for (idx, (zx, zy, sz)) in [
                (92.0, 34.0 - phase * 10.0, 5.2),
                (106.0, 20.0 - phase * 8.0, 7.0),
            ]
            .into_iter()
            .enumerate()
            {
                let col = if idx == 1 && frame % 2 == 1 { highlight } else { accent };
                let mut z = PathBuilder::new();
                z.move_to(zx - sz, zy - sz);
                z.line_to(zx + sz, zy - sz);
                z.line_to(zx - sz, zy + sz);
                z.line_to(zx + sz, zy + sz);
                if let Some(p) = z.finish() { stroke_round(&mut out, &p, col, 2.6); }
            }
        }
        "thinking" => {
            for n in 0..3 {
                let r = 3.6 + 1.1 * (phase * TAU - n as f32 * 1.3).cos();
                dot(&mut out, 82.0 + n as f32 * 14.0, 18.0, r, accent);
            }
            paw(&mut out, 98.0, 96.0 - 2.5 * step, 5.8, 4.8, shade, accent);
        }
        "permission" | "error" => {
            let (x, y) = (105.0 + dx, 23.0 - lift);
            dot(&mut out, x, y, 13.5, shade);
            dot(&mut out, x, y, 11.5, accent);
            let mut p = PathBuilder::new();
            if pose == "permission" {
                p.move_to(x - 3.8, y - 3.8);
                p.cubic_to(x - 3.8, y - 10.5, x + 9.5, y - 7.5, x + 2.8, y - 1.0);
                p.line_to(x, y + 1.0);
            } else {
                p.move_to(x, y - 6.8);
                p.line_to(x, y + 1.0);
            }
            let ink = Color::from_rgba8(20, 20, 28, 255);
            if let Some(path) = p.finish() { stroke_round(&mut out, &path, ink, 3.0); }
            dot(&mut out, x, y + 5.8, 1.8, ink);
        }
        "pet" => {
            mini_heart(&mut out, 98.0 + 3.0 * wave, 34.0 - phase * 26.0, 1.0);
        }
        "eat" => {
            let x = 64.0;
            let r = (9.6 - frame as f32 * 1.5).max(3.6);
            let y = (98.0 + stride * 5.0).min(112.0);
            dot(&mut out, x, y, r, Color::from_rgba8(238, 94, 75, 255));
            fill(&mut out, &oval(x + 3.0, y - r, 3.8, 2.4), Color::from_rgba8(115, 189, 98, 255));
            paw(&mut out, x - r - 2.0, y + 3.5, 4.8, 4.8, shade, accent);
            paw(&mut out, x + r + 2.0, y + 3.5, 4.8, 4.8, shade, accent);
        }
        "done" => {
            spark(&mut out, 18.0, 42.0 - lift, 6.8 + 3.6 * wave, accent, highlight);
            spark(&mut out, 105.0, 27.0 + lift * 0.6, 8.6 - 3.4 * wave, Color::from_rgba8(255, 203, 67, 255), highlight);
            spark(&mut out, 110.0, 64.0 - lift, 4.8 + 2.6 * stride, accent, highlight);
        }
        "dizzy" => {
            for i in 0..3 {
                let ang = phase * TAU + i as f32 * (TAU / 3.0);
                let sx = 64.0 + ang.cos() * 34.0;
                let sy = 18.0 + ang.sin() * 7.0;
                spark(&mut out, sx, sy, 5.2 + 1.5 * ang.sin(), Color::from_rgba8(255, 203, 67, 255), highlight);
            }
        }
        _ => {}
    }
    out
}
