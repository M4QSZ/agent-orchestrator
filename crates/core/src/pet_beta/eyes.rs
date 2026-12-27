//! Negative-space eye geometry (5 styles + state overrides) on `64x64` space.

use super::{BetaEyes, BetaState, PathCmd};
use PathCmd::*;

/// A single eye layer primitive (cutout fill, accent glint, or stroke).
#[derive(Clone, Debug, PartialEq)]
pub enum EyePart {
    /// Filled in negative-space graphite (`#111216`).
    Cutout(Vec<PathCmd>),
    /// Subtle accent-colored pinpoint glint (used inside `Visor`).
    AccentGlint { cx: f32, cy: f32, r: f32 },
    /// Crisp stroke in negative-space graphite (used for `Done` arcs & `Error` Xs).
    CutoutStroke { cmds: Vec<PathCmd>, width: f32 },
}

/// Builds the eye parts for `(style, state)` centered around `(32.0, cy)`.
pub fn build_eyes(style: BetaEyes, state: BetaState, cy: f32) -> Vec<EyePart> {
    match state {
        BetaState::Done | BetaState::Pet | BetaState::Greet | BetaState::HopSync => done_arcs(cy),
        BetaState::Error => error_crosses(cy),
        BetaState::Sleep => sleep_lines(cy),
        BetaState::Dizzy => dizzy_rings(cy),
        BetaState::Permission | BetaState::Climb => base_eyes(style, cy - 1.8),
        BetaState::Drag | BetaState::Eat => base_eyes(style, cy + 1.4),
        BetaState::Idle
        | BetaState::Walk
        | BetaState::Thinking
        | BetaState::Curious
        | BetaState::Coding
        | BetaState::Creative
        | BetaState::Basic => base_eyes(style, cy),
    }
}

fn sleep_lines(cy: f32) -> Vec<EyePart> {
    let y = cy + 0.8;
    vec![
        EyePart::CutoutStroke {
            cmds: vec![MoveTo(21.2, y), QuadTo(24.5, y + 3.0, 27.8, y)],
            width: 2.4,
        },
        EyePart::CutoutStroke {
            cmds: vec![MoveTo(36.2, y), QuadTo(39.5, y + 3.0, 42.8, y)],
            width: 2.4,
        },
    ]
}

fn dizzy_rings(cy: f32) -> Vec<EyePart> {
    vec![
        EyePart::CutoutStroke { cmds: circle_path(24.5, cy, 3.6), width: 2.2 },
        EyePart::CutoutStroke { cmds: circle_path(39.5, cy, 3.6), width: 2.2 },
    ]
}

fn base_eyes(style: BetaEyes, cy: f32) -> Vec<EyePart> {
    match style {
        BetaEyes::Capsules => vec![
            EyePart::Cutout(rounded_rect(24.5, cy, 4.4, 9.6, 2.2)),
            EyePart::Cutout(rounded_rect(39.5, cy, 4.4, 9.6, 2.2)),
        ],
        BetaEyes::Focus => vec![
            EyePart::Cutout(focus_eye(24.2, cy, -1.0)),
            EyePart::Cutout(focus_eye(39.8, cy, 1.0)),
        ],
        BetaEyes::Spark => vec![
            EyePart::Cutout(spark_diamond(24.2, cy, 4.8, 1.5)),
            EyePart::Cutout(spark_diamond(39.8, cy, 4.8, 1.5)),
        ],
        BetaEyes::Visor => vec![
            EyePart::Cutout(rounded_rect(32.0, cy, 26.0, 8.6, 4.3)),
            EyePart::AccentGlint { cx: 25.0, cy, r: 1.65 },
            EyePart::AccentGlint { cx: 39.0, cy, r: 1.65 },
        ],
        BetaEyes::Dots => vec![
            EyePart::Cutout(circle_path(24.5, cy, 3.4)),
            EyePart::Cutout(circle_path(39.5, cy, 3.4)),
        ],
    }
}

