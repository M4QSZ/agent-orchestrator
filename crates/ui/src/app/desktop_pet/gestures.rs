//! Motion for custom silhouettes. Use the pixel catalog's beats, never its artwork.
use super::*;
use std::f32::consts::TAU;
use tiny_skia::{FilterQuality, PixmapPaint};

#[derive(Clone, Copy)]
pub(super) struct Beat {
    pub action: &'static str,
    pub frame: usize,
    pub phase: f32,
}

impl Beat {
    pub fn new(action: &'static str, frame: usize, count: usize) -> Self {
        Self {
            action,
            frame,
            phase: frame as f32 / count as f32,
        }
    }

    pub fn gaze(self) -> (usize, bool) {
        let k = self.frame;
        match self.action {
            "walk" => (5, false),
            "climb" => (2, false),
            "drag" => ([7, 6, 7, 8][k % 4], false),
            "thinking" => (if k < 4 { 0 } else { 2 }, k == 4),
            "permission" => (2, k == 5),
            "error" => (7, k == 2 || k == 6),
            "pet" => (4, k != 3),
            "eat" => (7, k == 2),
            "done" => (4, (2..=5).contains(&k)),
            "greet" => (5, k == 2),
            "sleep" => (4, true),
            _ => (
                self.action
                    .strip_prefix("look-")
                    .and_then(|n| n.parse().ok())
                    .filter(|n: &usize| *n < 9)
                    .unwrap_or(4),
                k == 3,
            ),
        }
    }

    pub fn mouth(self, canvas: &mut Pixmap, x: f32, y: f32, ink: Color) {
        match self.action {
            "drag" | "permission" | "eat" if self.action != "eat" || self.frame % 2 == 0 => {
                fill(canvas, &oval(x, y + 2., 3.5, 4.), ink)
            }
            "error" => arc(canvas, x, y + 4., 5., -6., 3., ink),
            "thinking" => arc(canvas, x + 2., y + 2., 3., 0., 3., ink),
            "pet" | "greet" | "done" => arc(canvas, x, y, 6., 8., 3., ink),
            _ => arc(canvas, x, y, 4.5, 5., 2.8, ink),
        }
    }

