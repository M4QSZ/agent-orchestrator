//! Animation, cursor eye-tracking (`look-0`..`look-8`), and clip caching for
//! `orchestrator_core::pet_beta` collections (`glass:` and `beta:`).

#[path = "beta_draw.rs"]
mod draw;

use draw::{SIDE, draw_flat, draw_glass};
use image::{Rgba, RgbaImage, imageops};
use orchestrator_core::pet_beta::{BetaPet, BetaState, GlassPet};
use std::sync::{Arc, LazyLock, Mutex};
use tiny_skia::Pixmap;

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

    /// Fallback Flat Geometric Glyph for icon-only (`""`) or retired legacy pixel IDs.
    pub(crate) fn fallback_flat(id: &str, accent: u32) -> Self {
        let flat = super::simple::Simple::migrate_legacy(id, accent)
            .map(|s| BetaPet::migrate_from_simple(s.shape, s.eyes, s.color))
            .unwrap_or_else(|| BetaPet::default_pet(accent));
        Self::Flat(flat)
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

fn pose_gaze(pose: &str, frame: usize, count: usize) -> (usize, bool) {
    let phase = frame as f32 / count.max(1) as f32;
    match pose {
        "walk" => (5, false),
        "climb" => (2, false),
        "drag" => ([7, 6, 7, 8][((phase * 4.0) as usize) % 4], false),
        "thinking" => (if phase < 0.5 { 0 } else { 2 }, (0.48..0.58).contains(&phase)),
        "permission" => (2, phase >= 0.82),
        "error" => (7, (0.24..0.34).contains(&phase) || (0.68..0.78).contains(&phase)),
        "pet" => (4, !(0.72..0.88).contains(&phase)),
        "eat" => (7, (0.45..0.58).contains(&phase)),
        "done" => (4, (0.20..0.68).contains(&phase)),
        "greet" => (5, (0.16..0.44).contains(&phase) || (0.64..0.76).contains(&phase)),
        "hop-sync" => (5, (0.16..0.30).contains(&phase) || (0.50..0.64).contains(&phase)),
        "curious" => ([5, 5, 2, 5, 8, 5][((phase * 6.0) as usize) % 6], false),
        "coding" => ([3, 4, 5, 4, 3, 4][((phase * 6.0) as usize) % 6], phase >= 0.84),
        "creative" => ([1, 2, 4, 0, 1, 4][((phase * 6.0) as usize) % 6], false),
        "basic" => ([4, 4, 5, 4, 3, 4][((phase * 6.0) as usize) % 6], (0.48..0.60).contains(&phase)),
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
    let gx = ((look % 3) as f32 - 1.0) * 3.4;
    let gy = (((look / 3) % 3) as f32 - 1.0) * 2.6;
    match design {
        BetaDesign::Glass(p) => draw_glass(&mut canvas, p, state, gx, gy, blink, false),
        BetaDesign::Flat(p) => draw_flat(&mut canvas, p, state, gx, gy, blink),
    }
    let image = to_rgba(super::beta_gestures::animate_and_decorate(
        design, pose, look, frame, count, canvas,
    ));
    // Keep a common baseline across expressive hops so bounce arcs remain visible when grounded.
    let base = if grounded && super::beta_gestures::uses_gesture_baseline(pose) {
        9
    } else if grounded {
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
    static CLIPS: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::new(32 << 20)));
    let mut clips = CLIPS.lock().unwrap();
    let key = (design, action, mono, grounded);
    if let Some(pic) = clips.get(&key) {
        return pic;
    }
    let pose = super::canonical_action(action);
    let (count, _) = super::simple::state_spec(pose);
    let frames = (0..count)
        .map(|i| {
            let (look, blink) = pose_gaze(pose, i, count);
            // Smooth sub-pixel idle breathing is handled in `beta_gestures::animate_and_decorate`.
            let lift = 0;
            let ms = super::simple::frame_delay_ms(pose, i, count);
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
