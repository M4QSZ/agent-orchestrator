//! Animation, cursor eye-tracking (`look-0`..`look-8`), and clip caching for
//! `orchestrator_core::pet_beta` collections (`glass:` and `beta:`).

#[path = "beta_draw.rs"]
mod draw;

use draw::{SIDE, draw_flat, draw_glass};
use image::{Rgba, RgbaImage, imageops};
use orchestrator_core::pet_beta::{BetaPet, BetaState, GlassPet};
use std::f32::consts::TAU;
use std::sync::{Arc, LazyLock, Mutex};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BetaDesign {
    Glass(GlassPet),
    Flat(BetaPet),
}

impl BetaDesign {
    pub(crate) fn parse(id: &str) -> Option<Self> {
        GlassPet::parse(id)
            .map(Self::Glass)
            .or_else(|| BetaPet::parse(id).map(Self::Flat))
    }

    pub(crate) fn id(self) -> String {
        match self {
            Self::Glass(p) => p.id(),
            Self::Flat(p) => p.id(),
        }
    }

    pub(crate) fn color(self) -> u32 {
        match self {
            Self::Glass(p) => p.color,
            Self::Flat(p) => p.color,
        }
    }

    pub(crate) fn with_color(self, color: u32) -> Self {
        match self {
            Self::Glass(mut p) => { p.color = color; Self::Glass(p) }
            Self::Flat(mut p) => { p.color = color; Self::Flat(p) }
        }
    }
}

fn pose_to_state(pose: &str) -> BetaState {
    match pose {
        "thinking" => BetaState::Thinking,
        "done" => BetaState::Done,
        "permission" => BetaState::Permission,
        "error" => BetaState::Error,
        "walk" => BetaState::Walk,
        "climb" => BetaState::Climb,
        "drag" => BetaState::Drag,
        "eat" => BetaState::Eat,
        "pet" => BetaState::Pet,
        "greet" => BetaState::Greet,
        "hop-sync" => BetaState::HopSync,
        "curious" => BetaState::Curious,
        "coding" => BetaState::Coding,
        "creative" => BetaState::Creative,
        "basic" => BetaState::Basic,
        "dizzy" => BetaState::Dizzy,
        "sleep" => BetaState::Sleep,
        _ => BetaState::Idle,
    }
}

fn pose_gaze(pose: &str, frame: usize) -> (usize, bool) {
    match pose {
        "walk" => (5, false),
        "climb" => (2, false),
        "drag" => ([7, 6, 7, 8][frame % 4], false),
        "thinking" => (if frame < 4 { 0 } else { 2 }, frame == 4),
        "permission" => (2, frame == 5),
        "error" => (7, frame == 2 || frame == 6),
        "pet" => (4, frame != 3),
        "eat" => (7, frame == 2),
        "done" => (4, (2..=6).contains(&frame)),
        "greet" => (5, frame == 1 || frame == 2 || frame == 4),
        "hop-sync" => (5, frame == 1 || frame == 3),
        "curious" => ([5, 5, 2, 5, 8, 5][frame % 6], false),
        "coding" => ([3, 4, 5, 4, 3, 4][frame % 6], frame == 5),
        "creative" => ([1, 2, 4, 0, 1, 4][frame % 6], false),
        "basic" => ([4, 4, 5, 4, 3, 4][frame % 6], frame == 3),
        "sleep" => (4, false),
        _ => (
            pose.strip_prefix("look-")
                .and_then(|n| n.parse().ok())
                .filter(|n: &usize| *n < 9)
                .unwrap_or(4),
            frame == 1 || frame == 3,
        ),
    }
}

fn animate_body(pose: &str, frame: usize, count: usize, src: Pixmap) -> Pixmap {
    let phase = frame as f32 / count.max(1) as f32;
    let (wave, stride) = (phase * TAU).sin_cos();
    let step = wave.abs();
    let (deg, dx, dy, sy) = match pose {
        "walk" => (3.0 * stride, 0.0, -step * 4.5, 1.0 - step * 0.03),
        "climb" => (4.0 * stride, 1.0, -step * 3.0, 1.0 + step * 0.02),
        "drag" => (7.0 * wave, 0.0, -2.0 - stride * 2.0, 1.04),
        "eat" => (2.5 * wave, 0.0, 0.0, 0.97 + 0.03 * stride),
        "pet" => (-4.5 + wave * 3.0, 0.0, -2.0 - 2.0 * wave, 0.97),
        "thinking" => (2.0 * wave, 0.0, -2.0 + 1.5 * stride, 1.0),
        "permission" => (3.0 * wave, 0.0, -(1.0 - stride) * 3.0, 1.0),
        "error" => (0.0, if frame < 6 { 4.0 * (frame as f32 * 2.4).sin() } else { 0.0 }, 0.0, 0.98),
        "done" => (3.0 * wave, 0.0, -9.0 * (1.0 - stride).max(0.0) * 0.5, 1.0 - 0.04 * stride),
        "greet" => (-3.5 + 3.0 * wave, -2.0, -step * 4.5, 1.0),
        "hop-sync" => (2.5 * wave, 0.0, -8.0 * step, 1.0 + 0.04 * wave),
        "curious" => (6.0 + 2.0 * wave, 1.5, -1.5 * step, 1.0),
        "coding" => (-1.5 * wave, 0.0, -1.2 * (1.0 - stride), 1.0),
        "creative" => (3.0 * wave, 0.0, -3.0 * step, 1.0),
        "basic" => (2.0 * wave, 0.0, -2.0 * step, 1.0),
        "dizzy" => (7.0 * wave, stride * 3.0, -1.5, 1.0),
        "sleep" => (1.5 * wave, 0.0, 1.5, 0.96 - 0.02 * stride),
        _ => return src,
    };
    let mut out = Pixmap::new(SIDE, SIDE).unwrap();
    let xform = Transform::from_translate(-64.0, -64.0)
        .post_scale(1.0 / sy.sqrt(), sy)
        .post_rotate(deg)
        .post_translate(64.0 + dx, 64.0 + dy);
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
    out.draw_pixmap(0, 0, src.as_ref(), &paint, xform, None);
    out
}

