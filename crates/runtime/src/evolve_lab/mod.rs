//! Laboratorio Evolutivo de Matemáticas y Música (`cockpit_evolve`, $0 / 0-GPU).
//!
//! Unifica archivo MAP-Elites (`.cockpit/lab_log.jsonl`), radar de novedad paralelo
//! (OEIS + arXiv + Loogle + LeanSearch), verificación formal Lean 4, solvers SMT/SAT/CP-SAT/PySR,
//! análisis MIR ITU-LUFS, mastering Pedalboard/VST3/Matchering, stems estéreo, partituras
//! LilyPond, feedback visual 2×2 y síntesis Faust DSP.

mod archive;
mod math;
mod music_analyze;
mod music_master;
mod music_midi;
mod playbook;
mod radar;
mod runner;
mod visual_dsp;

#[cfg(test)]
mod tests;

pub use archive::{
    LabEntry, MathSolverOpts, append_lab_entry, detect_local_soundfont, extract_score_from_output,
    read_lab_entries, read_map_elites,
};
pub use math::{
    run_lean_verify, run_math_solver, run_math_solver_ext, run_math_solver_with_opts,
    run_sat_solver, run_sat_solver_with_timeout,
};
pub use music_analyze::run_music_analyze;
pub use music_master::{
    run_music_master, run_music_master_ext, run_stem_separate, run_stem_separate_ext,
};
pub use music_midi::{
    run_audio_preview, run_audio_to_midi, run_midi_humanize, run_music_lab, run_music_lab_ext,
    run_music_lab_with_timeout, run_music_score,
};
pub use playbook::{math_music_context_hint, math_music_playbook};
pub use radar::run_novelty_radar;
pub use visual_dsp::{run_faust_dsp, run_visual_feedback};
