//! Despachador de síntesis DSP procedural y duraciones por `(SoundPack, SoundCue)`.

use super::{SoundCategory, SoundCue, SoundPack, synth_alerts, synth_pet, synth_ui};

/// Síntesis procedural pura de un `(pack, cue)` a la frecuencia de muestreo indicada.
/// Todos los samples devueltos son finitos, en `[-1.0, 1.0]`, con fade-out final a `0.0`.
pub fn synthesize(pack: SoundPack, cue: SoundCue, sample_rate: u32) -> Vec<f32> {
    synthesize_pitched(pack, cue, sample_rate, 1.0)
}

/// Variante de [`synthesize`] con desplazamiento tonal acotado (`0.80..=1.25`) por perfil/especie.
pub fn synthesize_pitched(
    pack: SoundPack,
    cue: SoundCue,
    sample_rate: u32,
    pitch_scale: f32,
) -> Vec<f32> {
    let sr = sample_rate.max(8_000) as f32;
    let p = if pitch_scale.is_finite() {
        pitch_scale.clamp(0.80, 1.25)
    } else {
        1.0
    };
    let total_ms = cue_duration_ms(cue);
    let len = ((sr * total_ms / 1000.0).round() as usize).max(16);
    let mut buf = vec![0.0_f32; len];

    match cue.category() {
        SoundCategory::NavUi => synth_ui::render(&mut buf, sr, pack, cue, p),
        SoundCategory::Pet => synth_pet::render(&mut buf, sr, pack, cue, p),
        SoundCategory::Alert if cue.is_pet_cue() => synth_pet::render(&mut buf, sr, pack, cue, p),
        SoundCategory::Alert | SoundCategory::MicroUi => {
            synth_alerts::render(&mut buf, sr, pack, cue, p)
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

pub(super) fn cue_duration_ms(cue: SoundCue) -> f32 {
    match cue {
        SoundCue::TurnComplete => 260.0,
        SoundCue::ApprovalRequired => 280.0,
        SoundCue::TurnError => 270.0,
        SoundCue::SubagentDone => 190.0,
        SoundCue::MessageSent => 72.0,
        SoundCue::MessageQueued => 68.0,
        SoundCue::LiveVoiceStart => 195.0,
        SoundCue::LiveVoiceStop => 185.0,
        SoundCue::PetChirp => 140.0,
        SoundCue::PetDispatched => 125.0,
        SoundCue::PetReportReady => 225.0,
        SoundCue::PetNeedsAttention => 245.0,
        SoundCue::PetReact => 95.0,
        SoundCue::ChatSwitch => 32.0,
        SoundCue::ChatCreate => 62.0,
        SoundCue::FolderExpand => 40.0,
        SoundCue::FolderCollapse => 36.0,
        SoundCue::PanelOpen => 54.0,
        SoundCue::PanelClose => 48.0,
        SoundCue::SpaceSwitch => 88.0,
        SoundCue::ItemPin => 32.0,
        SoundCue::ItemComplete => 78.0,
        SoundCue::ItemTrash => 58.0,
        SoundCue::ItemRestore => 58.0,
        SoundCue::ItemDrop => 38.0,
        SoundCue::CopyTick => 38.0,
        SoundCue::PetAppear => 120.0,
        SoundCue::PetHide => 92.0,
        SoundCue::PetBubbleOpen => 48.0,
        SoundCue::PetBubbleClose => 42.0,
        SoundCue::PetPurr => 185.0,
        SoundCue::PetEat => 165.0,
        SoundCue::PetGrab => 64.0,
        SoundCue::PetLand => 60.0,
        SoundCue::PetDizzy => 215.0,
        SoundCue::PetJump => 76.0,
        SoundCue::PetGreet => 124.0,
        SoundCue::PetPin => 42.0,
        SoundCue::PetPreset => 86.0,
    }
}
