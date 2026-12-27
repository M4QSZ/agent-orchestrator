//! Canonical Beta Pet animation states (1:1 parity with `desktop_pet/gestures.rs`).

use serde::{Deserialize, Serialize};

/// 1:1 parity with all 18 canonical desktop_pet animations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BetaState {
    Idle,
    Walk,
    Climb,
    Drag,
    Eat,
    Pet,
    Thinking,
    Permission,
    Error,
    Done,
    Greet,
    HopSync,
    Curious,
    Coding,
    Creative,
    Basic,
    Dizzy,
    Sleep,
}

impl BetaState {
    pub const ALL: [Self; 18] = [
        Self::Idle, Self::Thinking, Self::Done, Self::Permission, Self::Error,
        Self::Walk, Self::Climb, Self::Drag, Self::Eat, Self::Pet,
        Self::Greet, Self::HopSync, Self::Curious, Self::Coding, Self::Creative,
        Self::Basic, Self::Dizzy, Self::Sleep,
    ];

    /// Maps any desktop_pet action string (including directional aliases & `look-*`) 1:1.
    pub fn from_slug(s: &str) -> Option<Self> {
        match s {
            "idle" => Some(Self::Idle),
            "walk" | "walk-left" | "ceiling" | "ceiling-right" => Some(Self::Walk),
            "climb" | "wall-left" | "wall-right" => Some(Self::Climb),
            "drag" => Some(Self::Drag),
            "eat" => Some(Self::Eat),
            "pet" => Some(Self::Pet),
            "thinking" => Some(Self::Thinking),
            "permission" => Some(Self::Permission),
            "error" => Some(Self::Error),
            "done" => Some(Self::Done),
            "greet" | "greet-left" => Some(Self::Greet),
            "hop-sync" | "hop-sync-left" => Some(Self::HopSync),
            "curious" | "curious-left" => Some(Self::Curious),
            "coding" => Some(Self::Coding),
            "creative" => Some(Self::Creative),
            "basic" => Some(Self::Basic),
            "dizzy" => Some(Self::Dizzy),
            "sleep" => Some(Self::Sleep),
            other if other.starts_with("look-") => Some(Self::Idle),
            _ => None,
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Walk => "walk",
            Self::Climb => "climb",
            Self::Drag => "drag",
            Self::Eat => "eat",
            Self::Pet => "pet",
            Self::Thinking => "thinking",
            Self::Permission => "permission",
            Self::Error => "error",
            Self::Done => "done",
            Self::Greet => "greet",
            Self::HopSync => "hop-sync",
            Self::Curious => "curious",
            Self::Coding => "coding",
            Self::Creative => "creative",
            Self::Basic => "basic",
            Self::Dizzy => "dizzy",
            Self::Sleep => "sleep",
        }
    }
}
