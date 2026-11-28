//! Mastering headless (`music_master`: Pedalboard/VST3/Matchering + ITU-LUFS) y separación estéreo de stems.

use std::fs;
use std::path::Path;

use super::runner::{resolve_path, run_uv_python, run_uv_python_with_timeout};

/// Mastering automático con objetivo `-14.0 LUFS` y pista de referencia opcional.
pub fn run_music_master(
    root: &Path,
    audio_path: &str,
    reference_path: Option<&str>,
    output_path: Option<&str>,
) -> Result<String, String> {
    run_music_master_ext(root, audio_path, reference_path, output_path, None, -14.0)
}

/// Mastering headless avanzado con soporte para plugin `.vst3` local y objetivo LUFS configurable.
pub fn run_music_master_ext(
    root: &Path,
    audio_path: &str,
    reference_path: Option<&str>,
    output_path: Option<&str>,
    vst3_path: Option<&str>,
    target_lufs: f64,
) -> Result<String, String> {
    let in_file = resolve_path(root, audio_path);
    if !in_file.is_file() {
        return Err(format!("No existe el archivo de audio: `{}`", in_file.display()));
    }
    let out_file = output_path
        .map(|p| resolve_path(root, p))
        .unwrap_or_else(|| {
            let stem = in_file
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "track".into());
            in_file.with_file_name(format!("{stem}_mastered.wav"))
        });
    if let Some(parent) = out_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let ref_file = reference_path
        .filter(|s| !s.trim().is_empty())
        .map(|p| resolve_path(root, p))
        .filter(|p| p.is_file());
    let vst_file = vst3_path
        .filter(|s| !s.trim().is_empty())
        .map(|p| resolve_path(root, p))
        .filter(|p| p.exists());

    let in_json = serde_json::to_string(&in_file.to_string_lossy()).unwrap_or_default();
    let out_json = serde_json::to_string(&out_file.to_string_lossy()).unwrap_or_default();
    let ref_json = serde_json::to_string(
        &ref_file.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
    )
    .unwrap_or_else(|_| "\"\"".into());
    let vst_json = serde_json::to_string(
        &vst_file.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
    )
    .unwrap_or_else(|_| "\"\"".into());
    let tgt_lufs = target_lufs.clamp(-24.0, -6.0);

    let script = format!(
        r#"import json, math
import numpy as np
import scipy.signal as signal
import soundfile as sf

in_path = {in_json}
out_path = {out_json}
ref_path = {ref_json}
vst3_path = {vst_json}
target_lufs = float({tgt_lufs})

def measure_lufs(arr, sr):
    try:
        import pyloudnorm as pyln
        v = float(pyln.Meter(sr).integrated_loudness(arr.astype(np.float64)))
        if math.isfinite(v):
            return v
    except Exception:
        pass
    rms = float(np.sqrt(np.mean(arr ** 2))) + 1e-9
    return 20.0 * math.log10(rms) - 0.691

def measure_tp(arr):
    try:
        mx = 0.0
        for ch in range(arr.shape[1]):
            up = signal.resample_poly(arr[:, ch].astype(np.float64), 4, 1)
            mx = max(mx, float(np.max(np.abs(up))))
        return 20.0 * math.log10(max(mx, 1e-9))
    except Exception:
        return 20.0 * math.log10(float(np.max(np.abs(arr))) + 1e-9)

y, sr = sf.read(in_path, always_2d=True)
y = y.astype(np.float32)
pre_lufs = round(measure_lufs(y, sr), 2)
pre_peak = round(measure_tp(y), 2)
engine = "scipy_studio_chain"
vst_loaded = None

if ref_path:
    try:
        import matchering as mg
        mg.process(target=in_path, reference=ref_path, results=[mg.pcm16(out_path)])
        y_out, _ = sf.read(out_path, always_2d=True)
        y = y_out.astype(np.float32)
        engine = "matchering_reference"
    except Exception:
        pass

if engine != "matchering_reference":
    try:
        from pedalboard import Pedalboard, HighpassFilter, Compressor, Gain, Limiter, load_plugin
        chain = [
            HighpassFilter(cutoff_frequency_hz=30.0),
            Compressor(threshold_db=-16.0, ratio=2.2, attack_ms=12.0, release_ms=120.0),
        ]
        if vst3_path:
            try:
                chain.append(load_plugin(vst3_path))
                vst_loaded = vst3_path
            except Exception:
                pass
        pre_board = Pedalboard(chain)
        y = pre_board(y.T, sr).T
        cur_lufs = measure_lufs(y, sr)
        gain_db = float(np.clip(target_lufs - cur_lufs, -12.0, 12.0))
        fin_board = Pedalboard([
            Gain(gain_db=gain_db),
            Limiter(threshold_db=-1.0, release_ms=60.0),
        ])
        y = fin_board(y.T, sr).T.astype(np.float32)
        engine = "spotify_pedalboard" + ("+vst3" if vst_loaded else "")
    except Exception:
        y = signal.sosfiltfilt(signal.butter(2, 30.0 / (0.5 * sr), btype='high', output='sos'), y, axis=0)
        cur_lufs = measure_lufs(y, sr)
        gain_lin = 10.0 ** (float(np.clip(target_lufs - cur_lufs, -12.0, 12.0)) / 20.0)
        y = np.tanh(y * gain_lin)
        peak = float(np.max(np.abs(y))) + 1e-9
        target_lin = 10.0 ** (-1.0 / 20.0)
        if peak > target_lin:
            y = y * (target_lin / peak)
        y = y.astype(np.float32)
    sf.write(out_path, y, sr)

post_lufs = round(measure_lufs(y, sr), 2)
post_tp = round(measure_tp(y), 2)
clips = int(np.sum(np.abs(y) >= 0.999))
lufs_err = abs(post_lufs - target_lufs)
tp_pen = 0.25 if post_tp > -0.5 else 0.0
score = round(max(0.0, min(1.0, 0.98 - min(0.35, lufs_err / 15.0) - tp_pen - min(0.3, clips / 100.0))), 4)

print(json.dumps({{
    "engine": engine,
    "vst3_loaded": vst_loaded,
    "input": in_path,
    "output": out_path,
    "target_lufs": target_lufs,
    "pre_lufs": pre_lufs,
    "post_lufs": post_lufs,
    "pre_true_peak_dbtp": pre_peak,
    "post_true_peak_dbtp": post_tp,
    "clipping_samples": clips,
    "score": score,
}}, indent=2))
print(f"SCORE={{score}}")
"#
    );

    let mut pkgs: Vec<&str> = vec!["pedalboard", "pyloudnorm", "numpy", "scipy", "soundfile"];
    if ref_file.is_some() {
        pkgs.push("matchering");
    }
    if let Ok(ok) = run_uv_python(root, &pkgs, &script) {
        return Ok(ok);
    }
    run_uv_python(root, &["pyloudnorm", "numpy", "scipy", "soundfile"], &script)
}

