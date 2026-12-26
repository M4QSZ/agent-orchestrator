//! Motor procedural de sonidos de interfaz para Cockpit (`cpal`, multiplataforma).
//!
//! - 0 assets binarios, 0 dependencias nuevas (reusa `cpal = "0.15"`), 0 ventanas cmd.
//! - Síntesis DSP ligera en memoria con fade-in/out anti-click y límite `[-1.0, 1.0]`.
//! - Hilo dedicado lazy (`cockpit-ui-sfx`) que se cierra solo tras 3 s de inactividad
//!   para no retener el dispositivo de audio ni consumir CPU en reposo.
//! - No-op seguro si no hay tarjeta de audio (CI / headless / VM muda).

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use serde::{Deserialize, Serialize};

pub const DEFAULT_SOUND_VOLUME_PCT: u8 = 55;
pub const MIN_SOUND_VOLUME_PCT: u8 = 20;
pub const MAX_SOUND_VOLUME_PCT: u8 = 100;

const MAX_VOICES: usize = 3;
const CUE_COOLDOWN_MS: u64 = 180;
const IDLE_SHUTDOWN: Duration = Duration::from_secs(3);
const MAX_QUEUED_CHUNKS: usize = 6;

static ENABLED: AtomicBool = AtomicBool::new(true);
static PACK: AtomicU8 = AtomicU8::new(SoundPack::Subtle as u8);
static VOLUME_PCT: AtomicU8 = AtomicU8::new(DEFAULT_SOUND_VOLUME_PCT);
static ONLY_UNFOCUSED: AtomicBool = AtomicBool::new(false);
static MICRO_UI: AtomicBool = AtomicBool::new(true);
static SUPPRESSED: AtomicBool = AtomicBool::new(false);

static LAST_PLAYED: LazyLock<Mutex<[Option<Instant>; SoundCue::COUNT]>> =
    LazyLock::new(|| Mutex::new([None; SoundCue::COUNT]));
static WORKER: LazyLock<Mutex<Option<WorkerHandle>>> = LazyLock::new(|| Mutex::new(None));

struct WorkerHandle {
    tx: flume::Sender<WorkerCmd>,
    thread: Option<JoinHandle<()>>,
}

enum WorkerCmd {
    Play {
        pack: SoundPack,
        cue: SoundCue,
        gain: f32,
    },
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum SoundPack {
    #[default]
    Subtle = 0,
    Tactile = 1,
    Synth = 2,
}

impl SoundPack {
    pub const ALL: [Self; 3] = [Self::Subtle, Self::Tactile, Self::Synth];

    pub fn id(self) -> &'static str {
        match self {
            Self::Subtle => "subtle",
            Self::Tactile => "tactile",
            Self::Synth => "synth",
        }
    }

