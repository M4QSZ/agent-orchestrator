//! Síntesis orgánica para gestos, física y ciclo de vida de mascotas de escritorio.
//!
//! Cada gesto responde a su física real en pantalla:
//! - Caricia (`PetPurr`): trino/ronroneo suave con modulación AM cálida.
//! - Comer (`PetEat`): doble mordisquito rítmico (`nom-nom`) con micro-crunch suave.
//! - Agarrar / aterrizar (`PetGrab` / `PetLand`): pellizco elástico vs. caída mullida.
//! - Mareo (`PetDizzy`): vibrato ondulante descendente.
//! - Aparecer / ocultar y burbuja: parejas ascendente/descendente coherentes.

use super::dsp::{
    add_air_brush, add_glass_note, add_purr_trill, add_sweep_pop, add_synth_note,
    add_vibrato_slide, add_wood_tap,
};
use super::{SoundCue, SoundPack};

pub(super) fn render(buf: &mut [f32], sr: f32, pack: SoundPack, cue: SoundCue, p: f32) {
    match cue {
        // ── Ciclo de trabajo de mascota (respetan identidad del pack) ──
        SoundCue::PetChirp => match pack {
            SoundPack::Subtle => {
                add_sweep_pop(buf, sr, 0.0, 62.0, 640.0 * p, 980.0 * p, 0.32);
                add_sweep_pop(buf, sr, 54.0, 78.0, 980.0 * p, 740.0 * p, 0.26);
            }
            SoundPack::Tactile => {
                add_wood_tap(buf, sr, 0.0, 55.0, 880.0 * p, 0.36);
                add_wood_tap(buf, sr, 48.0, 70.0, 1175.0 * p, 0.30);
            }
            SoundPack::Synth => {
                add_synth_note(buf, sr, 0.0, 58.0, 740.0 * p, 0.30);
                add_synth_note(buf, sr, 46.0, 82.0, 987.77 * p, 0.28);
            }
        },
        SoundCue::PetDispatched => match pack {
            SoundPack::Subtle => {
                add_glass_note(buf, sr, 0.0, 68.0, 587.33 * p, 0.42);
                add_glass_note(buf, sr, 46.0, 76.0, 880.00 * p, 0.38);
            }
            SoundPack::Tactile => {
                add_wood_tap(buf, sr, 0.0, 52.0, 740.0 * p, 0.46);
                add_wood_tap(buf, sr, 44.0, 70.0, 1040.0 * p, 0.42);
            }
            SoundPack::Synth => {
                add_synth_note(buf, sr, 0.0, 56.0, 587.33 * p, 0.36);
                add_synth_note(buf, sr, 44.0, 74.0, 880.00 * p, 0.36);
            }
        },
        SoundCue::PetReportReady => match pack {
            SoundPack::Subtle => {
                add_glass_note(buf, sr, 0.0, 96.0, 659.25 * p, 0.42);
                add_glass_note(buf, sr, 54.0, 96.0, 830.61 * p, 0.40);
                add_glass_note(buf, sr, 108.0, 115.0, 987.77 * p, 0.42);
            }
            SoundPack::Tactile => {
                add_wood_tap(buf, sr, 0.0, 70.0, 660.0 * p, 0.48);
                add_wood_tap(buf, sr, 52.0, 72.0, 880.0 * p, 0.44);
                add_wood_tap(buf, sr, 104.0, 95.0, 1175.0 * p, 0.44);
            }
            SoundPack::Synth => {
                add_synth_note(buf, sr, 0.0, 95.0, 659.25 * p, 0.38);
                add_synth_note(buf, sr, 52.0, 95.0, 830.61 * p, 0.36);
                add_synth_note(buf, sr, 104.0, 115.0, 987.77 * p, 0.38);
            }
        },
        SoundCue::PetNeedsAttention => match pack {
            SoundPack::Subtle => {
                add_glass_note(buf, sr, 0.0, 115.0, 587.33 * p, 0.46);
                add_sweep_pop(buf, sr, 105.0, 132.0, 622.25 * p, 740.0 * p, 0.44);
            }
            SoundPack::Tactile => {
                add_wood_tap(buf, sr, 0.0, 85.0, 440.0 * p, 0.52);
                add_wood_tap(buf, sr, 102.0, 110.0, 587.33 * p, 0.48);
            }
            SoundPack::Synth => {
                add_synth_note(buf, sr, 0.0, 115.0, 523.25 * p, 0.42);
                add_synth_note(buf, sr, 102.0, 132.0, 622.25 * p, 0.42);
            }
        },
        SoundCue::PetReact => match pack {
            SoundPack::Subtle => {
                add_sweep_pop(buf, sr, 0.0, 86.0, 560.0 * p, 840.0 * p, 0.30);
            }
            SoundPack::Tactile => {
                add_wood_tap(buf, sr, 0.0, 45.0, 780.0 * p, 0.34);
                add_wood_tap(buf, sr, 36.0, 52.0, 960.0 * p, 0.28);
            }
            SoundPack::Synth => {
                add_synth_note(buf, sr, 0.0, 44.0, 698.46 * p, 0.28);
                add_synth_note(buf, sr, 34.0, 56.0, 880.00 * p, 0.26);
            }
        },

        // ── Presencia y burbuja ──
        SoundCue::PetAppear => match pack {
            SoundPack::Subtle => {
                add_sweep_pop(buf, sr, 0.0, 56.0, 360.0 * p, 780.0 * p, 0.34);
                add_sweep_pop(buf, sr, 50.0, 62.0, 740.0 * p, 960.0 * p, 0.26);
            }
            SoundPack::Tactile => {
                add_wood_tap(buf, sr, 0.0, 46.0, 520.0 * p, 0.40);
                add_wood_tap(buf, sr, 42.0, 60.0, 880.0 * p, 0.36);
            }
            SoundPack::Synth => {
                add_sweep_pop(buf, sr, 0.0, 52.0, 392.0 * p, 784.0 * p, 0.30);
                add_synth_note(buf, sr, 46.0, 66.0, 987.77 * p, 0.28);
            }
        },
        SoundCue::PetHide => match pack {
            SoundPack::Subtle => {
                add_sweep_pop(buf, sr, 0.0, 82.0, 720.0 * p, 330.0 * p, 0.30);
                add_air_brush(buf, sr, 8.0, 42.0, 0.20, 0.07, 61);
            }
            SoundPack::Tactile => {
                add_wood_tap(buf, sr, 0.0, 42.0, 740.0 * p, 0.34);
                add_wood_tap(buf, sr, 34.0, 50.0, 420.0 * p, 0.30);
            }
            SoundPack::Synth => {
                add_sweep_pop(buf, sr, 0.0, 82.0, 698.46 * p, 311.13 * p, 0.28);
            }
        },
        SoundCue::PetBubbleOpen => match pack {
            SoundPack::Tactile => add_wood_tap(buf, sr, 0.0, 38.0, 640.0 * p, 0.36),
            SoundPack::Synth => add_sweep_pop(buf, sr, 0.0, 42.0, 440.0 * p, 720.0 * p, 0.28),
            SoundPack::Subtle => add_sweep_pop(buf, sr, 0.0, 42.0, 460.0 * p, 740.0 * p, 0.30),
        },
        SoundCue::PetBubbleClose => match pack {
            SoundPack::Tactile => add_wood_tap(buf, sr, 0.0, 34.0, 440.0 * p, 0.30),
            SoundPack::Synth => add_sweep_pop(buf, sr, 0.0, 36.0, 620.0 * p, 380.0 * p, 0.24),
            SoundPack::Subtle => add_sweep_pop(buf, sr, 0.0, 36.0, 640.0 * p, 390.0 * p, 0.26),
        },

        // ── Gestos afectivos y físicos ──
        SoundCue::PetPurr => {
            let base = match pack {
                SoundPack::Tactile => 340.0 * p,
                SoundPack::Synth => 415.0 * p,
                SoundPack::Subtle => 380.0 * p,
            };
            add_purr_trill(buf, sr, 0.0, 178.0, base, 24.0, 0.36);
        }
        SoundCue::PetEat => {
            // Dos mordisquitos rítmicos ("nom-nom"): crunch filtrado + pop corto.
            let amp = if pack == SoundPack::Tactile { 0.36 } else { 0.30 };
            add_sweep_pop(buf, sr, 0.0, 48.0, 540.0 * p, 350.0 * p, amp);
            add_air_brush(buf, sr, 4.0, 22.0, 0.55, 0.16, 71);
            add_sweep_pop(buf, sr, 84.0, 52.0, 590.0 * p, 390.0 * p, amp * 0.94);
            add_air_brush(buf, sr, 88.0, 24.0, 0.58, 0.15, 79);
        }
        SoundCue::PetGrab => {
            let amp = if pack == SoundPack::Tactile { 0.36 } else { 0.30 };
            add_sweep_pop(buf, sr, 0.0, 56.0, 450.0 * p, 810.0 * p, amp);
        }
        SoundCue::PetLand => {
            // Caída mullida de peluche (grave redondeado + micro-asentamiento).
            let amp = if pack == SoundPack::Tactile { 0.42 } else { 0.36 };
            add_sweep_pop(buf, sr, 0.0, 46.0, 285.0 * p, 145.0 * p, amp);
            add_sweep_pop(buf, sr, 24.0, 28.0, 210.0 * p, 160.0 * p, amp * 0.38);
        }
        SoundCue::PetDizzy => {
            let amp = if pack == SoundPack::Synth { 0.32 } else { 0.34 };
            add_vibrato_slide(buf, sr, 0.0, 205.0, 620.0 * p, 410.0 * p, 14.5, 0.065, amp);
        }
        SoundCue::PetJump => {
            let amp = if pack == SoundPack::Tactile { 0.36 } else { 0.32 };
            add_sweep_pop(buf, sr, 0.0, 68.0, 320.0 * p, 770.0 * p, amp);
        }
        SoundCue::PetGreet => match pack {
            SoundPack::Tactile => {
                add_wood_tap(buf, sr, 0.0, 46.0, 740.0 * p, 0.28);
                add_wood_tap(buf, sr, 54.0, 54.0, 987.77 * p, 0.26);
            }
            SoundPack::Synth => {
                add_synth_note(buf, sr, 0.0, 50.0, 659.25 * p, 0.26);
                add_synth_note(buf, sr, 54.0, 62.0, 880.00 * p, 0.24);
            }
            SoundPack::Subtle => {
                add_sweep_pop(buf, sr, 0.0, 50.0, 640.0 * p, 830.0 * p, 0.26);
                add_sweep_pop(buf, sr, 54.0, 62.0, 780.0 * p, 960.0 * p, 0.24);
            }
        },
        SoundCue::PetPin => match pack {
            SoundPack::Tactile => add_wood_tap(buf, sr, 0.0, 34.0, 540.0 * p, 0.34),
            SoundPack::Synth => add_synth_note(buf, sr, 0.0, 36.0, 493.88 * p, 0.28),
            SoundPack::Subtle => add_sweep_pop(buf, sr, 0.0, 36.0, 520.0 * p, 420.0 * p, 0.28),
        },
        SoundCue::PetPreset => match pack {
            SoundPack::Tactile => {
                add_wood_tap(buf, sr, 0.0, 34.0, 659.25 * p, 0.34);
                add_wood_tap(buf, sr, 30.0, 46.0, 880.00 * p, 0.32);
            }
            SoundPack::Synth => {
                add_synth_note(buf, sr, 0.0, 38.0, 659.25 * p, 0.28);
                add_synth_note(buf, sr, 32.0, 48.0, 880.00 * p, 0.28);
            }
            SoundPack::Subtle => {
                add_glass_note(buf, sr, 0.0, 38.0, 659.25 * p, 0.30);
                add_glass_note(buf, sr, 32.0, 48.0, 880.00 * p, 0.28);
            }
        },
        _ => {}
    }
}
