//! Motor procedural de sonidos de interfaz para Cockpit (`cpal`, multiplataforma).
//!
//! - 0 assets binarios, 0 dependencias nuevas (reusa `cpal = "0.15"`), 0 ventanas cmd.
//! - Síntesis DSP ligera en memoria con fade-in/out anti-click y límite `[-1.0, 1.0]`.
//! - Hilo dedicado lazy (`cockpit-ui-sfx`) que se cierra solo tras 3 s de inactividad.
//! - No-op seguro si no hay tarjeta de audio (CI / headless / VM muda).

mod dsp;
mod synth;
mod synth_alerts;
mod synth_pet;
mod synth_ui;
#[cfg(test)]
mod tests;
mod types;
mod worker;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub use synth::{synthesize, synthesize_pitched};
pub use types::{
    DEFAULT_SOUND_VOLUME_PCT, MAX_SOUND_VOLUME_PCT, MIN_SOUND_VOLUME_PCT, SoundCategory,
    SoundConfig, SoundCue, SoundPack,
};

static ENABLED: AtomicBool = AtomicBool::new(true);
static PACK: AtomicU8 = AtomicU8::new(SoundPack::Subtle as u8);
static VOLUME_PCT: AtomicU8 = AtomicU8::new(DEFAULT_SOUND_VOLUME_PCT);
static ONLY_UNFOCUSED: AtomicBool = AtomicBool::new(false);
static MICRO_UI: AtomicBool = AtomicBool::new(true);
static NAV_UI: AtomicBool = AtomicBool::new(true);
static PET_SFX: AtomicBool = AtomicBool::new(true);
static SUPPRESSED: AtomicBool = AtomicBool::new(false);
static NAV_JITTER_SEQ: AtomicUsize = AtomicUsize::new(0);

static LAST_PLAYED: LazyLock<Mutex<[Option<Instant>; SoundCue::COUNT]>> =
    LazyLock::new(|| Mutex::new([None; SoundCue::COUNT]));
static NAV_SUPPRESS_UNTIL: LazyLock<Mutex<Option<Instant>>> = LazyLock::new(|| Mutex::new(None));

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

/// Variación tonal combinada por perfil + silueta (`simple::SHAPES`):
/// formas ligeras suenan ligeramente más ágiles y formas robustas más cálidas.
pub fn pitch_for_pet(profile_id: u64, shape_id: Option<usize>) -> f32 {
    let base = pitch_for_profile(profile_id);
    let shape_bias = match shape_id {
        Some(0 | 4 | 5 | 8 | 9 | 13 | 14 | 15) => 1.04, // Bloom, Bunny, Heart, Skipper, Seedling, Luma, Dew, Mochi
        Some(2 | 3 | 7) => 0.95,                        // Peak, Pebble, Bear
        _ => 1.0,                                       // Orb, Diamond, Tide, Comet, Nimbus
    };
    (base * shape_bias).clamp(0.86, 1.16)
}

pub fn configure(cfg: SoundConfig) {
    ENABLED.store(cfg.enabled, Ordering::Relaxed);
    PACK.store(cfg.pack as u8, Ordering::Relaxed);
    VOLUME_PCT.store(clamp_volume_pct(cfg.volume_pct), Ordering::Relaxed);
    ONLY_UNFOCUSED.store(cfg.only_unfocused, Ordering::Relaxed);
    MICRO_UI.store(cfg.micro_ui, Ordering::Relaxed);
    NAV_UI.store(cfg.nav_ui, Ordering::Relaxed);
    PET_SFX.store(cfg.pet_sfx, Ordering::Relaxed);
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

/// Reproduce un cue de mascota con su variación tonal por `profile_id` y silueta opcional.
pub fn play_pet_shaped(cue: SoundCue, profile_id: u64, shape_id: Option<usize>) -> bool {
    play_pitched(cue, pitch_for_pet(profile_id, shape_id), false)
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

/// Silencia brevemente cues `NavUi` subsiguientes (p. ej. tras `SpaceSwitch` para no duplicar `ChatSwitch`).
pub fn suppress_nav_for_ms(ms: u64) {
    if let Ok(mut until) = NAV_SUPPRESS_UNTIL.lock() {
        let next = Instant::now() + Duration::from_millis(ms);
        if until.is_none_or(|prev| next > prev) {
            *until = Some(next);
        }
    }
}

fn nav_is_suppressed() -> bool {
    NAV_SUPPRESS_UNTIL
        .lock()
        .ok()
        .and_then(|g| *g)
        .is_some_and(|until| Instant::now() < until)
}

fn nav_pitch_jitter() -> f32 {
    const RING: [f32; 5] = [0.985, 1.0, 1.015, 0.992, 1.008];
    let idx = NAV_JITTER_SEQ.fetch_add(1, Ordering::Relaxed) % RING.len();
    RING[idx]
}

fn play_pitched(cue: SoundCue, pitch_scale: f32, focused_and_active: bool) -> bool {
    if !ENABLED.load(Ordering::Relaxed) || SUPPRESSED.load(Ordering::Relaxed) {
        return false;
    }
    match cue.category() {
        SoundCategory::Alert => {
            if cue.is_pet_cue() && !PET_SFX.load(Ordering::Relaxed) {
                return false;
            }
            if ONLY_UNFOCUSED.load(Ordering::Relaxed) && focused_and_active {
                return false;
            }
        }
        SoundCategory::MicroUi => {
            if !MICRO_UI.load(Ordering::Relaxed) {
                return false;
            }
        }
        SoundCategory::NavUi => {
            if !NAV_UI.load(Ordering::Relaxed) || nav_is_suppressed() {
                return false;
            }
        }
        SoundCategory::Pet => {
            if !PET_SFX.load(Ordering::Relaxed) {
                return false;
            }
        }
    }
    if !check_and_stamp_cooldown(cue) {
        return false;
    }
    let pack = SoundPack::from_u8(PACK.load(Ordering::Relaxed));
    let gain = gain_from_pct(VOLUME_PCT.load(Ordering::Relaxed)) * cue.gain_scale();
    let final_pitch = if cue.category() == SoundCategory::NavUi {
        pitch_scale * nav_pitch_jitter()
    } else {
        pitch_scale
    };
    worker::enqueue_play(pack, cue, gain, final_pitch)
}

/// Previsualiza un pack desde Ajustes (ignora `only_unfocused` y filtros por categoría).
pub fn preview(pack: SoundPack, cue: SoundCue) {
    if SUPPRESSED.load(Ordering::Relaxed) {
        return;
    }
    if !check_and_stamp_cooldown(cue) {
        return;
    }
    let gain = gain_from_pct(VOLUME_PCT.load(Ordering::Relaxed)) * cue.gain_scale().max(0.65);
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
    let cooldown = Duration::from_millis(cue.cooldown_ms());
    if let Some(prev) = stamps[idx]
        && now.duration_since(prev) < cooldown
    {
        return false;
    }
    stamps[idx] = Some(now);
    true
}
