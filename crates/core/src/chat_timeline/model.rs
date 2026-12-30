//! Data types and helpers shared between Cockpit GPUI and the web preview lab.

use serde::{Deserialize, Serialize};

/// Maximum visual slots before dense chats bucket multiple turns together.
pub const MAX_BUCKETS: usize = 22;

/// Number of perceptual frequency bands (mirrors runtime system-audio `BAND_COUNT`).
pub const BAND_COUNT: usize = 22;

/// Visual behavior preset: `Legacy` reproduces current Cockpit ("Antes"),
/// `Adaptive` uses compact rest, smooth hover expansion, and live voice/audio motion ("Después").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineStyle {
    Legacy,
    #[default]
    Adaptive,
}

/// Priority classification of a timeline slot (matches `crates/ui/src/app/chat_timeline.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    #[default]
    Normal = 0,
    Modified = 1,
    Error = 2,
    Running = 3,
}

/// Live speech or voice-note playback state driving timeline wave reactivity.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VoiceActivity {
    #[default]
    Idle,
    /// User is actively speaking (Live Voice mic open or dictating a voice note).
    UserSpeaking { level: f32 },
    /// Assistant is speaking back via Live Voice.
    AssistantSpeaking { level: f32 },
    /// A recorded voice note or audio clip in the conversation is currently playing.
    VoiceNotePlaying { slot_idx: usize, level: f32 },
}

impl VoiceActivity {
    pub fn energy(self) -> f32 {
        match self {
            Self::Idle => 0.0,
            Self::UserSpeaking { level }
            | Self::AssistantSpeaking { level }
            | Self::VoiceNotePlaying { level, .. } => level.clamp(0.0, 1.0),
        }
    }

    pub fn is_active(self) -> bool {
        self.energy() > 0.01
    }
}

/// Static semantic metadata for one visual slot on the chat timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineSlotInput {
    pub slot_id: usize,
    pub is_active: bool,
    pub is_marked: bool,
    pub kind: SlotKind,
    pub is_landmark: bool,
    pub is_hidden: bool,
    /// True when any turn in this exchange/bucket is starred (protected landmark).
    #[serde(default)]
    pub is_starred: bool,
    /// True when the exchange contains a voice note / audio clip or dictated audio turn.
    pub has_voice_note: bool,
}

/// Layout and behavior configuration for the timeline renderer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimelineConfig {
    pub style: TimelineStyle,
    pub rail_width: f32,
    pub rail_height: f32,
    pub reduce_motion: bool,
    /// Multiplier for compact resting size (`0.7..=1.25`, default `1.0`).
    pub compact_scale: f32,
}

impl Default for TimelineConfig {
    fn default() -> Self {
        Self {
            style: TimelineStyle::Adaptive,
            rail_width: 36.0,
            rail_height: 460.0,
            reduce_motion: false,
            compact_scale: 1.0,
        }
    }
}

/// Per-frame interactive and audio inputs fed into `TimelineAnimator::step`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineFrameInput {
    pub hovered: bool,
    pub hover_slot: Option<usize>,
    /// Optional continuous pointer position in slot units (`0.0..slot_count-1`).
    pub hover_cursor_slot: Option<f32>,
    pub voice: VoiceActivity,
    /// Optional real-time microphone / voice FFT bands (when captured live via cpal/WebAudio).
    pub voice_bands_override: Option<[f32; BAND_COUNT]>,
    pub system_bands: [f32; BAND_COUNT],
    pub system_active: bool,
    pub elapsed_secs: f32,
}

impl Default for TimelineFrameInput {
    fn default() -> Self {
        Self {
            hovered: false,
            hover_slot: None,
            hover_cursor_slot: None,
            voice: VoiceActivity::Idle,
            voice_bands_override: None,
            system_bands: [0.0; BAND_COUNT],
            system_active: false,
            elapsed_secs: 0.0,
        }
    }
}

/// Computed render parameters for one horizontal pill/tick on the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RenderedBar {
    pub slot_id: usize,
    pub kind: SlotKind,
    pub width: f32,
    pub height: f32,
    pub y_offset: f32,
    pub opacity: f32,
    pub primary_mix: f32,
    pub voice_mix: f32,
    pub wave_energy: f32,
    pub is_active: bool,
    pub is_marked: bool,
    pub is_landmark: bool,
    #[serde(default)]
    pub is_starred: bool,
    pub has_voice_note: bool,
    pub is_voice_playing: bool,
}

/// Complete computed timeline frame ready for GPUI quads or SVG/DOM rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineFrame {
    pub style: TimelineStyle,
    pub expand: f32,
    pub audio_wake: f32,
    pub slot_pitch: f32,
    pub total_height: f32,
    pub max_tick_width: f32,
    pub avg_width: f32,
    pub max_width: f32,
    pub animating: bool,
    /// True while interactive hover/expand/cursor/bar-geometry transitions are still settling.
    #[serde(default)]
    pub interactive_animating: bool,
    pub bars: Vec<RenderedBar>,
}

/// Maps an exchange index `0..total` into its visual slot `0..count`.
pub fn slot_for_exchange(position: usize, total: usize, count: usize) -> usize {
    if total == 0 || count == 0 {
        return 0;
    }
    ((position + 1) * count).div_ceil(total).saturating_sub(1).min(count - 1)
}

/// Steady Codex-style vertical pitch (`10px` nominal) shared by visual bars and hit targets.
pub fn slot_pitch_for(slot_count: usize, rail_height: f32) -> f32 {
    ((rail_height - 20.0).min(220.0) / slot_count.max(1) as f32).clamp(6.0, 10.0)
}

/// Detects whether an attachment filename represents a voice note or audio clip.
pub fn is_audio_attachment_name(name: &str) -> bool {
    let Some((_, ext)) = name.trim().rsplit_once('.') else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "wav" | "mp3" | "ogg" | "opus" | "m4a" | "aac" | "flac" | "webm" | "caf" | "aiff"
    )
}
