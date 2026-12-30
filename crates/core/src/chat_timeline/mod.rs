//! Pure-Rust adaptive chat timeline geometry, spring physics, and voice/audio motion.
//!
//! Zero GPUI dependencies so Cockpit (`crates/ui/src/app/chat_timeline.rs`) and the
//! local Rust web preview lab (`crates/core/examples/timeline_lab.rs`) run the exact
//! same compact resting geometry, hover expansion springs, and voice/audio waves.

pub mod animator;
pub mod audio;
mod legacy;
pub mod model;
mod spring;

#[cfg(test)]
mod tests;

pub use animator::TimelineAnimator;
pub use audio::{
    blend_audio_sources, sample_band_for_slot, synthesize_demo_system_bands,
    synthesize_voice_bands,
};
pub use model::{
    BAND_COUNT, MAX_BUCKETS, RenderedBar, SlotKind, TimelineConfig, TimelineFrame,
    TimelineFrameInput, TimelineSlotInput, TimelineStyle, VoiceActivity,
    is_audio_attachment_name, slot_for_exchange, slot_pitch_for,
};
