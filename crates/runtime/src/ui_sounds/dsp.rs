//! Primitivas DSP puras en memoria (0 allocaciones por muestra) para síntesis de UI y mascotas.

use std::f32::consts::TAU;

pub(super) fn add_glass_note(
    buf: &mut [f32],
    sr: f32,
    start_ms: f32,
    dur_ms: f32,
    freq: f32,
    amp: f32,
) {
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

pub(super) fn add_wood_tap(
    buf: &mut [f32],
    sr: f32,
    start_ms: f32,
    dur_ms: f32,
    freq: f32,
    amp: f32,
) {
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

pub(super) fn add_synth_note(
    buf: &mut [f32],
    sr: f32,
    start_ms: f32,
    dur_ms: f32,
    freq: f32,
    amp: f32,
) {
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

pub(super) fn add_sweep_pop(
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
    let attack = (sr * 0.0035).max(1.0);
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

/// Ronroneo / trino afectuoso: tono cálido con modulación AM suave y leve sonrisa final.
pub(super) fn add_purr_trill(
    buf: &mut [f32],
    sr: f32,
    start_ms: f32,
    dur_ms: f32,
    base_freq: f32,
    trill_hz: f32,
    amp: f32,
) {
    let start = (sr * start_ms / 1000.0) as usize;
    let dur = (sr * dur_ms / 1000.0).max(16.0) as usize;
    let attack = (sr * 0.014).max(1.0);
    let mut phase = 0.0_f32;
    for i in 0..dur {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / sr;
        let prog = i as f32 / dur as f32;
        let freq = base_freq * (1.0 + 0.14 * prog * prog);
        phase += TAU * freq / sr;
        let att = (i as f32 / attack).min(1.0);
        let tail = (1.0 - prog).powf(1.25);
        let am = 0.72 + 0.28 * (TAU * trill_hz * t).sin();
        let body = phase.sin() + 0.22 * (phase * 2.0).sin();
        buf[idx] += body * att * tail * am * amp * 0.80;
    }
}

/// Deslizamiento con vibrato FM para mareo cómico (`PetDizzy`).
#[allow(clippy::too_many_arguments)]
pub(super) fn add_vibrato_slide(
    buf: &mut [f32],
    sr: f32,
    start_ms: f32,
    dur_ms: f32,
    f0: f32,
    f1: f32,
    lfo_hz: f32,
    depth: f32,
    amp: f32,
) {
    let start = (sr * start_ms / 1000.0) as usize;
    let dur = (sr * dur_ms / 1000.0).max(16.0) as usize;
    let attack = (sr * 0.010).max(1.0);
    let mut phase = 0.0_f32;
    for i in 0..dur {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / sr;
        let prog = i as f32 / dur as f32;
        let base = f0 + (f1 - f0) * prog;
        let freq = base * (1.0 + depth * (TAU * lfo_hz * t).sin());
        phase += TAU * freq / sr;
        let att = (i as f32 / attack).min(1.0);
        let env = att * (1.0 - prog).powf(1.3);
        let wave = phase.sin() + 0.14 * (phase * 2.0).sin();
        buf[idx] += wave * env * amp * 0.84;
    }
}

/// Micro-ráfaga de aire/crunch determinista filtrada (1 polo LP) para paneles, papelera y comer.
pub(super) fn add_air_brush(
    buf: &mut [f32],
    sr: f32,
    start_ms: f32,
    dur_ms: f32,
    lp_alpha: f32,
    amp: f32,
    seed: u32,
) {
    let start = (sr * start_ms / 1000.0) as usize;
    let dur = (sr * dur_ms / 1000.0).max(8.0) as usize;
    let attack = (sr * 0.003).max(1.0);
    let alpha = lp_alpha.clamp(0.05, 0.85);
    let mut rng = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let mut lp = 0.0_f32;
    for i in 0..dur {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let white = ((rng >> 9) as f32 / ((1u32 << 23) as f32)) * 2.0 - 1.0;
        lp += alpha * (white - lp);
        let prog = i as f32 / dur as f32;
        let att = (i as f32 / attack).min(1.0);
        let env = att * (1.0 - prog).powf(2.0);
        buf[idx] += lp * env * amp;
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