    pub fn label(self, english: bool) -> &'static str {
        match (self, english) {
            (Self::Subtle, true) => "Subtle",
            (Self::Subtle, false) => "Sutil",
            (Self::Tactile, true) => "Tactile",
            (Self::Tactile, false) => "Táctil",
            (Self::Synth, true) => "Synth",
            (Self::Synth, false) => "Synth",
        }
    }

    pub fn from_id(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "tactile" | "tactil" | "táctil" | "click" | "wood" => Self::Tactile,
            "synth" | "sintetico" | "sintético" | "retro" | "analog" => Self::Synth,
            _ => Self::Subtle,
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "subtle" | "sutil" | "glass" | "soft" | "default" => Some(Self::Subtle),
            "tactile" | "tactil" | "táctil" | "click" | "wood" => Some(Self::Tactile),
            "synth" | "sintetico" | "sintético" | "retro" | "analog" => Some(Self::Synth),
            _ => None,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Tactile,
            2 => Self::Synth,
            _ => Self::Subtle,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum SoundCue {
    TurnComplete = 0,
    ApprovalRequired = 1,
    TurnError = 2,
    SubagentDone = 3,
    MessageSent = 4,
    MessageQueued = 5,
    LiveVoiceStart = 6,
    LiveVoiceStop = 7,
    PetChirp = 8,
}

impl SoundCue {
    pub const COUNT: usize = 9;

    pub fn is_micro_ui(self) -> bool {
        matches!(
            self,
            Self::MessageSent
                | Self::MessageQueued
                | Self::LiveVoiceStart
                | Self::LiveVoiceStop
                | Self::PetChirp
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundConfig {
    pub enabled: bool,
    pub pack: SoundPack,
    pub volume_pct: u8,
    pub only_unfocused: bool,
    pub micro_ui: bool,
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            pack: SoundPack::Subtle,
            volume_pct: DEFAULT_SOUND_VOLUME_PCT,
            only_unfocused: false,
            micro_ui: true,
        }
    }
}

pub const fn clamp_default_volume() -> u8 {
    DEFAULT_SOUND_VOLUME_PCT
}

pub fn clamp_volume_pct(raw: u8) -> u8 {
    if raw == 0 {
        DEFAULT_SOUND_VOLUME_PCT
    } else {
        raw.clamp(MIN_SOUND_VOLUME_PCT, MAX_SOUND_VOLUME_PCT)
    }
}

pub fn normalize_pack_id(raw: &str) -> Option<&'static str> {
    SoundPack::parse(raw).map(SoundPack::id)
}

pub fn configure(cfg: SoundConfig) {
    ENABLED.store(cfg.enabled, Ordering::Relaxed);
    PACK.store(cfg.pack as u8, Ordering::Relaxed);
    VOLUME_PCT.store(clamp_volume_pct(cfg.volume_pct), Ordering::Relaxed);
    ONLY_UNFOCUSED.store(cfg.only_unfocused, Ordering::Relaxed);
    MICRO_UI.store(cfg.micro_ui, Ordering::Relaxed);
}

/// Silencia temporalmente los SFX de UI (p. ej. mientras Live Voice está activo con micrófono).
pub fn set_suppressed(suppressed: bool) {
    SUPPRESSED.store(suppressed, Ordering::Relaxed);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn current_pack() -> SoundPack {
    SoundPack::from_u8(PACK.load(Ordering::Relaxed))
}

pub fn current_volume_pct() -> u8 {
    clamp_volume_pct(VOLUME_PCT.load(Ordering::Relaxed))
}

fn gain_from_pct(pct: u8) -> f32 {
    // Curva perceptual suave para que 55% suene discreto y 100% nunca sature.
    let norm = (clamp_volume_pct(pct) as f32) / 100.0;
    (norm * norm * 0.58).clamp(0.02, 0.62)
}

/// Reproduce un cue si la configuración, el modo silencioso y el cooldown lo permiten.
/// Devuelve `true` si fue aceptado y enviado al hilo de audio.
pub fn play(cue: SoundCue) -> bool {
    play_for_event(cue, false)
}

/// Reproduce un cue asociado a un evento de turno/alerta.
/// `focused_and_active` indica si la ventana está enfocada y el usuario está viendo ese chat.
/// Devuelve `true` si Cockpit emitió el sonido (útil para evitar doble sonido con el SO).
pub fn play_for_event(cue: SoundCue, focused_and_active: bool) -> bool {
    if !ENABLED.load(Ordering::Relaxed) || SUPPRESSED.load(Ordering::Relaxed) {
        return false;
    }
    if cue.is_micro_ui() && !MICRO_UI.load(Ordering::Relaxed) {
        return false;
    }
    if !cue.is_micro_ui() && ONLY_UNFOCUSED.load(Ordering::Relaxed) && focused_and_active {
        return false;
    }
    if !check_and_stamp_cooldown(cue) {
        return false;
    }
    let pack = SoundPack::from_u8(PACK.load(Ordering::Relaxed));
    let gain = gain_from_pct(VOLUME_PCT.load(Ordering::Relaxed));
    enqueue_play(pack, cue, gain)
}

/// Previsualiza un pack desde Ajustes (ignora `only_unfocused` y `micro_ui`).
pub fn preview(pack: SoundPack, cue: SoundCue) {
    if SUPPRESSED.load(Ordering::Relaxed) {
        return;
    }
    if !check_and_stamp_cooldown(cue) {
        return;
    }
    let gain = gain_from_pct(VOLUME_PCT.load(Ordering::Relaxed));
    let _ = enqueue_play(pack, cue, gain);
}

/// Detiene el hilo de audio y libera el dispositivo inmediatamente (salida / bandeja).
pub fn stop() {
    let handle = WORKER.lock().ok().and_then(|mut g| g.take());
    if let Some(mut h) = handle {
        let _ = h.tx.try_send(WorkerCmd::Stop);
        drop(h.tx);
        if let Some(t) = h.thread.take() {
            let _ = t.join();
        }
    }
}

fn check_and_stamp_cooldown(cue: SoundCue) -> bool {
    let Ok(mut stamps) = LAST_PLAYED.lock() else {
        return false;
    };
    let now = Instant::now();
    let idx = cue as usize;
    if let Some(prev) = stamps[idx]
        && now.duration_since(prev) < Duration::from_millis(CUE_COOLDOWN_MS)
    {
        return false;
    }
    stamps[idx] = Some(now);
    true
}

fn enqueue_play(pack: SoundPack, cue: SoundCue, gain: f32) -> bool {
    let Ok(mut guard) = WORKER.lock() else {
        return false;
    };
    if let Some(ref existing) = *guard {
        match existing
            .tx
            .try_send(WorkerCmd::Play { pack, cue, gain })
        {
            Ok(()) => return true,
            Err(flume::TrySendError::Full(_)) => return false,
            Err(flume::TrySendError::Disconnected(_)) => {}
        }
    }
    // Hilo muerto o aún no iniciado: limpiamos y arrancamos uno nuevo.
    if let Some(mut old) = guard.take()
        && let Some(t) = old.thread.take()
        && t.is_finished()
    {
        let _ = t.join();
    }
    let (tx, rx) = flume::bounded::<WorkerCmd>(MAX_QUEUED_CHUNKS);
    let _ = tx.try_send(WorkerCmd::Play { pack, cue, gain });
    let spawned = std::thread::Builder::new()
        .name("cockpit-ui-sfx".into())
        .spawn(move || run_audio_worker(rx));
    match spawned {
        Ok(thread) => {
            *guard = Some(WorkerHandle {
                tx,
                thread: Some(thread),
            });
            true
        }
        Err(_) => false,
    }
}

struct ActiveVoice {
    samples: Vec<f32>,
    pos: usize,
}

fn run_audio_worker(rx: flume::Receiver<WorkerCmd>) {
    let host = cpal::default_host();
    let Some(out_dev) = host.default_output_device() else {
        return;
    };
    let Ok(out_sup) = out_dev.default_output_config() else {
        return;
    };
    let out_fmt = out_sup.sample_format();
    let out_cfg: StreamConfig = out_sup.into();
    let out_channels = out_cfg.channels as usize;
    let out_rate = out_cfg.sample_rate.0.max(8_000);

    let voices: std::sync::Arc<Mutex<VecDeque<ActiveVoice>>> =
        std::sync::Arc::new(Mutex::new(VecDeque::with_capacity(MAX_VOICES)));
    let err_out = |e| tracing::debug!(target: "ui_sounds", "output stream error: {e}");

    let stream = match out_fmt {
        SampleFormat::F32 => {
            let v = std::sync::Arc::clone(&voices);
            out_dev.build_output_stream(
                &out_cfg,
                move |out: &mut [f32], _| mix_output(out, out_channels, &v, |s| s),
                err_out,
                None,
            )
        }
        SampleFormat::I16 => {
            let v = std::sync::Arc::clone(&voices);
            out_dev.build_output_stream(
                &out_cfg,
                move |out: &mut [i16], _| {
                    mix_output(out, out_channels, &v, |s| (s * i16::MAX as f32) as i16)
                },
                err_out,
                None,
            )
        }
        SampleFormat::I32 => {
            let v = std::sync::Arc::clone(&voices);
            out_dev.build_output_stream(
                &out_cfg,
                move |out: &mut [i32], _| {
                    mix_output(out, out_channels, &v, |s| (s * i32::MAX as f32) as i32)
                },
                err_out,
                None,
            )
        }
        SampleFormat::U16 => {
            let v = std::sync::Arc::clone(&voices);
            out_dev.build_output_stream(
                &out_cfg,
                move |out: &mut [u16], _| {
                    mix_output(out, out_channels, &v, |s| {
                        ((s + 1.0) * 0.5 * u16::MAX as f32) as u16
                    })
                },
                err_out,
                None,
            )
        }
        _ => return,
    };
    let Ok(stream) = stream else {
        return;
    };
    if stream.play().is_err() {
        return;
    }

    let mut last_activity = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(WorkerCmd::Play { pack, cue, gain }) => {
                let mut pcm = synthesize(pack, cue, out_rate);
                for s in &mut pcm {
                    *s = (*s * gain).clamp(-1.0, 1.0);
                }
                if let Ok(mut q) = voices.lock() {
                    while q.len() >= MAX_VOICES {
                        q.pop_front();
                    }
                    q.push_back(ActiveVoice {
                        samples: pcm,
                        pos: 0,
                    });
                }
                last_activity = Instant::now();
            }
            Ok(WorkerCmd::Stop) => break,
            Err(flume::RecvTimeoutError::Disconnected) => break,
            Err(flume::RecvTimeoutError::Timeout) => {
                let active = voices.lock().is_ok_and(|q| !q.is_empty());
                if active {
                    last_activity = Instant::now();
                } else if last_activity.elapsed() >= IDLE_SHUTDOWN {
                    break;
                }
            }
        }
    }
    drop(stream);
}

