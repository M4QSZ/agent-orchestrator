//! Motor procedural de sonidos de interfaz para Cockpit (`cpal`, multiplataforma).
//!
//! - 0 assets binarios, 0 dependencias nuevas (reusa `cpal = "0.15"`), 0 ventanas cmd.
//! - Síntesis DSP ligera en memoria con fade-in/out anti-click y límite `[-1.0, 1.0]`.
//! - Hilo dedicado lazy (`cockpit-ui-sfx`) que se cierra solo tras 3 s de inactividad.
//! - No-op seguro si no hay tarjeta de audio (CI / headless / VM muda).

mod synth;
#[cfg(test)]
mod tests;
mod worker;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub use synth::{synthesize, synthesize_pitched};

pub const DEFAULT_SOUND_VOLUME_PCT: u8 = 55;
pub const MIN_SOUND_VOLUME_PCT: u8 = 20;
pub const MAX_SOUND_VOLUME_PCT: u8 = 100;

const CUE_COOLDOWN_MS: u64 = 180;

static ENABLED: AtomicBool = AtomicBool::new(true);
static PACK: AtomicU8 = AtomicU8::new(SoundPack::Subtle as u8);
static VOLUME_PCT: AtomicU8 = AtomicU8::new(DEFAULT_SOUND_VOLUME_PCT);
static ONLY_UNFOCUSED: AtomicBool = AtomicBool::new(false);
static MICRO_UI: AtomicBool = AtomicBool::new(true);
static SUPPRESSED: AtomicBool = AtomicBool::new(false);

static LAST_PLAYED: LazyLock<Mutex<[Option<Instant>; SoundCue::COUNT]>> =
    LazyLock::new(|| Mutex::new([None; SoundCue::COUNT]));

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
    PetDispatched = 9,
    PetReportReady = 10,
    PetNeedsAttention = 11,
    PetReact = 12,
}

impl SoundCue {
    pub const COUNT: usize = 13;

    pub fn is_micro_ui(self) -> bool {
        matches!(
            self,
            Self::MessageSent
                | Self::MessageQueued
                | Self::LiveVoiceStart
                | Self::LiveVoiceStop
                | Self::PetChirp
                | Self::PetReact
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

/// Variación tonal sutil (`0.92..=1.08`) por mascota para distinguir a oído varias mascotas activas.
pub fn pitch_for_profile(profile_id: u64) -> f32 {
    if profile_id == 0 {
        return 1.0;
    }
    const OFFSETS: [f32; 6] = [1.06, 0.94, 1.08, 0.92, 1.04, 0.96];
    OFFSETS[((profile_id - 1) as usize) % OFFSETS.len()]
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
pub fn play(cue: SoundCue) -> bool {
    play_pitched(cue, 1.0, false)
}

/// Reproduce un cue de mascota con su variación tonal estable por `profile_id`.
pub fn play_pet(cue: SoundCue, profile_id: u64) -> bool {
    play_pitched(cue, pitch_for_profile(profile_id), false)
}

/// Reproduce un cue asociado a un evento de turno/alerta.
/// `focused_and_active` indica si la ventana está enfocada y el usuario está viendo ese chat.
pub fn play_for_event(cue: SoundCue, focused_and_active: bool) -> bool {
    play_pitched(cue, 1.0, focused_and_active)
}

/// Reproduce un cue de evento de mascota con su variación tonal estable por `profile_id`.
pub fn play_pet_for_event(cue: SoundCue, profile_id: u64, focused_and_active: bool) -> bool {
    play_pitched(cue, pitch_for_profile(profile_id), focused_and_active)
}

fn play_pitched(cue: SoundCue, pitch_scale: f32, focused_and_active: bool) -> bool {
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
    worker::enqueue_play(pack, cue, gain, pitch_scale)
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
    let _ = worker::enqueue_play(pack, cue, gain, 1.0);
}

/// Detiene el hilo de audio y libera el dispositivo inmediatamente (salida / bandeja).
pub fn stop() {
    worker::stop_worker();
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
