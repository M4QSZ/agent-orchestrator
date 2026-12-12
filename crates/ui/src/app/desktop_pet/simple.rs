//! Compact, portable pet designs. Both apps and the desktop player already pass
//! pet_id across process boundaries, so a simple pet travels with its appearance.
use image::{Rgba, RgbaImage, imageops};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, Rect,
    SpreadMode, Stroke, Transform,
};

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
    ("Oval", "Ovalados"),
    ("Lashes", "Pestañas"),
    ("Twinkle", "Brillo"),
    ("Round", "Redondos"),
];
pub(crate) const COLORS: [u32; 10] = [
    0xe7eaf7, 0xf56ba8, 0xd366dc, 0xa361ff, 0x5984ff, 0x15b7f5, 0x15bfa7, 0xb7d924, 0xffcb43,
    0xff8267,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

fn outline(shape: usize) -> Path {
    let mut p = PathBuilder::new();
    match shape {
        0 => {
            p.move_to(64., 17.);
            p.cubic_to(82., 5., 98., 17., 99., 35.);
            p.cubic_to(121., 39., 124., 65., 109., 78.);
            p.cubic_to(116., 100., 93., 116., 76., 107.);
            p.cubic_to(60., 124., 34., 115., 32., 94.);
            p.cubic_to(9., 91., 3., 65., 20., 50.);
            p.cubic_to(14., 27., 41., 6., 64., 17.);
        }
        1 => return oval(64., 64., 52., 52.),
        2 => {
            p.move_to(44., 27.);
            p.cubic_to(53., 9., 75., 9., 84., 27.);
            p.line_to(114., 81.);
            p.cubic_to(123., 99., 111., 111., 96., 111.);
            p.line_to(32., 111.);
            p.cubic_to(17., 111., 5., 99., 14., 81.);
            p.close();
        }
        3 => {
            p.move_to(63., 14.);
            p.cubic_to(106., 9., 113., 23., 116., 59.);
            p.cubic_to(120., 98., 107., 112., 69., 115.);
            p.cubic_to(29., 119., 15., 108., 12., 69.);
            p.cubic_to(8., 29., 23., 17., 63., 14.);
        }
        4 => {
            p.move_to(41., 38.);
            p.cubic_to(32., 6., 56., 0., 63., 24.);
            p.cubic_to(76., 1., 96., 17., 84., 39.);
            p.cubic_to(129., 59., 114., 119., 64., 119.);
            p.cubic_to(14., 119., 0., 60., 41., 38.);
        }
        5 => {
            p.move_to(64., 33.);
            p.cubic_to(39., -2., -5., 25., 16., 65.);
            p.cubic_to(29., 90., 52., 113., 64., 113.);
            p.cubic_to(76., 113., 99., 90., 112., 65.);
            p.cubic_to(133., 25., 89., -2., 64., 33.);
        }
        6 => {
            p.move_to(48., 18.);
            p.quad_to(64., 2., 80., 18.);
            p.line_to(110., 48.);
            p.quad_to(126., 64., 110., 80.);
            p.line_to(80., 110.);
            p.quad_to(64., 126., 48., 110.);
            p.line_to(18., 80.);
            p.quad_to(2., 64., 18., 48.);
            p.close();
        }
        7 => {
            p.move_to(22., 46.);
            p.cubic_to(9., 18., 42., 4., 53., 28.);
            p.quad_to(64., 26., 75., 28.);
            p.cubic_to(86., 4., 119., 18., 106., 46.);
            p.cubic_to(135., 84., 105., 111., 64., 111.);
            p.cubic_to(23., 111., -7., 84., 22., 46.);
        }
        // A curved mainsail with a separate, tucked leeward tip.
        8 => {
            p.move_to(12., 81.);
            p.cubic_to(43., 68., 57., 37., 56., 18.);
            p.quad_to(56., 5., 67., 14.);
            p.cubic_to(84., 26., 102., 50., 101., 74.);
            p.quad_to(125., 64., 117., 85.);
            p.cubic_to(101., 126., 37., 121., 14., 96.);
            p.quad_to(5., 86., 12., 81.);
        }
        9 => {
            p.move_to(57., 43.);
            p.cubic_to(33., 42., 20., 27., 29., 17.);
            p.quad_to(44., 7., 61., 31.);
            p.cubic_to(72., 6., 102., 6., 103., 15.);
            p.quad_to(106., 34., 69., 42.);
            p.cubic_to(134., 50., 122., 116., 62., 116.);
            p.cubic_to(1., 116., -3., 49., 57., 43.);
        }
        10 => {
            p.move_to(14., 83.);
            p.cubic_to(5., 43., 35., 14., 65., 14.);
            p.cubic_to(101., 14., 119., 49., 114., 84.);
            p.cubic_to(112., 113., 99., 119., 87., 101.);
            p.quad_to(81., 93., 76., 106.);
            p.cubic_to(70., 122., 54., 118., 50., 105.);
            p.quad_to(46., 93., 39., 103.);
            p.quad_to(21., 123., 14., 83.);
        }
        11 => {
            p.move_to(19., 53.);
            p.cubic_to(40., 22., 78., 37., 99., 14.);
            p.quad_to(115., 3., 105., 35.);
            p.cubic_to(100., 51., 131., 34., 111., 67.);
            p.cubic_to(101., 86., 102., 111., 61., 115.);
            p.cubic_to(23., 119., -1., 83., 19., 53.);
        }
        // Pointed ears for the small cat, fox and dog icons.
        _ => {
            p.move_to(16., 53.);
            p.quad_to(10., -5., 47., 29.);
            p.quad_to(64., 24., 81., 29.);
            p.quad_to(118., -5., 112., 53.);
            p.cubic_to(130., 134., -2., 134., 16., 53.);
        }
    }
    p.close();
    p.finish().unwrap()
}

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

/// A single line weight, open center and two dots remain legible at 14 logical px.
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
    for x in [48., 80.] {
        fill(&mut canvas, &oval(x, face_y(shape), 7., 10.), color);
    }
    pixels(canvas)
}
fn face_y(shape: usize) -> f32 {
    match shape {
        2 | 7 => 70.,
        4 | 8 | 9 | 11 => 74.,
        5 => 59.,
        _ => 63.,
    }
}

