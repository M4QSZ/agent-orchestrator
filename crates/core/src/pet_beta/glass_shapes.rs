//! 10-shape Hardware / Optical Glass catalog for "Cristal Oscuro + Neón".
//! Zero animals, plants, or ghosts — strictly physical obsidian-glass modules on `64x64`.

use serde::{Deserialize, Serialize};

use super::PathCmd;
use PathCmd::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassShape {
    Pod,
    Visor,
    Lens,
    Monolith,
    Shield,
    Hex,
    Prism,
    Dome,
    Pebble,
    Octa,
}

impl GlassShape {
    pub const ALL: [Self; 10] = [
        Self::Pod, Self::Visor, Self::Lens, Self::Monolith, Self::Shield,
        Self::Hex, Self::Prism, Self::Dome, Self::Pebble, Self::Octa,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(i: usize) -> Option<Self> {
        if i < Self::ALL.len() { Some(Self::ALL[i]) } else { None }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|v| v.slug() == s)
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Pod => "pod",
            Self::Visor => "visor",
            Self::Lens => "lens",
            Self::Monolith => "monolith",
            Self::Shield => "shield",
            Self::Hex => "hex",
            Self::Prism => "prism",
            Self::Dome => "dome",
            Self::Pebble => "pebble",
            Self::Octa => "octa",
        }
    }

    pub const fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Pod => ("Pod", "Squircle"),
            Self::Visor => ("Visor", "Cápsula"),
            Self::Lens => ("Lens", "Lente"),
            Self::Monolith => ("Monolith", "Módulo"),
            Self::Shield => ("Shield", "Escudo"),
            Self::Hex => ("Hex", "Hexágono"),
            Self::Prism => ("Prism", "Prisma"),
            Self::Dome => ("Dome", "Cúpula"),
            Self::Pebble => ("Pebble", "Obsidiana"),
            Self::Octa => ("Octa", "Chasis"),
        }
    }

    pub const fn eye_center_y(self) -> f32 {
        match self {
            Self::Shield => 30.5,
            Self::Dome => 35.0,
            Self::Pebble => 34.5,
            _ => 32.0,
        }
    }
}

/// Outer closed silhouette on `64x64`.
pub fn outline(shape: GlassShape) -> Vec<PathCmd> {
    match shape {
        GlassShape::Pod => pod(),
        GlassShape::Visor => visor(),
        GlassShape::Lens => lens(),
        GlassShape::Monolith => monolith(),
        GlassShape::Shield => shield(),
        GlassShape::Hex => hex(),
        GlassShape::Prism => prism(),
        GlassShape::Dome => dome(),
        GlassShape::Pebble => pebble(),
        GlassShape::Octa => octa(),
    }
}

/// Curved upper-interior specular reflection band tailored to each hardware contour.
pub fn top_highlight(shape: GlassShape) -> Vec<PathCmd> {
    match shape {
        GlassShape::Pod => crescent(15.0, 14.5, 49.0, 14.5, 32.0, 10.0, 32.0, 15.8),
        GlassShape::Visor => crescent(12.5, 20.5, 51.5, 20.5, 32.0, 16.5, 32.0, 21.8),
        GlassShape::Lens => crescent(17.0, 15.5, 47.0, 15.5, 32.0, 8.2, 32.0, 14.2),
        GlassShape::Monolith => crescent(19.5, 11.5, 44.5, 11.5, 32.0, 7.2, 32.0, 12.6),
        GlassShape::Shield => crescent(14.5, 14.2, 49.5, 14.2, 32.0, 9.5, 32.0, 15.6),
        GlassShape::Hex => crescent(18.0, 15.5, 46.0, 15.5, 32.0, 8.8, 32.0, 14.8),
        GlassShape::Prism => crescent(21.0, 17.5, 43.0, 17.5, 32.0, 8.8, 32.0, 15.2),
        GlassShape::Dome => crescent(15.5, 17.0, 48.5, 17.0, 32.0, 9.0, 32.0, 15.5),
        GlassShape::Pebble => crescent(17.0, 16.5, 47.0, 16.5, 32.0, 10.5, 32.0, 16.4),
        GlassShape::Octa => crescent(18.5, 13.5, 45.5, 13.5, 32.0, 9.8, 32.0, 14.8),
    }
}

fn crescent(x1: f32, y1: f32, x2: f32, y2: f32, top_x: f32, top_y: f32, bot_x: f32, bot_y: f32) -> Vec<PathCmd> {
    vec![
        MoveTo(x1, y1),
        QuadTo(top_x, top_y, x2, y2),
        QuadTo(bot_x, bot_y, x1, y1),
        Close,
    ]
}

/// 1. Pod: classic generous superellipse (squircle).
fn pod() -> Vec<PathCmd> {
    vec![
        MoveTo(32.0, 10.0),
        CubicTo(49.5, 10.0, 54.0, 14.5, 54.0, 32.0),
        CubicTo(54.0, 49.5, 49.5, 54.0, 32.0, 54.0),
        CubicTo(14.5, 54.0, 10.0, 49.5, 10.0, 32.0),
        CubicTo(10.0, 14.5, 14.5, 10.0, 32.0, 10.0),
        Close,
    ]
}

