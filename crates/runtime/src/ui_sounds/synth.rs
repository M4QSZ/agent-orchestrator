//! Síntesis DSP procedural en memoria para cada `(SoundPack, SoundCue)`.

use std::f32::consts::TAU;

use super::{SoundCue, SoundPack};

/// Síntesis procedural pura de un `(pack, cue)` a la frecuencia de muestreo indicada.
/// Todos los samples devueltos son finitos, en `[-1.0, 1.0]`, con fade-out final a `0.0`.
pub fn synthesize(pack: SoundPack, cue: SoundCue, sample_rate: u32) -> Vec<f32> {
    synthesize_pitched(pack, cue, sample_rate, 1.0)
}

/// Variante de [`synthesize`] con desplazamiento tonal acotado (`0.80..=1.25`) por perfil de mascota.
pub fn synthesize_pitched(
    pack: SoundPack,
    cue: SoundCue,
    sample_rate: u32,
    pitch_scale: f32,
) -> Vec<f32> {
    let sr = sample_rate.max(8_000) as f32;
    let p = if pitch_scale.is_finite() {
        pitch_scale.clamp(0.80, 1.25)
    } else {
        1.0
    };
    let total_ms: f32 = match cue {
        SoundCue::TurnComplete => 260.0,
        SoundCue::ApprovalRequired => 280.0,
        SoundCue::TurnError => 270.0,
        SoundCue::SubagentDone => 190.0,
        SoundCue::MessageSent => 72.0,
        SoundCue::MessageQueued => 68.0,
        SoundCue::LiveVoiceStart => 195.0,
        SoundCue::LiveVoiceStop => 185.0,
        SoundCue::PetChirp => 140.0,
        SoundCue::PetDispatched => 125.0,
        SoundCue::PetReportReady => 225.0,
        SoundCue::PetNeedsAttention => 245.0,
        SoundCue::PetReact => 95.0,
    };
    let len = ((sr * total_ms / 1000.0).round() as usize).max(16);
    let mut buf = vec![0.0_f32; len];

    match (pack, cue) {
        // ── Pack: Subtle (vidrio/marimba suave, armónicos redondos) ──
        (SoundPack::Subtle, SoundCue::TurnComplete) => {
            add_glass_note(&mut buf, sr, 0.0, 175.0, 523.25 * p, 0.58);
            add_glass_note(&mut buf, sr, 72.0, 185.0, 783.99 * p, 0.48);
        }
        (SoundPack::Subtle, SoundCue::ApprovalRequired) => {
            add_glass_note(&mut buf, sr, 0.0, 150.0, 392.00 * p, 0.54);
            add_glass_note(&mut buf, sr, 95.0, 180.0, 523.25 * p, 0.52);
        }
        (SoundPack::Subtle, SoundCue::TurnError) => {
            add_glass_note(&mut buf, sr, 0.0, 155.0, 329.63 * p, 0.56);
            add_glass_note(&mut buf, sr, 88.0, 175.0, 261.63 * p, 0.52);
        }
        (SoundPack::Subtle, SoundCue::SubagentDone) => {
            add_glass_note(&mut buf, sr, 0.0, 110.0, 783.99 * p, 0.38);
            add_glass_note(&mut buf, sr, 55.0, 130.0, 1046.50 * p, 0.32);
        }
        (SoundPack::Subtle, SoundCue::MessageSent) => {
            add_sweep_pop(&mut buf, sr, 0.0, 65.0, 420.0 * p, 680.0 * p, 0.34);
        }
        (SoundPack::Subtle, SoundCue::MessageQueued) => {
            add_sweep_pop(&mut buf, sr, 0.0, 62.0, 360.0 * p, 290.0 * p, 0.28);
        }
        (SoundPack::Subtle, SoundCue::LiveVoiceStart) => {
            add_glass_note(&mut buf, sr, 0.0, 120.0, 440.0 * p, 0.42);
            add_glass_note(&mut buf, sr, 58.0, 132.0, 659.25 * p, 0.40);
        }
        (SoundPack::Subtle, SoundCue::LiveVoiceStop) => {
            add_glass_note(&mut buf, sr, 0.0, 115.0, 659.25 * p, 0.36);
            add_glass_note(&mut buf, sr, 54.0, 125.0, 440.0 * p, 0.34);
        }
        (SoundPack::Subtle, SoundCue::PetChirp) => {
            add_sweep_pop(&mut buf, sr, 0.0, 62.0, 640.0 * p, 980.0 * p, 0.32);
            add_sweep_pop(&mut buf, sr, 54.0, 78.0, 980.0 * p, 740.0 * p, 0.26);
        }
        (SoundPack::Subtle, SoundCue::PetDispatched) => {
            add_glass_note(&mut buf, sr, 0.0, 68.0, 587.33 * p, 0.42);
            add_glass_note(&mut buf, sr, 46.0, 76.0, 880.00 * p, 0.38);
        }
        (SoundPack::Subtle, SoundCue::PetReportReady) => {
            add_glass_note(&mut buf, sr, 0.0, 110.0, 659.25 * p, 0.44);
            add_glass_note(&mut buf, sr, 54.0, 115.0, 830.61 * p, 0.40);
            add_glass_note(&mut buf, sr, 108.0, 115.0, 987.77 * p, 0.42);
        }
        (SoundPack::Subtle, SoundCue::PetNeedsAttention) => {
            add_glass_note(&mut buf, sr, 0.0, 115.0, 587.33 * p, 0.46);
            add_sweep_pop(&mut buf, sr, 105.0, 132.0, 622.25 * p, 740.0 * p, 0.44);
        }
        (SoundPack::Subtle, SoundCue::PetReact) => {
            add_sweep_pop(&mut buf, sr, 0.0, 86.0, 560.0 * p, 840.0 * p, 0.30);
        }

        // ── Pack: Tactile (clics orgánicos tipo madera/tecla mecánica suave) ──
        (SoundPack::Tactile, SoundCue::TurnComplete) => {
            add_wood_tap(&mut buf, sr, 0.0, 95.0, 620.0 * p, 0.62);
            add_wood_tap(&mut buf, sr, 68.0, 135.0, 880.0 * p, 0.56);
        }
        (SoundPack::Tactile, SoundCue::ApprovalRequired) => {
            add_wood_tap(&mut buf, sr, 0.0, 95.0, 520.0 * p, 0.60);
            add_wood_tap(&mut buf, sr, 108.0, 110.0, 520.0 * p, 0.55);
        }
        (SoundPack::Tactile, SoundCue::TurnError) => {
            add_wood_tap(&mut buf, sr, 0.0, 105.0, 340.0 * p, 0.62);
            add_wood_tap(&mut buf, sr, 88.0, 135.0, 220.0 * p, 0.58);
        }
        (SoundPack::Tactile, SoundCue::SubagentDone) => {
            add_wood_tap(&mut buf, sr, 0.0, 75.0, 960.0 * p, 0.44);
            add_wood_tap(&mut buf, sr, 50.0, 95.0, 1280.0 * p, 0.34);
        }
        (SoundPack::Tactile, SoundCue::MessageSent) => {
            add_wood_tap(&mut buf, sr, 0.0, 55.0, 760.0 * p, 0.48);
        }
        (SoundPack::Tactile, SoundCue::MessageQueued) => {
            add_wood_tap(&mut buf, sr, 0.0, 55.0, 480.0 * p, 0.40);
        }
        (SoundPack::Tactile, SoundCue::LiveVoiceStart) => {
            add_wood_tap(&mut buf, sr, 0.0, 80.0, 540.0 * p, 0.46);
            add_wood_tap(&mut buf, sr, 55.0, 95.0, 810.0 * p, 0.44);
        }
        (SoundPack::Tactile, SoundCue::LiveVoiceStop) => {
            add_wood_tap(&mut buf, sr, 0.0, 80.0, 810.0 * p, 0.42);
            add_wood_tap(&mut buf, sr, 55.0, 95.0, 540.0 * p, 0.38);
        }
        (SoundPack::Tactile, SoundCue::PetChirp) => {
            add_wood_tap(&mut buf, sr, 0.0, 55.0, 880.0 * p, 0.36);
            add_wood_tap(&mut buf, sr, 48.0, 70.0, 1175.0 * p, 0.30);
        }
        (SoundPack::Tactile, SoundCue::PetDispatched) => {
            add_wood_tap(&mut buf, sr, 0.0, 52.0, 740.0 * p, 0.46);
            add_wood_tap(&mut buf, sr, 44.0, 70.0, 1040.0 * p, 0.42);
        }
        (SoundPack::Tactile, SoundCue::PetReportReady) => {
            add_wood_tap(&mut buf, sr, 0.0, 70.0, 660.0 * p, 0.48);
            add_wood_tap(&mut buf, sr, 52.0, 72.0, 880.0 * p, 0.44);
            add_wood_tap(&mut buf, sr, 104.0, 95.0, 1175.0 * p, 0.44);
        }
        (SoundPack::Tactile, SoundCue::PetNeedsAttention) => {
            add_wood_tap(&mut buf, sr, 0.0, 85.0, 440.0 * p, 0.52);
            add_wood_tap(&mut buf, sr, 102.0, 110.0, 587.33 * p, 0.48);
        }
        (SoundPack::Tactile, SoundCue::PetReact) => {
            add_wood_tap(&mut buf, sr, 0.0, 45.0, 780.0 * p, 0.34);
            add_wood_tap(&mut buf, sr, 36.0, 52.0, 960.0 * p, 0.28);
        }

        // ── Pack: Synth (triángulo cálido con shimmer analógico sutil) ──
        (SoundPack::Synth, SoundCue::TurnComplete) => {
            add_synth_note(&mut buf, sr, 0.0, 130.0, 523.25 * p, 0.44);
            add_synth_note(&mut buf, sr, 56.0, 130.0, 659.25 * p, 0.40);
            add_synth_note(&mut buf, sr, 112.0, 145.0, 783.99 * p, 0.44);
        }
        (SoundPack::Synth, SoundCue::ApprovalRequired) => {
            add_synth_note(&mut buf, sr, 0.0, 135.0, 440.0 * p, 0.46);
            add_synth_note(&mut buf, sr, 95.0, 175.0, 587.33 * p, 0.46);
        }
        (SoundPack::Synth, SoundCue::TurnError) => {
            add_synth_note(&mut buf, sr, 0.0, 140.0, 349.23 * p, 0.48);
            add_synth_note(&mut buf, sr, 88.0, 170.0, 233.08 * p, 0.46);
        }
        (SoundPack::Synth, SoundCue::SubagentDone) => {
            add_synth_note(&mut buf, sr, 0.0, 95.0, 783.99 * p, 0.34);
            add_synth_note(&mut buf, sr, 52.0, 130.0, 1174.66 * p, 0.32);
        }
        (SoundPack::Synth, SoundCue::MessageSent) => {
            add_sweep_pop(&mut buf, sr, 0.0, 66.0, 330.0 * p, 660.0 * p, 0.30);
        }
        (SoundPack::Synth, SoundCue::MessageQueued) => {
            add_sweep_pop(&mut buf, sr, 0.0, 60.0, 392.0 * p, 261.63 * p, 0.26);
        }
        (SoundPack::Synth, SoundCue::LiveVoiceStart) => {
            add_synth_note(&mut buf, sr, 0.0, 105.0, 440.0 * p, 0.38);
            add_synth_note(&mut buf, sr, 52.0, 130.0, 659.25 * p, 0.38);
        }
        (SoundPack::Synth, SoundCue::LiveVoiceStop) => {
            add_synth_note(&mut buf, sr, 0.0, 105.0, 659.25 * p, 0.35);
            add_synth_note(&mut buf, sr, 52.0, 125.0, 440.0 * p, 0.33);
        }
        (SoundPack::Synth, SoundCue::PetChirp) => {
            add_synth_note(&mut buf, sr, 0.0, 58.0, 740.0 * p, 0.30);
            add_synth_note(&mut buf, sr, 46.0, 82.0, 987.77 * p, 0.28);
        }
        (SoundPack::Synth, SoundCue::PetDispatched) => {
            add_synth_note(&mut buf, sr, 0.0, 56.0, 587.33 * p, 0.36);
            add_synth_note(&mut buf, sr, 44.0, 74.0, 880.00 * p, 0.36);
        }
        (SoundPack::Synth, SoundCue::PetReportReady) => {
            add_synth_note(&mut buf, sr, 0.0, 95.0, 659.25 * p, 0.38);
            add_synth_note(&mut buf, sr, 52.0, 95.0, 830.61 * p, 0.36);
            add_synth_note(&mut buf, sr, 104.0, 115.0, 987.77 * p, 0.38);
        }
        (SoundPack::Synth, SoundCue::PetNeedsAttention) => {
            add_synth_note(&mut buf, sr, 0.0, 115.0, 523.25 * p, 0.42);
            add_synth_note(&mut buf, sr, 102.0, 132.0, 622.25 * p, 0.42);
        }
        (SoundPack::Synth, SoundCue::PetReact) => {
            add_synth_note(&mut buf, sr, 0.0, 44.0, 698.46 * p, 0.28);
            add_synth_note(&mut buf, sr, 34.0, 56.0, 880.00 * p, 0.26);
        }
    }

    // Taper final garantizado a 0.0 para evitar cualquier click al cerrar el buffer.
    let fade_samples = ((sr * 0.008) as usize).min(len / 2).max(4);
    for i in 0..fade_samples {
        let k = (i as f32) / (fade_samples as f32);
        let idx = len - fade_samples + i;
        buf[idx] *= 1.0 - k;
    }
    if let Some(last) = buf.last_mut() {
        *last = 0.0;
    }
    for s in &mut buf {
        *s = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
    }
    buf
}

