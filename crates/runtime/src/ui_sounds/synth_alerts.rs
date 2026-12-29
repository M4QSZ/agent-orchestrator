//! Síntesis de alertas principales y micro-interacciones de mensajería/voz.

use super::dsp::{add_glass_note, add_sweep_pop, add_synth_note, add_wood_tap};
use super::{SoundCue, SoundPack};

pub(super) fn render(buf: &mut [f32], sr: f32, pack: SoundPack, cue: SoundCue, p: f32) {
    match (pack, cue) {
        // ── Pack: Subtle ──
        (SoundPack::Subtle, SoundCue::TurnComplete) => {
            add_glass_note(buf, sr, 0.0, 175.0, 523.25 * p, 0.58);
            add_glass_note(buf, sr, 72.0, 185.0, 783.99 * p, 0.48);
        }
        (SoundPack::Subtle, SoundCue::ApprovalRequired) => {
            add_glass_note(buf, sr, 0.0, 150.0, 392.00 * p, 0.54);
            add_glass_note(buf, sr, 95.0, 180.0, 523.25 * p, 0.52);
        }
        (SoundPack::Subtle, SoundCue::TurnError) => {
            add_glass_note(buf, sr, 0.0, 155.0, 329.63 * p, 0.56);
            add_glass_note(buf, sr, 88.0, 175.0, 261.63 * p, 0.52);
        }
        (SoundPack::Subtle, SoundCue::SubagentDone) => {
            add_glass_note(buf, sr, 0.0, 110.0, 783.99 * p, 0.38);
            add_glass_note(buf, sr, 55.0, 130.0, 1046.50 * p, 0.32);
        }
        (SoundPack::Subtle, SoundCue::MessageSent) => {
            add_sweep_pop(buf, sr, 0.0, 65.0, 420.0 * p, 680.0 * p, 0.34);
        }
        (SoundPack::Subtle, SoundCue::MessageQueued) => {
            add_sweep_pop(buf, sr, 0.0, 62.0, 360.0 * p, 290.0 * p, 0.28);
        }
        (SoundPack::Subtle, SoundCue::LiveVoiceStart) => {
            add_glass_note(buf, sr, 0.0, 120.0, 440.0 * p, 0.42);
            add_glass_note(buf, sr, 58.0, 132.0, 659.25 * p, 0.40);
        }
        (SoundPack::Subtle, SoundCue::LiveVoiceStop) => {
            add_glass_note(buf, sr, 0.0, 115.0, 659.25 * p, 0.36);
            add_glass_note(buf, sr, 54.0, 125.0, 440.0 * p, 0.34);
        }

        // ── Pack: Tactile ──
        (SoundPack::Tactile, SoundCue::TurnComplete) => {
            add_wood_tap(buf, sr, 0.0, 95.0, 620.0 * p, 0.62);
            add_wood_tap(buf, sr, 68.0, 135.0, 880.0 * p, 0.56);
        }
        (SoundPack::Tactile, SoundCue::ApprovalRequired) => {
            add_wood_tap(buf, sr, 0.0, 95.0, 520.0 * p, 0.60);
            add_wood_tap(buf, sr, 108.0, 110.0, 520.0 * p, 0.55);
        }
        (SoundPack::Tactile, SoundCue::TurnError) => {
            add_wood_tap(buf, sr, 0.0, 105.0, 340.0 * p, 0.62);
            add_wood_tap(buf, sr, 88.0, 135.0, 220.0 * p, 0.58);
        }
        (SoundPack::Tactile, SoundCue::SubagentDone) => {
            add_wood_tap(buf, sr, 0.0, 75.0, 960.0 * p, 0.44);
            add_wood_tap(buf, sr, 50.0, 95.0, 1280.0 * p, 0.34);
        }
        (SoundPack::Tactile, SoundCue::MessageSent) => {
            add_wood_tap(buf, sr, 0.0, 55.0, 760.0 * p, 0.48);
        }
        (SoundPack::Tactile, SoundCue::MessageQueued) => {
            add_wood_tap(buf, sr, 0.0, 55.0, 480.0 * p, 0.40);
        }
        (SoundPack::Tactile, SoundCue::LiveVoiceStart) => {
            add_wood_tap(buf, sr, 0.0, 80.0, 540.0 * p, 0.46);
            add_wood_tap(buf, sr, 55.0, 95.0, 810.0 * p, 0.44);
        }
        (SoundPack::Tactile, SoundCue::LiveVoiceStop) => {
            add_wood_tap(buf, sr, 0.0, 80.0, 810.0 * p, 0.42);
            add_wood_tap(buf, sr, 55.0, 95.0, 540.0 * p, 0.38);
        }

        // ── Pack: Synth ──
        (SoundPack::Synth, SoundCue::TurnComplete) => {
            add_synth_note(buf, sr, 0.0, 130.0, 523.25 * p, 0.44);
            add_synth_note(buf, sr, 56.0, 130.0, 659.25 * p, 0.40);
            add_synth_note(buf, sr, 112.0, 145.0, 783.99 * p, 0.44);
        }
        (SoundPack::Synth, SoundCue::ApprovalRequired) => {
            add_synth_note(buf, sr, 0.0, 135.0, 440.0 * p, 0.46);
            add_synth_note(buf, sr, 95.0, 175.0, 587.33 * p, 0.46);
        }
        (SoundPack::Synth, SoundCue::TurnError) => {
            add_synth_note(buf, sr, 0.0, 140.0, 349.23 * p, 0.48);
            add_synth_note(buf, sr, 88.0, 170.0, 233.08 * p, 0.46);
        }
        (SoundPack::Synth, SoundCue::SubagentDone) => {
            add_synth_note(buf, sr, 0.0, 95.0, 783.99 * p, 0.34);
            add_synth_note(buf, sr, 52.0, 130.0, 1174.66 * p, 0.32);
        }
        (SoundPack::Synth, SoundCue::MessageSent) => {
            add_sweep_pop(buf, sr, 0.0, 66.0, 330.0 * p, 660.0 * p, 0.30);
        }
        (SoundPack::Synth, SoundCue::MessageQueued) => {
            add_sweep_pop(buf, sr, 0.0, 60.0, 392.0 * p, 261.63 * p, 0.26);
        }
        (SoundPack::Synth, SoundCue::LiveVoiceStart) => {
            add_synth_note(buf, sr, 0.0, 105.0, 440.0 * p, 0.38);
            add_synth_note(buf, sr, 52.0, 130.0, 659.25 * p, 0.38);
        }
        (SoundPack::Synth, SoundCue::LiveVoiceStop) => {
            add_synth_note(buf, sr, 0.0, 105.0, 659.25 * p, 0.35);
            add_synth_note(buf, sr, 52.0, 125.0, 440.0 * p, 0.33);
        }
        _ => {}
    }
}
