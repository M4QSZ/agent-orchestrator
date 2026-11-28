//! Composición MIDI/síntesis, transcripción `audio_to_midi`, humanizador, partituras LilyPond y preescucha.

use std::fs;
use std::path::Path;

use super::runner::{DEFAULT_TIMEOUT_SECS, resolve_path, run_uv_python, run_uv_python_with_timeout};

/// Ejecuta un script de composición/síntesis musical en el sandbox Python.
pub fn run_music_lab(root: &Path, code: &str) -> Result<String, String> {
    run_music_lab_ext(root, code, &[])
}

/// Ejecuta el laboratorio musical permitiendo paquetes extra bajo demanda.
pub fn run_music_lab_ext(
    root: &Path,
    code: &str,
    extra_packages: &[String],
) -> Result<String, String> {
    run_music_lab_with_timeout(root, code, extra_packages, DEFAULT_TIMEOUT_SECS)
}

/// Ejecuta el laboratorio musical con paquetes adicionales y timeout configurable.
pub fn run_music_lab_with_timeout(
    root: &Path,
    code: &str,
    extra_packages: &[String],
    timeout_secs: u64,
) -> Result<String, String> {
    let mut pkgs: Vec<&str> = vec![
        "midiutil",
        "music21",
        "numpy",
        "scipy",
        "soundfile",
        "z3-solver",
    ];
    for ep in extra_packages {
        let t = ep.trim();
        if !t.is_empty() && !pkgs.contains(&t) {
            pkgs.push(t);
        }
    }
    run_uv_python_with_timeout(root, &pkgs, code, timeout_secs)
}

/// Convierte audio/tarareo en `.mid` usando Spotify Basic Pitch (polifónico) o fallback Librosa pYIN.
pub fn run_audio_to_midi(
    root: &Path,
    audio_path: &str,
    output_path: Option<&str>,
    polyphonic: bool,
) -> Result<String, String> {
    let in_path = resolve_path(root, audio_path);
    if !in_path.is_file() {
        return Err(format!("No existe el archivo de audio: `{}`", in_path.display()));
    }
    let out_path = output_path
        .map(|p| resolve_path(root, p))
        .unwrap_or_else(|| in_path.with_extension("mid"));

    if let Some(parent) = out_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let in_json = serde_json::to_string(&in_path.to_string_lossy()).unwrap_or_default();
    let out_json = serde_json::to_string(&out_path.to_string_lossy()).unwrap_or_default();
    let try_bp = if polyphonic { "True" } else { "False" };

    let script = format!(
        r#"import json, os, shutil
import numpy as np
import soundfile as sf
import librosa
from midiutil import MIDIFile

in_path = {in_json}
out_path = {out_json}
try_bp = {try_bp}
engine = "librosa_pyin"
notes_count = 0
fallback_reason = None

if try_bp:
    try:
        from basic_pitch.inference import predict
        from basic_pitch import ICASSP_2022_MODEL_PATH
        _, midi_data, note_events = predict(in_path, model_or_model_path=ICASSP_2022_MODEL_PATH)
        midi_data.write(out_path)
        notes_count = len(note_events) if note_events is not None else 0
        engine = "spotify_basic_pitch"
    except Exception as e:
        fallback_reason = str(e)[:180]
        engine = "librosa_pyin"

if engine == "librosa_pyin":
    y, sr = sf.read(in_path, always_2d=True)
    mono = np.mean(y, axis=1).astype(np.float32)
    tempo, _ = librosa.beat.beat_track(y=mono, sr=sr)
    bpm = float(np.atleast_1d(tempo)[0]) if tempo is not None and float(np.atleast_1d(tempo)[0]) > 30 else 120.0
    hop = 512
    f0, voiced_flag, _ = librosa.pyin(mono, fmin=librosa.note_to_hz('C2'), fmax=librosa.note_to_hz('C7'), sr=sr, hop_length=hop)
    mf = MIDIFile(1)
    mf.addTempo(0, 0, bpm)
    sec_per_beat = 60.0 / bpm
    cur_pitch, start_idx = None, 0
    for idx, (hz, v) in enumerate(zip(f0, voiced_flag)):
        pitch = int(round(librosa.hz_to_midi(hz))) if (v and hz is not None and not np.isnan(hz)) else None
        if pitch != cur_pitch:
            if cur_pitch is not None:
                dur_s = (idx - start_idx) * hop / float(sr)
                if dur_s >= 0.07:
                    mf.addNote(0, 0, int(cur_pitch), (start_idx * hop / float(sr)) / sec_per_beat, dur_s / sec_per_beat, 96)
                    notes_count += 1
            cur_pitch = pitch
            start_idx = idx
    if cur_pitch is not None:
        dur_s = (len(f0) - start_idx) * hop / float(sr)
        if dur_s >= 0.07:
            mf.addNote(0, 0, int(cur_pitch), (start_idx * hop / float(sr)) / sec_per_beat, dur_s / sec_per_beat, 96)
            notes_count += 1
    with open(out_path, "wb") as f:
        mf.writeFile(f)

out = {{"engine": engine, "input": in_path, "midi_output": out_path, "notes_extracted": notes_count}}
if fallback_reason:
    out["fallback_reason"] = fallback_reason
print(json.dumps(out, indent=2))
"#
    );

    if polyphonic
        && let Ok(ok) = run_uv_python_with_timeout(
            root,
            &["basic-pitch", "librosa", "soundfile", "midiutil", "numpy", "scipy"],
            &script,
            180,
        )
    {
        return Ok(ok);
    }
    run_uv_python(
        root,
        &["librosa", "soundfile", "midiutil", "numpy", "scipy"],
        &script,
    )
}