impl Simple {
    pub fn render(self, look: usize, blink: bool, lift: u32, grounded: bool) -> RgbaImage {
        self.pose(look, blink, lift, grounded, None)
    }

    fn pose(self, look: usize, blink: bool, lift: u32, grounded: bool, dizzy: Option<f32>) -> RgbaImage {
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
        let ink = Color::from_rgba8(27, 24, 37, 255);
        let dx = ((look % 3) as f32 - 1.) * 7.;
        let y = face_y(self.shape) + ((look / 3) as f32 - 1.) * 5.;
        for dir in [-1., 1.] {
            let x = 64. + dir * 14. + dx;
            if let Some(phase) = dizzy {
                let mut spiral = PathBuilder::new();
                spiral.move_to(x, y);
                for i in 1..=48 {
                    let t = i as f32 / 48.;
                    let (sy, sx) = (std::f32::consts::TAU * (1.5 * t + phase)).sin_cos();
                    spiral.line_to(x + dir * sx * t * 10., y + sy * t * 10.);
                }
                let mut paint = Paint::default();
                paint.set_color(ink);
                canvas.stroke_path(&spiral.finish().unwrap(), &paint,
                    &Stroke { width: 3.4, line_cap: tiny_skia::LineCap::Round, ..Default::default() },
                    Transform::identity(), None);
                continue;
            }
            if blink {
                fill(&mut canvas, &oval(x, y, 6., 1.7), ink);
                continue;
            }
            let (rx, ry) = match self.eyes {
                2 => (8., 10.),
                3 => (5.8, 5.8),
                _ => (5.2, 8.5),
            };
            fill(&mut canvas, &oval(x, y, rx, ry), ink);
            if self.eyes == 1 {
                let mut p = PathBuilder::new();
                p.move_to(x, y - 4.);
                p.line_to(x + dir * 13., y - 6.);
                p.line_to(x, y + 4.);
                p.close();
                fill(&mut canvas, &p.finish().unwrap(), ink);
            }
            if self.eyes == 2 {
                fill(&mut canvas, &oval(x - 2., y - 3., 3., 3.), Color::WHITE);
                fill(&mut canvas, &oval(x + 2., y + 3., 1.5, 1.5), Color::WHITE);
            }
        }
        let image = pixels(canvas);
        let base = if grounded {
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
mod tests {
    use super::*;
    #[test]
    fn all_designs_round_trip_and_track_without_clipping() {
        for shape in 0..SHAPES.len() {
            for eyes in 0..EYES.len() {
                let pet = Simple {
                    shape,
                    eyes,
                    color: COLORS[shape % COLORS.len()],
                };
                assert_eq!(Simple::parse(&pet.id()), Some(pet));
                let a = pet.render(0, false, 3, false);
                assert_ne!(a, pet.render(8, false, 3, false));
                assert_ne!(a, pet.render(0, true, 3, false));
                assert!(
                    a.enumerate_pixels()
                        .all(|(x, y, p)| p[3] == 0 || (x > 0 && x < 127 && y > 0 && y < 127))
                );
                let icon = glyph(Some(&pet.id()), pet.color);
                assert_eq!(icon.get_pixel(64, 64)[3], 0);
                assert!(icon.pixels().any(|p| p[3] == 255));
            }
        }
        for bad in [
            "gato",
            "simple:12:0:abcdef",
            "simple:1:5:123456",
            "simple:1:1:+ffabc",
            "simple:0:0:ff0000:x",
        ] {
            assert_eq!(Simple::parse(bad), None);
        }
    }
}

pub(super) fn animation(
    pet: Simple,
    action: &'static str,
    mono: bool,
    grounded: bool,
) -> std::sync::Arc<gpui::RenderImage> {
    use std::{
        collections::HashMap,
        sync::{Arc, LazyLock, Mutex},
    };
    type Cache = HashMap<(String, &'static str, bool, bool), Arc<gpui::RenderImage>>;
    static CLIPS: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);
    let mut clips = CLIPS.lock().unwrap();
    let key = (pet.id(), action, mono, grounded);
    if let Some(pic) = clips.get(&key) {
        return pic.clone();
    }
    if clips.len() >= 96 {
        clips.clear();
    }
    let look = action
        .strip_prefix("look-")
        .and_then(|i| i.parse::<usize>().ok())
        .filter(|i| *i < 9)
        .unwrap_or(4);
    let steps: &[(bool, u32, u32)] = match action {
        "paused" => &[(false, 0, 1000)],
        "sleep" => &[(true, 0, 1300), (true, 1, 1300)],
        "dizzy" => &[(false, 1, 115), (false, 3, 115), (false, 2, 115), (false, 0, 115)],
        "walk" | "wall-left" | "wall-right" | "ceiling" | "pet" | "done" => {
            &[(false, 0, 90), (false, 3, 70), (false, 5, 90), (false, 4, 65), (false, 2, 70)]
        }
        _ => &[
            (false, 0, 1800),
            (false, 2, 1350),
            (true, 1, 110),
            (false, 1, 240),
        ],
    };
    let frames = steps
        .iter()
        .enumerate()
        .map(|(i, &(blink, lift, ms))| {
            let phase = (action == "dizzy").then_some(i as f32 / steps.len() as f32);
            let mut rgba = pet.pose(look, blink, lift, grounded, phase);
            if grounded {
                rgba = match action {
                    "wall-left" => imageops::rotate90(&rgba),
                    "wall-right" => imageops::rotate270(&rgba),
                    "ceiling" => imageops::rotate180(&rgba),
                    _ => rgba,
                };
            }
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
