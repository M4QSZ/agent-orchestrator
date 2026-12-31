//! Captura de audio de micrófono (`cpal` WASAPI/CoreAudio/ALSA + fallback Unix `rec`/`arecord`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use crate::live_voice::resample::{f32_to_pcm16le, resample_f32_to_mono_f32, rms_f32};

use super::live_stream::LiveDictationHandle;
use super::VoiceRecorder;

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
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&sample_rate.to_le_bytes());
    header.extend_from_slice(&byte_rate.to_le_bytes());
    header.extend_from_slice(&2u16.to_le_bytes());
    header.extend_from_slice(&16u16.to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&data_len.to_le_bytes());
    header.extend_from_slice(pcm_le);
    std::fs::write(path, &header).map_err(|e| format!("No se pudo guardar WAV nativo: {e}"))
}

pub(super) fn start_cpal_recorder(prefer_spanish: bool) -> Result<VoiceRecorder, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    let (stop_tx, stop_rx) = mpsc::channel::<mpsc::Sender<Result<PathBuf, String>>>();
    let wav_path = temp_voice_wav_path();
    let rms_bits = Arc::new(AtomicU32::new(0));
    let rms_bg = Arc::clone(&rms_bits);
    let (live_handle, live_tx) = LiveDictationHandle::spawn(prefer_spanish);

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
                    let _ = live_tx.send(mono_16k.clone());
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
                cpal::SampleFormat::F32 => {
                    dev.build_input_stream(&config, move |d: &[f32], _| handle_f32(d), err_fn, None)
                }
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
                        let f: Vec<f32> =
                            d.iter().map(|&s| s as f32 / 2_147_483_648.0).collect();
                        handle_f32(&f);
                    },
                    err_fn,
                    None,
                ),
                other => {
                    let _ = ready_tx
                        .send(Err(format!("Formato de micrófono no soportado: {other:?}")));
                    return;
                }
            };
            let Ok(stream) = stream_res else {
                let _ = ready_tx
                    .send(Err("No se pudo abrir el stream del micrófono (WASAPI/cpal).".into()));
                return;
            };
            if let Err(e) = stream.play() {
                let _ = ready_tx
                    .send(Err(format!("No se pudo iniciar la grabación del micrófono: {e}")));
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
    Ok(VoiceRecorder::from_parts(stop_tx, rms_bits, Some(live_handle)))
}

#[cfg(not(target_os = "windows"))]
pub(super) fn start_unix_recorder() -> Result<VoiceRecorder, String> {
    use std::process::{Command, Stdio};
    let wav_path = temp_voice_wav_path();
    let out = wav_path.to_string_lossy().to_string();
    let cmds: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
        vec![(
            "rec",
            vec![
                "-q".into(), "-r".into(), "16000".into(), "-c".into(),
                "1".into(), "-b".into(), "16".into(), out.clone(),
            ],
        )]
    } else {
        vec![(
            "arecord",
            vec![
                "-q".into(), "-f".into(), "S16_LE".into(), "-r".into(),
                "16000".into(), "-c".into(), "1".into(), "-t".into(), "wav".into(), out.clone(),
            ],
        )]
    };
    let mut child = cmds
        .into_iter()
        .find_map(|(b, a)| {
            Command::new(b)
                .args(&a)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        })
        .ok_or_else(|| "No se pudo abrir micrófono con cpal ni con grabador del sistema.".to_string())?;
    let (stop_tx, stop_rx) = mpsc::channel::<mpsc::Sender<Result<PathBuf, String>>>();
    std::thread::Builder::new()
        .name("cockpit-voice-unix".into())
        .spawn(move || {
            let stop_child = |c: &mut std::process::Child| {
                let _ = Command::new("kill").args(["-INT", &c.id().to_string()]).status();
                for _ in 0..20 {
                    if let Ok(Some(_)) = c.try_wait() {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                let _ = c.kill();
                let _ = c.wait();
            };
            if let Ok(reply) = stop_rx.recv() {
                stop_child(&mut child);
                let _ = reply.send(if wav_path.is_file() {
                    Ok(wav_path)
                } else {
                    Err("No se generó WAV.".into())
                });
            } else {
                stop_child(&mut child);
                let _ = std::fs::remove_file(&wav_path);
            }
        })
        .map_err(|e| format!("Error hilo audio Unix: {e}"))?;
    Ok(VoiceRecorder::from_parts(stop_tx, Arc::new(AtomicU32::new(0)), None))
}