/// Aplica swing, micro-timing natural y fraseo dinámico de velocity a un archivo `.mid`.
pub fn run_midi_humanize(
    root: &Path,
    midi_path: &str,
    output_path: Option<&str>,
    swing: f64,
    jitter_ms: f64,
) -> Result<String, String> {
    let in_file = resolve_path(root, midi_path);
    if !in_file.is_file() {
        return Err(format!("No existe el archivo MIDI: `{}`", in_file.display()));
    }
    let out_file = output_path
        .map(|p| resolve_path(root, p))
        .unwrap_or_else(|| {
            let stem = in_file
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "track".into());
            in_file.with_file_name(format!("{stem}_humanized.mid"))
        });
    if let Some(parent) = out_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let in_json = serde_json::to_string(&in_file.to_string_lossy()).unwrap_or_default();
    let out_json = serde_json::to_string(&out_file.to_string_lossy()).unwrap_or_default();
    let sw = swing.clamp(0.0, 0.35);
    let jit = jitter_ms.clamp(0.0, 35.0);

    let script = format!(
        r#"import json, math
import numpy as np
import music21

in_path = {in_json}
out_path = {out_json}
swing = float({sw})
jitter_ms = float({jit})

rng = np.random.default_rng(42)
score = music21.converter.parse(in_path)

bpm = 120.0
for mm in score.recurse().getElementsByClass(music21.tempo.MetronomeMark):
    if mm.number:
        bpm = float(mm.number)
        break
beats_per_ms = bpm / 60000.0
jitter_ql = jitter_ms * beats_per_ms

touched = 0
for el in score.recurse().notes:
    off = float(el.offset)
    frac = off - math.floor(off)
    if abs(frac - 0.5) < 0.08:
        off += swing * 0.5
    off = max(0.0, off + float(rng.normal(0.0, jitter_ql)))
    el.offset = round(off, 4)

    beat_in_bar = off % 4.0
    accent = 8 if beat_in_bar < 0.25 else (4 if abs(beat_in_bar - 2.0) < 0.25 else -3)
    phrase_arc = int(round(6.0 * math.sin(2.0 * math.pi * (off % 16.0) / 16.0)))
    base_vel = int(el.volume.velocity if (el.volume and el.volume.velocity) else 84)
    new_vel = int(np.clip(base_vel + accent + phrase_arc + int(rng.normal(0, 4.5)), 28, 124))
    el.volume.velocity = new_vel
    touched += 1

score.write('midi', fp=out_path)
print(json.dumps({{
    "input": in_path,
    "output": out_path,
    "bpm_detected": round(bpm, 2),
    "swing": swing,
    "jitter_ms": jitter_ms,
    "notes_humanized": touched
}}, indent=2))
"#
    );
    run_uv_python(root, &["music21", "numpy"], &script)
}

/// Reproduce o detiene al instante un archivo `.wav`/`.mp3`/`.mid` usando `voice.rs`.
pub fn run_audio_preview(
    root: &Path,
    audio_path: Option<&str>,
    stop: bool,
) -> Result<String, String> {
    if stop {
        crate::voice::stop_audio_playback()?;
        return Ok("Reproducción detenida.".into());
    }
    let Some(p) = audio_path.filter(|s| !s.trim().is_empty()) else {
        return Err("Pasa `audio_path` (o `stop:true`) para `cockpit_evolve(action:'audio_preview')`.".into());
    };
    let target = resolve_path(root, p);
    crate::voice::play_audio_file(&target)
}

/// Compila un archivo `.mid` a partitura LilyPond (`.ly`), MusicXML y PDF si `lilypond` está en PATH.
pub fn run_music_score(
    root: &Path,
    midi_path: &str,
    output_path: Option<&str>,
) -> Result<String, String> {
    let in_file = resolve_path(root, midi_path);
    if !in_file.is_file() {
        return Err(format!("No existe el archivo MIDI: `{}`", in_file.display()));
    }
    let base_out = output_path
        .map(|p| resolve_path(root, p))
        .unwrap_or_else(|| in_file.with_extension("ly"));
    if let Some(parent) = base_out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let ly_out = base_out.with_extension("ly");
    let xml_out = base_out.with_extension("musicxml");
    let in_json = serde_json::to_string(&in_file.to_string_lossy()).unwrap_or_default();
    let ly_json = serde_json::to_string(&ly_out.to_string_lossy()).unwrap_or_default();
    let xml_json = serde_json::to_string(&xml_out.to_string_lossy()).unwrap_or_default();

    let script = format!(
        r#"import json, shutil, subprocess
import music21

in_path = {in_json}
ly_path = {ly_json}
xml_path = {xml_json}
s = music21.converter.parse(in_path)
s.write('lily.ly', fp=ly_path)
s.write('musicxml', fp=xml_path)
pdf_path = None
if shutil.which("lilypond"):
    out_stem = ly_path[:-3] if ly_path.endswith(".ly") else ly_path
    r = subprocess.run(["lilypond", "-o", out_stem, ly_path], capture_output=True, text=True)
    if r.returncode == 0:
        pdf_path = out_stem + ".pdf"
print(json.dumps({{"midi_input": in_path, "lilypond_ly": ly_path, "musicxml": xml_path, "pdf_rendered": pdf_path}}, indent=2))
"#
    );
    run_uv_python(root, &["music21"], &script)
}
