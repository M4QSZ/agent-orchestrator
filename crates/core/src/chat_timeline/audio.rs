//! Speech-formant synthesis, voice-note ripples, and 22-band spectrum sampling.

use std::f32::consts::TAU;

use super::model::{BAND_COUNT, VoiceActivity};

/// Maps a vertical timeline slot (`0` = top, `slot_count - 1` = bottom) to a smoothly
/// interpolated spectrum band (sub-bass anchored at bottom, treble at top).
pub fn sample_band_for_slot(
    bands: &[f32; BAND_COUNT],
    slot_idx: usize,
    slot_count: usize,
) -> f32 {
    if slot_count == 0 {
        return 0.0;
    }
    if slot_count == 1 {
        let avg: f32 = bands.iter().copied().sum::<f32>() / BAND_COUNT as f32;
        return avg.clamp(0.0, 1.0);
    }
    let norm_from_bottom =
        1.0 - (slot_idx.min(slot_count - 1) as f32 / (slot_count - 1) as f32);
    let pos = norm_from_bottom * (BAND_COUNT - 1) as f32;
    let lo = (pos.floor() as usize).min(BAND_COUNT - 1);
    let hi = (lo + 1).min(BAND_COUNT - 1);
    let frac = pos - lo as f32;
    (bands[lo] * (1.0 - frac) + bands[hi] * frac).clamp(0.0, 1.0)
}

/// Synthesizes organic 22-band vocal / voice-note motion envelopes when raw FFT bands
/// are not provided (or blends smoothly with live microphone/TTS RMS `level`).
pub fn synthesize_voice_bands(
    activity: VoiceActivity,
    slot_count: usize,
    elapsed_secs: f32,
) -> [f32; BAND_COUNT] {
    let mut out = [0.0_f32; BAND_COUNT];
    let level = activity.energy();
    if level <= 0.01 {
        return out;
    }
    // Natural syllable cadence stays well below 3 Hz (calm & accessible, never strobing).
    let cadence = 0.52
        + 0.30 * (elapsed_secs * 2.15 * TAU * 0.45).sin()
        + 0.18 * (elapsed_secs * 1.35 * TAU * 0.52 + 1.1).cos();
    let phrase_breath = (0.72 + 0.28 * (elapsed_secs * 0.42 * TAU).sin()).clamp(0.35, 1.0);
    let env = (level * cadence.clamp(0.20, 1.0) * phrase_breath).clamp(0.0, 1.0);

    match activity {
        VoiceActivity::Idle => {}
        VoiceActivity::UserSpeaking { .. } => {
            // Warm vocal formant profile weighted toward chest & mid-speech bands.
            for (b, dst) in out.iter_mut().enumerate() {
                let u = b as f32 / (BAND_COUNT - 1) as f32;
                let formant_lo = (-0.5 * ((u - 0.28) / 0.22).powi(2)).exp();
                let formant_hi = 0.65 * (-0.5 * ((u - 0.66) / 0.18).powi(2)).exp();
                let ripple = 0.72 + 0.28 * (elapsed_secs * 3.1 + b as f32 * 0.62).sin();
                *dst = (env * (formant_lo + formant_hi) * ripple).clamp(0.0, 1.0);
            }
        }
        VoiceActivity::AssistantSpeaking { .. } => {
            // Luminous, balanced center-traveling harmonic wave for AI voice replies.
            let center = 0.50 + 0.12 * (elapsed_secs * 1.15).sin();
            for (b, dst) in out.iter_mut().enumerate() {
                let u = b as f32 / (BAND_COUNT - 1) as f32;
                let bell = (-0.5 * ((u - center) / 0.30).powi(2)).exp();
                let shimmer = 0.74 + 0.26 * (elapsed_secs * 2.6 - b as f32 * 0.48).cos();
                *dst = (env * bell * shimmer * 1.08).clamp(0.0, 1.0);
            }
        }
        VoiceActivity::VoiceNotePlaying { slot_idx, .. } => {
            // Localized acoustic wave centered on the playing voice-note slot.
            let count = slot_count.max(1);
            let slot_norm_from_bottom = if count <= 1 {
                0.5
            } else {
                1.0 - (slot_idx.min(count - 1) as f32 / (count - 1) as f32)
            };
            for (b, dst) in out.iter_mut().enumerate() {
                let u = b as f32 / (BAND_COUNT - 1) as f32;
                let dist = (u - slot_norm_from_bottom).abs();
                let focus = (-0.5 * (dist / 0.17).powi(2)).exp();
                let ripple = 0.76 + 0.24 * (elapsed_secs * 3.4 - dist * 12.0).sin();
                *dst = (env * focus * ripple * 1.12).clamp(0.0, 1.0);
            }
        }
    }
    out
}

/// Generates a realistic 22-band musical system-audio spectrum for preview & tests.
pub fn synthesize_demo_system_bands(elapsed_secs: f32) -> [f32; BAND_COUNT] {
    let mut out = [0.0_f32; BAND_COUNT];
    let beat_phase = (elapsed_secs * 1.95).fract();
    let kick = (-beat_phase * 5.5).exp();
    let groove = 0.55 + 0.45 * (elapsed_secs * 1.95 * TAU * 0.5).sin().abs();
    let hi_spark = 0.5 + 0.5 * (elapsed_secs * 2.8 * TAU * 0.5).cos();

    for (b, dst) in out.iter_mut().enumerate() {
        let u = b as f32 / (BAND_COUNT - 1) as f32;
        let bass = kick * (-0.5 * (u / 0.18).powi(2)).exp();
        let mids = groove * 0.72 * (-0.5 * ((u - 0.46) / 0.22).powi(2)).exp()
            * (0.72 + 0.28 * (elapsed_secs * 2.9 + b as f32 * 0.55).sin());
        let highs = hi_spark * 0.48 * (-0.5 * ((u - 0.84) / 0.16).powi(2)).exp()
            * (0.68 + 0.32 * (elapsed_secs * 3.6 - b as f32 * 0.7).cos());
        *dst = (bass * 0.92 + mids + highs).clamp(0.0, 1.0);
    }
    out
}

/// Combines live voice / voice-note bands with system-audio bands for one slot.
/// Returns `(combined_band, voice_tint_mix)`.
pub fn blend_audio_sources(
    voice_bands: &[f32; BAND_COUNT],
    voice_active: bool,
    system_bands: &[f32; BAND_COUNT],
    system_active: bool,
    slot_idx: usize,
    slot_count: usize,
) -> (f32, f32) {
    let v = if voice_active {
        sample_band_for_slot(voice_bands, slot_idx, slot_count)
    } else {
        0.0
    };
    let s = if system_active {
        sample_band_for_slot(system_bands, slot_idx, slot_count)
    } else {
        0.0
    };
    let combined = (v.max(s) + 0.18 * v.min(s)).clamp(0.0, 1.0);
    let voice_tint = if voice_active { v } else { 0.0 };
    (combined, voice_tint)
}
