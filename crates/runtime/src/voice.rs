//! Grabador de notas de voz unificado con `cpal` (WASAPI / CoreAudio / ALSA) y transcripción
//! local `$0` bilingüe ES+EN con **TinyASR** (con fallback automático a Groq/OpenAI Whisper).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use crate::live_voice::resample::{f32_to_pcm16le, resample_f32_to_mono_f32, rms_f32};
use crate::tiny_asr::TinyAsrLanguage;

pub use crate::voice_playback::{play_audio_file, stop_audio_playback};

/// Grabador de audio PCM 16 kHz mono controlado por canal con medición RMS en vivo.
pub struct VoiceRecorder {
    stop_tx: mpsc::Sender<mpsc::Sender<Result<PathBuf, String>>>,
    rms_bits: Arc<AtomicU32>,
}

fn temp_voice_wav_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "cockpit-voice-{}-{}.wav",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ))
}

impl VoiceRecorder {
    /// Inicia captura unificada `cpal` 16 kHz mono (WASAPI en Windows, CoreAudio en macOS, ALSA en Linux).
    pub fn start() -> Result<Self, String> {
        #[cfg(not(target_os = "windows"))]
        {
            start_cpal_recorder().or_else(|_| start_unix_recorder())
        }
        #[cfg(target_os = "windows")]
        {
            start_cpal_recorder()
        }
    }

    /// Nivel RMS suavizado `[0.0, 1.0]` del micrófono mientras graba.
    pub fn rms_level(&self) -> f32 {
        f32::from_bits(self.rms_bits.load(Ordering::Relaxed))
    }

    /// Detiene la grabación y devuelve la ruta del WAV 16 kHz mono generado en disco.
    pub fn stop(self) -> Result<PathBuf, String> {
        let (tx, rx) = mpsc::channel();
        self.stop_tx
            .send(tx)
            .map_err(|_| "La sesión de grabación ya terminó.".to_string())?;
        rx.recv()
            .map_err(|_| "No se pudo finalizar el archivo de audio.".to_string())?
    }
}

fn write_pcm16_mono_wav(path: &Path, sample_rate: u32, pcm_le: &[u8]) -> Result<(), String> {
    let data_len = pcm_le.len() as u32;
    let riff_len = 36u32.saturating_add(data_len);
    let byte_rate = sample_rate * 2;
    let mut header = Vec::with_capacity(44 + pcm_le.len());
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&riff_len.to_le_bytes());
    header.extend_from_slice(b"WAVE");
    header.extend_from_slice(b"fmt ");
    header.extend_from_slice(&16u32.to_le_bytes());
    header.extend_from_slice(&1u16.to_le_bytes()); // PCM
    header.extend_from_slice(&1u16.to_le_bytes()); // mono
    header.extend_from_slice(&sample_rate.to_le_bytes());
    header.extend_from_slice(&byte_rate.to_le_bytes());
    header.extend_from_slice(&2u16.to_le_bytes()); // block align
    header.extend_from_slice(&16u16.to_le_bytes()); // bits/sample
    header.extend_from_slice(b"data");
    header.extend_from_slice(&data_len.to_le_bytes());
    header.extend_from_slice(pcm_le);
    std::fs::write(path, &header).map_err(|e| format!("No se pudo guardar WAV nativo: {e}"))
}

