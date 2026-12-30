//! Low-level `tiny_skia` layer painters for `orchestrator_core::pet_beta`
//! (5-layer Dark Glass + Neon and Flat Geometric Glyph).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use orchestrator_core::pet_beta::{
    BetaEyes, BetaPet, BetaShape, BetaState, GlassPet, GlassShape, PathCmd,
    eyes::{EyePart, build_eyes},
    glass_shapes, shapes,
};
use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path,
    PathBuilder, Pixmap, Point, RadialGradient, SpreadMode, Stroke, Transform,
};

pub(super) const SIDE: u32 = 128;
const SCALE: f32 = 2.0;

fn rgb_color(rgb: u32, alpha: f32) -> Color {
    let r = ((rgb >> 16) & 0xff) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xff) as f32 / 255.0;
    let b = (rgb & 0xff) as f32 / 255.0;
    Color::from_rgba(r, g, b, alpha).unwrap_or(Color::WHITE)
}

fn brighten(rgb: u32, amount: f32, alpha: f32) -> Color {
    let mix = |shift: u32| {
        let c = ((rgb >> shift) & 0xff) as f32 / 255.0;
        (c + (1.0 - c) * amount).clamp(0.0, 1.0)
    };
    Color::from_rgba(mix(16), mix(8), mix(0), alpha).unwrap_or(Color::WHITE)
}

fn build_path(cmds: &[PathCmd], tx: f32, ty: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(x, y) => pb.move_to((x + tx) * SCALE, (y + ty) * SCALE),
            PathCmd::LineTo(x, y) => pb.line_to((x + tx) * SCALE, (y + ty) * SCALE),
            PathCmd::QuadTo(cx, cy, x, y) => pb.quad_to(
                (cx + tx) * SCALE,
                (cy + ty) * SCALE,
                (x + tx) * SCALE,
                (y + ty) * SCALE,
            ),
            PathCmd::CubicTo(x1, y1, x2, y2, x, y) => pb.cubic_to(
                (x1 + tx) * SCALE,
                (y1 + ty) * SCALE,
                (x2 + tx) * SCALE,
                (y2 + ty) * SCALE,
                (x + tx) * SCALE,
                (y + ty) * SCALE,
            ),
            PathCmd::Close => pb.close(),
        }
    }
    pb.finish()
}

