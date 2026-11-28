//! Análisis MIR de grado de estudio (`music_analyze`): ITU-R BS.1770-4 LUFS, True Peak 4×,
//! correlación estéreo, BPM, tonalidad, 60 acordes extendidos alineados a beats y estructura.

use std::path::Path;

use super::runner::{resolve_path, run_uv_python};

/// Ejecuta análisis completo MIR y de sonoridad sobre un archivo de audio, devolviendo JSON y `SCORE=`.
pub fn run_music_analyze(root: &Path, audio_path: &str) -> Result<String, String> {
    let target = resolve_path(root, audio_path);
    if !target.is_file() {
        return Err(format!("No existe el archivo de audio: `{}`", target.display()));
    }
    let path_json = serde_json::to_string(&target.to_string_lossy()).unwrap_or_default();
    let script = format!(
        r#"import json, math
import numpy as np
import scipy.signal as signal
import soundfile as sf
import librosa

path = {path_json}
y, sr = sf.read(path, always_2d=True)
y = y.astype(np.float64)
channels = int(y.shape[1])
mono = np.mean(y, axis=1).astype(np.float32)
dur = float(len(mono)) / float(sr) if sr > 0 else 0.0

peak = float(np.max(np.abs(y))) if len(mono) else 0.0
peak_db = 20.0 * math.log10(max(peak, 1e-9))

try:
    tp_max = 0.0
    for ch in range(channels):
        up = signal.resample_poly(y[:, ch], 4, 1)
        tp_max = max(tp_max, float(np.max(np.abs(up))))
    true_peak_dbtp = 20.0 * math.log10(max(tp_max, 1e-9))
except Exception:
    true_peak_dbtp = peak_db

rms = float(np.sqrt(np.mean(mono ** 2))) if len(mono) else 0.0
rms_db = 20.0 * math.log10(max(rms, 1e-9))
crest_db = peak_db - rms_db
clipping_samples = int(np.sum(np.abs(y) >= 0.999))
dc_offset = float(np.mean(mono)) if len(mono) else 0.0

lufs_engine = "pyloudnorm_itu1770"
short_term_max_lufs = None
try:
    import pyloudnorm as pyln
    meter = pyln.Meter(sr)
    lufs_int = float(meter.integrated_loudness(y))
    if not math.isfinite(lufs_int):
        lufs_int = rms_db - 0.691
    win_3s = int(sr * 3.0)
    if len(y) >= win_3s:
        step = max(int(sr * 0.5), 1)
        st_vals = []
        for s0 in range(0, len(y) - win_3s + 1, step):
            v = float(meter.integrated_loudness(y[s0:s0 + win_3s]))
            if math.isfinite(v):
                st_vals.append(v)
        if st_vals:
            short_term_max_lufs = round(max(st_vals), 2)
except Exception:
    lufs_engine = "rms_k_approx"
    lufs_int = rms_db - 0.691

if channels >= 2:
    L, R = y[:, 0], y[:, 1]
    denom = float(np.sqrt(np.sum(L * L) * np.sum(R * R))) + 1e-12
    stereo_corr = float(np.sum(L * R)) / denom
    mid = 0.5 * (L + R)
    side = 0.5 * (L - R)
    mid_rms = float(np.sqrt(np.mean(mid ** 2))) + 1e-12
    side_rms = float(np.sqrt(np.mean(side ** 2))) + 1e-12
    ms_width_ratio = round(side_rms / mid_rms, 3)
    lr_balance_db = round(20.0 * math.log10((float(np.sqrt(np.mean(R ** 2))) + 1e-9) / (float(np.sqrt(np.mean(L ** 2))) + 1e-9)), 2)
    mono_compat = "ok" if stereo_corr >= 0.2 else ("phase_risk" if stereo_corr >= 0.0 else "phase_cancellation")
else:
    stereo_corr = 1.0
    ms_width_ratio = 0.0
    lr_balance_db = 0.0
    mono_compat = "mono"

hop_c = 512
tempo, beat_frames = librosa.beat.beat_track(y=mono, sr=sr, hop_length=hop_c)
bpm = float(np.atleast_1d(tempo)[0]) if tempo is not None else 0.0

chroma = librosa.feature.chroma_cqt(y=mono, sr=sr, hop_length=hop_c)
chroma_mean = np.mean(chroma, axis=1)
names = ['C','C#','D','D#','E','F','F#','G','G#','A','A#','B']
maj_prof = np.array([6.35,2.23,3.48,2.33,4.38,4.09,2.52,5.19,2.39,3.66,2.29,2.88])
min_prof = np.array([6.33,2.68,3.52,5.38,2.60,3.53,2.54,4.75,3.98,2.69,3.34,3.17])
best_key, best_corr = "C major", -999.0
for i in range(12):
    cm = np.corrcoef(chroma_mean, np.roll(maj_prof, i))[0, 1]
    cn = np.corrcoef(chroma_mean, np.roll(min_prof, i))[0, 1]
    if cm > best_corr:
        best_corr, best_key = float(cm), f"{{names[i]}} major"
    if cn > best_corr:
        best_corr, best_key = float(cn), f"{{names[i]}} minor"

cent = float(np.mean(librosa.feature.spectral_centroid(y=mono, sr=sr)))
rolloff = float(np.mean(librosa.feature.spectral_rolloff(y=mono, sr=sr)))

chord_defs = [
    ("",     [0, 4, 7],     [1.0, 0.85, 0.90]),
    ("m",    [0, 3, 7],     [1.0, 0.85, 0.90]),
    ("7",    [0, 4, 7, 10], [1.0, 0.80, 0.85, 0.72]),
    ("maj7", [0, 4, 7, 11], [1.0, 0.80, 0.85, 0.72]),
    ("m7",   [0, 3, 7, 10], [1.0, 0.80, 0.85, 0.72]),
    ("dim",  [0, 3, 6],     [1.0, 0.85, 0.85]),
    ("aug",  [0, 4, 8],     [1.0, 0.85, 0.85]),
    ("sus2", [0, 2, 7],     [1.0, 0.78, 0.88]),
    ("sus4", [0, 5, 7],     [1.0, 0.78, 0.88]),
]
templates = []
for r in range(12):
    for suf, ivs, wts in chord_defs:
        v = np.zeros(12, dtype=np.float32)
        for iv, wt in zip(ivs, wts):
            v[(r + iv) % 12] = wt
        v /= (float(np.linalg.norm(v)) + 1e-9)
        templates.append((f"{{names[r]}}{{suf}}", v))

if beat_frames is not None and len(beat_frames) >= 4:
    bar_bounds = beat_frames[::2]
    sync_chroma = librosa.util.sync(chroma, bar_bounds, aggregate=np.median)
    seg_times = librosa.frames_to_time(np.concatenate([[0], bar_bounds]), sr=sr, hop_length=hop_c)
else:
    win_f = max(1, int(round(1.5 * sr / hop_c)))
    bounds = np.arange(0, chroma.shape[1], win_f)
    sync_chroma = librosa.util.sync(chroma, bounds, aggregate=np.median)
    seg_times = librosa.frames_to_time(bounds, sr=sr, hop_length=hop_c)

chord_prog = []
for idx in range(sync_chroma.shape[1]):
    seg = sync_chroma[:, idx]
    if float(np.max(seg)) < 0.05:
        continue
    seg_n = seg / (float(np.linalg.norm(seg)) + 1e-9)
    b_ch, b_sc = "N", -1.0
    for cname, tv in templates:
        sc = float(np.dot(seg_n, tv))
        if sc > b_sc:
            b_sc, b_ch = sc, cname
    t_sec = round(float(seg_times[min(idx, len(seg_times) - 1)]), 2)
    if not chord_prog or chord_prog[-1]["chord"] != b_ch:
        chord_prog.append({{"time_sec": t_sec, "chord": b_ch, "confidence": round(b_sc, 2)}})

structure_sec = [0.0]
try:
    if chroma.shape[1] >= 16:
        k_sec = min(6, max(2, int(dur // 12) + 1))
        b_frames = librosa.segment.agglomerative(chroma, k_sec)
        structure_sec = [round(float(t), 2) for t in librosa.frames_to_time(b_frames, sr=sr, hop_length=hop_c)]
except Exception:
    pass

S = np.abs(np.fft.rfft(mono)) ** 2
freqs = np.fft.rfftfreq(len(mono), 1.0 / sr)
tot_e = float(np.sum(S)) + 1e-12
def band_pct(f_lo, f_hi):
    m = (freqs >= f_lo) & (freqs < f_hi)
    return round(100.0 * float(np.sum(S[m])) / tot_e, 2)

bands = {{
    "sub_bass_20_80hz_pct": band_pct(20, 80),
    "low_mid_80_500hz_pct": band_pct(80, 500),
    "mid_presence_500_4khz_pct": band_pct(500, 4000),
    "high_air_4k_20khz_pct": band_pct(4000, 20000),
}}

clip_pen = min(0.30, clipping_samples / 200.0) + (0.12 if true_peak_dbtp > -0.3 else 0.0)
lufs_pen = min(0.25, abs(lufs_int - (-14.0)) / 28.0)
crest_pen = 0.14 if crest_db < 4.5 else 0.0
phase_pen = 0.20 if stereo_corr < 0.0 else (0.08 if stereo_corr < 0.2 else 0.0)
key_bonus = max(0.0, min(0.15, (best_corr - 0.5) * 0.3))
score = round(max(0.0, min(1.0, 0.85 - clip_pen - lufs_pen - crest_pen - phase_pen + key_bonus)), 4)

out = {{
    "file": path,
    "sample_rate": sr,
    "channels": channels,
    "duration_secs": round(dur, 3),
    "bpm": round(bpm, 2),
    "estimated_key": best_key,
    "key_confidence": round(best_corr, 3),
    "lufs_engine": lufs_engine,
    "lufs_integrated": round(lufs_int, 2),
    "lufs_short_term_max": short_term_max_lufs,
    "peak_dbfs": round(peak_db, 2),
    "true_peak_dbtp": round(true_peak_dbtp, 2),
    "rms_dbfs": round(rms_db, 2),
    "crest_factor_db": round(crest_db, 2),
    "clipping_samples": clipping_samples,
    "dc_offset": round(dc_offset, 6),
    "stereo_correlation": round(stereo_corr, 3),
    "ms_width_ratio": ms_width_ratio,
    "lr_balance_db": lr_balance_db,
    "mono_compatibility": mono_compat,
    "spectral_centroid_hz": round(cent, 1),
    "spectral_rolloff_hz": round(rolloff, 1),
    "structure_sections_sec": structure_sec,
    "chord_progression": chord_prog[:32],
    "bands": bands,
    "score": score,
}}
print(json.dumps(out, indent=2))
print(f"SCORE={{score}}")
"#
    );
    run_uv_python(
        root,
        &["librosa", "soundfile", "numpy", "scipy", "pyloudnorm"],
        &script,
    )
}
