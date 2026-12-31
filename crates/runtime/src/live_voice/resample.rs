//! Mezcla a mono, filtrado anti-aliasing pasa-bajos y remuestreo PCM para adaptar cualquier
//! tasa de hardware (`44.1/48 kHz` estéreo/mono) a `16 kHz` (ASR/TinyASR/Live) y `24 kHz` (salida).

use std::f32::consts::PI;

/// Mezcla a mono y remuestrea muestras `f32` intercaladas (`src_rate`) a mono `f32` (`dst_rate`).
/// Al submuestrear (`src_rate > dst_rate`), aplica un filtro FIR sinc con ventana Hann (anti-aliasing)
/// para evitar que frecuencias por encima de Nyquist (`dst_rate / 2`) degraden el reconocimiento de voz.
pub fn resample_f32_to_mono_f32(
    interleaved: &[f32],
    channels: usize,
    src_rate: u32,
    dst_rate: u32,
) -> Vec<f32> {
    if interleaved.is_empty() || channels == 0 || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    let frames = interleaved.len() / channels;
    if frames == 0 {
        return Vec::new();
    }
    let mut mono = Vec::with_capacity(frames);
    for frame in interleaved.chunks_exact(channels) {
        let sum: f32 = frame.iter().copied().sum();
        mono.push((sum / channels as f32).clamp(-1.0, 1.0));
    }
    if src_rate == dst_rate {
        return mono;
    }
    let out_len = ((frames as u64 * dst_rate as u64) / src_rate as u64).max(1) as usize;
    let ratio = src_rate as f64 / dst_rate as f64;
    let mut out = Vec::with_capacity(out_len);

    if src_rate > dst_rate {
        // Windowed-sinc low-pass anti-aliasing filter (cutoff = 0.45 * dst_rate / src_rate).
        let cutoff = 0.45_f32 / ratio as f32;
        let half_taps = ((ratio.ceil() as isize) * 4).clamp(4, 16);
        let radius = half_taps as f32;
        for i in 0..out_len {
            let center = i as f64 * ratio;
            let base = center.floor() as isize;
            let mut acc = 0.0_f32;
            let mut wsum = 0.0_f32;
            for k in -half_taps..=half_taps {
                let idx = (base + k).clamp(0, frames as isize - 1) as usize;
                let dx = (base + k) as f32 - center as f32;
                let dist = dx.abs();
                if dist > radius {
                    continue;
                }
                let sinc = if dist < 1e-6 {
                    2.0 * cutoff
                } else {
                    (2.0 * PI * cutoff * dx).sin() / (PI * dx)
                };
                let hann = 0.5 * (1.0 + (PI * dx / radius).cos());
                let w = sinc * hann;
                acc += mono[idx] * w;
                wsum += w;
            }
            let sample = if wsum.abs() > 1e-7 { acc / wsum } else { mono[(center as usize).min(frames - 1)] };
            out.push(sample.clamp(-1.0, 1.0));
        }
    } else {
        for i in 0..out_len {
            let pos = i as f64 * ratio;
            let idx = (pos as usize).min(frames - 1);
            let next = (idx + 1).min(frames - 1);
            let frac = (pos - idx as f64) as f32;
            out.push((mono[idx] * (1.0 - frac) + mono[next] * frac).clamp(-1.0, 1.0));
        }
    }
    out
}

/// Mezcla a mono y remuestrea muestras `f32` intercaladas (`src_rate`) a PCM 16-bit LE (`dst_rate`).
pub fn resample_f32_to_pcm16le(
    interleaved: &[f32],
    channels: usize,
    src_rate: u32,
    dst_rate: u32,
) -> Vec<u8> {
    let mono = resample_f32_to_mono_f32(interleaved, channels, src_rate, dst_rate);
    f32_to_pcm16le(&mono)
}

/// Convierte mono `f32` (`[-1.0, 1.0]`) a PCM 16-bit LE.
pub fn f32_to_pcm16le(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for &sample in samples {
        let q = (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

/// Convierte PCM 16-bit LE mono a `f32` normalizado en `[-1.0, 1.0]`.
pub fn pcm16le_to_f32(pcm: &[u8]) -> Vec<f32> {
    let frames = pcm.len() / 2;
    let mut out = Vec::with_capacity(frames);
    for pair in pcm.chunks_exact(2) {
        let s = i16::from_le_bytes([pair[0], pair[1]]);
        out.push(s as f32 / 32768.0);
    }
    out
}

/// Calcula nivel RMS normalizado `[0.0, 1.0]` para visualización de actividad de voz y silencio.
pub fn rms_f32(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    ((sum_sq / samples.len() as f64).sqrt() as f32).clamp(0.0, 1.0)
}

/// Calcula nivel RMS normalizado `[0.0, 1.0]` sobre PCM 16-bit LE.
pub fn rms_pcm16le(pcm: &[u8]) -> f32 {
    let frames = pcm.len() / 2;
    if frames == 0 {
        return 0.0;
    }
    let sum_sq: f64 = pcm
        .chunks_exact(2)
        .map(|b| {
            let s = f64::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0;
            s * s
        })
        .sum();
    ((sum_sq / frames as f64).sqrt() as f32).clamp(0.0, 1.0)
}

/// Decodifica PCM 16-bit LE mono (`src_rate`, 24 kHz de Gemini) y remuestrea a `f32` (`dst_rate`).
pub fn resample_pcm16le_to_f32(pcm: &[u8], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    let mono = pcm16le_to_f32(pcm);
    if mono.is_empty() || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    if src_rate == dst_rate {
        return mono;
    }
    resample_f32_to_mono_f32(&mono, 1, src_rate, dst_rate)
}