fn add_glass_note(buf: &mut [f32], sr: f32, start_ms: f32, dur_ms: f32, freq: f32, amp: f32) {
    let start = (sr * start_ms / 1000.0) as usize;
    let dur = (sr * dur_ms / 1000.0).max(8.0) as usize;
    let attack = (sr * 0.005).max(1.0);
    for i in 0..dur {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / sr;
        let prog = i as f32 / dur as f32;
        let att = (i as f32 / attack).min(1.0);
        let env = att * (-prog * 4.4).exp();
        let w = (TAU * freq * t).sin() + 0.18 * (TAU * freq * 2.0 * t).sin();
        buf[idx] += w * env * amp * 0.78;
    }
}

fn add_wood_tap(buf: &mut [f32], sr: f32, start_ms: f32, dur_ms: f32, freq: f32, amp: f32) {
    let start = (sr * start_ms / 1000.0) as usize;
    let dur = (sr * dur_ms / 1000.0).max(8.0) as usize;
    let attack = (sr * 0.0025).max(1.0);
    let mut phase = 0.0_f32;
    for i in 0..dur {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let prog = i as f32 / dur as f32;
        let f = freq * (1.0 - 0.18 * prog.min(1.0));
        phase += TAU * f / sr;
        let att = (i as f32 / attack).min(1.0);
        let env = att * (-prog * 7.2).exp();
        let w = phase.sin() + 0.25 * (phase * 2.4).sin() * (-prog * 14.0).exp();
        buf[idx] += w * env * amp * 0.72;
    }
}