fn start_cpal_recorder() -> Result<VoiceRecorder, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    let (stop_tx, stop_rx) = mpsc::channel::<mpsc::Sender<Result<PathBuf, String>>>();
    let wav_path = temp_voice_wav_path();
    let rms_bits = Arc::new(AtomicU32::new(0));
    let rms_bg = Arc::clone(&rms_bits);

    std::thread::Builder::new()
        .name("cockpit-voice-cpal".into())
        .spawn(move || {
            let host = cpal::default_host();
            let Some(dev) = host.default_input_device() else {
                let _ = ready_tx.send(Err("No se detectó ningún micrófono conectado.".into()));
                return;
            };
            let Ok(sup) = dev.default_input_config() else {
                let _ = ready_tx.send(Err("Configuración de micrófono no soportada.".into()));
                return;
            };
            let channels = sup.channels() as usize;
            let in_rate = sup.sample_rate().0;
            let fmt = sup.sample_format();
            let config: cpal::StreamConfig = sup.config();
            let pcm_buf: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::with_capacity(64 * 1024)));
            let peak_bits = Arc::new(AtomicU32::new(0));

            let handle_f32 = {
                let buf_cb = Arc::clone(&pcm_buf);
                let rms_cb = Arc::clone(&rms_bg);
                let peak_cb = Arc::clone(&peak_bits);
                move |samples: &[f32]| {
                    let mono_16k = resample_f32_to_mono_f32(samples, channels, in_rate, 16_000);
                    if mono_16k.is_empty() {
                        return;
                    }
                    let rms = rms_f32(&mono_16k);
                    rms_cb.store((rms * 4.5).clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
                    let prev_peak = f32::from_bits(peak_cb.load(Ordering::Relaxed));
                    if rms > prev_peak {
                        peak_cb.store(rms.to_bits(), Ordering::Relaxed);
                    }
                    let chunk = f32_to_pcm16le(&mono_16k);
                    if let Ok(mut g) = buf_cb.lock()
                        && g.len() < 16_000 * 2 * 180
                    {
                        g.extend_from_slice(&chunk);
                    }
                }
            };

            let err_fn = |e| tracing::warn!(target: "voice", "cpal recorder error: {e}");
            let stream_res = match fmt {
                cpal::SampleFormat::F32 => dev.build_input_stream(&config, move |d: &[f32], _| handle_f32(d), err_fn, None),
                cpal::SampleFormat::I16 => dev.build_input_stream(
                    &config,
                    move |d: &[i16], _| {
                        let f: Vec<f32> = d.iter().map(|&s| s as f32 / 32768.0).collect();
                        handle_f32(&f);
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::U16 => dev.build_input_stream(
                    &config,
                    move |d: &[u16], _| {
                        let f: Vec<f32> = d.iter().map(|&s| (s as f32 / 32768.0) - 1.0).collect();
                        handle_f32(&f);
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::I32 => dev.build_input_stream(
                    &config,
                    move |d: &[i32], _| {
                        let f: Vec<f32> = d.iter().map(|&s| s as f32 / 2_147_483_648.0).collect();
                        handle_f32(&f);
                    },
                    err_fn,
                    None,
                ),
                other => {
                    let _ = ready_tx.send(Err(format!("Formato de micrófono no soportado: {other:?}")));
                    return;
                }
            };
            let Ok(stream) = stream_res else {
                let _ = ready_tx.send(Err("No se pudo abrir el stream del micrófono (WASAPI/cpal).".into()));
                return;
            };
            if let Err(e) = stream.play() {
                let _ = ready_tx.send(Err(format!("No se pudo iniciar la grabación del micrófono: {e}")));
                return;
            }
            let _ = ready_tx.send(Ok(()));
            if let Ok(reply) = stop_rx.recv() {
                drop(stream);
                rms_bg.store(0, Ordering::Relaxed);
                let data = pcm_buf.lock().map(|g| g.clone()).unwrap_or_default();
                let peak = f32::from_bits(peak_bits.load(Ordering::Relaxed));
                let res = if data.len() < 1600 {
                    Err("Grabación demasiado corta.".into())
                } else if peak < 0.0002 {
                    Err("No se detectó señal en el micrófono (revisa si está silenciado o selecciona el micrófono correcto en Windows).".into())
                } else {
                    write_pcm16_mono_wav(&wav_path, 16_000, &data).map(|()| wav_path)
                };
                let _ = reply.send(res);
            }
        })
        .map_err(|e| format!("Error iniciando hilo cpal: {e}"))?;

    ready_rx
        .recv()
        .map_err(|_| "El grabador de audio cerró inesperadamente.".to_string())??;
    Ok(VoiceRecorder { stop_tx, rms_bits })
}

/// Attempts to execute a short spoken transcript as an instant local computer-control reflex (<10ms).
pub fn execute_quick_voice_command(
    transcript: &str,
    pc_control_enabled: bool,
) -> Option<Result<String, String>> {
    let reflex = crate::live_voice::voice_reflex::parse_voice_reflex(transcript)?;
    if !pc_control_enabled && !matches!(reflex, crate::live_voice::voice_reflex::VoiceReflex::Abort) {
        return None;
    }
    Some(crate::live_voice::voice_reflex::execute_voice_reflex(&reflex))
}

#[cfg(not(target_os = "windows"))]
fn start_unix_recorder() -> Result<VoiceRecorder, String> {
    use std::process::{Command, Stdio};
    let wav_path = temp_voice_wav_path();
    let out = wav_path.to_string_lossy().to_string();
    let cmds: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
        vec![("rec", vec!["-q".into(), "-r".into(), "16000".into(), "-c".into(), "1".into(), "-b".into(), "16".into(), out.clone()])]
    } else {
        vec![("arecord", vec!["-q".into(), "-f".into(), "S16_LE".into(), "-r".into(), "16000".into(), "-c".into(), "1".into(), "-t".into(), "wav".into(), out.clone()])]
    };
    let mut child = cmds
        .into_iter()
        .find_map(|(b, a)| Command::new(b).args(&a).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok())
        .ok_or_else(|| "No se pudo abrir micrófono con cpal ni con grabador del sistema.".to_string())?;
    let (stop_tx, stop_rx) = mpsc::channel::<mpsc::Sender<Result<PathBuf, String>>>();
    std::thread::Builder::new()
        .name("cockpit-voice-unix".into())
        .spawn(move || {
            let stop_child = |c: &mut std::process::Child| {
                let _ = Command::new("kill").args(["-INT", &c.id().to_string()]).status();
                for _ in 0..20 {
                    if let Ok(Some(_)) = c.try_wait() { return; }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                let _ = c.kill();
                let _ = c.wait();
            };
            if let Ok(reply) = stop_rx.recv() {
                stop_child(&mut child);
                let _ = reply.send(if wav_path.is_file() { Ok(wav_path) } else { Err("No se generó WAV.".into()) });
            } else {
                stop_child(&mut child);
                let _ = std::fs::remove_file(&wav_path);
            }
        })
        .map_err(|e| format!("Error hilo audio Unix: {e}"))?;
    Ok(VoiceRecorder { stop_tx, rms_bits: Arc::new(AtomicU32::new(0)) })
}

pub enum TranscriptionEndpoint {
    Groq(String),
    OpenAi(String),
}

pub fn find_groq_key_in_home(home: &Path) -> Option<String> {
    let dir = home.join(".local").join("share").join("opencode");
    if let Ok(raw) = std::fs::read_to_string(dir.join("account.json"))
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(accounts) = v.get("accounts").and_then(|a| a.as_object())
    {
        for item in accounts.values() {
            if item.get("serviceID").and_then(|s| s.as_str()) == Some("groq")
                && let Some(key) = item.get("credential").and_then(|c| c.get("key")).and_then(|k| k.as_str())
                && !key.trim().is_empty()
            {
                return Some(key.trim().to_string());
            }
        }
    }
    if let Ok(raw) = std::fs::read_to_string(dir.join("auth.json"))
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(key) = v.get("groq").and_then(|g| g.get("key")).and_then(|k| k.as_str())
        && !key.trim().is_empty()
    {
        return Some(key.trim().to_string());
    }
    None
}

fn find_transcription_endpoint() -> Option<TranscriptionEndpoint> {
    if let Ok(k) = std::env::var("GROQ_API_KEY")
        && !k.trim().is_empty()
    {
        return Some(TranscriptionEndpoint::Groq(k.trim().to_string()));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
        && let Some(k) = find_groq_key_in_home(&home)
    {
        return Some(TranscriptionEndpoint::Groq(k));
    }
    if let Ok(k) = std::env::var("OPENAI_API_KEY")
        && !k.trim().is_empty()
    {
        return Some(TranscriptionEndpoint::OpenAi(k.trim().to_string()));
    }
    let cfg = crate::live_voice::load_config();
    if !cfg.openai_api_key.trim().is_empty() {
        return Some(TranscriptionEndpoint::OpenAi(cfg.openai_api_key.trim().to_string()));
    }
    None
}

pub fn parse_whisper_response(raw: &str) -> Result<String, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw.trim()).map_err(|e| format!("Respuesta inválida de audio: {e}"))?;
    if let Some(err) = v.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
        return Err(err.to_string());
    }
    let text = v.get("text").and_then(|t| t.as_str()).unwrap_or("").trim().to_string();
    if text.is_empty() {
        return Err("No se detectó voz en la grabación.".into());
    }
    Ok(text)
}

