//! Síntesis táctil para navegación y cambios de estado estructurales en Cockpit.
//!
//! Principios acústicos aplicados:
//! - Parejas abrir/cerrar simétricas (ascendente = abrir, descendente = cerrar).
//! - Superficies más grandes (panel/sidebar) suenan más graves que carpetas o filas.
//! - Duraciones ultra-breves (26..86 ms) y amplitud discreta para uso prolongado sin fatiga.

use super::dsp::{
    add_air_brush, add_glass_note, add_sweep_pop, add_synth_note, add_wood_tap,
};
use super::{SoundCue, SoundPack};

pub(super) fn render(buf: &mut [f32], sr: f32, pack: SoundPack, cue: SoundCue, p: f32) {
    match (pack, cue) {
        // ── Pack: Subtle (vidrio amortiguado / aire limpio) ──
        (SoundPack::Subtle, SoundCue::ChatSwitch) => {
            add_sweep_pop(buf, sr, 0.0, 28.0, 310.0 * p, 390.0 * p, 0.34);
        }
        (SoundPack::Subtle, SoundCue::ChatCreate) => {
            add_sweep_pop(buf, sr, 0.0, 34.0, 420.0 * p, 640.0 * p, 0.30);
            add_glass_note(buf, sr, 18.0, 40.0, 740.0 * p, 0.24);
        }
        (SoundPack::Subtle, SoundCue::FolderExpand) => {
            add_sweep_pop(buf, sr, 0.0, 34.0, 340.0 * p, 540.0 * p, 0.32);
            add_air_brush(buf, sr, 0.0, 14.0, 0.45, 0.08, 11);
        }
        (SoundPack::Subtle, SoundCue::FolderCollapse) => {
            add_sweep_pop(buf, sr, 0.0, 30.0, 510.0 * p, 310.0 * p, 0.28);
            add_air_brush(buf, sr, 0.0, 12.0, 0.30, 0.07, 17);
        }
        (SoundPack::Subtle, SoundCue::PanelOpen) => {
            add_sweep_pop(buf, sr, 0.0, 46.0, 210.0 * p, 330.0 * p, 0.32);
            add_air_brush(buf, sr, 0.0, 36.0, 0.22, 0.11, 23);
        }
        (SoundPack::Subtle, SoundCue::PanelClose) => {
            add_sweep_pop(buf, sr, 0.0, 42.0, 320.0 * p, 195.0 * p, 0.28);
            add_air_brush(buf, sr, 0.0, 32.0, 0.18, 0.09, 29);
        }
        (SoundPack::Subtle, SoundCue::SpaceSwitch) => {
            add_glass_note(buf, sr, 0.0, 48.0, 349.23 * p, 0.32);
            add_glass_note(buf, sr, 30.0, 54.0, 523.25 * p, 0.28);
        }
        (SoundPack::Subtle, SoundCue::ItemPin) => {
            add_sweep_pop(buf, sr, 0.0, 26.0, 620.0 * p, 920.0 * p, 0.34);
        }
        (SoundPack::Subtle, SoundCue::ItemComplete) => {
            add_glass_note(buf, sr, 0.0, 38.0, 587.33 * p, 0.32);
            add_glass_note(buf, sr, 26.0, 48.0, 739.99 * p, 0.30);
        }
        (SoundPack::Subtle, SoundCue::ItemTrash) => {
            add_sweep_pop(buf, sr, 0.0, 48.0, 330.0 * p, 165.0 * p, 0.34);
            add_air_brush(buf, sr, 4.0, 26.0, 0.32, 0.11, 37);
        }
        (SoundPack::Subtle, SoundCue::ItemRestore) => {
            add_sweep_pop(buf, sr, 0.0, 48.0, 210.0 * p, 430.0 * p, 0.32);
        }
        (SoundPack::Subtle, SoundCue::ItemDrop) => {
            add_sweep_pop(buf, sr, 0.0, 34.0, 270.0 * p, 150.0 * p, 0.38);
        }
        (SoundPack::Subtle, SoundCue::CopyTick) => {
            add_sweep_pop(buf, sr, 0.0, 14.0, 760.0 * p, 940.0 * p, 0.28);
            add_sweep_pop(buf, sr, 15.0, 16.0, 960.0 * p, 1180.0 * p, 0.26);
        }

        // ── Pack: Tactile (madera / switch mecánico amortiguado) ──
        (SoundPack::Tactile, SoundCue::ChatSwitch) => {
            add_wood_tap(buf, sr, 0.0, 26.0, 440.0 * p, 0.42);
        }
        (SoundPack::Tactile, SoundCue::ChatCreate) => {
            add_wood_tap(buf, sr, 0.0, 28.0, 520.0 * p, 0.38);
            add_wood_tap(buf, sr, 20.0, 34.0, 780.0 * p, 0.34);
        }
        (SoundPack::Tactile, SoundCue::FolderExpand) => {
            add_wood_tap(buf, sr, 0.0, 24.0, 460.0 * p, 0.36);
            add_wood_tap(buf, sr, 12.0, 24.0, 680.0 * p, 0.30);
        }
        (SoundPack::Tactile, SoundCue::FolderCollapse) => {
            add_wood_tap(buf, sr, 0.0, 24.0, 620.0 * p, 0.32);
            add_wood_tap(buf, sr, 10.0, 22.0, 390.0 * p, 0.30);
        }
        (SoundPack::Tactile, SoundCue::PanelOpen) => {
            add_wood_tap(buf, sr, 0.0, 40.0, 260.0 * p, 0.42);
            add_air_brush(buf, sr, 0.0, 28.0, 0.24, 0.10, 41);
        }
        (SoundPack::Tactile, SoundCue::PanelClose) => {
            add_wood_tap(buf, sr, 0.0, 36.0, 210.0 * p, 0.38);
            add_air_brush(buf, sr, 0.0, 24.0, 0.18, 0.08, 43);
        }
        (SoundPack::Tactile, SoundCue::SpaceSwitch) => {
            add_wood_tap(buf, sr, 0.0, 40.0, 392.0 * p, 0.40);
            add_wood_tap(buf, sr, 30.0, 48.0, 587.33 * p, 0.38);
        }
        (SoundPack::Tactile, SoundCue::ItemPin) => {
            add_wood_tap(buf, sr, 0.0, 26.0, 920.0 * p, 0.44);
        }
        (SoundPack::Tactile, SoundCue::ItemComplete) => {
            add_wood_tap(buf, sr, 0.0, 32.0, 660.0 * p, 0.38);
            add_wood_tap(buf, sr, 24.0, 42.0, 880.0 * p, 0.38);
        }
        (SoundPack::Tactile, SoundCue::ItemTrash) => {
            add_wood_tap(buf, sr, 0.0, 42.0, 280.0 * p, 0.42);
            add_air_brush(buf, sr, 6.0, 24.0, 0.28, 0.12, 47);
        }
        (SoundPack::Tactile, SoundCue::ItemRestore) => {
            add_wood_tap(buf, sr, 0.0, 32.0, 360.0 * p, 0.34);
            add_wood_tap(buf, sr, 18.0, 34.0, 540.0 * p, 0.34);
        }
        (SoundPack::Tactile, SoundCue::ItemDrop) => {
            add_wood_tap(buf, sr, 0.0, 34.0, 240.0 * p, 0.48);
        }
        (SoundPack::Tactile, SoundCue::CopyTick) => {
            add_wood_tap(buf, sr, 0.0, 14.0, 980.0 * p, 0.34);
            add_wood_tap(buf, sr, 15.0, 16.0, 1240.0 * p, 0.30);
        }

        // ── Pack: Synth (analógico cálido) ──
        (SoundPack::Synth, SoundCue::ChatSwitch) => {
            add_synth_note(buf, sr, 0.0, 28.0, 360.0 * p, 0.32);
        }
        (SoundPack::Synth, SoundCue::ChatCreate) => {
            add_synth_note(buf, sr, 0.0, 30.0, 440.0 * p, 0.30);
            add_synth_note(buf, sr, 20.0, 38.0, 659.25 * p, 0.28);
        }
        (SoundPack::Synth, SoundCue::FolderExpand) => {
            add_sweep_pop(buf, sr, 0.0, 34.0, 330.0 * p, 523.25 * p, 0.30);
        }
        (SoundPack::Synth, SoundCue::FolderCollapse) => {
            add_sweep_pop(buf, sr, 0.0, 30.0, 523.25 * p, 330.0 * p, 0.26);
        }
        (SoundPack::Synth, SoundCue::PanelOpen) => {
            add_sweep_pop(buf, sr, 0.0, 46.0, 196.0 * p, 329.63 * p, 0.30);
            add_air_brush(buf, sr, 0.0, 30.0, 0.20, 0.08, 53);
        }
        (SoundPack::Synth, SoundCue::PanelClose) => {
            add_sweep_pop(buf, sr, 0.0, 42.0, 329.63 * p, 196.0 * p, 0.26);
            add_air_brush(buf, sr, 0.0, 26.0, 0.16, 0.07, 59);
        }
        (SoundPack::Synth, SoundCue::SpaceSwitch) => {
            add_synth_note(buf, sr, 0.0, 46.0, 329.63 * p, 0.30);
            add_synth_note(buf, sr, 30.0, 52.0, 493.88 * p, 0.28);
        }
        (SoundPack::Synth, SoundCue::ItemPin) => {
            add_synth_note(buf, sr, 0.0, 28.0, 783.99 * p, 0.34);
        }
        (SoundPack::Synth, SoundCue::ItemComplete) => {
            add_synth_note(buf, sr, 0.0, 36.0, 523.25 * p, 0.32);
            add_synth_note(buf, sr, 24.0, 48.0, 659.25 * p, 0.30);
        }
        (SoundPack::Synth, SoundCue::ItemTrash) => {
            add_sweep_pop(buf, sr, 0.0, 48.0, 311.13 * p, 155.56 * p, 0.32);
        }
        (SoundPack::Synth, SoundCue::ItemRestore) => {
            add_sweep_pop(buf, sr, 0.0, 48.0, 220.0 * p, 440.0 * p, 0.30);
        }
        (SoundPack::Synth, SoundCue::ItemDrop) => {
            add_sweep_pop(buf, sr, 0.0, 34.0, 246.94 * p, 146.83 * p, 0.36);
        }
        (SoundPack::Synth, SoundCue::CopyTick) => {
            add_sweep_pop(buf, sr, 0.0, 14.0, 880.0 * p, 987.77 * p, 0.30);
            add_sweep_pop(buf, sr, 15.0, 16.0, 1174.66 * p, 1318.51 * p, 0.28);
        }
        _ => {}
    }
}
