//! Compact, portable plush-vector pet designs. Both apps and the desktop player
//! pass `pet_id` across process boundaries, so every companion travels as crisp
//! procedural vector artwork with zero bitmap/pixel-art sprites.
// cockpit-size: Plush-vector companion parsing, shading, facial features, and clip rendering share tightly coupled tiny-skia helpers.
use image::{Rgba, RgbaImage, imageops};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, Rect,
    SpreadMode, Stroke, Transform,
};

// Persisted indices in simple:<shape>:<eyes>:<rgb>. Keep both tables append-only.
pub(crate) const SHAPES: [(&str, &str); 16] = [
    ("Bloom", "Flor"),
    ("Orb", "Esfera"),
    ("Peak", "Triángulo"),
    ("Pebble", "Piedrita"),
    ("Bunny", "Conejito"),
    ("Heart", "Corazón"),
    ("Diamond", "Rombo"),
    ("Bear", "Osito"),
    ("Skipper", "Velita"),
    ("Seedling", "Brote"),
    ("Tide", "Marea"),
    ("Comet", "Cometa"),
    ("Nimbus", "Nube"),
    ("Luma", "Lucero"),
    ("Dew", "Gotita"),
    ("Mochi", "Mochi"),
];
pub(crate) const EYES: [(&str, &str); 4] = [
    ("Flight", "Vuelo"),
    ("Wings", "Alas"),
    ("North star", "Estrella"),
    ("Orbit", "Órbita"),
];
pub(crate) const COLORS: [u32; 10] = [
    0xe7eaf7, 0xf56ba8, 0xd366dc, 0xa361ff, 0x5984ff, 0x15b7f5, 0x15bfa7, 0xb7d924, 0xffcb43,
    0xff8267,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Simple {
    pub shape: usize,
    pub eyes: usize,
    pub color: u32,
}

impl Simple {
    pub fn parse(id: &str) -> Option<Self> {
        let mut parts = id.strip_prefix("simple:")?.split(':');
        let shape = parts.next()?.parse().ok()?;
        let eyes = parts.next()?.parse().ok()?;
        let hex = parts.next()?;
        if parts.next().is_some()
            || hex.len() != 6
            || !hex.bytes().all(|b| b.is_ascii_hexdigit())
            || shape >= SHAPES.len()
            || eyes >= EYES.len()
        {
            return None;
        }
        Some(Self {
            shape,
            eyes,
            color: u32::from_str_radix(hex, 16).ok()?,
        })
    }

    /// Gracefully upgrades legacy saved pixel-pet IDs into smooth original vector pets.
    pub fn migrate_legacy(id: &str, fallback_color: u32) -> Option<Self> {
        let (shape, eyes, color) = match id {
            "gato" => (4, 1, 0xf56ba8),
            "oso" => (7, 0, 0xffcb43),
            "rana" => (14, 0, 0x15bfa7),
            "pollito" => (15, 0, 0xffcb43),
            "fantasma" => (12, 3, 0xa361ff),
            "zorro" => (4, 1, 0xff8267),
            "pinguino" => (14, 0, 0x5984ff),
            "brote" => (9, 0, 0xb7d924),
            "robot" => (1, 3, 0x15b7f5),
            "perro" => (7, 0, 0xff8267),
            "pulpo" => (10, 1, 0xf56ba8),
            "estrella" => (13, 2, 0xffcb43),
            "hongo" => (15, 1, 0xd366dc),
            "panda" => (7, 3, 0xe7eaf7),
            "pato" => (8, 0, 0xffcb43),
            "foca" => (12, 0, 0x15b7f5),
            _ => return None,
        };
        let color = if fallback_color != 0 { fallback_color } else { color };
        Some(Self { shape, eyes, color })
    }

    /// Resolves any saved pet ID (vector, legacy pixel ID, or icon-only `None`) into a vector pet.
    pub fn resolve(id: Option<&str>, accent: u32) -> Self {
        id.and_then(|raw| Self::parse(raw).or_else(|| Self::migrate_legacy(raw, accent)))
            .unwrap_or(Self {
                shape: 0,
                eyes: 0,
                color: accent,
            })
    }

    pub fn id(self) -> String {
        format!("simple:{}:{}:{:06x}", self.shape, self.eyes, self.color)
    }

    #[allow(dead_code)]
    pub fn accent(self) -> String {
        format!("#{:06x}", self.color)
    }
}

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Path {
    PathBuilder::from_oval(Rect::from_xywh(x - rx, y - ry, rx * 2., ry * 2.).unwrap()).unwrap()
}

#[path = "gestures.rs"]
mod gestures;
#[path = "silhouettes.rs"]
mod silhouettes;
use gestures::Beat;
use silhouettes::outline;

fn tint(rgb: u32, light: f32) -> Color {
    let component = |shift: u32| {
        let x = ((rgb >> shift) & 255) as f32 / 255.;
        x * (1. - light.abs()) + light.max(0.)
    };
    Color::from_rgba(component(16), component(8), component(0), 1.).unwrap()
}

fn tint_alpha(rgb: u32, light: f32, alpha: f32) -> Color {
    let c = tint(rgb, light);
    Color::from_rgba(c.red(), c.green(), c.blue(), alpha).unwrap()
}

fn fill(canvas: &mut Pixmap, path: &Path, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    canvas.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn fill_atop(canvas: &mut Pixmap, path: &Path, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.blend_mode = tiny_skia::BlendMode::SourceAtop;
    canvas.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn pixels(canvas: Pixmap) -> RgbaImage {
    RgbaImage::from_fn(128, 128, |x, y| {
        let p = canvas.pixel(x, y).unwrap().demultiply();
        Rgba([p.red(), p.green(), p.blue(), p.alpha()])
    })
}

/// A single line weight, open center and swept lenses remain legible at 14 logical px.
pub(crate) fn glyph(id: Option<&str>, accent: u32) -> RgbaImage {
    let shape = id
        .and_then(|raw| Simple::parse(raw).or_else(|| Simple::migrate_legacy(raw, accent)))
        .map(|s| s.shape)
        .unwrap_or(0);
    let mut canvas = Pixmap::new(128, 128).unwrap();
    let color = tint(accent, 0.);
    let mut paint = Paint::default();
    paint.set_color(color);
    canvas.stroke_path(
        &outline(shape),
        &paint,
        &Stroke {
            width: 10.,
            line_join: tiny_skia::LineJoin::Round,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );
    let (cx, cy, _) = face(shape);
    for dir in [-1., 1.] {
        fill(&mut canvas, &lens(cx + dir * 16., cy, dir, 10.), color);
    }
    pixels(canvas)
}

// Optical center of the head and half the eye spacing. Ears, leaves and
// tails contribute to the silhouette, but not to the center of the face.
fn face(shape: usize) -> (f32, f32, f32) {
    match shape {
        0 => (64., 68., 14.),
        2 => (64., 76., 13.),
        3 => (65., 68., 15.),
        4 => (64., 79., 16.),
        5 => (64., 58., 14.),
        6 => (64., 64., 13.),
        7 => (64., 68., 17.),
        8 => (65., 82., 14.),
        9 => (64., 83., 15.),
        10 => (64., 58., 16.),
        11 => (58., 75., 14.),
        12 => (64., 69., 15.),
        13 => (64., 69., 14.),
        14 => (64., 77., 15.),
        15 => (64., 76., 16.),
        _ => (64., 63., 14.),
    }
}

fn details(canvas: &mut Pixmap, pet: Simple) {
    let shade = tint(pet.color, -0.19);
    let light = tint(pet.color, 0.46);
    let gloss = Color::from_rgba(1., 1., 1., 0.24).unwrap();
    let soft_rim = Color::from_rgba(1., 1., 1., 0.14).unwrap();
    // Subtle plush crown highlight clipped cleanly to the silhouette.
    let (cx, cy, _) = face(pet.shape);
    fill_atop(canvas, &oval(cx - 10., (cy - 28.).max(22.), 26., 13.), soft_rim);
    match pet.shape {
        4 => {
            for side in [-1., 1.] {
                let mut ear = PathBuilder::new();
                ear.move_to(64. + side * 18., 45.);
                ear.cubic_to(
                    64. + side * 43.,
                    9.,
                    64. + side * 18.,
                    6.,
                    64. + side * 13.,
                    43.,
                );
                ear.close();
                fill_atop(canvas, &ear.finish().unwrap(), shade);
            }
        }
        7 => {
            for x in [31., 97.] {
                fill_atop(canvas, &oval(x, 32., 10., 10.), shade);
            }
            fill_atop(canvas, &oval(64., 86., 13., 10.), light);
        }
        9 => {
            let mut veins = PathBuilder::new();
            veins.move_to(55., 37.);
            veins.quad_to(39., 35., 32., 23.);
            veins.quad_to(47., 26., 55., 37.);
            veins.move_to(70., 36.);
            veins.quad_to(78., 21., 96., 17.);
            veins.quad_to(87., 32., 70., 36.);
            fill_atop(canvas, &veins.finish().unwrap(), light);
        }
        12 => {
            // Soft pillowy cloud puff highlights on Nimbus's top domes.
            fill_atop(canvas, &oval(52., 34., 16., 9.), gloss);
            fill_atop(canvas, &oval(88., 38., 11., 7.), soft_rim);
        }
        13 => {
            // Subtle glowing starlight sheen inside Luma's crown tip.
            fill_atop(canvas, &oval(64., 31., 8., 11.), gloss);
            fill_atop(canvas, &oval(31., 54., 8., 5.), soft_rim);
        }
        14 => {
            // Dewdrop specular crescent along the upper-left curve.
            fill_atop(canvas, &oval(46., 49., 6.5, 13.), gloss);
            fill_atop(canvas, &oval(42., 65., 3.2, 4.5), gloss);
        }
        15 => {
            // Mochi's plush crown sheen and soft belly pillow glow.
            fill_atop(canvas, &oval(57., 29., 7., 4.5), gloss);
            fill_atop(canvas, &oval(64., 96., 24., 10.), soft_rim);
        }
        _ => {}
    }
}

// A pair of swept flight goggles. Keep the frame anchored while the irises
// follow the cursor, so even a small face reads as a single character.
fn lens(x: f32, y: f32, side: f32, size: f32) -> Path {
    let sx = side * size;
    let mut p = PathBuilder::new();
    p.move_to(x - sx, y - 0.12 * size);
    p.quad_to(x - sx, y - size * 0.86, x - sx * 0.35, y - size * 0.9);
    p.line_to(x + sx * 0.88, y - size);
    p.quad_to(x + sx * 1.2, y - size, x + sx, y - size * 0.18);
    p.line_to(x + sx * 0.94, y + size * 0.27);
    p.cubic_to(
        x + sx * 0.74,
        y + size * 1.28,
        x - sx,
        y + size * 1.32,
        x - sx,
        y - size * 0.12,
    );
    p.close();
    p.finish().unwrap()
}

fn arc(canvas: &mut Pixmap, x: f32, y: f32, half: f32, bend: f32, width: f32, color: Color) {
    let mut p = PathBuilder::new();
    p.move_to(x - half, y);
    p.quad_to(x, y + bend, x + half, y);
    let mut paint = Paint::default();
    paint.set_color(color);
    canvas.stroke_path(
        &p.finish().unwrap(),
        &paint,
        &Stroke {
            width,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );
}

fn brow(canvas: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color) {
    let mut p = PathBuilder::new();
    p.move_to(x0, y0);
    p.line_to(x1, y1);
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.blend_mode = tiny_skia::BlendMode::SourceAtop;
    canvas.stroke_path(
        &p.finish().unwrap(),
        &paint,
        &Stroke {
            width,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );
}

fn star_path(x: f32, y: f32, outer: f32, inner: f32) -> Path {
    let mut star = PathBuilder::new();
    star.move_to(x, y - outer);
    for (a, b) in [
        (inner, -inner),
        (outer, 0.),
        (inner, inner),
        (0., outer),
        (-inner, inner),
        (-outer, 0.),
        (-inner, -inner),
    ] {
        star.line_to(x + a, y + b);
    }
    star.close();
    star.finish().unwrap()
}

fn eye(canvas: &mut Pixmap, style: usize, x: f32, y: f32, side: f32, ink: Color, glint: Color) {
    match style {
        1 => {
            // Winged lid with primary and crisp secondary glossy highlight dots.
            let mut p = PathBuilder::new();
            p.move_to(x - side * 8., y);
            p.quad_to(x - side * 4., y - 9., x + side * 5., y - 6.);
            p.quad_to(x + side * 9., y - 5., x + side * 11., y - 10.);
            p.cubic_to(
                x + side * 11.,
                y + 8.,
                x - side * 5.,
                y + 11.,
                x - side * 8.,
                y,
            );
            p.close();
            fill(canvas, &p.finish().unwrap(), ink);
            fill(canvas, &oval(x - 1.2, y - 2.6, 2.8, 1.55), glint);
            fill(canvas, &oval(x + 2.6, y + 2.2, 1.15, 1.15), glint);
        }
        2 => {
            fill(canvas, &star_path(x, y, 10., 3.), ink);
            fill(canvas, &oval(x - 0.8, y - 0.8, 2.2, 2.2), glint);
        }
        3 => {
            fill(canvas, &oval(x, y, 8., 8.), ink);
            fill(canvas, &oval(x, y, 4.5, 4.5), glint);
            fill(canvas, &oval(x, y, 2.6, 2.6), ink);
            fill(canvas, &oval(x - 2.3, y - 2.4, 1.35, 1.35), glint);
        }
        _ => {
            // A tapered, horizontally cut iris with a pair of glossy glints.
            fill(canvas, &lens(x, y, side, 7.9), ink);
            fill(canvas, &oval(x - 2.5, y - 3.1, 2.8, 1.65), glint);
            fill(canvas, &oval(x + 2.7, y + 2.1, 1.35, 1.35), glint);
        }
    }
}

impl Simple {
    pub fn render(self, look: usize, blink: bool, lift: u32, grounded: bool) -> RgbaImage {
        self.pose(look, blink, lift, grounded, Beat::new("idle", 0, 1))
    }

    fn pose(self, look: usize, blink: bool, lift: u32, grounded: bool, beat: Beat) -> RgbaImage {
        let mut canvas = Pixmap::new(128, 128).unwrap();
        let contour = outline(self.shape);

        let mut body = Paint::default();
        body.shader = LinearGradient::new(
            Point::from_xy(35., 10.),
            Point::from_xy(86., 120.),
            vec![
                GradientStop::new(0., tint(self.color, 0.34)),
                GradientStop::new(0.52, tint(self.color, 0.)),
                GradientStop::new(1., tint(self.color, -0.18)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        canvas.fill_path(
            &contour,
            &body,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        details(&mut canvas, self);

        // Older profiles may carry arbitrary RGB values, including near-black.
        let [_, r, g, b] = self.color.to_be_bytes().map(u32::from);
        let dark = Color::from_rgba8(27, 24, 37, 255);
        let (ink, glint) = if 54 * r + 183 * g + 19 * b < 96 * 256 {
            (Color::WHITE, dark)
        } else {
            (dark, Color::WHITE)
        };
        let (cx, cy, spacing) = face(self.shape);

        // Soft rosy cheeks (warmer & stronger on happy/social/creative states), clipped inside body.
        let happy_state = matches!(
            beat.action,
            "pet" | "done" | "greet" | "hop-sync" | "basic" | "creative"
        );
        let cheek_alpha = if happy_state { 0.42 } else { 0.22 };
        let cheek_color = Color::from_rgba(1.0, 0.45, 0.62, cheek_alpha).unwrap();
        for dir in [-1., 1.] {
            fill_atop(
                &mut canvas,
                &oval(cx + dir * (spacing + 8.), cy + 14.5, 6.2, 3.6),
                cheek_color,
            );
        }

        if matches!(self.shape, 4 | 7) {
            let nose_y = cy + 19.;
            let width = if self.shape == 4 { 3.5 } else { 5. };
            let mut nose = PathBuilder::new();
            nose.move_to(cx, nose_y + 3.);
            nose.quad_to(cx - width * 2., nose_y - 3., cx, nose_y - 3.);
            nose.quad_to(cx + width * 2., nose_y - 3., cx, nose_y + 3.);
            fill(&mut canvas, &nose.finish().unwrap(), ink);
        }
        if !matches!(self.shape, 4 | 7) {
            beat.mouth(&mut canvas, cx, cy + 15., ink);
        }

        let dx = ((look % 3) as f32 - 1.) * 3.;
        let dy = (((look / 3) % 3) as f32 - 1.) * 2.5;
        let lens_color = if glint == Color::WHITE {
            tint(self.color, 0.83)
        } else {
            tint(self.color, -0.6)
        };
        arc(&mut canvas, cx, cy - 1., spacing, -4., 4., ink);

        let happy_crescent = matches!(beat.action, "pet" | "done" | "greet" | "hop-sync");
        let sparkle_eyes = beat.action == "creative";
        let coding_visor = beat.action == "coding";
        let sleepy_lids = beat.action == "sleep";
        let curious_eyes = matches!(beat.action, "curious" | "permission");
        let worried_brows = beat.action == "error";

        for dir in [-1., 1.] {
            let anchor = cx + dir * spacing;
            fill(&mut canvas, &lens(anchor, cy, dir, 14.), ink);
            fill(&mut canvas, &lens(anchor, cy, dir, 11.9), lens_color);
            let x = anchor + dx;
            let y = cy + dy;
            if beat.action == "dizzy" {
                let phase = beat.phase;
                let mut spiral = PathBuilder::new();
                spiral.move_to(x, y);
                for i in 1..=48 {
                    let t = i as f32 / 48.;
                    let (sy, sx) = (std::f32::consts::TAU * (1.5 * t + phase)).sin_cos();
                    spiral.line_to(x + dir * sx * t * 10., y + sy * t * 10.);
                }
                let mut paint = Paint::default();
                paint.set_color(ink);
                canvas.stroke_path(
                    &spiral.finish().unwrap(),
                    &paint,
                    &Stroke {
                        width: 3.4,
                        line_cap: tiny_skia::LineCap::Round,
                        ..Default::default()
                    },
                    Transform::identity(),
                    None,
                );
                continue;
            }
            if sleepy_lids {
                // Peaceful drooping shut eyelids.
                arc(&mut canvas, anchor, cy + 2., 6.5, 4.5, 3.2, ink);
                continue;
            }
            if happy_crescent && blink {
                // Joyful upward crescent eyes (`^^`).
                arc(&mut canvas, anchor, cy + 2.5, 6.2, -6.5, 3.4, ink);
                continue;
            }
            if blink {
                arc(&mut canvas, anchor, cy + 1., 6., 4., 3.4, ink);
                continue;
            }
            if sparkle_eyes {
                // Sparkling creative star-in-eye expression!
                fill(&mut canvas, &oval(x, y, 7.6, 7.6), ink);
                let pulse = 4.2 + 1.2 * (beat.phase * std::f32::consts::TAU).sin();
                fill(&mut canvas, &star_path(x - 0.5, y - 0.5, pulse, pulse * 0.32), glint);
                fill(&mut canvas, &oval(x + 3.2, y + 2.8, 1.3, 1.3), glint);
                continue;
            }
            if curious_eyes {
                // Slightly widened glossy eyes for curiosity/attention.
                fill(&mut canvas, &oval(x, y, 8.2, 8.6), ink);
                fill(&mut canvas, &oval(x - 2.6, y - 3.0, 2.9, 2.0), glint);
                fill(&mut canvas, &oval(x + 2.6, y + 2.4, 1.4, 1.4), glint);
                continue;
            }
            eye(&mut canvas, self.eyes, x, y, dir, ink, glint);
            if coding_visor {
                // Translucent glowing coder visor scanline across each lens.
                let scan = (beat.phase * std::f32::consts::TAU).sin() * 2.5;
                let visor_tint = tint_alpha(self.color, 0.35, 0.32);
                fill_atop(
                    &mut canvas,
                    &oval(anchor, cy - 2. + scan * 0.3, 10.5, 3.6),
                    visor_tint,
                );
            }
        }

        // Expressive micro-brows clipped strictly to the silhouette.
        if coding_visor {
            // Focused concentrated brows angled subtly inward.
            brow(&mut canvas, cx - spacing - 7., cy - 16., cx - spacing + 6., cy - 13.5, 2.6, ink);
            brow(&mut canvas, cx + spacing + 7., cy - 16., cx + spacing - 6., cy - 13.5, 2.6, ink);
        } else if worried_brows {
            // Worried raised inner brows on error.
            brow(&mut canvas, cx - spacing - 7., cy - 13., cx - spacing + 5., cy - 16.5, 2.6, ink);
            brow(&mut canvas, cx + spacing + 7., cy - 13., cx + spacing - 5., cy - 16.5, 2.6, ink);
        } else if curious_eyes {
            // Asymmetric inquisitive brow lift!
            brow(&mut canvas, cx - spacing - 6., cy - 15.5, cx - spacing + 5., cy - 16.5, 2.4, ink);
            brow(&mut canvas, cx + spacing - 5., cy - 18.5, cx + spacing + 6., cy - 16.5, 2.4, ink);
        }

        let idle_pose =
            matches!(beat.action, "idle" | "portrait") || beat.action.starts_with("look-");
        let canvas_base = (grounded && idle_pose).then(|| {
            canvas
                .data()
                .chunks_exact(128 * 4)
                .rposition(|row| row.chunks_exact(4).any(|p| p[3] > 0))
                .map(|y| 127 - y as u32)
                .unwrap_or(0)
        });
        let image = pixels(beat.animate(self, canvas));
        // Use a common baseline across a gesture so a hop or smooth idle breath remains visible.
        let base = if let Some(b) = canvas_base {
            b
        } else if grounded
            && matches!(
                beat.action,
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
            ) {
            9
        } else if grounded {
            (0..128)
                .find(|n| (0..128).any(|x| image.get_pixel(x, 127 - n)[3] > 0))
                .unwrap_or(0)
        } else {
            0
        };
        if base == lift {
            return image;
        }
        let mut aligned = RgbaImage::new(128, 128);
        imageops::overlay(&mut aligned, &image, 0, i64::from(base) - i64::from(lift));
        aligned
    }
}

#[cfg(test)]
#[path = "simple_tests.rs"]
mod tests;

pub(super) fn state_spec(pose: &str) -> (usize, u32) {
    match pose {
        "paused" => (1, 1300),
        "idle" | "portrait" => (16, 75),
        p if p.starts_with("look-") => (16, 75),
        "walk" | "climb" => (12, 38),
        "drag" => (12, 40),
        "eat" => (14, 52),
        "pet" => (14, 50),
        "thinking" => (18, 60),
        "permission" => (16, 55),
        "error" => (16, 42),
        "done" => (20, 44),
        "sleep" => (16, 140),
        "dizzy" => (16, 42),
        "greet" => (16, 48),
        "hop-sync" => (16, 45),
        "curious" => (16, 55),
        "coding" => (18, 65),
        "creative" => (18, 55),
        "basic" => (18, 65),
        _ => (12, 50),
    }
}

pub(super) fn frame_delay_ms(pose: &str, i: usize, count: usize) -> u32 {
    let idle = matches!(pose, "idle" | "portrait") || pose.starts_with("look-");
    match (pose, i) {
        ("paused", _) => 1300,
        ("done", idx) if idx + 1 == count => 1400,
        // Natural double-blink cadence: calm open hold -> quick blink -> brief open -> second blink -> 12 smooth breathing frames.
        (_, 0) if idle => 1150,
        (_, 1) if idle => 80,
        (_, 2) if idle => 105,
        (_, 3) if idle => 80,
        _ if idle => 75,
        _ => state_spec(pose).1,
    }
}

pub(super) fn animation(
    pet: Simple,
    action: &'static str,
    mono: bool,
    grounded: bool,
) -> std::sync::Arc<gpui::RenderImage> {
    use std::sync::{Arc, LazyLock, Mutex};
    type Cache = super::cache::Clips<(Simple, &'static str, bool, bool)>;
    static CLIPS: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::new(32 << 20)));
    let mut clips = CLIPS.lock().unwrap();
    let key = (pet, action, mono, grounded);
    if let Some(pic) = clips.get(&key) {
        return pic;
    }
    let pose = super::canonical_action(action);
    let (count, _) = state_spec(pose);
    let frames = (0..count)
        .map(|i| {
            let beat = Beat::new(pose, i, count);
            let (look, blink) = beat.gaze();
            let ms = frame_delay_ms(pose, i, count);
            let mut rgba = super::orient(pet.pose(look, blink, 0, grounded, beat), action);
            for p in rgba.pixels_mut() {
                if mono {
                    let gray =
                        ((54 * p[0] as u32 + 183 * p[1] as u32 + 19 * p[2] as u32) >> 8) as u8;
                    p.0[..3].fill(gray);
                } else {
                    p.0.swap(0, 2);
                }
            }
            image::Frame::from_parts(rgba, 0, 0, image::Delay::from_numer_denom_ms(ms, 1))
        })
        .collect::<Vec<_>>();
    let clip = Arc::new(gpui::RenderImage::new(frames));
    clips.insert(key, clip.clone());
    clip
}
