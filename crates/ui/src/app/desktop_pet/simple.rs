//! Compact, portable pet designs. Both apps and the desktop player already pass
//! pet_id across process boundaries, so a simple pet travels with its appearance.
use image::{Rgba, RgbaImage, imageops};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, Rect,
    SpreadMode, Stroke, Transform,
};

// Persisted indices in simple:<shape>:<eyes>:<rgb>. Keep both tables append-only.
pub(crate) const SHAPES: [(&str, &str); 12] = [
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
    pub fn id(self) -> String {
        format!("simple:{}:{}:{:06x}", self.shape, self.eyes, self.color)
    }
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

fn fill(canvas: &mut Pixmap, path: &Path, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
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
        .and_then(Simple::parse)
        .map(|s| s.shape)
        .unwrap_or(match id {
            Some("oso" | "panda" | "rana") => 7,
            Some("gato" | "zorro" | "perro") => SHAPES.len(),
            Some("robot" | "hongo") => 3,
            Some("brote") => 9,
            Some("estrella") => 6,
            Some("pollito" | "pato" | "pinguino" | "foca") => 1,
            _ => 0,
        });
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
        _ => (64., 63., 14.),
    }
}

fn details(canvas: &mut Pixmap, pet: Simple) {
    let shade = tint(pet.color, -0.19);
    let light = tint(pet.color, 0.46);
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
                fill(canvas, &ear.finish().unwrap(), shade);
            }
        }
        7 => {
            for x in [31., 97.] {
                fill(canvas, &oval(x, 32., 10., 10.), shade);
            }
            fill(canvas, &oval(64., 86., 13., 10.), light);
        }
        9 => {
            let mut veins = PathBuilder::new();
            veins.move_to(55., 37.);
            veins.quad_to(39., 35., 32., 23.);
            veins.quad_to(47., 26., 55., 37.);
            veins.move_to(70., 36.);
            veins.quad_to(78., 21., 96., 17.);
            veins.quad_to(87., 32., 70., 36.);
            fill(canvas, &veins.finish().unwrap(), light);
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

fn eye(canvas: &mut Pixmap, style: usize, x: f32, y: f32, side: f32, ink: Color, glint: Color) {
    match style {
        1 => {
            // Winged lid and a small reflected slash.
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
            fill(canvas, &oval(x - 1., y - 2.5, 2.8, 1.45), glint);
        }
        2 => {
            let mut star = PathBuilder::new();
            star.move_to(x, y - 10.);
            for (a, b) in [
                (3., -3.),
                (10., 0.),
                (3., 3.),
                (0., 10.),
                (-3., 3.),
                (-10., 0.),
                (-3., -3.),
            ] {
                star.line_to(x + a, y + b);
            }
            star.close();
            fill(canvas, &star.finish().unwrap(), ink);
            fill(canvas, &oval(x, y, 2.1, 2.1), glint);
        }
        3 => {
            fill(canvas, &oval(x, y, 8., 8.), ink);
            fill(canvas, &oval(x, y, 4.5, 4.5), glint);
            fill(canvas, &oval(x, y, 2.6, 2.6), ink);
        }
        _ => {
            // A tapered, horizontally cut iris with a pair of glints.
            fill(canvas, &lens(x, y, side, 7.9), ink);
            fill(canvas, &oval(x - 2.5, y - 3.1, 2.7, 1.6), glint);
            fill(canvas, &oval(x + 2.7, y + 2.1, 1.3, 1.3), glint);
        }
    }
}

impl Simple {
    pub fn render(self, look: usize, blink: bool, lift: u32, grounded: bool) -> RgbaImage {
        self.pose(look, blink, lift, grounded, Beat::new("idle", 0, 1))
    }

    fn pose(self, look: usize, blink: bool, lift: u32, grounded: bool, beat: Beat) -> RgbaImage {
        let mut canvas = Pixmap::new(128, 128).unwrap();
        let mut body = Paint::default();
        body.shader = LinearGradient::new(
            Point::from_xy(35., 10.),
            Point::from_xy(86., 120.),
            vec![
                GradientStop::new(0., tint(self.color, 0.32)),
                GradientStop::new(0.53, tint(self.color, 0.)),
                GradientStop::new(1., tint(self.color, -0.17)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        canvas.fill_path(
            &outline(self.shape),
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
            if blink {
                arc(&mut canvas, anchor, cy + 1., 6., 4., 3.4, ink);
                continue;
            }
            eye(&mut canvas, self.eyes, x, y, dir, ink, glint);
        }
        let image = pixels(beat.animate(self, canvas));
        // Use a common baseline across a gesture so a hop remains visible.
        let base = if grounded
            && matches!(
                beat.action,
                "done" | "pet" | "permission" | "thinking" | "dizzy" | "greet"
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

pub(super) fn animation(
    pet: Simple,
    action: &'static str,
    mono: bool,
    grounded: bool,
) -> std::sync::Arc<gpui::RenderImage> {
    use std::sync::{Arc, LazyLock, Mutex};
    type Cache = super::cache::Clips<(Simple, &'static str, bool, bool)>;
    static CLIPS: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::new(16 << 20)));
    let mut clips = CLIPS.lock().unwrap();
    let key = (pet, action, mono, grounded);
    if let Some(pic) = clips.get(&key) {
        return pic;
    }
    let pose = super::canonical_action(action);
    let spec = super::META["states"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == pose);
    let count = match pose {
        "paused" => 1,
        "sleep" => 2,
        _ => spec.and_then(|s| s["frames"].as_u64()).unwrap_or(4) as usize,
    };
    let delay = spec.and_then(|s| s["ms"].as_u64()).unwrap_or(185) as u32;
    let frames = (0..count)
        .map(|i| {
            let beat = Beat::new(pose, i, count);
            let (look, blink) = beat.gaze();
            let idle = matches!(pose, "idle" | "portrait") || pose.starts_with("look-");
            let lift = if idle { [0, 2, 1, 1][i] } else { 0 };
            let ms = match (pose, i) {
                ("paused" | "sleep", _) => 1300,
                ("walk" | "climb", _) => 105,
                ("done", 9) => 2000,
                (_, 0) if idle => 1850,
                (_, 3) if idle => 100,
                _ => delay,
            };
            let mut rgba = super::orient(pet.pose(look, blink, lift, grounded, beat), action);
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