/// Detiene la grabación, transcribe localmente con TinyASR (ES+EN `$0`, fallback Groq/OpenAI) y borra el WAV.
pub fn stop_and_transcribe(recorder: VoiceRecorder, proxy: Option<&str>) -> Result<String, String> {
    let wav = recorder.stop()?;
    let res = transcribe_wav(&wav, proxy);
    let _ = std::fs::remove_file(&wav);
    res
}

fn audio_mime_for_path(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("ogg" | "oga" | "opus") => "audio/ogg",
        Some("mp3") => "audio/mpeg",
        Some("m4a" | "mp4") => "audio/mp4",
        Some("webm") => "audio/webm",
        Some("flac") => "audio/flac",
        _ => "audio/wav",
    }
}

/// Transcribe un archivo de audio (`.wav` con TinyASR local ES+EN primero; otros formatos o fallback vía Groq/OpenAI).
pub fn transcribe_audio_file(audio_path: &Path, proxy: Option<&str>) -> Result<String, String> {
    let meta = std::fs::metadata(audio_path)
        .map_err(|e| format!("No se pudo leer archivo de audio `{}`: {e}", audio_path.display()))?;
    if meta.len() < 256 {
        return Err("Nota de voz demasiado corta o vacía.".into());
    }
    let is_wav = audio_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"));

    let mut tiny_err: Option<String> = None;
    if is_wav {
        match crate::tiny_asr::decode_wav_to_16k_f32(audio_path)
            .and_then(|pcm| crate::tiny_asr::transcribe_f32_16k(&pcm, TinyAsrLanguage::AutoEsEn, true))
        {
            Ok(text) if !text.trim().is_empty() => return Ok(text),
            Ok(_) => return Err("No se detectó voz en la grabación.".into()),
            Err(err) => {
                tracing::warn!(target: "voice", "TinyASR fallback to cloud STT: {err}");
                tiny_err = Some(err);
            }
        }
    }

    let Some(endpoint) = find_transcription_endpoint() else {
        return Err(tiny_err.unwrap_or_else(|| {
            "TinyASR no disponible y no hay GROQ_API_KEY / OPENAI_API_KEY configurada.".into()
        }));
    };
    let (url, key, model) = match endpoint {
        TranscriptionEndpoint::Groq(k) => ("https://api.groq.com/openai/v1/audio/transcriptions", k, "whisper-large-v3-turbo"),
        TranscriptionEndpoint::OpenAi(k) => ("https://api.openai.com/v1/audio/transcriptions", k, "whisper-1"),
    };
    let bearer = format!("Bearer {key}");
    let mime = audio_mime_for_path(audio_path);
    let resp = crate::http_client::post_multipart_file(
        url,
        &[("Authorization", bearer.as_str())],
        &[("model", model), ("response_format", "json")],
        "file",
        audio_path,
        mime,
        35,
        proxy,
    )
    .map_err(|e| format!("Error transcribiendo audio: {e}"))?;
    let stdout = resp.text_lossy();
    if !(200..300).contains(&resp.status) && stdout.trim().is_empty() {
        return Err(format!("Error transcribiendo audio: HTTP {}", resp.status));
    }
    parse_whisper_response(&stdout)
}

fn transcribe_wav(wav: &Path, proxy: Option<&str>) -> Result<String, String> {
    let meta = std::fs::metadata(wav).map_err(|e| format!("No se pudo leer WAV: {e}"))?;
    if meta.len() < 1200 {
        return Err("Nota de voz demasiado corta.".into());
    }
    transcribe_audio_file(wav, proxy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_groq_key_and_parses_whisper_json() {
        let root = std::env::temp_dir().join(format!("voicetest-{}", std::process::id()));
        let dir = root.join(".local").join("share").join("opencode");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("account.json"),
            r#"{"accounts":{"a1":{"serviceID":"groq","credential":{"key":"gsk_test_123"}}}}"#,
        )
        .unwrap();
        assert_eq!(find_groq_key_in_home(&root).as_deref(), Some("gsk_test_123"));
        assert_eq!(parse_whisper_response(r#"{"text":" Hola mundo "}"#).unwrap(), "Hola mundo");
        assert!(parse_whisper_response(r#"{"error":{"message":"bad key"}}"#).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
