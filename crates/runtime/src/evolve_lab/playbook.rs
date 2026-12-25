//! Guía oficial del laboratorio (`math_music_playbook`) y detector contextual para prompts de mate/música.

use std::path::Path;

/// Mapa oficial de recursos de Matemáticas y Música disponible bajo demanda vía `action:'playbook'`.
pub fn math_music_playbook() -> String {
    r#"# Cockpit Math & Music Lab — Guía de Recursos para IAs (`cockpit_evolve`)

## 1. Arquitectura de Alto Rendimiento ($0 / 0-GPU / 0 MB extra en el binario)
- **Ejecución asíncrona + timeout estricto:** `cockpit_evolve` corre en hilo dedicado MCP (nunca bloquea `fs_read_range`/`fs_patch`) y aplica timeout configurable (`timeout_secs`, default 120s, máx 600s) matando procesos colgados.
- **Archivo evolutivo AlphaEvolve / MAP-Elites:** `.cockpit/lab_log.jsonl` guarda experimentos con `score`, `island`, `niche`, `parent_id` y `artifact_path`. Usa `action:'map_elites'` para ver los campeones diversos por celda `(island::niche)` o `action:'best'` para el ranking global.
- **Motor Python bajo demanda:** `uv run --with <paquetes> python` sin ventanas emergentes (`0x0800_0000`), cacheado por `uv`.
- **APIs científicas paralelas ($0, sin API key):**
  - **OEIS API** (`oeis.org/search?fmt=json`): secuencias enteras.
  - **arXiv API** (`export.arxiv.org/api/query`): preprints de matemáticas, física y DSP.
  - **Loogle API** (`loogle.lean-lang.org/json`): búsqueda por firma/tipo en `Mathlib4`.
  - **LeanSearch API** (`leansearch.net`): búsqueda semántica en lenguaje natural sobre `Mathlib4`.
- **Puentes MCP 1-clic (`bridges::CATALOG`):**
  - `lean-lsp-mcp` (Lean 4 LSP + Mathlib), `reaper-mcp` (REAPER DAW), `fl-studio-mcp` (FL Studio), `ableton-mcp` (Ableton Live), `suno-mcp` (Suno AI Music), `supercollider-mcp` (SuperCollider Live-Coding).

---

## 2. Matemáticas (Nivel Aristotle / AlphaEvolve / Seed-Prover)
1. **`cockpit_evolve(action:'novelty_radar', sequence:'...', query:'...')`**
   - Consulta en paralelo **OEIS + arXiv + Loogle + LeanSearch** antes de iterar para no redescubrir resultados conocidos.
2. **`cockpit_evolve(action:'lean_verify', code:'...', query:'...')`**
   - Compila con `lake env lean` / `lean`, verifica automáticamente **`#print axioms`** (bloquea `sorryAx` o axiomas falsos para `VERIFIED_QED`), lista líneas exactas con `sorry` (descomposición de sublemas), y si hay `unknown identifier` o `unsolved goals`, consulta automáticamente **Loogle + LeanSearch**.
3. **`cockpit_evolve(action:'math_solve', code:'...', use_ortools:false, use_flint:false, use_cvxpy:false, use_pysr:false, extra_packages:[...])`**
   - **Base instantánea:** `z3-solver` (SMT), `python-sat` (**CaDiCaL 1.9.5 + DRAT**), `sympy`, `numpy`, `scipy`, `networkx`.
   - **Motores élite bajo demanda:**
     - `use_ortools:true`: **Google OR-Tools CP-SAT + MIP** (órdenes de magnitud más rápido que Z3 en combinatoria/grafos/cotas).
     - `use_flint:true`: **FLINT (`python-flint`) + `mpmath`** (teoría de números, polinomios y precisión arbitraria a velocidad C).
     - `use_cvxpy:true`: **CVXPY + HiGHS** (optimización convexa/LP/SDP).
     - `use_pysr:true`: **PySR (`SymbolicRegression.jl`)** (descubrimiento evolutivo de ecuaciones en frente de Pareto).
4. **`cockpit_evolve(action:'sat_solve', code:'...')`**
   - Resuelve CNF/combinatoria dura con **CaDiCaL 1.9.5 (`with_proof=True`)**, emite certificado **DRAT** en `.cockpit/unsat_proof.drat` y lo verifica automáticamente con `drat-trim` / `cake_lpr` si está en PATH.

---

## 3. Música (Nivel Estudio: Voz -> MIDI Humanizado -> VST3/FluidSynth -> Master ITU-LUFS -> Preview)
1. **`cockpit_evolve(action:'audio_to_midi', audio_path:'...', output_path:'...', polyphonic:true)`**
   - Convierte audio/tarareo (`voice.rs` `.wav`) a `.mid` usando **Spotify Basic Pitch** real (`basic-pitch`, polifónico con pitch-bends) con fallback automático a **Librosa pYIN** + conteo exacto de notas.
2. **`cockpit_evolve(action:'music_render', code:'...', extra_packages:[...])`**
   - Composición/síntesis (`midiutil`, `music21`, `numpy`, `scipy`, `soundfile`, `z3-solver` para contrapunto y microtonalidad N-EDO) + variable `COCKPIT_SOUNDFONT` auto-detectada para FluidSynth.
3. **`cockpit_evolve(action:'midi_humanize', midi_path:'...', output_path:'...', swing:0.08, jitter_ms:9.0)`**
   - Humanizer/Groove Engine: añade swing, micro-timing natural, fraseo de velocity y curvas CC64/CC11 para que el MIDI nunca suene robótico.
4. **`cockpit_evolve(action:'music_analyze', audio_path:'...')`**
   - MIR real de estudio: **LUFS integrado y short-term ITU-R BS.1770-4 (`pyloudnorm`)**, **True Peak dBTP (oversampling 4×)**, **Correlación Estéreo / M-S Width / Check Mono**, **BPM**, **Tonalidad Krumhansl-Schmuckler**, **Progresión de 60 acordes extendidos alineados a beats** (`Maj/Min/7/Maj7/m7/dim/aug/sus2/sus4`), **segmentación estructural**, 4 bandas y `SCORE=<0..1>`.
5. **`cockpit_evolve(action:'music_master', audio_path:'...', reference_path:'...', vst3_path:'...', target_lufs:-14.0, output_path:'...')`**
   - Cadena real con **Spotify Pedalboard** (+ carga opcional de tu plugin local `.vst3` vía `vst3_path`) o **Matchering** con pista de referencia, normalización real ITU-LUFS y limitador True-Peak `-1.0 dBTP`, devolviendo métricas antes/después y `SCORE=` real.
6. **`cockpit_evolve(action:'stem_separate', audio_path:'...', output_path:'...', use_demucs:false)`**
   - **Estéreo completo**: `use_demucs:false` separa instantáneamente en 0-GPU (`harmonic`, `percussive`, `bass`, `vocals_lead` con crossovers `sosfiltfilt` fase cero en estéreo); `use_demucs:true` usa **HTDemucs** real en 4 stems estéreo (`vocals`, `drums`, `bass`, `other`).
7. **`cockpit_evolve(action:'music_score', midi_path:'...', output_path:'...')`**
   - Genera `.ly`, `.musicxml` y `.pdf` editorial con **Music21 + LilyPond**.
8. **`cockpit_evolve(action:'audio_preview', audio_path:'...', stop:false)`**
   - Reproduce/detiene al instante cualquier `.wav`, `.mp3` o `.mid` para audición A/B sin salir de Cockpit.

---

## 4. Compartidos (Matemáticas + Música)
1. **`cockpit_evolve(action:'visual_feedback', audio_path:'...', midi_path:'...', code:'...', output_path:'...')`**
   - PNG oscuro 2×2 (Audio: waveform+clipping/espectrograma/cromagrama/PSD; MIDI: piano-roll/velocity/pitch-class/intervalos; Math: Pareto/curvas/grafos).
2. **`cockpit_evolve(action:'faust_dsp', dsp_code:'...', output_path:'...', freq_hz:220.0, duration_secs:2.0)`**
   - Ejecuta el código **Faust DSP** real vía **DawDreamer (`FaustProcessor`)** o **`faust` CLI** (compila `.cpp` + renderiza `.wav` real), reportando el motor exacto utilizado."#
        .to_string()
}