fn add_synth_note(buf: &mut [f32], sr: f32, start_ms: f32, dur_ms: f32, freq: f32, amp: f32) {
    let start = (sr * start_ms / 1000.0) as usize;
    let dur = (sr * dur_ms / 1000.0).max(8.0) as usize;
    let attack = (sr * 0.008).max(1.0);
    for i in 0..dur {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / sr;
        let prog = i as f32 / dur as f32;
        let att = (i as f32 / attack).min(1.0);
        let env = att * (-prog * 3.8).exp();
        let tri1 = triangle_wave(freq * t);
        let tri2 = triangle_wave(freq * 1.003 * t);
        let sine = (TAU * freq * t).sin();
        buf[idx] += (0.55 * sine + 0.25 * tri1 + 0.20 * tri2) * env * amp;
    }
}

fn add_sweep_pop(
    buf: &mut [f32],
    sr: f32,
    start_ms: f32,
    dur_ms: f32,
    f0: f32,
    f1: f32,
    amp: f32,
) {
    let start = (sr * start_ms / 1000.0) as usize;
    let dur = (sr * dur_ms / 1000.0).max(8.0) as usize;
    let attack = (sr * 0.004).max(1.0);
    let mut phase = 0.0_f32;
    for i in 0..dur {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let prog = i as f32 / dur as f32;
        let freq = f0 + (f1 - f0) * prog;
        phase += TAU * freq / sr;
        let att = (i as f32 / attack).min(1.0);
        let env = att * (1.0 - prog).powf(1.8);
        buf[idx] += phase.sin() * env * amp;
    }
}

#[inline]
fn triangle_wave(cycles: f32) -> f32 {
    let p = cycles.fract();
    let p = if p < 0.0 { p + 1.0 } else { p };
    if p < 0.5 {
        4.0 * p - 1.0
    } else {
        3.0 - 4.0 * p
    }
}