/// Separa una pista de audio en stems estéreo mediante HPSS 0-GPU.
pub fn run_stem_separate(
    root: &Path,
    audio_path: &str,
    output_dir: Option<&str>,
) -> Result<String, String> {
    run_stem_separate_ext(root, audio_path, output_dir, false)
}

/// Separa en stems estéreo usando HPSS + crossovers fase cero o HTDemucs (`use_demucs: true`).
pub fn run_stem_separate_ext(
    root: &Path,
    audio_path: &str,
    output_dir: Option<&str>,
    use_demucs: bool,
) -> Result<String, String> {
    let in_file = resolve_path(root, audio_path);
    if !in_file.is_file() {
        return Err(format!("No existe el archivo de audio: `{}`", in_file.display()));
    }
    let out_dir = output_dir
        .map(|p| resolve_path(root, p))
        .unwrap_or_else(|| root.join(".cockpit").join("stems"));
    let _ = fs::create_dir_all(&out_dir);

    let in_json = serde_json::to_string(&in_file.to_string_lossy()).unwrap_or_default();
    let out_json = serde_json::to_string(&out_dir.to_string_lossy()).unwrap_or_default();
    let try_demucs = if use_demucs { "True" } else { "False" };

    let script = format!(
        r#"import glob, json, os, subprocess, sys
import numpy as np
import scipy.signal as signal
import soundfile as sf
import librosa

in_path = {in_json}
out_dir = {out_json}
try_demucs = {try_demucs}
engine = "stereo_hpss_sos"
stems = {{}}
fallback_note = None

if try_demucs:
    try:
        r = subprocess.run(
            [sys.executable, "-m", "demucs", "-n", "htdemucs", "-o", out_dir, in_path],
            capture_output=True, text=True
        )
        if r.returncode == 0:
            found = glob.glob(os.path.join(out_dir, "htdemucs", "*", "*.wav"))
            if found:
                for p in found:
                    stems[os.path.splitext(os.path.basename(p))[0]] = p
                engine = "demucs_htdemucs_stereo"
        else:
            fallback_note = (r.stderr or r.stdout)[:180]
    except Exception as e:
        fallback_note = str(e)[:180]

if not stems:
    y, sr = sf.read(in_path, always_2d=True)
    y = y.astype(np.float32)
    ch = y.shape[1]
    harm_chs, perc_chs = [], []
    for c in range(ch):
        h, p = librosa.effects.hpss(y[:, c])
        harm_chs.append(h)
        perc_chs.append(p)
    y_harm = np.stack(harm_chs, axis=1).astype(np.float32)
    y_perc = np.stack(perc_chs, axis=1).astype(np.float32)

    sos_low = signal.butter(4, min(0.45, 220.0 / (0.5 * sr)), btype='low', output='sos')
    sos_bp = signal.butter(3, [min(0.4, 240.0 / (0.5 * sr)), min(0.48, 4500.0 / (0.5 * sr))], btype='band', output='sos')
    y_bass = signal.sosfiltfilt(sos_low, y_harm, axis=0).astype(np.float32)
    y_lead = signal.sosfiltfilt(sos_bp, y_harm, axis=0).astype(np.float32)

    stems = {{
        "harmonic": os.path.join(out_dir, "harmonic.wav"),
        "percussive": os.path.join(out_dir, "percussive.wav"),
        "bass": os.path.join(out_dir, "bass.wav"),
        "vocals_lead": os.path.join(out_dir, "vocals_lead.wav"),
    }}
    sf.write(stems["harmonic"], y_harm, sr)
    sf.write(stems["percussive"], y_perc, sr)
    sf.write(stems["bass"], y_bass, sr)
    sf.write(stems["vocals_lead"], y_lead, sr)

out = {{"engine": engine, "input": in_path, "stems_dir": out_dir, "stems": stems}}
if fallback_note:
    out["fallback_note"] = fallback_note
print(json.dumps(out, indent=2))
"#
    );

    if use_demucs
        && let Ok(ok) = run_uv_python_with_timeout(
            root,
            &["demucs", "librosa", "soundfile", "numpy", "scipy"],
            &script,
            300,
        )
    {
        return Ok(ok);
    }
    run_uv_python(root, &["librosa", "soundfile", "numpy", "scipy"], &script)
}
