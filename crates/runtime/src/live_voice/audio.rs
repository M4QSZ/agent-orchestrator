//! Captura y reproducción PCM en tiempo real multiplataforma con `cpal`
//! (Windows WASAPI, macOS CoreAudio, Linux ALSA; 0 ventanas cmd, anti-aliasing, RMS y barge-in).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};

pub use super::resample::{
    pcm16le_to_f32, resample_f32_to_mono_f32, resample_f32_to_pcm16le, resample_pcm16le_to_f32,
    rms_f32,
};

pub const INPUT_TARGET_RATE: u32 = 16_000;
pub const OUTPUT_SOURCE_RATE: u32 = 24_000;
/// ~40 ms de audio PCM 16-bit LE mono a 16 kHz = 640 muestras = 1280 bytes por paquete.
pub const INPUT_CHUNK_BYTES: usize = 1280;
/// Límite de cola de salida (~10 s a 48 kHz) para mantener memoria acotada (~2 MB).
const MAX_PLAYBACK_SAMPLES: usize = 480_000;

/// Lista nombres de micrófonos disponibles en el host (para diagnóstico/selector).
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices()
        .ok()
        .map(|devs| devs.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

/// Motor de audio full-duplex o solo-entrada en hilo dedicado (evita afinidad COM/CoreAudio).
pub struct AudioEngine {
    playback_ring: Arc<Mutex<VecDeque<f32>>>,
    output_rate: u32,
    mic_enabled: Arc<AtomicBool>,
    speaker_muted: Arc<AtomicBool>,
    echo_guard: Arc<AtomicBool>,
    playing: Arc<AtomicBool>,
    rms_bits: Arc<AtomicU32>,
    stop_tx: Option<flume::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    pub fn start(
        mic_tx: flume::Sender<Vec<u8>>,
        initial_mic_enabled: bool,
        initial_echo_guard: bool,
    ) -> Result<Self, String> {
        Self::start_with_options(mic_tx, initial_mic_enabled, initial_echo_guard, false)
    }

    /// Inicia captura (`input_only = true` evita abrir altavoces en Modo Dive In silencioso / TinyASR).
    pub fn start_with_options(
        mic_tx: flume::Sender<Vec<u8>>,
        initial_mic_enabled: bool,
        initial_echo_guard: bool,
        input_only: bool,
    ) -> Result<Self, String> {
        let playback_ring = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(48_000)));
        let mic_enabled = Arc::new(AtomicBool::new(initial_mic_enabled));
        let echo_guard = Arc::new(AtomicBool::new(initial_echo_guard));
        let playing = Arc::new(AtomicBool::new(false));
        let rms_bits = Arc::new(AtomicU32::new(0));
        let (stop_tx, stop_rx) = flume::bounded::<()>(1);
        let (ready_tx, ready_rx) = flume::bounded::<Result<u32, String>>(1);

        let ring_bg = Arc::clone(&playback_ring);
        let mic_bg = Arc::clone(&mic_enabled);
        let echo_bg = Arc::clone(&echo_guard);
        let play_bg = Arc::clone(&playing);
        let rms_bg = Arc::clone(&rms_bits);

        let thread = std::thread::Builder::new()
            .name("cockpit-live-audio".into())
            .spawn(move || {
                match open_streams(mic_tx, ring_bg, mic_bg, echo_bg, play_bg, rms_bg, input_only) {
                    Ok((out_rate, _in_stream, _out_stream)) => {
                        let _ = ready_tx.send(Ok(out_rate));
                        let _ = stop_rx.recv();
                    }
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                    }
                }
            })
            .map_err(|e| format!("No se pudo crear hilo de audio Live Voice: {e}"))?;

        let output_rate = ready_rx
            .recv()
            .map_err(|_| "El hilo de audio se cerró antes de inicializar.".to_string())??;

        Ok(Self {
            playback_ring,
            output_rate,
            mic_enabled,
            speaker_muted: Arc::new(AtomicBool::new(input_only)),
            echo_guard,
            playing,
            rms_bits,
            stop_tx: Some(stop_tx),
            thread: Some(thread),
        })
    }

    pub fn set_mic_enabled(&self, enabled: bool) {
        self.mic_enabled.store(enabled, Ordering::Relaxed);
        if !enabled {
            self.rms_bits.store(0, Ordering::Relaxed);
        }
    }

    pub fn set_speaker_muted(&self, muted: bool) {
        self.speaker_muted.store(muted, Ordering::Relaxed);
        if muted {
            self.clear_playback();
        }
    }

    pub fn set_echo_guard(&self, enabled: bool) {
        self.echo_guard.store(enabled, Ordering::Relaxed);
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    /// Nivel RMS suavizado `[0.0, 1.0]` del micrófono en vivo (para animar el HUD de mascota).
    pub fn rms_level(&self) -> f32 {
        f32::from_bits(self.rms_bits.load(Ordering::Relaxed))
    }

    /// Encola audio PCM 16-bit LE mono 24 kHz recibido del backend en el ring buffer de salida.
    pub fn push_pcm24k(&self, pcm: &[u8]) {
        if self.speaker_muted.load(Ordering::Relaxed) {
            return;
        }
        let samples = resample_pcm16le_to_f32(pcm, OUTPUT_SOURCE_RATE, self.output_rate);
        if samples.is_empty() {
            return;
        }
        if let Ok(mut q) = self.playback_ring.lock() {
            let overflow = (q.len() + samples.len()).saturating_sub(MAX_PLAYBACK_SAMPLES);
            for _ in 0..overflow {
                q.pop_front();
            }
            q.extend(samples);
            self.playing.store(true, Ordering::Relaxed);
        }
    }

    /// Vacía el buffer de salida al instante al recibir `serverContent.interrupted == true`.
    pub fn clear_playback(&self) {
        if let Ok(mut q) = self.playback_ring.lock() {
            q.clear();
        }
        self.playing.store(false, Ordering::Relaxed);
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.clear_playback();
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

fn open_streams(
    mic_tx: flume::Sender<Vec<u8>>,
    playback_ring: Arc<Mutex<VecDeque<f32>>>,
    mic_enabled: Arc<AtomicBool>,
    echo_guard: Arc<AtomicBool>,
    playing: Arc<AtomicBool>,
    rms_bits: Arc<AtomicU32>,
    input_only: bool,
) -> Result<(u32, cpal::Stream, Option<cpal::Stream>), String> {
    let host = cpal::default_host();
    let in_dev = host
        .default_input_device()
        .ok_or_else(|| "No se encontró ningún micrófono disponible.".to_string())?;
    let in_sup = in_dev
        .default_input_config()
        .map_err(|e| format!("Configuración de micrófono no disponible: {e}"))?;

    let in_fmt = in_sup.sample_format();
    let in_cfg: StreamConfig = in_sup.into();
    let in_channels = in_cfg.channels as usize;
    let in_rate = in_cfg.sample_rate.0;

    let acc = Arc::new(Mutex::new(Vec::<u8>::with_capacity(INPUT_CHUNK_BYTES * 2)));
    let on_in_samples = {
        let mic_tx = mic_tx.clone();
        let mic_enabled = Arc::clone(&mic_enabled);
        let echo_guard = Arc::clone(&echo_guard);
        let playing = Arc::clone(&playing);
        let rms_bits = Arc::clone(&rms_bits);
        let acc = Arc::clone(&acc);
        move |f32_samples: &[f32]| {
            if !mic_enabled.load(Ordering::Relaxed) {
                rms_bits.store(0, Ordering::Relaxed);
                return;
            }
            if echo_guard.load(Ordering::Relaxed) && playing.load(Ordering::Relaxed) {
                rms_bits.store(0, Ordering::Relaxed);
                return;
            }
            let mono_16k = resample_f32_to_mono_f32(f32_samples, in_channels, in_rate, INPUT_TARGET_RATE);
            if mono_16k.is_empty() {
                return;
            }
            let level = (rms_f32(&mono_16k) * 4.5).clamp(0.0, 1.0);
            let prev = f32::from_bits(rms_bits.load(Ordering::Relaxed));
            let smoothed = if level > prev { prev * 0.45 + level * 0.55 } else { prev * 0.8 + level * 0.2 };
            rms_bits.store(smoothed.to_bits(), Ordering::Relaxed);

            let pcm = super::resample::f32_to_pcm16le(&mono_16k);
            if let Ok(mut buf) = acc.lock() {
                buf.extend_from_slice(&pcm);
                while buf.len() >= INPUT_CHUNK_BYTES {
                    let chunk: Vec<u8> = buf.drain(..INPUT_CHUNK_BYTES).collect();
                    let _ = mic_tx.try_send(chunk);
                }
            }
        }
    };

    let err_in = |e| tracing::warn!(target: "live_voice", "input stream error: {e}");
    let in_stream = match in_fmt {
        SampleFormat::F32 => in_dev.build_input_stream(&in_cfg, move |data: &[f32], _| on_in_samples(data), err_in, None),
        SampleFormat::I16 => in_dev.build_input_stream(
            &in_cfg,
            move |data: &[i16], _| {
                let f: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                on_in_samples(&f);
            },
            err_in,
            None,
        ),
        SampleFormat::U16 => in_dev.build_input_stream(
            &in_cfg,
            move |data: &[u16], _| {
                let f: Vec<f32> = data.iter().map(|&s| (s as f32 / 32768.0) - 1.0).collect();
                on_in_samples(&f);
            },
            err_in,
            None,
        ),
        SampleFormat::I32 => in_dev.build_input_stream(
            &in_cfg,
            move |data: &[i32], _| {
                let f: Vec<f32> = data.iter().map(|&s| s as f32 / 2_147_483_648.0).collect();
                on_in_samples(&f);
            },
            err_in,
            None,
        ),
        other => return Err(format!("Formato de micrófono no soportado: {other:?}")),
    }
    .map_err(|e| format!("No se pudo abrir el micrófono: {e}"))?;

    in_stream.play().map_err(|e| format!("Error iniciando micrófono: {e}"))?;

    if input_only {
        return Ok((OUTPUT_SOURCE_RATE, in_stream, None));
    }

    let out_dev = host
        .default_output_device()
        .ok_or_else(|| "No se encontró ningún dispositivo de salida de audio.".to_string())?;
    let out_sup = out_dev
        .default_output_config()
        .map_err(|e| format!("Configuración de altavoces no disponible: {e}"))?;
    let out_fmt = out_sup.sample_format();
    let out_cfg: StreamConfig = out_sup.into();
    let out_channels = out_cfg.channels as usize;
    let out_rate = out_cfg.sample_rate.0;

    let err_out = |e| tracing::warn!(target: "live_voice", "output stream error: {e}");
    let out_stream = match out_fmt {
        SampleFormat::F32 => build_out(&out_dev, &out_cfg, out_channels, &playback_ring, &playing, err_out, |s| s),
        SampleFormat::I16 => build_out(&out_dev, &out_cfg, out_channels, &playback_ring, &playing, err_out, |s| (s * i16::MAX as f32) as i16),
        SampleFormat::U16 => build_out(&out_dev, &out_cfg, out_channels, &playback_ring, &playing, err_out, |s| ((s + 1.0) * 0.5 * u16::MAX as f32) as u16),
        SampleFormat::I32 => build_out(&out_dev, &out_cfg, out_channels, &playback_ring, &playing, err_out, |s| (s * i32::MAX as f32) as i32),
        other => return Err(format!("Formato de salida de audio no soportado: {other:?}")),
    }
    .map_err(|e| format!("No se pudo abrir la salida de audio: {e}"))?;

    out_stream.play().map_err(|e| format!("Error iniciando altavoces: {e}"))?;
    Ok((out_rate, in_stream, Some(out_stream)))
}

fn build_out<T: cpal::SizedSample>(
    dev: &cpal::Device,
    cfg: &StreamConfig,
    channels: usize,
    ring: &Arc<Mutex<VecDeque<f32>>>,
    playing: &Arc<AtomicBool>,
    err_fn: impl FnMut(cpal::StreamError) + Send + 'static,
    conv: impl Fn(f32) -> T + Send + 'static,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let ring = Arc::clone(ring);
    let playing = Arc::clone(playing);
    dev.build_output_stream(
        cfg,
        move |out: &mut [T], _| fill_output(out, channels, &ring, &playing, &conv),
        err_fn,
        None,
    )
}

fn fill_output<T: Copy>(
    out: &mut [T],
    channels: usize,
    ring: &Arc<Mutex<VecDeque<f32>>>,
    playing: &Arc<AtomicBool>,
    conv: &impl Fn(f32) -> T,
) {
    let mut guard = match ring.lock() {
        Ok(g) => g,
        Err(_) => {
            out.fill(conv(0.0));
            return;
        }
    };
    for frame in out.chunks_mut(channels.max(1)) {
        let s = guard.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0);
        let converted = conv(s);
        for slot in frame.iter_mut() {
            *slot = converted;
        }
    }
    if guard.is_empty() {
        playing.store(false, Ordering::Relaxed);
    }
}
