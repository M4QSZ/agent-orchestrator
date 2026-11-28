//! Diagnóstico visual 2×2 en tema oscuro (`visual_feedback`) y compilador/sintetizador Faust DSP (`faust_dsp`).

use std::fs;
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
use super::runner::CREATE_NO_WINDOW;
use super::runner::{resolve_path, run_uv_python};

/// Genera un PNG diagnóstico 2×2 para audio, MIDI o código matemático personalizado (`matplotlib`).
pub fn run_visual_feedback(
    root: &Path,
    audio_path: Option<&str>,
    midi_path: Option<&str>,
    code: Option<&str>,
    output_path: Option<&str>,
) -> Result<String, String> {
    let out_file = output_path
        .map(|p| resolve_path(root, p))
        .unwrap_or_else(|| root.join(".cockpit").join("lab_visual.png"));
    if let Some(parent) = out_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let out_json = serde_json::to_string(&out_file.to_string_lossy()).unwrap_or_default();

    if let Some(a_path) = audio_path.filter(|s| !s.trim().is_empty()) {
        let in_file = resolve_path(root, a_path);
        if !in_file.is_file() {
            return Err(format!("No existe el archivo de audio: `{}`", in_file.display()));
        }
        let in_json = serde_json::to_string(&in_file.to_string_lossy()).unwrap_or_default();
        let script = format!(
            r#"import numpy as np
import soundfile as sf
import librosa, librosa.display
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt

in_path = {in_json}
out_path = {out_json}
y, sr = sf.read(in_path, always_2d=True)
mono = np.mean(y, axis=1).astype(np.float32)
t = np.arange(len(mono)) / float(sr)

plt.style.use('dark_background')
fig, axes = plt.subplots(2, 2, figsize=(12, 7.5), dpi=130)

axes[0, 0].plot(t, mono, color='#38bdf8', linewidth=0.5)
clip_idx = np.where(np.abs(mono) >= 0.999)[0]
if len(clip_idx) > 0:
    axes[0, 0].scatter(t[clip_idx], mono[clip_idx], color='#ef4444', s=8, label=f'Clips ({{len(clip_idx)}})')
    axes[0, 0].legend(loc='upper right', fontsize=8)
axes[0, 0].set_title(f'Waveform (Clips={{len(clip_idx)}})', fontsize=10)
axes[0, 0].set_ylim(-1.08, 1.08)

D = librosa.amplitude_to_db(np.abs(librosa.stft(mono)), ref=np.max)
librosa.display.specshow(D, sr=sr, x_axis='time', y_axis='log', ax=axes[0, 1], cmap='magma')
axes[0, 1].set_title('STFT Spectrogram (dB)', fontsize=10)

C = librosa.feature.chroma_cqt(y=mono, sr=sr)
librosa.display.specshow(C, sr=sr, x_axis='time', y_axis='chroma', ax=axes[1, 0], cmap='viridis')
axes[1, 0].set_title('Chromagram (12 Pitch Classes)', fontsize=10)

freqs = np.fft.rfftfreq(len(mono), 1.0 / sr)
psd = 20.0 * np.log10(np.abs(np.fft.rfft(mono)) / max(len(mono), 1) + 1e-12)
mask = freqs >= 20
axes[1, 1].semilogx(freqs[mask], psd[mask], color='#a78bfa', linewidth=0.8)
axes[1, 1].set_title('Frequency Spectrum (20 Hz - Nyquist)', fontsize=10)
axes[1, 1].set_xlabel('Hz')
axes[1, 1].set_ylabel('dB')
axes[1, 1].grid(True, alpha=0.25)

plt.tight_layout()
plt.savefig(out_path)
print(f"VISUAL_PNG={{out_path}}")
"#
        );
        return run_uv_python(
            root,
            &["matplotlib", "librosa", "soundfile", "numpy", "scipy"],
            &script,
        );
    }

    if let Some(m_path) = midi_path.filter(|s| !s.trim().is_empty()) {
        let in_file = resolve_path(root, m_path);
        if !in_file.is_file() {
            return Err(format!("No existe el archivo MIDI: `{}`", in_file.display()));
        }
        let in_json = serde_json::to_string(&in_file.to_string_lossy()).unwrap_or_default();
        let script = format!(
            r#"import numpy as np
import music21
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt

in_path = {in_json}
out_path = {out_json}
score = music21.converter.parse(in_path)
notes = []
for el in score.recurse().notes:
    off = float(el.offset)
    dur = float(el.quarterLength)
    vel = int(el.volume.velocity or 80)
    if el.isChord:
        for p in el.pitches:
            notes.append((off, dur, int(p.midi), vel))
    else:
        notes.append((off, dur, int(el.pitch.midi), vel))

plt.style.use('dark_background')
fig, axes = plt.subplots(2, 2, figsize=(12, 7.5), dpi=130)
if notes:
    arr = np.array(notes)
    for off, dur, midi_p, vel in notes:
        axes[0, 0].barh(midi_p, max(dur, 0.05), left=off, height=0.75, color='#38bdf8', alpha=max(0.25, vel/127.0))
    axes[0, 0].set_title(f'Piano Roll ({{len(notes)}} notes)', fontsize=10)
    axes[0, 0].set_xlabel('Beats')
    axes[0, 0].set_ylabel('MIDI Pitch')

    axes[0, 1].scatter(arr[:, 0], arr[:, 3], color='#34d399', s=14)
    axes[0, 1].set_title('Velocity Profile', fontsize=10)
    axes[0, 1].set_ylim(0, 130)

    pcs = (arr[:, 2].astype(int)) % 12
    counts = [int(np.sum(pcs == i)) for i in range(12)]
    names = ['C','C#','D','D#','E','F','F#','G','G#','A','A#','B']
    axes[1, 0].bar(names, counts, color='#f472b6')
    axes[1, 0].set_title('Pitch-Class Histogram', fontsize=10)

    diffs = np.diff(arr[:, 2]) if len(arr) > 1 else np.array([0])
    axes[1, 1].hist(diffs, bins=25, color='#fbbf24')
    axes[1, 1].set_title('Melodic Interval Distribution (semitones)', fontsize=10)

plt.tight_layout()
plt.savefig(out_path)
print(f"VISUAL_PNG={{out_path}}")
"#
        );
        return run_uv_python(root, &["matplotlib", "music21", "numpy"], &script);
    }

    if let Some(custom_code) = code.filter(|s| !s.trim().is_empty()) {
        let script = format!(
            "import matplotlib\nmatplotlib.use('Agg')\nimport matplotlib.pyplot as plt\nimport numpy as np\nOUT_PATH = {out_json}\n{custom_code}\n"
        );
        return run_uv_python(root, &["matplotlib", "numpy", "scipy", "sympy"], &script);
    }

    Err("Pasa `audio_path`, `midi_path` o `code` a `cockpit_evolve(action:'visual_feedback')`.".into())
}