/// 2. Visor: wide panoramic cockpit optical capsule.
fn visor() -> Vec<PathCmd> {
    vec![
        MoveTo(22.0, 16.0),
        LineTo(42.0, 16.0),
        CubicTo(53.5, 16.0, 58.0, 22.0, 58.0, 32.0),
        CubicTo(58.0, 42.0, 53.5, 48.0, 42.0, 48.0),
        LineTo(22.0, 48.0),
        CubicTo(10.5, 48.0, 6.0, 42.0, 6.0, 32.0),
        CubicTo(6.0, 22.0, 10.5, 16.0, 22.0, 16.0),
        Close,
    ]
}

/// 3. Lens: pure optical glass orb.
fn lens() -> Vec<PathCmd> {
    let (cx, cy, r) = (32.0, 32.0, 22.5);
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

/// 4. Monolith: compact vertical hardware badge.
fn monolith() -> Vec<PathCmd> {
    vec![
        MoveTo(32.0, 7.5),
        CubicTo(44.5, 7.5, 48.5, 11.5, 48.5, 22.5),
        LineTo(48.5, 41.5),
        CubicTo(48.5, 52.5, 44.5, 56.5, 32.0, 56.5),
        CubicTo(19.5, 56.5, 15.5, 52.5, 15.5, 41.5),
        LineTo(15.5, 22.5),
        CubicTo(15.5, 11.5, 19.5, 7.5, 32.0, 7.5),
        Close,
    ]
}

/// 5. Shield: aerodynamic wide-top cockpit pilot shield tapering cleanly down.
fn shield() -> Vec<PathCmd> {
    vec![
        MoveTo(32.0, 9.5),
        CubicTo(47.5, 9.5, 54.0, 13.5, 54.0, 25.0),
        CubicTo(54.0, 39.5, 45.5, 52.0, 32.0, 55.5),
        CubicTo(18.5, 52.0, 10.0, 39.5, 10.0, 25.0),
        CubicTo(10.0, 13.5, 16.5, 9.5, 32.0, 9.5),
        Close,
    ]
}

/// 6. Hex: smoothly faceted hexagonal crystal core.
fn hex() -> Vec<PathCmd> {
    vec![
        MoveTo(27.5, 10.0),
        QuadTo(32.0, 7.5, 36.5, 10.0),
        LineTo(49.5, 17.5),
        QuadTo(54.0, 20.0, 54.0, 25.0),
        LineTo(54.0, 39.0),
        QuadTo(54.0, 44.0, 49.5, 46.5),
        LineTo(36.5, 54.0),
        QuadTo(32.0, 56.5, 27.5, 54.0),
        LineTo(14.5, 46.5),
        QuadTo(10.0, 44.0, 10.0, 39.0),
        LineTo(10.0, 25.0),
        QuadTo(10.0, 20.0, 14.5, 17.5),
        Close,
    ]
}

/// 7. Prism: soft-cornered geometric diamond / optical gem.
fn prism() -> Vec<PathCmd> {
    vec![
        MoveTo(27.5, 11.0),
        QuadTo(32.0, 6.5, 36.5, 11.0),
        LineTo(53.0, 27.5),
        QuadTo(57.5, 32.0, 53.0, 36.5),
        LineTo(36.5, 53.0),
        QuadTo(32.0, 57.5, 27.5, 53.0),
        LineTo(11.0, 36.5),
        QuadTo(6.5, 32.0, 11.0, 27.5),
        Close,
    ]
}

/// 8. Dome: flat-ish rounded desktop base with polished semicircular arch top.
fn dome() -> Vec<PathCmd> {
    vec![
        MoveTo(10.5, 34.0),
        CubicTo(10.5, 17.5, 19.5, 10.0, 32.0, 10.0),
        CubicTo(44.5, 10.0, 53.5, 17.5, 53.5, 34.0),
        LineTo(53.5, 44.5),
        CubicTo(53.5, 51.5, 49.0, 54.0, 41.5, 54.0),
        LineTo(22.5, 54.0),
        CubicTo(15.0, 54.0, 10.5, 51.5, 10.5, 44.5),
        Close,
    ]
}

/// 9. Pebble: smooth organic obsidian pebble, subtly wider at the base.
fn pebble() -> Vec<PathCmd> {
    vec![
        MoveTo(32.0, 11.5),
        CubicTo(44.5, 11.5, 51.0, 19.0, 53.5, 32.5),
        CubicTo(55.5, 44.0, 48.5, 53.5, 32.0, 53.5),
        CubicTo(15.5, 53.5, 8.5, 44.0, 10.5, 32.5),
        CubicTo(13.0, 19.0, 19.5, 11.5, 32.0, 11.5),
        Close,
    ]
}

/// 10. Octa: compact industrial beveled octagon chassis.
fn octa() -> Vec<PathCmd> {
    vec![
        MoveTo(22.0, 10.0),
        LineTo(42.0, 10.0),
        QuadTo(45.5, 10.0, 48.0, 12.5),
        LineTo(51.5, 16.0),
        QuadTo(54.0, 18.5, 54.0, 22.0),
        LineTo(54.0, 42.0),
        QuadTo(54.0, 45.5, 51.5, 48.0),
        LineTo(48.0, 51.5),
        QuadTo(45.5, 54.0, 42.0, 54.0),
        LineTo(22.0, 54.0),
        QuadTo(18.5, 54.0, 16.0, 51.5),
        LineTo(12.5, 48.0),
        QuadTo(10.0, 45.5, 10.0, 42.0),
        LineTo(10.0, 22.0),
        QuadTo(10.0, 18.5, 12.5, 16.0),
        LineTo(16.0, 12.5),
        QuadTo(18.5, 10.0, 22.0, 10.0),
        Close,
    ]
}
