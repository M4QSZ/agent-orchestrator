//! Expressive procedural motion & micro-animations for plush-vector companions.
use super::*;
use std::f32::consts::TAU;
use tiny_skia::{FilterQuality, PixmapPaint};

#[derive(Clone, Copy)]
pub(super) struct Beat {
    pub action: &'static str,
    pub frame: usize,
    pub count: usize,
    pub phase: f32,
}

impl Beat {
    pub fn new(action: &'static str, frame: usize, count: usize) -> Self {
        Self {
            action,
            frame,
            count,
            phase: frame as f32 / count.max(1) as f32,
        }
    }

    pub fn gaze(self) -> (usize, bool) {
        let k = self.frame;
        match self.action {
            "walk" => (5, false),
            "climb" => (2, false),
            "drag" => ([7, 6, 7, 8][((self.phase * 4.0) as usize) % 4], false),
            "thinking" => (
                if self.phase < 0.5 { 0 } else { 2 },
                (0.48..0.58).contains(&self.phase),
            ),
            "permission" => (2, self.phase >= 0.82),
            "error" => (
                7,
                (0.24..0.34).contains(&self.phase) || (0.68..0.78).contains(&self.phase),
            ),
            "pet" => (4, !(0.72..0.88).contains(&self.phase)),
            "eat" => (7, (0.45..0.58).contains(&self.phase)),
            "done" => (4, (0.20..0.68).contains(&self.phase)),
            "greet" => (
                5,
                (0.16..0.44).contains(&self.phase) || (0.64..0.76).contains(&self.phase),
            ),
            "hop-sync" => (
                5,
                (0.16..0.30).contains(&self.phase) || (0.50..0.64).contains(&self.phase),
            ),
            "curious" => ([5, 5, 2, 5, 8, 5][((self.phase * 6.0) as usize) % 6], false),
            "coding" => (
                [3, 4, 5, 4, 3, 4][((self.phase * 6.0) as usize) % 6],
                self.phase >= 0.84,
            ),
            "creative" => ([1, 2, 4, 0, 1, 4][((self.phase * 6.0) as usize) % 6], false),
            "basic" => (
                [4, 4, 5, 4, 3, 4][((self.phase * 6.0) as usize) % 6],
                (0.48..0.60).contains(&self.phase),
            ),
            "sleep" => (4, true),
            _ => (
                self.action
                    .strip_prefix("look-")
                    .and_then(|n| n.parse().ok())
                    .filter(|n: &usize| *n < 9)
                    .unwrap_or(4),
                k == 1 || k == 3,
            ),
        }
    }

    pub fn mouth(self, canvas: &mut Pixmap, x: f32, y: f32, ink: Color) {
        match self.action {
            "drag" | "permission" | "eat"
                if self.action != "eat" || ((self.phase * 4.0) as usize) % 2 == 0 =>
            {
                fill(canvas, &oval(x, y + 2., 3.5, 4.), ink)
            }
            "curious" => fill(canvas, &oval(x, y + 2., 2.6, 3.0), ink),
            "error" => arc(canvas, x, y + 4., 5., -6., 3., ink),
            "thinking" | "coding" => arc(canvas, x + 1.5, y + 2., 3.2, 0.5, 2.8, ink),
            "sleep" => fill(canvas, &oval(x, y + 2., 2.2, 1.8), ink),
            "pet" | "greet" | "done" | "hop-sync" | "creative" | "basic" => {
                arc(canvas, x, y, 6., 8., 3., ink)
            }
            _ => arc(canvas, x, y, 4.5, 5., 2.8, ink),
        }
    }