fn fill_path(canvas: &mut Pixmap, path: &Path, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    canvas.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn stroke_path(canvas: &mut Pixmap, path: &Path, color: Color, width: f32) {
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

fn circle_path(cx: f32, cy: f32, r: f32) -> Option<Path> {
    let rect = tiny_skia::Rect::from_xywh(cx - r, cy - r, r * 2.0, r * 2.0)?;
    PathBuilder::from_oval(rect)
}

fn blink_strokes(cy: f32, gx: f32, gy: f32, happy: bool) -> Vec<EyePart> {
    let y = cy + gy + if happy { 1.0 } else { 0.6 };
    let bend = if happy { -4.4 } else { 2.8 };
    vec![
        EyePart::CutoutStroke {
            cmds: vec![
                PathCmd::MoveTo(21.4 + gx, y),
                PathCmd::QuadTo(24.5 + gx, y + bend, 27.6 + gx, y),
            ],
            width: 2.4,
        },
        EyePart::CutoutStroke {
            cmds: vec![
                PathCmd::MoveTo(36.4 + gx, y),
                PathCmd::QuadTo(39.5 + gx, y + bend, 42.6 + gx, y),
            ],
            width: 2.4,
        },
    ]
}

pub(super) fn draw_glass(
    canvas: &mut Pixmap,
    pet: GlassPet,
    state: BetaState,
    gx: f32,
    gy: f32,
    blink: bool,
    micro: bool,
) {
    draw_glass_body(canvas, pet.shape, pet.color, gx, gy, micro);
    let cy = pet.shape.eye_center_y();
    let happy = matches!(state, BetaState::Done | BetaState::Pet | BetaState::Greet | BetaState::HopSync);
    let parts = if blink && !matches!(state, BetaState::Error | BetaState::Dizzy | BetaState::Sleep) {
        blink_strokes(cy, gx, gy, happy)
    } else if happy {
        // Alternate open eyes and joyful crescents across frames instead of freezing on `^^`.
        build_eyes(pet.eyes, BetaState::Idle, cy)
    } else {
        build_eyes(pet.eyes, state, cy)
    };
    let halo_outer = rgb_color(pet.color, 0.14);
    let halo_inner = rgb_color(pet.color, 0.28);
    let accent = rgb_color(pet.color, 1.0);
    let core = brighten(pet.color, 0.44, 0.42);
    let core_solid = brighten(pet.color, 0.44, 1.0);

    for part in parts {
        match part {
            EyePart::Cutout(cmds) => {
                let (ox, oy) = if pet.eyes == BetaEyes::Visor { (gx * 0.5, gy * 0.5) } else { (gx, gy) };
                if let Some(p) = build_path(&cmds, ox, oy) {
                    if pet.eyes == BetaEyes::Visor {
                        fill_path(canvas, &p, Color::from_rgba8(5, 7, 8, 224));
                        stroke_path(canvas, &p, rgb_color(pet.color, 0.42), 1.8);
                    } else {
                        stroke_path(canvas, &p, halo_outer, 7.5);
                        stroke_path(canvas, &p, halo_inner, 3.6);
                        fill_path(canvas, &p, accent);
                        fill_path(canvas, &p, core);
                    }
                }
            }
            EyePart::AccentGlint { cx, cy, r } => {
                if let Some(p) = circle_path((cx + gx * 1.4) * SCALE, (cy + gy * 1.1) * SCALE, r * 1.2 * SCALE) {
                    stroke_path(canvas, &p, halo_inner, 4.5);
                    fill_path(canvas, &p, core_solid);
                }
            }
            EyePart::CutoutStroke { cmds, width } => {
                let (ox, oy) = if blink { (0.0, 0.0) } else { (gx, gy) };
                if let Some(p) = build_path(&cmds, ox, oy) {
                    stroke_path(canvas, &p, halo_outer, width * SCALE + 6.0);
                    stroke_path(canvas, &p, core_solid, width * SCALE);
                }
            }
        }
    }

    if let Some(body) = build_path(&glass_shapes::outline(pet.shape), 0.0, 0.0) {
        let rim_w = if micro { 3.4 } else { 2.6 };
        let rim_op = if micro { 0.72 } else { 0.56 };
        stroke_path(canvas, &body, rgb_color(pet.color, rim_op), rim_w);
    }
}

fn draw_glass_body(canvas: &mut Pixmap, shape: GlassShape, color: u32, gx: f32, gy: f32, micro: bool) {
    type GlassKey = (GlassShape, u32, u32, u32, bool);
    static GLASS_BODY_CACHE: LazyLock<Mutex<HashMap<GlassKey, Vec<u8>>>> =
        LazyLock::new(Default::default);
    let key = (shape, color, gx.to_bits(), gy.to_bits(), micro);
    if let Some(cached) = GLASS_BODY_CACHE.lock().unwrap().get(&key) {
        canvas.data_mut().copy_from_slice(cached);
        return;
    }
    let Some(body) = build_path(&glass_shapes::outline(shape), 0.0, 0.0) else { return };
    let mut obs = Paint::default();
    obs.shader = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(0.0, SIDE as f32),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(19, 24, 27, 255)),
            GradientStop::new(0.55, Color::from_rgba8(11, 14, 16, 255)),
            GradientStop::new(1.0, Color::from_rgba8(6, 8, 9, 255)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    canvas.fill_path(&body, &obs, FillRule::Winding, Transform::identity(), None);

    let cy = shape.eye_center_y();
    let glow_center = Point::from_xy((32.0 + gx * 0.6) * SCALE, (cy + gy * 0.6) * SCALE);
    let mut glow = Paint { blend_mode: BlendMode::SourceAtop, ..Default::default() };
    glow.shader = RadialGradient::new(
        glow_center,
        0.0,
        glow_center,
        30.0 * SCALE,
        vec![
            GradientStop::new(0.0, rgb_color(color, if micro { 0.50 } else { 0.44 })),
            GradientStop::new(0.52, rgb_color(color, 0.15)),
            GradientStop::new(1.0, rgb_color(color, 0.0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    canvas.fill_path(&body, &glow, FillRule::Winding, Transform::identity(), None);

    if let Some(spec) = build_path(&glass_shapes::top_highlight(shape), 0.0, 0.0) {
        let mut sp = Paint { blend_mode: BlendMode::SourceAtop, ..Default::default() };
        sp.shader = LinearGradient::new(
            Point::from_xy(0.0, 14.0),
            Point::from_xy(0.0, 44.0),
            vec![
                GradientStop::new(0.0, Color::from_rgba(1.0, 1.0, 1.0, if micro { 0.16 } else { 0.28 }).unwrap()),
                GradientStop::new(1.0, Color::from_rgba(1.0, 1.0, 1.0, 0.0).unwrap()),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        canvas.fill_path(&spec, &sp, FillRule::Winding, Transform::identity(), None);
    }
    let mut cache = GLASS_BODY_CACHE.lock().unwrap();
    if cache.len() >= 64 {
        cache.clear();
    }
    cache.insert(key, canvas.data().to_vec());
}

fn draw_flat_body(canvas: &mut Pixmap, shape: BetaShape, color: u32) -> bool {
    type FlatKey = (BetaShape, u32);
    static FLAT_BODY_CACHE: LazyLock<Mutex<HashMap<FlatKey, Vec<u8>>>> =
        LazyLock::new(Default::default);
    let key = (shape, color);
    if let Some(cached) = FLAT_BODY_CACHE.lock().unwrap().get(&key) {
        canvas.data_mut().copy_from_slice(cached);
        return true;
    }
    let Some(body) = build_path(&shapes::outline(shape), 0.0, 0.0) else { return false };
    fill_path(canvas, &body, rgb_color(color, 1.0));

    let mut bev = Paint { blend_mode: BlendMode::SourceAtop, ..Default::default() };
    bev.shader = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(0.0, SIDE as f32),
        vec![
            GradientStop::new(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.16).unwrap()),
            GradientStop::new(0.28, Color::from_rgba(1.0, 1.0, 1.0, 0.0).unwrap()),
            GradientStop::new(0.76, Color::from_rgba(0.0, 0.0, 0.0, 0.0).unwrap()),
            GradientStop::new(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.16).unwrap()),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    canvas.fill_path(&body, &bev, FillRule::Winding, Transform::identity(), None);
    let mut cache = FLAT_BODY_CACHE.lock().unwrap();
    if cache.len() >= 64 {
        cache.clear();
    }
    cache.insert(key, canvas.data().to_vec());
    true
}

pub(super) fn draw_flat(
    canvas: &mut Pixmap,
    pet: BetaPet,
    state: BetaState,
    gx: f32,
    gy: f32,
    blink: bool,
) {
    if !draw_flat_body(canvas, pet.shape, pet.color) {
        return;
    }

    let neg = Color::from_rgba8(17, 18, 22, 255);
    let accent = rgb_color(pet.color, 1.0);
    let cy = pet.shape.eye_center_y();
    let happy = matches!(state, BetaState::Done | BetaState::Pet | BetaState::Greet | BetaState::HopSync);
    if happy || matches!(state, BetaState::Creative | BetaState::Basic) {
        let blush = Color::from_rgba(1.0, 0.42, 0.58, if happy { 0.34 } else { 0.22 }).unwrap();
        let mut paint = Paint { blend_mode: BlendMode::SourceAtop, ..Default::default() };
        paint.set_color(blush);
        for sx in [-1.0_f32, 1.0] {
            let bx = (32.0 + sx * 14.5 + gx * 0.45) * SCALE;
            let by = (cy + 6.2 + gy * 0.45) * SCALE;
            if let Some(rect) = tiny_skia::Rect::from_xywh(bx - 5.2, by - 2.8, 10.4, 5.6)
                && let Some(oval) = PathBuilder::from_oval(rect)
            {
                canvas.fill_path(&oval, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    }
    let parts = if blink && !matches!(state, BetaState::Error | BetaState::Dizzy | BetaState::Sleep) {
        blink_strokes(cy, gx, gy, happy)
    } else if happy {
        // Alternate open eyes and joyful crescents across frames instead of freezing on `^^`.
        build_eyes(pet.eyes, BetaState::Idle, cy)
    } else {
        build_eyes(pet.eyes, state, cy)
    };
    for part in parts {
        match part {
            EyePart::Cutout(cmds) => {
                let (ox, oy) = if pet.eyes == BetaEyes::Visor { (gx * 0.5, gy * 0.5) } else { (gx, gy) };
                if let Some(p) = build_path(&cmds, ox, oy) {
                    fill_path(canvas, &p, neg);
                }
            }
            EyePart::AccentGlint { cx, cy, r } => {
                if let Some(p) = circle_path((cx + gx * 1.4) * SCALE, (cy + gy * 1.1) * SCALE, r * SCALE) {
                    fill_path(canvas, &p, accent);
                }
            }
            EyePart::CutoutStroke { cmds, width } => {
                let (ox, oy) = if blink { (0.0, 0.0) } else { (gx, gy) };
                if let Some(p) = build_path(&cmds, ox, oy) {
                    stroke_path(canvas, &p, neg, width * SCALE);
                }
            }
        }
    }
    if state == BetaState::Coding {
        // Crisp horizontal coder visor glint clipped cleanly to the flat silhouette.
        let mut scan = Paint { blend_mode: BlendMode::SourceAtop, ..Default::default() };
        scan.set_color(Color::from_rgba(1.0, 1.0, 1.0, 0.22).unwrap());
        if let Some(rect) = tiny_skia::Rect::from_xywh(
            (18.0 + gx * 0.6) * SCALE,
            (cy - 1.2 + gy * 0.5) * SCALE,
            28.0 * SCALE,
            2.4 * SCALE,
        ) && let Some(band) = PathBuilder::from_oval(rect)
        {
            canvas.fill_path(&band, &scan, FillRule::Winding, Transform::identity(), None);
        }
    }
}