fn done_arcs(cy: f32) -> Vec<EyePart> {
    let y = cy + 1.0;
    vec![
        EyePart::CutoutStroke {
            cmds: vec![MoveTo(21.2, y), QuadTo(24.5, y - 4.8, 27.8, y)],
            width: 2.6,
        },
        EyePart::CutoutStroke {
            cmds: vec![MoveTo(36.2, y), QuadTo(39.5, y - 4.8, 42.8, y)],
            width: 2.6,
        },
    ]
}

fn error_crosses(cy: f32) -> Vec<EyePart> {
    let mut out = Vec::with_capacity(4);
    for cx in [24.5_f32, 39.5_f32] {
        let d = 3.1;
        out.push(EyePart::CutoutStroke {
            cmds: vec![MoveTo(cx - d, cy - d), LineTo(cx + d, cy + d)],
            width: 2.5,
        });
        out.push(EyePart::CutoutStroke {
            cmds: vec![MoveTo(cx + d, cy - d), LineTo(cx - d, cy + d)],
            width: 2.5,
        });
    }
    out
}

fn rounded_rect(cx: f32, cy: f32, w: f32, h: f32, r: f32) -> Vec<PathCmd> {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let r = r.min(hw).min(hh);
    let k = r * 0.55228;
    let (l, ri, t, b) = (cx - hw, cx + hw, cy - hh, cy + hh);
    vec![
        MoveTo(l + r, t),
        LineTo(ri - r, t),
        CubicTo(ri - r + k, t, ri, t + r - k, ri, t + r),
        LineTo(ri, b - r),
        CubicTo(ri, b - r + k, ri - r + k, b, ri - r, b),
        LineTo(l + r, b),
        CubicTo(l + r - k, b, l, b - r + k, l, b - r),
        LineTo(l, t + r),
        CubicTo(l, t + r - k, l + r - k, t, l + r, t),
        Close,
    ]
}

fn focus_eye(cx: f32, cy: f32, side: f32) -> Vec<PathCmd> {
    // Subtle technical slant: inner top slightly lower for attentive copilot expression.
    let (hw, hh) = (2.7, 4.0);
    let drop = 1.6;
    let tl = (cx - hw, cy - hh + if side > 0.0 { drop } else { 0.0 });
    let tr = (cx + hw, cy - hh + if side < 0.0 { drop } else { 0.0 });
    let br = (cx + hw, cy + hh);
    let bl = (cx - hw, cy + hh);
    vec![
        MoveTo(tl.0, tl.1 + 1.2),
        QuadTo(tl.0, tl.1, tl.0 + 1.2, tl.1 + (tr.1 - tl.1) * 0.2),
        LineTo(tr.0 - 1.2, tr.1 - (tr.1 - tl.1) * 0.2),
        QuadTo(tr.0, tr.1, tr.0, tr.1 + 1.2),
        LineTo(br.0, br.1 - 1.4),
        QuadTo(br.0, br.1, br.0 - 1.4, br.1),
        LineTo(bl.0 + 1.4, bl.1),
        QuadTo(bl.0, bl.1, bl.0, bl.1 - 1.4),
        Close,
    ]
}

fn spark_diamond(cx: f32, cy: f32, r: f32, waist: f32) -> Vec<PathCmd> {
    vec![
        MoveTo(cx, cy - r),
        QuadTo(cx + waist * 0.35, cy - waist * 0.35, cx + r, cy),
        QuadTo(cx + waist * 0.35, cy + waist * 0.35, cx, cy + r),
        QuadTo(cx - waist * 0.35, cy + waist * 0.35, cx - r, cy),
        QuadTo(cx - waist * 0.35, cy - waist * 0.35, cx, cy - r),
        Close,
    ]
}

fn circle_path(cx: f32, cy: f32, r: f32) -> Vec<PathCmd> {
    let k = r * 0.55228;
    vec![
        MoveTo(cx, cy - r),
        CubicTo(cx + k, cy - r, cx + r, cy - k, cx + r, cy),
        CubicTo(cx + r, cy + k, cx + k, cy + r, cx, cy + r),
        CubicTo(cx - k, cy + r, cx - r, cy + k, cx - r, cy),
        CubicTo(cx - r, cy - k, cx - k, cy - r, cx, cy - r),
        Close,
    ]
}