    pub fn animate(self, pet: Simple, body: Pixmap) -> Pixmap {
        let idle_pose =
            matches!(self.action, "idle" | "portrait") || self.action.starts_with("look-");
        if idle_pose && self.frame < 4 {
            return body;
        }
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
            "thinking" => (0.05 * wave, 0., 2.5 - 2. * stride, 1.0 - 0.02 * wave),
            "permission" => (0.06 * wave, 0., (1. - stride) * 3., 1.),
            "error" => (
                0.,
                if self.phase < 0.75 {
                    4.2 * (self.phase * TAU * 3.0).sin()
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
            "greet" => (-0.06 + 0.05 * wave, -2.5, step * 5., 1. - 0.03 * step),
            "hop-sync" => (0.04 * wave, 0., 10. * step, 1. + 0.05 * wave),
            "curious" => (0.11 + 0.03 * wave, 1.5, 1.5 * step, 1.0),
            "coding" => (-0.03 * wave, 0., 1.2 * (1. - stride), 0.99 + 0.015 * stride),
            "creative" => (0.05 * wave, 0., 3.0 * step, 1. + 0.025 * wave),
            "basic" => (0.035 * wave, 0., 2.5 * step, 1. - 0.02 * step),
            "dizzy" => (0.13 * wave, stride * 3., 2. - 2. * stride, 1.),
            "sleep" => (0.03 * wave, 0., 0., 0.97 - 0.025 * stride),
            _ if idle_pose => {
                let bp = (self.frame - 4) as f32 / self.count.saturating_sub(4).max(1) as f32;
                let b = 0.5 - 0.5 * (bp * TAU).cos();
                if b <= 0.0 {
                    return body;
                }
                (0., 0., b * 2.2, 1. + b * 0.025)
            }
            _ => return body,
        };
        let locomotion = matches!(self.action, "walk" | "climb");
        let extra = matches!(
            self.action,
            "done"
                | "thinking"
                | "permission"
                | "greet"
                | "hop-sync"
                | "curious"
                | "coding"
                | "creative"
                | "basic"
                | "sleep"
                | "eat"
                | "pet"
                | "error"
        );
        let scale = if idle_pose {
            1.0
        } else if extra {
            0.82
        } else {
            0.90
        };
        let (sn, cs) = lean.sin_cos();
        let (a, b, c, d) = (
            cs * scale,
            sn * scale,
            -sn * scale * stretch,
            cs * scale * stretch,
        );
        let bottom = body
            .data()
            .chunks_exact(128 * 4)
            .rposition(|row| row.chunks_exact(4).any(|p| p[3] > 0))
            .unwrap_or(112) as f32;
        let foot = if idle_pose {
            bottom
        } else if locomotion || self.action == "drag" || self.action == "dizzy" {
            112.
        } else {
            117.
        };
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
        let spark = |pix: &mut Pixmap, x: f32, y: f32, r: f32, col: Color| {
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
            fill(pix, &p.finish().unwrap(), col);
            dot(pix, x, y, r * 0.18, highlight);
        };
        let mini_heart = |pix: &mut Pixmap, x: f32, y: f32, s: f32| {
            let mut heart = PathBuilder::new();
            heart.move_to(x, y + 10. * s);
            heart.cubic_to(
                x - 24. * s,
                y - 5. * s,
                x - 5. * s,
                y - 14. * s,
                x,
                y - 5. * s,
            );
            heart.cubic_to(
                x + 5. * s,
                y - 14. * s,
                x + 24. * s,
                y - 5. * s,
                x,
                y + 10. * s,
            );
            fill(
                pix,
                &heart.finish().unwrap(),
                Color::from_rgba8(255, 105, 148, 255),
            );
        };
        match self.action {
            "greet" => {
                // Waving paw + rising happy heart & spark pop!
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
                mini_heart(&mut out, 97. + 3. * wave, 26. - self.phase * 12., 0.72);
                spark(
                    &mut out,
                    22.,
                    36. - 4. * step,
                    6. + 2.5 * wave,
                    Color::from_rgba8(255, 203, 67, 255),
                );
            }
            "hop-sync" => {
                // Synchronized celebratory pet-to-pet hop with joyful sparks!
                paw(&mut out, 24., 86. - lift, 6., 7.);
                paw(&mut out, 104., 86. - lift, 6., 7.);
                spark(&mut out, 22., 34. - lift * 0.5, 6.5 + 2.5 * wave, accent);
                spark(
                    &mut out,
                    106.,
                    30. - lift * 0.5,
                    7.5 - 2. * wave,
                    Color::from_rgba8(255, 203, 67, 255),
                );
            }
            "curious" => {
                // Curious neighbor glance with floating sparkle & soft question dot.
                spark(&mut out, 106., 26. - 3. * step, 6.5 + 2. * wave, accent);
                dot(&mut out, 95., 38. - 2. * stride, 2.8, highlight);
            }
            "coding" => {
                // Subtle floating `</>` code brackets near upper right.
                let (bx, by) = (102., 22. - 2.5 * wave);
                let mut pen = Paint::default();
                pen.set_color(accent);
                let stroke = Stroke {
                    width: 2.8,
                    line_cap: tiny_skia::LineCap::Round,
                    line_join: tiny_skia::LineJoin::Round,
                    ..Default::default()
                };
                let mut left = PathBuilder::new();
                left.move_to(bx - 7., by - 5.);
                left.line_to(bx - 12., by);
                left.line_to(bx - 7., by + 5.);
                out.stroke_path(&left.finish().unwrap(), &pen, &stroke, Transform::identity(), None);
                let mut right = PathBuilder::new();
                right.move_to(bx + 7., by - 5.);
                right.line_to(bx + 12., by);
                right.line_to(bx + 7., by + 5.);
                out.stroke_path(&right.finish().unwrap(), &pen, &stroke, Transform::identity(), None);
                let mut slash = PathBuilder::new();
                slash.move_to(bx + 2., by - 6.);
                slash.line_to(bx - 2., by + 6.);
                out.stroke_path(&slash.finish().unwrap(), &pen, &stroke, Transform::identity(), None);
            }
            "creative" => {
                // Floating pastel sparkles drifting around the creative pet!
                spark(
                    &mut out,
                    20.,
                    34. - 4. * wave,
                    6.5 + 2.5 * stride,
                    Color::from_rgba8(245, 107, 168, 255),
                );
                spark(
                    &mut out,
                    108.,
                    24. + 3. * stride,
                    8. - 2. * wave,
                    Color::from_rgba8(255, 203, 67, 255),
                );
                spark(
                    &mut out,
                    104.,
                    56. - 3. * wave,
                    5. + 2. * wave,
                    Color::from_rgba8(21, 183, 245, 255),
                );
            }
            "basic" => {
                // Cheerful helper aura spark on top-right.
                spark(&mut out, 104., 28. - 3. * step, 6.5 + 2. * wave, accent);
            }
            "sleep" => {
                // Floating `z` / `Z` gently rising from the sleeping pet.
                let mut pen = Paint::default();
                pen.set_color(accent);
                let stroke = Stroke {
                    width: 2.6,
                    line_cap: tiny_skia::LineCap::Round,
                    line_join: tiny_skia::LineJoin::Round,
                    ..Default::default()
                };
                for (idx, (zx, zy, sz)) in [
                    (92., 34. - self.phase * 10., 5.5),
                    (106., 20. - self.phase * 8., 7.5),
                ]
                .into_iter()
                .enumerate()
                {
                    if idx == 1 && ((self.phase * 2.0) as usize) % 2 == 1 {
                        pen.set_color(highlight);
                    }
                    let mut z = PathBuilder::new();
                    z.move_to(zx - sz, zy - sz);
                    z.line_to(zx + sz, zy - sz);
                    z.line_to(zx - sz, zy + sz);
                    z.line_to(zx + sz, zy + sz);
                    out.stroke_path(&z.finish().unwrap(), &pen, &stroke, Transform::identity(), None);
                }
            }
            "thinking" => {
                for n in 0..3 {
                    let r = 3.5 + (self.phase * TAU - n as f32 * 1.3).cos();
                    dot(&mut out, 82. + n as f32 * 15., 17., r, accent);
                }
                // Subtle contemplative paw tap.
                paw(&mut out, 98., 96. - 2.5 * step, 6., 5.);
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
                mini_heart(&mut out, 98. + 3. * wave, 34. - self.phase * 27., 1.0);
            }
            "eat" => {
                let mut point = Point::from_xy(face(pet.shape).0, face(pet.shape).1 + 20.);
                xf.map_point(&mut point);
                let (x, y) = (point.x, point.y);
                let r = (10.0 - self.phase * 6.4).max(3.6);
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
                spark(&mut out, 17., 43. - lift, 7. + 4. * wave, accent);
                spark(
                    &mut out,
                    105.,
                    27. + lift,
                    9. - 4. * wave,
                    Color::from_rgba8(255, 203, 67, 255),
                );
                spark(&mut out, 111., 65. - lift, 5. + 3. * stride, accent);
            }
            _ => {}
        }
        out
    }
}
