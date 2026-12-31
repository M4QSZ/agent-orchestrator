//! Motor nativo de reconocimiento de voz offline/streaming **TinyASR** (Telegram, Rust puro, `$0`)
//! compartido entre grabación de micrófono y Modo Dive In con soporte bilingüe Español + Inglés.

pub mod download;
pub mod engine;

use std::path::Path;

pub use download::{ModelPaths, ensure_models_in, find_existing_paths, model_dir};
pub use engine::{
    TinyAsrEngine, TinyAsrLanguage, TinyAsrStream, TinyAsrStreamEvent, clean_transcript,
    shared_engine, words_to_text,
};

/// Devuelve `true` si los modelos locales de TinyASR (ES + EN + Silero VAD) ya están descargados.
pub fn is_ready() -> bool {
    find_existing_paths(&model_dir()).is_some()
}

/// Transcribe audio PCM 16-bit LE mono a 16 kHz localmente con TinyASR (auto-descarga si falta).
pub fn transcribe_pcm16_16k(
    pcm16_16k: &[u8],
    lang_pref: TinyAsrLanguage,
    prefer_spanish: bool,
) -> Result<String, String> {
    let f32_samples = crate::live_voice::resample::pcm16le_to_f32(pcm16_16k);
    transcribe_f32_16k(&f32_samples, lang_pref, prefer_spanish)
}

/// Transcribe muestras `f32` mono a 16 kHz localmente con TinyASR (auto-descarga si falta).
pub fn transcribe_f32_16k(
    pcm_16k: &[f32],
    lang_pref: TinyAsrLanguage,
    prefer_spanish: bool,
) -> Result<String, String> {
    let engine = shared_engine(|_, _| {})?;
    let (text, _lang) = engine.transcribe_f32_16k(pcm_16k, lang_pref, prefer_spanish)?;
    Ok(text)
}

/// Decodifica un archivo WAV PCM (8/16/24/32-bit int o 32-bit float, cualquier tasa/canales)
/// a mono 16 kHz `f32` para pasarlo directamente a TinyASR.
pub fn decode_wav_to_16k_f32(path: &Path) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("No se pudo leer WAV `{}`: {e}", path.display()))?;
    decode_wav_bytes_to_16k_f32(&bytes)
}

/// Decodifica bytes WAV RIFF en memoria a mono 16 kHz `f32`.
pub fn decode_wav_bytes_to_16k_f32(bytes: &[u8]) -> Result<Vec<f32>, String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Archivo WAV inválido (falta cabecera RIFF/WAVE).".into());
    }
    let mut pos = 12usize;
    let mut audio_format = 1u16;
    let mut channels = 1usize;
    let mut sample_rate = 16_000u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        let body = &bytes[body_start..body_end];
        if id == b"fmt " && body.len() >= 16 {
            audio_format = u16::from_le_bytes([body[0], body[1]]);
            channels = u16::from_le_bytes([body[2], body[3]]).max(1) as usize;
            sample_rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]).max(1);
            bits_per_sample = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            data_slice = Some(body);
            break;
        }
        pos = body_end + (size & 1);
    }

    let data = data_slice.ok_or_else(|| "Archivo WAV sin bloque de datos PCM.".to_string())?;
    let interleaved: Vec<f32> = match (audio_format, bits_per_sample) {
        (1, 16) => data
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect(),
        (1, 32) => data
            .chunks_exact(4)
            .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0)
            .collect(),
        (3, 32) => data
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
        _ => {
            return Err(format!(
                "Formato WAV no soportado (fmt={audio_format}, bits={bits_per_sample})."
            ));
        }
    };

    Ok(crate::live_voice::resample::resample_f32_to_mono_f32(
        &interleaved,
        channels,
        sample_rate,
        16_000,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_voice::local_offline::encode_pcm16_16k_wav;
    use crate::live_voice::resample::{resample_f32_to_mono_f32, rms_f32};

    #[test]
    fn words_to_text_respects_join_and_punctuation() {
        let words = vec![
            tinyasr::Word { text: "Hola".into(), start: 0.0, end: 0.4, join: false },
            tinyasr::Word { text: ",".into(), start: 0.4, end: 0.45, join: false },
            tinyasr::Word { text: "mundo".into(), start: 0.5, end: 0.9, join: false },
            tinyasr::Word { text: "!".into(), start: 0.9, end: 0.95, join: true },
        ];
        assert_eq!(words_to_text(&words), "Hola, mundo!");
        assert_eq!(clean_transcript("  ...  "), "");
        assert_eq!(clean_transcript("Abre Chrome..."), "Abre Chrome");
    }

    #[test]
    fn pack_name_matcher_handles_multilingual_bundles() {
        assert!(download::pack_name_has_lang("en-es-it-pt", "es"));
        assert!(download::pack_name_has_lang("en-es-it-pt", "en"));
        assert!(download::pack_name_has_lang("es-pt-it", "es"));
        assert!(!download::pack_name_has_lang("es-pt-it", "en"));
        assert!(download::pack_name_has_lang("en-ru-uk", "en"));
        assert!(!download::pack_name_has_lang("en-ru-uk", "es"));
    }

    #[test]
    fn wav_decoder_and_antialiasing_resampler_preserve_signal_and_suppress_aliasing() {
        // Round-trip 16 kHz mono WAV
        let pcm: Vec<u8> = (0..1600)
            .flat_map(|i| {
                let s = ((i as f32 * 0.1).sin() * 12000.0) as i16;
                s.to_le_bytes()
            })
            .collect();
        let wav = encode_pcm16_16k_wav(&pcm);
        let decoded = decode_wav_bytes_to_16k_f32(&wav).unwrap();
        assert_eq!(decoded.len(), 1600);
        assert!(rms_f32(&decoded) > 0.2);

        // Anti-aliasing check: 16 kHz tone in 48 kHz input is above 16 kHz Nyquist (8 kHz)
        // and MUST be strongly attenuated when downsampling 48k -> 16k.
        let high_tone_48k: Vec<f32> = (0..4800)
            .map(|i| (2.0 * std::f32::consts::PI * 16_000.0 * i as f32 / 48_000.0).sin())
            .collect();
        let down = resample_f32_to_mono_f32(&high_tone_48k, 1, 48_000, 16_000);
        assert!(rms_f32(&down) < 0.08, "expected anti-aliasing attenuation, got rms={}", rms_f32(&down));
    }
}