/// Sintetizador/compilador Faust DSP vía DawDreamer (`FaustProcessor`) y `faust` CLI si existe.
pub fn run_faust_dsp(
    root: &Path,
    dsp_code: &str,
    output_path: Option<&str>,
    freq_hz: f64,
    duration_secs: f64,
) -> Result<String, String> {
    let cockpit_dir = root.join(".cockpit");
    let _ = fs::create_dir_all(&cockpit_dir);
    let dsp_file = cockpit_dir.join("patch.dsp");
    fs::write(&dsp_file, dsp_code).map_err(|e| format!("Error guardando patch.dsp: {e}"))?;

    let wav_file = output_path
        .map(|p| resolve_path(root, p))
        .unwrap_or_else(|| cockpit_dir.join("faust_preview.wav"));
    if let Some(parent) = wav_file.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let mut faust_cli_note = String::from("faust_cli: not on PATH");
    let cpp_file = cockpit_dir.join("patch.cpp");
    let mut faust_cmd = Command::new("faust");
    faust_cmd.args([
        "-o",
        &cpp_file.to_string_lossy(),
        &dsp_file.to_string_lossy(),
    ]);
    #[cfg(windows)]
    faust_cmd.creation_flags(CREATE_NO_WINDOW);
    if let Ok(out) = faust_cmd.output()
        && out.status.success()
    {
        faust_cli_note = format!("faust_cli: compiled C++ DSP -> `{}`", cpp_file.display());
    }

    let wav_json = serde_json::to_string(&wav_file.to_string_lossy()).unwrap_or_default();
    let dsp_json = serde_json::to_string(dsp_code).unwrap_or_default();
    let f_hz = freq_hz.clamp(20.0, 8000.0);
    let dur = duration_secs.clamp(0.2, 30.0);

    let script = format!(
        r#"import json, math, re
import numpy as np
import scipy.signal as signal
import soundfile as sf

dsp_src = {dsp_json}
out_wav = {wav_json}
sr = 44100
dur = float({dur})
freq = float({f_hz})
engine = "python_dsp_fallback"
sig = None
fallback_note = None

try:
    import dawdreamer as daw
    eng = daw.RenderEngine(sr, 512)
    fp = eng.make_faust_processor("cockpit_faust")
    if fp.set_dsp_string(dsp_src):
        for p in fp.get_parameters_description():
            name = str(p.get("name", "")).lower()
            if "freq" in name:
                fp.set_parameter(p["name"], freq)
            elif "gate" in name:
                fp.set_parameter(p["name"], 1.0)
        eng.load_graph([(fp, [])])
        eng.render(dur)
        audio = eng.get_audio()
        if audio is not None and audio.size > 0:
            sig = audio.T.astype(np.float32)
            engine = "dawdreamer_faust"
except Exception as e:
    fallback_note = str(e)[:160]

if sig is None:
    t = np.linspace(0.0, dur, int(sr * dur), endpoint=False)
    low = dsp_src.lower()
    env = np.exp(-2.2 * t / max(dur, 0.1)) * (1.0 - np.exp(-80.0 * t))
    if "no.noise" in low or "noise" in low:
        rng = np.random.default_rng(0)
        base = rng.normal(0.0, 0.4, len(t))
    elif "sawtooth" in low or "os.saw" in low:
        base = signal.sawtooth(2 * np.pi * freq * t)
    elif "square" in low or "os.square" in low:
        base = signal.square(2 * np.pi * freq * t)
    elif "triangle" in low or "os.triangle" in low:
        base = signal.sawtooth(2 * np.pi * freq * t, 0.5)
    else:
        base = np.sin(2 * np.pi * freq * t)
    sig = base * env
    if "lowpass" in low:
        m = re.search(r"lowpass\s*\([^,]+,\s*([0-9.]+)", low)
        cut = float(m.group(1)) if m else min(freq * 4.5, 0.42 * sr)
        b, a = signal.butter(4, min(0.45, max(40.0, cut) / (0.5 * sr)), btype='low')
        sig = signal.lfilter(b, a, sig)
    elif "highpass" in low:
        m = re.search(r"highpass\s*\([^,]+,\s*([0-9.]+)", low)
        cut = float(m.group(1)) if m else 120.0
        b, a = signal.butter(4, min(0.45, max(20.0, cut) / (0.5 * sr)), btype='high')
        sig = signal.lfilter(b, a, sig)

peak = float(np.max(np.abs(sig))) if sig.size else 1.0
if peak > 1e-9:
    sig = (0.85 * sig / peak).astype(np.float32)
sf.write(out_wav, sig, sr)
out = {{
    "engine": engine,
    "dsp_file": {dsp_file:?},
    "faust_compiler": {faust_cli_note:?},
    "wav_output": out_wav,
    "freq_hz": freq,
    "duration_secs": dur,
    "peak_dbfs": round(20.0 * math.log10(max(float(np.max(np.abs(sig))), 1e-9)), 2)
}}
if fallback_note:
    out["dawdreamer_note"] = fallback_note
print(json.dumps(out, indent=2))
"#
    );

    if let Ok(ok) = run_uv_python(
        root,
        &["dawdreamer", "numpy", "scipy", "soundfile"],
        &script,
    ) {
        return Ok(ok);
    }
    run_uv_python(root, &["numpy", "scipy", "soundfile"], &script)
}