/// Devuelve un recordatorio contextual corto solo cuando el prompt trata explícitamente de matemáticas o música.
pub fn math_music_context_hint(_working_dir: &Path, prompt: &str) -> Option<String> {
    let p = prompt.to_ascii_lowercase();
    let prompt_hit = [
        "matem", "teorema", "lean 4", "lean4", "mathlib", "loogle", "moogle", "leansearch",
        "z3", "cadical", "kissat", "pysat", "pysr", "ortools", "cp-sat", "flint", "cvxpy",
        "regresión simbólica", "regresion simbolica", "symbolic regression", "oeis",
        "combinatoria", "ramsey", "contraejemplo", "música", "musica", "midi", "fluidsynth",
        "soundfont", "pedalboard", "matchering", "dawdreamer", "librosa", "basic pitch",
        "espectrograma", "piano roll", "piano-roll", "lilypond", "partitura", "faust", "csound",
        "dsp", "vst3", "reaper", "fl studio", "ableton", "suno", "supercollider", "contrapunto",
        "microtonal", "lufs", "mastering", "midi humaniz", "humanize midi", "midi_humanize",
        "humanizar midi", "acorde musical", "progresión de acordes",
        "progresion de acordes", "melodía", "melodia",
    ]
    .iter()
    .any(|kw| p.contains(kw));

    if !prompt_hit {
        return None;
    }

    Some(
        "[Math-Music-Lab-Ready: Cockpit Math & Music Lab via `cockpit_evolve` ($0 / 0-GPU, async + timeout): \
         (1) NOVELTY RADAR FIRST: `action:'novelty_radar'` checks OEIS + arXiv + Loogle + LeanSearch in parallel; \
         (2) MATH: `action:'lean_verify'` (Lean 4 + `#print axioms` anti-cheat + auto Loogle/LeanSearch on errors + `sorry` lines), `action:'math_solve'` (`z3-solver`+`python-sat`+`sympy`+`numpy`+`scipy`+`networkx`, opt-in `use_ortools`/`use_flint`/`use_cvxpy`/`use_pysr`), `action:'sat_solve'` (CaDiCaL195 + DRAT + `drat-trim` check), `action:'map_elites'`/`'best'`/`'log'`; \
         (3) MUSIC: `action:'audio_to_midi'` (real Spotify Basic Pitch + pYIN fallback), `action:'music_render'` (`midiutil`/`music21`/`z3-solver` + auto `COCKPIT_SOUNDFONT`), `action:'midi_humanize'` (swing/micro-timing/CC groove), `action:'music_analyze'` (ITU-R BS.1770-4 LUFS `pyloudnorm`, 4x True Peak dBTP, Stereo Correlation/M-S Width, Beat-Aligned 60-Chord Detection, Structure), `action:'music_master'` (real Pedalboard + optional `vst3_path` + Matchering + target LUFS), `action:'stem_separate'` (Stereo HPSS or `use_demucs:true` HTDemucs), `action:'music_score'` (LilyPond PDF), `action:'audio_preview'` (instant playback/stop); \
         (4) SHARED: `action:'visual_feedback'` (2x2 dark PNG), `action:'faust_dsp'` (real DawDreamer/Faust CLI), `action:'playbook'`. \
         1-click MCP bridges: `lean-lsp-mcp`, `reaper-mcp`, `fl-studio-mcp`, `ableton-mcp`, `suno-mcp`, `supercollider-mcp`.]"
            .to_string(),
    )
}

#[cfg(test)]
mod playbook_tests {
    use super::*;

    #[test]
    fn spanish_acorde_non_musical_does_not_trigger_math_music_lab() {
        let cwd = Path::new(".");
        for plain in [
            "Ajusta el diseño acorde a las reglas del proyecto",
            "Haz el refactor acorde con el plan acordado",
            "Revisa los permisos acorde al perfil actual",
            "[Skills] Personal: caveman, agent-browser, humanizer, grill-me",
            "Por favor humaniza este correo para clientes",
        ] {
            assert!(
                math_music_context_hint(cwd, plain).is_none(),
                "false positive on: {plain}"
            );
        }
        for musical in [
            "Analiza este acorde musical en C mayor",
            "Genera una progresión de acordes en Re menor",
            "Crea una progresion de acordes jazz",
        ] {
            assert!(
                math_music_context_hint(cwd, musical)
                    .is_some_and(|h| h.contains("[Math-Music-Lab-Ready")),
                "expected musical trigger on: {musical}"
            );
        }
    }
}
