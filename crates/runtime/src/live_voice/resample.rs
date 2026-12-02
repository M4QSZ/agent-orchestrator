//! Mezcla a mono y remuestreo lineal ligero para adaptar cualquier tasa de hardware
//! (`44.1/48 kHz` estéreo/mono) al formato nativo de Gemini Live (`16 kHz` in / `24 kHz` out).

/// Mezcla a mono y remuestrea muestras `f32` intercaladas (`src_rate`) a PCM 16-bit LE (`dst_rate`).
pub fn resample_f32_to_pcm16le(
    interleaved: &[f32],
    channels: usize,
    src_rate: u32,
    dst_rate: u32,
) -> Vec<u8> {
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
    let out_len = if src_rate == dst_rate {
        frames
    } else {
        ((frames as u64 * dst_rate as u64) / src_rate as u64).max(1) as usize
    };
    let ratio = src_rate as f64 / dst_rate as f64;
    let mut out = Vec::with_capacity(out_len * 2);
    for i in 0..out_len {
        let sample = if src_rate == dst_rate {
            mono[i]
        } else {
            let pos = i as f64 * ratio;
            let idx = (pos as usize).min(frames - 1);
            let next = (idx + 1).min(frames - 1);
            let frac = (pos - idx as f64) as f32;
            mono[idx] * (1.0 - frac) + mono[next] * frac
        };
        let q = (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

/// Decodifica PCM 16-bit LE mono (`src_rate`, 24 kHz de Gemini) y remuestrea a `f32` (`dst_rate`).
pub fn resample_pcm16le_to_f32(pcm: &[u8], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    let frames = pcm.len() / 2;
    if frames == 0 || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    let mut mono = Vec::with_capacity(frames);
    for pair in pcm.chunks_exact(2) {
        let s = i16::from_le_bytes([pair[0], pair[1]]);
        mono.push(s as f32 / 32768.0);
    }
    if src_rate == dst_rate {
        return mono;
    }
    let out_len = ((frames as u64 * dst_rate as u64) / src_rate as u64).max(1) as usize;
    let ratio = src_rate as f64 / dst_rate as f64;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = (pos as usize).min(frames - 1);
        let next = (idx + 1).min(frames - 1);
        let frac = (pos - idx as f64) as f32;
        out.push((mono[idx] * (1.0 - frac) + mono[next] * frac).clamp(-1.0, 1.0));
    }
    out
}