    pub fn animate(self, pet: Simple, body: Pixmap) -> Pixmap {
        let k = self.frame;
        let (wave, stride) = (self.phase * TAU).sin_cos();
        let step = wave.abs();
        // Preserve a planted foot throughout each step and articulate the other
        // independently. Climbing reaches higher and leads with a forepaw.
        let (lean, dx, lift, stretch) = match self.action {
            "walk" => (0.045 * stride, 0., step * 4., 1. - step * 0.04),
            "climb" => (0.065 * stride, 1., step * 2., 1. + step * 0.03),
            "drag" => (0.14 * wave, 0., 2. + stride * 2., 1.04),
            "eat" => (0.04 * wave, 0., 0., 0.97 + 0.03 * stride),
            "pet" => (-0.09 + wave * 0.055, 0., 2. + 2. * wave, 0.96),
            "thinking" => (0.045 * wave, 0., 2. - 2. * stride, 1.),
            "permission" => (0., 0., (1. - stride) * 3., 1.),
            "error" => (
                0.,
                if k < 6 {
                    4. * (k as f32 * 2.4).sin()
                } else {
                    0.
                },
                0.,
                0.97,
            ),
            "done" => (
                0.055 * wave,
                0.,
                11. * (1. - stride).max(0.) * 0.5,
                1. - 0.05 * stride,
            ),
            "greet" => (-0.055 + 0.045 * wave, -3., step * 4., 1.),
            "dizzy" => (0.13 * wave, stride * 3., 2. - 2. * stride, 1.),
            "sleep" => (0., 0., 0., 1. - 0.03 * k as f32),
            _ => return body,
        };
        let locomotion = matches!(self.action, "walk" | "climb");
        let extra = matches!(
            self.action,
            "done" | "thinking" | "permission" | "greet" | "eat" | "pet" | "error"
        );
        let scale = if extra { 0.82 } else { 0.90 };
        let (sn, cs) = lean.sin_cos();
        let (a, b, c, d) = (
            cs * scale,
            sn * scale,
            -sn * scale * stretch,
            cs * scale * stretch,
        );
        let foot = if locomotion {
            112.
        } else if self.action == "drag" || self.action == "dizzy" {
            112.
        } else {
            117.
        };
        let bottom = body
            .data()
            .chunks_exact(128 * 4)
            .rposition(|row| row.chunks_exact(4).any(|p| p[3] > 0))
            .unwrap_or(112) as f32;
        let xf = Transform::from_row(
            a,
            b,
            c,
            d,
            64. + dx - 64. * a - bottom * c,
            foot - lift - 64. * b - bottom * d,
        );
        let mut out = Pixmap::new(128, 128).unwrap();
        let accent = tint(pet.color, 0.28);
        let shade = tint(pet.color, -0.24);
        let highlight = tint(pet.color, 0.76);
        let dot = |pix: &mut Pixmap, x, y, r, color| fill(pix, &oval(x, y, r, r), color);
        let paw = |pix: &mut Pixmap, x, y, rx, ry| {
            fill(pix, &oval(x, y, rx, ry), shade);
            fill(pix, &oval(x, y - 1., rx - 1.2, ry - 1.2), accent);
        };
        out.draw_pixmap(
            0,
            0,
            body.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            },
            xf,
            None,
        );
        if locomotion {
            for dir in [-1., 1.] {
                let reach = if self.action == "climb" { 13. } else { 9. };
                paw(
                    &mut out,
                    64. + dir * (11. + reach * stride),
                    113. - (dir * wave).max(0.) * 8.,
                    9.,
                    5.,
                );
            }
            if self.action == "climb" {
                paw(&mut out, 95. + stride * 11., 108. - 5. * wave, 7., 6.);
            }
        }
        let spark = |pix: &mut Pixmap, x: f32, y: f32, r: f32| {
            let mut p = PathBuilder::new();
            p.move_to(x, y - r);
            for (u, v) in [
                (0.24, -0.24),
                (0.84, 0.),
                (0.24, 0.24),
                (0., 1.),
                (-0.24, 0.24),
                (-0.84, 0.),
                (-0.24, -0.24),
            ] {
                p.line_to(x + u * r, y + v * r);
            }
            p.close();
            fill(pix, &p.finish().unwrap(), accent);
            dot(pix, x, y, r * 0.17, highlight);
        };
        match self.action {
            "greet" => {
                paw(&mut out, 106. + 6. * wave, 63. + 8. * stride, 8., 10.);
                arc(
                    &mut out,
                    108. + 4. * wave,
                    44. + 8. * stride,
                    7.,
                    -6.,
                    3.,
                    accent,
                );
            }
            "thinking" => {
                for n in 0..3 {
                    let r = 3.5 + (self.phase * TAU - n as f32 * 1.3).cos();
                    dot(&mut out, 82. + n as f32 * 15., 17., r, accent);
                }
            }
            "permission" | "error" => {
                let (x, y) = (106. + dx, 23. - lift);
                dot(&mut out, x, y, 14., shade);
                dot(&mut out, x, y, 12., accent);
                let mut p = PathBuilder::new();
                if self.action == "permission" {
                    p.move_to(x - 4., y - 4.);
                    p.cubic_to(x - 4., y - 11., x + 10., y - 8., x + 3., y - 1.);
                    p.line_to(x, y + 1.);
                } else {
                    p.move_to(x, y - 7.);
                    p.line_to(x, y + 1.);
                }
                let mut pen = Paint::default();
                pen.set_color(Color::from_rgba8(30, 24, 41, 255));
                out.stroke_path(
                    &p.finish().unwrap(),
                    &pen,
                    &Stroke {
                        width: 3.2,
                        line_cap: tiny_skia::LineCap::Round,
                        ..Default::default()
                    },
                    Transform::identity(),
                    None,
                );
                dot(&mut out, x, y + 6., 1.8, Color::from_rgba8(30, 24, 41, 255));
            }
            "pet" => {
                let (x, y) = (98. + 3. * wave, 34. - self.phase * 27.);
                let mut heart = PathBuilder::new();
                heart.move_to(x, y + 10.);
                heart.cubic_to(x - 24., y - 5., x - 5., y - 14., x, y - 5.);
                heart.cubic_to(x + 5., y - 14., x + 24., y - 5., x, y + 10.);
                fill(
                    &mut out,
                    &heart.finish().unwrap(),
                    Color::from_rgba8(255, 105, 148, 255),
                );
            }
            "eat" => {
                let mut point = Point::from_xy(face(pet.shape).0, face(pet.shape).1 + 20.);
                xf.map_point(&mut point);
                let (x, y) = (point.x, point.y);
                let r = 10. - k as f32 * 1.6;
                let y = (y + 12. + stride * 6.).min(113.);
                dot(&mut out, x, y, r, Color::from_rgba8(238, 94, 75, 255));
                fill(
                    &mut out,
                    &oval(x + 3., y - r, 4., 2.5),
                    Color::from_rgba8(115, 189, 98, 255),
                );
                paw(&mut out, x - r - 2., y + 4., 5., 5.);
                paw(&mut out, x + r + 2., y + 4., 5., 5.);
            }
            "done" => {
                spark(&mut out, 17., 43. - lift, 7. + 4. * wave);
                spark(&mut out, 105., 27. + lift, 9. - 4. * wave);
                spark(&mut out, 111., 65. - lift, 5. + 3. * stride);
            }
            _ => {}
        }
        out
    }
}
