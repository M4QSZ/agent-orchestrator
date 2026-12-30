//! Reusable geometric vector pet system ("Beta") for Cockpit.
//!
//! Pure data + vector path commands on a standardized `64x64` viewBox so both
//! the web preview lab (SVG) and Cockpit GPUI (`tiny_skia`) consume the exact
//! same geometry, eye cutouts, palette, and state definitions.

pub mod eyes;
pub mod glass_shapes;
pub mod glass_svg;
pub mod shapes;
pub mod state;
pub mod svg;

pub use glass_shapes::GlassShape;
pub use state::BetaState;

use serde::{Deserialize, Serialize};

/// Standardized coordinate space for every Beta pet silhouette.
pub const VIEWBOX_SIZE: f32 = 64.0;

/// Cockpit accent palette (mirrors `crates/ui/src/app/desktop_pet/simple.rs`).
pub const COLORS: [u32; 10] = [
    0xe7eaf7, 0xf56ba8, 0xd366dc, 0xa361ff, 0x5984ff,
    0x15b7f5, 0x15bfa7, 0xb7d924, 0xffcb43, 0xff8267,
];

/// Negative-space cutout surface matching Cockpit's dark graphite UI.
pub const NEGATIVE_SPACE_HEX: &str = "#111216";

/// Default Flat Geometric Glyph (`Glifos Planos`) companion ID for new profiles.
pub const DEFAULT_PET_ID: &str = "beta:0:0:5984ff";

/// Backend-agnostic 2D vector path command (`64x64` space).
/// Maps 1:1 to both SVG `<path d="...">` and `tiny_skia::PathBuilder`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetaShape {
    Kitsu,
    Bunny,
    Manta,
    Specter,
    Sentinel,
    Core,
    Drone,
    Sprout,
    Star,
    Cloud,
}

