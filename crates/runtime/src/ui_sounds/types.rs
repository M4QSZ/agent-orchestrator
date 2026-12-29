//! Tipos de configuración, packs, categorías y catálogo de cues de `ui_sounds`.

use serde::{Deserialize, Serialize};

pub const DEFAULT_SOUND_VOLUME_PCT: u8 = 55;
pub const MIN_SOUND_VOLUME_PCT: u8 = 20;
pub const MAX_SOUND_VOLUME_PCT: u8 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum SoundPack {
    #[default]
    Subtle = 0,
    Tactile = 1,
    Synth = 2,
}

impl SoundPack {
    pub const ALL: [Self; 3] = [Self::Subtle, Self::Tactile, Self::Synth];

    pub fn id(self) -> &'static str {
        match self {
            Self::Subtle => "subtle",
            Self::Tactile => "tactile",
            Self::Synth => "synth",
        }
    }

    pub fn label(self, english: bool) -> &'static str {
        match (self, english) {
            (Self::Subtle, true) => "Subtle",
            (Self::Subtle, false) => "Sutil",
            (Self::Tactile, true) => "Tactile",
            (Self::Tactile, false) => "Táctil",
            (Self::Synth, true) => "Synth",
            (Self::Synth, false) => "Synth",
        }
    }

    pub fn from_id(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "tactile" | "tactil" | "táctil" | "click" | "wood" => Self::Tactile,
            "synth" | "sintetico" | "sintético" | "retro" | "analog" => Self::Synth,
            _ => Self::Subtle,
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "subtle" | "sutil" | "glass" | "soft" | "default" => Some(Self::Subtle),
            "tactile" | "tactil" | "táctil" | "click" | "wood" => Some(Self::Tactile),
            "synth" | "sintetico" | "sintético" | "retro" | "analog" => Some(Self::Synth),
            _ => None,
        }
    }

    pub(super) fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Tactile,
            2 => Self::Synth,
            _ => Self::Subtle,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCategory {
    Alert,
    MicroUi,
    NavUi,
    Pet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum SoundCue {
    TurnComplete = 0,
    ApprovalRequired = 1,
    TurnError = 2,
    SubagentDone = 3,
    MessageSent = 4,
    MessageQueued = 5,
    LiveVoiceStart = 6,
    LiveVoiceStop = 7,
    PetChirp = 8,
    PetDispatched = 9,
    PetReportReady = 10,
    PetNeedsAttention = 11,
    PetReact = 12,
    ChatSwitch = 13,
    ChatCreate = 14,
    FolderExpand = 15,
    FolderCollapse = 16,
    PanelOpen = 17,
    PanelClose = 18,
    SpaceSwitch = 19,
    ItemPin = 20,
    ItemComplete = 21,
    ItemTrash = 22,
    ItemRestore = 23,
    ItemDrop = 24,
    CopyTick = 25,
    PetAppear = 26,
    PetHide = 27,
    PetBubbleOpen = 28,
    PetBubbleClose = 29,
    PetPurr = 30,
    PetEat = 31,
    PetGrab = 32,
    PetLand = 33,
    PetDizzy = 34,
    PetJump = 35,
    PetGreet = 36,
    PetPin = 37,
    PetPreset = 38,
}

impl SoundCue {
    pub const COUNT: usize = 39;

    pub const ALL: [Self; Self::COUNT] = [
        Self::TurnComplete,
        Self::ApprovalRequired,
        Self::TurnError,
        Self::SubagentDone,
        Self::MessageSent,
        Self::MessageQueued,
        Self::LiveVoiceStart,
        Self::LiveVoiceStop,
        Self::PetChirp,
        Self::PetDispatched,
        Self::PetReportReady,
        Self::PetNeedsAttention,
        Self::PetReact,
        Self::ChatSwitch,
        Self::ChatCreate,
        Self::FolderExpand,
        Self::FolderCollapse,
        Self::PanelOpen,
        Self::PanelClose,
        Self::SpaceSwitch,
        Self::ItemPin,
        Self::ItemComplete,
        Self::ItemTrash,
        Self::ItemRestore,
        Self::ItemDrop,
        Self::CopyTick,
        Self::PetAppear,
        Self::PetHide,
        Self::PetBubbleOpen,
        Self::PetBubbleClose,
        Self::PetPurr,
        Self::PetEat,
        Self::PetGrab,
        Self::PetLand,
        Self::PetDizzy,
        Self::PetJump,
        Self::PetGreet,
        Self::PetPin,
        Self::PetPreset,
    ];

    pub fn category(self) -> SoundCategory {
        match self {
            Self::TurnComplete
            | Self::ApprovalRequired
            | Self::TurnError
            | Self::SubagentDone
            | Self::PetDispatched
            | Self::PetReportReady
            | Self::PetNeedsAttention => SoundCategory::Alert,
            Self::MessageSent
            | Self::MessageQueued
            | Self::LiveVoiceStart
            | Self::LiveVoiceStop => SoundCategory::MicroUi,
            Self::ChatSwitch
            | Self::ChatCreate
            | Self::FolderExpand
            | Self::FolderCollapse
            | Self::PanelOpen
            | Self::PanelClose
            | Self::SpaceSwitch
            | Self::ItemPin
            | Self::ItemComplete
            | Self::ItemTrash
            | Self::ItemRestore
            | Self::ItemDrop
            | Self::CopyTick => SoundCategory::NavUi,
            Self::PetChirp
            | Self::PetReact
            | Self::PetAppear
            | Self::PetHide
            | Self::PetBubbleOpen
            | Self::PetBubbleClose
            | Self::PetPurr
            | Self::PetEat
            | Self::PetGrab
            | Self::PetLand
            | Self::PetDizzy
            | Self::PetJump
            | Self::PetGreet
            | Self::PetPin
            | Self::PetPreset => SoundCategory::Pet,
        }
    }

    pub fn is_pet_cue(self) -> bool {
        matches!(
            self,
            Self::PetChirp
                | Self::PetDispatched
                | Self::PetReportReady
                | Self::PetNeedsAttention
                | Self::PetReact
                | Self::PetAppear
                | Self::PetHide
                | Self::PetBubbleOpen
                | Self::PetBubbleClose
                | Self::PetPurr
                | Self::PetEat
                | Self::PetGrab
                | Self::PetLand
                | Self::PetDizzy
                | Self::PetJump
                | Self::PetGreet
                | Self::PetPin
                | Self::PetPreset
        )
    }

    pub fn is_micro_ui(self) -> bool {
        !matches!(self.category(), SoundCategory::Alert)
    }

    pub fn cooldown_ms(self) -> u64 {
        match self {
            Self::PetGreet => 4_000,
            Self::PetDizzy => 900,
            Self::PetGrab | Self::PetLand => 160,
            cue => match cue.category() {
                SoundCategory::Alert => 180,
                SoundCategory::MicroUi => 140,
                SoundCategory::NavUi => 50,
                SoundCategory::Pet => 110,
            },
        }
    }

    pub(crate) fn gain_scale(self) -> f32 {
        match self {
            Self::PetGreet => 0.48,
            cue => match cue.category() {
                SoundCategory::Alert => 1.0,
                SoundCategory::MicroUi => 0.85,
                SoundCategory::NavUi => 0.44,
                SoundCategory::Pet => 0.68,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundConfig {
    pub enabled: bool,
    pub pack: SoundPack,
    pub volume_pct: u8,
    pub only_unfocused: bool,
    pub micro_ui: bool,
    pub nav_ui: bool,
    pub pet_sfx: bool,
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            pack: SoundPack::Subtle,
            volume_pct: DEFAULT_SOUND_VOLUME_PCT,
            only_unfocused: false,
            micro_ui: true,
            nav_ui: true,
            pet_sfx: true,
        }
    }
}