fn to_rgba(canvas: Pixmap) -> RgbaImage {
    RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        let p = canvas.pixel(x, y).unwrap().demultiply();
        Rgba([p.red(), p.green(), p.blue(), p.alpha()])
    })
}

pub(crate) fn render_frame(
    design: BetaDesign,
    look: usize,
    blink: bool,
    lift: u32,
    grounded: bool,
    pose: &str,
    frame: usize,
    count: usize,
) -> RgbaImage {
    let mut canvas = Pixmap::new(SIDE, SIDE).unwrap();
    let state = pose_to_state(pose);
    let gx = ((look % 3) as f32 - 1.0) * 2.2;
    let gy = (((look / 3) % 3) as f32 - 1.0) * 1.7;
    match design {
        BetaDesign::Glass(p) => draw_glass(&mut canvas, p, state, gx, gy, blink, false),
        BetaDesign::Flat(p) => draw_flat(&mut canvas, p, state, gx, gy, blink),
    }
    let image = to_rgba(animate_body(pose, frame, count, canvas));
    let base = if grounded {
        (0..SIDE)
            .find(|n| (0..SIDE).any(|x| image.get_pixel(x, SIDE - 1 - n)[3] > 0))
            .unwrap_or(0)
    } else {
        0
    };
    if base == lift {
        return image;
    }
    let mut aligned = RgbaImage::new(SIDE, SIDE);
    imageops::overlay(&mut aligned, &image, 0, i64::from(base) - i64::from(lift));
    aligned
}

/// Crisp `128x128` glyph for small sidebar/tab icons (`14px–20px`).
pub(crate) fn glyph(design: BetaDesign, accent: u32) -> RgbaImage {
    let mut canvas = Pixmap::new(SIDE, SIDE).unwrap();
    match design.with_color(accent) {
        BetaDesign::Glass(p) => draw_glass(&mut canvas, p, BetaState::Idle, 0.0, 0.0, false, true),
        BetaDesign::Flat(p) => draw_flat(&mut canvas, p, BetaState::Idle, 0.0, 0.0, false),
    }
    to_rgba(canvas)
}

pub(super) fn animation(
    design: BetaDesign,
    action: &'static str,
    mono: bool,
    grounded: bool,
) -> Arc<gpui::RenderImage> {
    type Cache = super::cache::Clips<(BetaDesign, &'static str, bool, bool)>;
    static CLIPS: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::new(16 << 20)));
    let mut clips = CLIPS.lock().unwrap();
    let key = (design, action, mono, grounded);
    if let Some(pic) = clips.get(&key) {
        return pic;
    }
    let pose = super::canonical_action(action);
    let (count, delay) = super::simple::state_spec(pose);
    let frames = (0..count)
        .map(|i| {
            let (look, blink) = pose_gaze(pose, i);
            let idle = matches!(pose, "idle" | "portrait") || pose.starts_with("look-");
            let lift = if idle { [0, 1, 2, 1, 1, 0][i % 6] } else { 0 };
            let ms = match (pose, i) {
                ("paused", _) => 1300,
                ("sleep", _) => 650,
                ("walk" | "climb", _) => 105,
                ("done", 9) => 1800,
                (_, 0) if idle => 1750,
                (_, 1) if idle => 95,
                (_, 2) if idle => 140,
                (_, 3) if idle => 95,
                (_, 4) if idle => 420,
                (_, 5) if idle => 360,
                _ => delay,
            };
            let mut rgba = super::orient(
                render_frame(design, look, blink, lift, grounded, pose, i, count),
                action,
            );
            for p in rgba.pixels_mut() {
                if mono {
                    let gray = ((54 * p[0] as u32 + 183 * p[1] as u32 + 19 * p[2] as u32) >> 8) as u8;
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