impl BetaShape {
    pub const ALL: [Self; 10] = [
        Self::Kitsu, Self::Bunny, Self::Manta, Self::Specter, Self::Sentinel,
        Self::Core, Self::Drone, Self::Sprout, Self::Star, Self::Cloud,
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
            Self::Kitsu => "kitsu",
            Self::Bunny => "bunny",
            Self::Manta => "manta",
            Self::Specter => "specter",
            Self::Sentinel => "sentinel",
            Self::Core => "core",
            Self::Drone => "drone",
            Self::Sprout => "sprout",
            Self::Star => "star",
            Self::Cloud => "cloud",
        }
    }

    pub const fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Kitsu => ("Kitsu", "Zorro"),
            Self::Bunny => ("Bunny", "Conejo"),
            Self::Manta => ("Manta", "Manta"),
            Self::Specter => ("Specter", "Espectro"),
            Self::Sentinel => ("Sentinel", "Centinela"),
            Self::Core => ("Core", "Núcleo"),
            Self::Drone => ("Drone", "Dron"),
            Self::Sprout => ("Sprout", "Brote"),
            Self::Star => ("Spark", "Estrella"),
            Self::Cloud => ("Flux", "Nube"),
        }
    }

    /// Vertical optical center for eyes inside the `64x64` viewBox.
    pub const fn eye_center_y(self) -> f32 {
        match self {
            Self::Kitsu => 36.0,
            Self::Bunny => 40.5,
            Self::Manta => 32.5,
            Self::Specter => 31.5,
            Self::Sentinel => 34.5,
            Self::Core => 32.0,
            Self::Drone => 36.5,
            Self::Sprout => 40.0,
            Self::Star => 32.0,
            Self::Cloud => 36.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetaEyes {
    Capsules,
    Focus,
    Spark,
    Visor,
    Dots,
}

impl BetaEyes {
    pub const ALL: [Self; 5] = [
        Self::Capsules, Self::Focus, Self::Spark, Self::Visor, Self::Dots,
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
            Self::Capsules => "capsules",
            Self::Focus => "focus",
            Self::Spark => "spark",
            Self::Visor => "visor",
            Self::Dots => "dots",
        }
    }

    pub const fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Capsules => ("Capsules", "Cápsulas"),
            Self::Focus => ("Focus", "Enfoque"),
            Self::Spark => ("Spark", "Destello"),
            Self::Visor => ("Visor", "Visor"),
            Self::Dots => ("Dots", "Puntos"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GlassPet {
    pub shape: GlassShape,
    pub eyes: BetaEyes,
    pub color: u32,
}

impl GlassPet {
    pub const fn new(shape: GlassShape, eyes: BetaEyes, color: u32) -> Self {
        Self { shape, eyes, color }
    }

    pub fn id(self) -> String {
        format!("glass:{}:{}:{:06x}", self.shape.index(), self.eyes.index(), self.color & 0x00ff_ffff)
    }

    pub fn parse(id: &str) -> Option<Self> {
        let mut parts = id.strip_prefix("glass:")?.split(':');
        let shape = GlassShape::from_index(parts.next()?.parse().ok()?)?;
        let eyes = BetaEyes::from_index(parts.next()?.parse().ok()?)?;
        let hex = parts.next()?;
        if parts.next().is_some() || hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Some(Self { shape, eyes, color: u32::from_str_radix(hex, 16).ok()? })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BetaPet {
    pub shape: BetaShape,
    pub eyes: BetaEyes,
    pub color: u32,
}

impl BetaPet {
    pub const fn new(shape: BetaShape, eyes: BetaEyes, color: u32) -> Self {
        Self { shape, eyes, color }
    }

    pub const fn default_pet(color: u32) -> Self {
        Self::new(BetaShape::Kitsu, BetaEyes::Capsules, color)
    }

    pub fn id(self) -> String {
        format!("beta:{}:{}:{:06x}", self.shape.index(), self.eyes.index(), self.color & 0x00ff_ffff)
    }

    pub fn parse(id: &str) -> Option<Self> {
        let mut parts = id.strip_prefix("beta:")?.split(':');
        let shape = BetaShape::from_index(parts.next()?.parse().ok()?)?;
        let eyes = BetaEyes::from_index(parts.next()?.parse().ok()?)?;
        let hex = parts.next()?;
        if parts.next().is_some() || hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Some(Self { shape, eyes, color: u32::from_str_radix(hex, 16).ok()? })
    }

    /// Safe migration from legacy `simple:<shape>:<eyes>:<rgb>` indices.
    pub fn migrate_from_simple(shape_idx: usize, eyes_idx: usize, color: u32) -> Self {
        let shape = match shape_idx {
            0 | 9 => BetaShape::Sprout,
            1 => BetaShape::Core,
            2 | 7 => BetaShape::Sentinel,
            3 | 14 | 15 => BetaShape::Core,
            4 => BetaShape::Bunny,
            5 | 6 => BetaShape::Manta,
            8 | 11 => BetaShape::Drone,
            10 => BetaShape::Specter,
            12 => BetaShape::Cloud,
            13 => BetaShape::Star,
            _ => BetaShape::Kitsu,
        };
        let eyes = match eyes_idx {
            1 => BetaEyes::Focus,
            2 => BetaEyes::Spark,
            3 => BetaEyes::Visor,
            _ => BetaEyes::Capsules,
        };
        Self { shape, eyes, color: if color != 0 { color } else { COLORS[4] } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_beta_id_and_all_svg_render() {
        let pet = BetaPet::default_pet(COLORS[4]);
        assert_eq!(pet.id(), DEFAULT_PET_ID);
        let parsed = BetaPet::parse(&pet.id()).expect("valid beta id");
        assert_eq!(parsed, pet);
        for shape in BetaShape::ALL {
            assert!(!shapes::outline(shape).is_empty());
            for eyes in BetaEyes::ALL {
                for state in BetaState::ALL {
                    let out = svg::render_svg(BetaPet::new(shape, eyes, 0x5984ff), state, true);
                    assert!(out.contains("viewBox=\"0 0 64 64\""));
                    assert!(out.contains("data-layer=\"body\""));
                    assert!(out.contains("data-layer=\"eyes\""));
                    assert!(!out.contains("<pattern"));
                }
            }
        }
    }

    #[test]
    fn glass_catalog_renders_five_layers_with_zero_dot_patterns() {
        for shape in GlassShape::ALL {
            assert!(!glass_shapes::outline(shape).is_empty());
            assert!(!glass_shapes::top_highlight(shape).is_empty());
            for eyes in BetaEyes::ALL {
                for state in BetaState::ALL {
                    let out = glass_svg::render_glass_svg(shape, eyes, 0x15bfa7, state, false);
                    assert!(out.contains("radialGradient"));
                    assert!(out.contains("data-layer=\"rim\""));
                    assert!(out.contains("feGaussianBlur"));
                    assert!(!out.contains("<pattern"));
                }
            }
        }
    }

    #[test]
    fn migrates_legacy_simple_indices_safely() {
        let mapped = BetaPet::migrate_from_simple(4, 2, 0xf56ba8);
        assert_eq!(mapped.shape, BetaShape::Bunny);
        assert_eq!(mapped.eyes, BetaEyes::Spark);
        assert_eq!(mapped.color, 0xf56ba8);
    }
}