fn mix_output<T: Copy>(
    out: &mut [T],
    channels: usize,
    voices: &Mutex<VecDeque<ActiveVoice>>,
    conv: impl Fn(f32) -> T,
) {
    let ch = channels.max(1);
    let Ok(mut q) = voices.lock() else {
        out.fill(conv(0.0));
        return;
    };
    if q.is_empty() {
        out.fill(conv(0.0));
        return;
    }
    for frame in out.chunks_mut(ch) {
        let mut sum = 0.0_f32;
        for voice in q.iter_mut() {
            if let Some(&s) = voice.samples.get(voice.pos) {
                sum += s;
                voice.pos += 1;
            }
        }
        // Soft limiter para evitar clipping con 2-3 voces superpuestas.
        let sample = if sum.is_finite() {
            sum.tanh().clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let converted = conv(sample);
        for slot in frame.iter_mut() {
            *slot = converted;
        }
    }
    q.retain(|v| v.pos < v.samples.len());
}

/// Síntesis procedural pura de un `(pack, cue)` a la frecuencia de muestreo indicada.
/// Todos los samples devueltos son finitos, en `[-1.0, 1.0]`, con fade-out final a `0.0`.
pub fn synthesize(pack: SoundPack, cue: SoundCue, sample_rate: u32) -> Vec<f32> {
    let sr = sample_rate.max(8_000) as f32;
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
    };
    let len = ((sr * total_ms / 1000.0).round() as usize).max(16);
    let mut buf = vec![0.0_f32; len];

    match (pack, cue) {
        // ── Pack: Subtle (vidrio/marimba suave, armónicos redondos) ──
        (SoundPack::Subtle, SoundCue::TurnComplete) => {
            add_glass_note(&mut buf, sr, 0.0, 175.0, 523.25, 0.58); // C5
            add_glass_note(&mut buf, sr, 72.0, 185.0, 783.99, 0.48); // G5
        }
        (SoundPack::Subtle, SoundCue::ApprovalRequired) => {
            add_glass_note(&mut buf, sr, 0.0, 150.0, 392.00, 0.54); // G4
            add_glass_note(&mut buf, sr, 95.0, 180.0, 523.25, 0.52); // C5
        }
        (SoundPack::Subtle, SoundCue::TurnError) => {
            add_glass_note(&mut buf, sr, 0.0, 155.0, 329.63, 0.56); // E4
            add_glass_note(&mut buf, sr, 88.0, 175.0, 261.63, 0.52); // C4
        }
        (SoundPack::Subtle, SoundCue::SubagentDone) => {
            add_glass_note(&mut buf, sr, 0.0, 110.0, 783.99, 0.38); // G5
            add_glass_note(&mut buf, sr, 55.0, 130.0, 1046.50, 0.32); // C6
        }
        (SoundPack::Subtle, SoundCue::MessageSent) => {
            add_sweep_pop(&mut buf, sr, 0.0, 65.0, 420.0, 680.0, 0.34);
        }
        (SoundPack::Subtle, SoundCue::MessageQueued) => {
            add_sweep_pop(&mut buf, sr, 0.0, 62.0, 360.0, 290.0, 0.28);
        }
        (SoundPack::Subtle, SoundCue::LiveVoiceStart) => {
            add_glass_note(&mut buf, sr, 0.0, 120.0, 440.0, 0.42);
            add_glass_note(&mut buf, sr, 58.0, 132.0, 659.25, 0.40);
        }
        (SoundPack::Subtle, SoundCue::LiveVoiceStop) => {
            add_glass_note(&mut buf, sr, 0.0, 115.0, 659.25, 0.36);
            add_glass_note(&mut buf, sr, 54.0, 125.0, 440.0, 0.34);
        }
        (SoundPack::Subtle, SoundCue::PetChirp) => {
            add_sweep_pop(&mut buf, sr, 0.0, 62.0, 640.0, 980.0, 0.32);
            add_sweep_pop(&mut buf, sr, 54.0, 78.0, 980.0, 740.0, 0.26);
        }

        // ── Pack: Tactile (clics orgánicos tipo madera/tecla mecánica suave) ──
        (SoundPack::Tactile, SoundCue::TurnComplete) => {
            add_wood_tap(&mut buf, sr, 0.0, 95.0, 620.0, 0.62);
            add_wood_tap(&mut buf, sr, 68.0, 135.0, 880.0, 0.56);
        }
        (SoundPack::Tactile, SoundCue::ApprovalRequired) => {
            add_wood_tap(&mut buf, sr, 0.0, 95.0, 520.0, 0.60);
            add_wood_tap(&mut buf, sr, 108.0, 110.0, 520.0, 0.55);
        }
        (SoundPack::Tactile, SoundCue::TurnError) => {
            add_wood_tap(&mut buf, sr, 0.0, 105.0, 340.0, 0.62);
            add_wood_tap(&mut buf, sr, 88.0, 135.0, 220.0, 0.58);
        }
        (SoundPack::Tactile, SoundCue::SubagentDone) => {
            add_wood_tap(&mut buf, sr, 0.0, 75.0, 960.0, 0.44);
            add_wood_tap(&mut buf, sr, 50.0, 95.0, 1280.0, 0.34);
        }
        (SoundPack::Tactile, SoundCue::MessageSent) => {
            add_wood_tap(&mut buf, sr, 0.0, 55.0, 760.0, 0.48);
        }
        (SoundPack::Tactile, SoundCue::MessageQueued) => {
            add_wood_tap(&mut buf, sr, 0.0, 55.0, 480.0, 0.40);
        }
        (SoundPack::Tactile, SoundCue::LiveVoiceStart) => {
            add_wood_tap(&mut buf, sr, 0.0, 80.0, 540.0, 0.46);
            add_wood_tap(&mut buf, sr, 55.0, 95.0, 810.0, 0.42);
        }
        (SoundPack::Tactile, SoundCue::LiveVoiceStop) => {
            add_wood_tap(&mut buf, sr, 0.0, 80.0, 810.0, 0.42);
            add_wood_tap(&mut buf, sr, 55.0, 95.0, 540.0, 0.38);
        }
        (SoundPack::Tactile, SoundCue::PetChirp) => {
            add_wood_tap(&mut buf, sr, 0.0, 55.0, 880.0, 0.36);
            add_wood_tap(&mut buf, sr, 48.0, 70.0, 1175.0, 0.30);
        }

        // ── Pack: Synth (triángulo cálido con shimmer analógico sutil) ──
        (SoundPack::Synth, SoundCue::TurnComplete) => {
            add_synth_note(&mut buf, sr, 0.0, 130.0, 523.25, 0.44);
            add_synth_note(&mut buf, sr, 56.0, 130.0, 659.25, 0.40);
            add_synth_note(&mut buf, sr, 112.0, 145.0, 783.99, 0.44);
        }
        (SoundPack::Synth, SoundCue::ApprovalRequired) => {
            add_synth_note(&mut buf, sr, 0.0, 135.0, 440.0, 0.46);
            add_synth_note(&mut buf, sr, 95.0, 175.0, 587.33, 0.46);
        }
        (SoundPack::Synth, SoundCue::TurnError) => {
            add_synth_note(&mut buf, sr, 0.0, 140.0, 349.23, 0.48);
            add_synth_note(&mut buf, sr, 88.0, 170.0, 233.08, 0.46);
        }
        (SoundPack::Synth, SoundCue::SubagentDone) => {
            add_synth_note(&mut buf, sr, 0.0, 95.0, 783.99, 0.34);
            add_synth_note(&mut buf, sr, 52.0, 130.0, 1174.66, 0.32);
        }
        (SoundPack::Synth, SoundCue::MessageSent) => {
            add_sweep_pop(&mut buf, sr, 0.0, 66.0, 330.0, 660.0, 0.30);
        }
        (SoundPack::Synth, SoundCue::MessageQueued) => {
            add_sweep_pop(&mut buf, sr, 0.0, 60.0, 392.0, 261.63, 0.26);
        }
        (SoundPack::Synth, SoundCue::LiveVoiceStart) => {
            add_synth_note(&mut buf, sr, 0.0, 105.0, 440.0, 0.38);
            add_synth_note(&mut buf, sr, 52.0, 130.0, 659.25, 0.38);
        }
        (SoundPack::Synth, SoundCue::LiveVoiceStop) => {
            add_synth_note(&mut buf, sr, 0.0, 105.0, 659.25, 0.35);
            add_synth_note(&mut buf, sr, 52.0, 125.0, 440.0, 0.33);
        }
        (SoundPack::Synth, SoundCue::PetChirp) => {
            add_synth_note(&mut buf, sr, 0.0, 58.0, 740.0, 0.30);
            add_synth_note(&mut buf, sr, 46.0, 82.0, 987.77, 0.28);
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
        let tri2 = triangle_wave(freq * 1.003 * t); // detune sutil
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesize_all_packs_and_cues_bounded_and_click_free() {
        let cues = [
            SoundCue::TurnComplete,
            SoundCue::ApprovalRequired,
            SoundCue::TurnError,
            SoundCue::SubagentDone,
            SoundCue::MessageSent,
            SoundCue::MessageQueued,
            SoundCue::LiveVoiceStart,
            SoundCue::LiveVoiceStop,
            SoundCue::PetChirp,
        ];
        for pack in SoundPack::ALL {
            for cue in cues {
                let pcm = synthesize(pack, cue, 48_000);
                assert!(!pcm.is_empty(), "{pack:?}/{cue:?} empty");
                assert!(
                    pcm.iter().all(|s| s.is_finite() && *s >= -1.0 && *s <= 1.0),
                    "{pack:?}/{cue:?} out of bounds"
                );
                let peak = pcm.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
                assert!(peak > 0.05, "{pack:?}/{cue:?} nearly silent ({peak})");
                assert_eq!(*pcm.last().unwrap(), 0.0, "{pack:?}/{cue:?} trailing click");
            }
        }
    }

    #[test]
    fn volume_clamp_and_pack_parsing_defaults_safely() {
        assert_eq!(clamp_volume_pct(0), DEFAULT_SOUND_VOLUME_PCT);
        assert_eq!(clamp_volume_pct(5), MIN_SOUND_VOLUME_PCT);
        assert_eq!(clamp_volume_pct(150), MAX_SOUND_VOLUME_PCT);
        assert_eq!(clamp_volume_pct(72), 72);

        assert_eq!(SoundPack::from_id("tactile"), SoundPack::Tactile);
        assert_eq!(SoundPack::from_id("táctil"), SoundPack::Tactile);
        assert_eq!(SoundPack::from_id("synth"), SoundPack::Synth);
        assert_eq!(SoundPack::from_id("unknown"), SoundPack::Subtle);
        assert_eq!(SoundPack::parse("bogus"), None);
        assert_eq!(normalize_pack_id("Sutil"), Some("subtle"));
    }

    #[test]
    fn micro_ui_classification_matches_contract() {
        assert!(!SoundCue::TurnComplete.is_micro_ui());
        assert!(!SoundCue::ApprovalRequired.is_micro_ui());
        assert!(!SoundCue::TurnError.is_micro_ui());
        assert!(!SoundCue::SubagentDone.is_micro_ui());
        assert!(SoundCue::MessageSent.is_micro_ui());
        assert!(SoundCue::MessageQueued.is_micro_ui());
        assert!(SoundCue::LiveVoiceStart.is_micro_ui());
        assert!(SoundCue::LiveVoiceStop.is_micro_ui());
        assert!(SoundCue::PetChirp.is_micro_ui());
    }
}
