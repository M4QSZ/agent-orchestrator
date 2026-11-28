"""Eliminación automática de silencios con `auto-editor` o fallback FFmpeg `silencedetect`."""
from __future__ import annotations

import re
import subprocess
from pathlib import Path

from media_studio import find_ffmpeg_binary, probe_media

from .ffmpeg_ops import find_auto_editor, render_segments_ffmpeg


def run_silence_cut(
    input_path: Path,
    output_path: Path | None,
    margin_sec: float = 0.15,
    threshold: float = 0.04,
    export_format: str = "mp4",
    script_dir: Path | None = None,
) -> dict:
    """Elimina pausas silenciosas usando `auto-editor` (con soporte XML) o FFmpeg `silencedetect`."""
    if not input_path.is_file():
        raise FileNotFoundError(f"Input file not found: {input_path}")

    base_dir = script_dir or Path(__file__).resolve().parent.parent
    auto_editor = find_auto_editor(base_dir)
    ext = {"mp4": ".mp4", "resolve": ".fcpxml", "premiere": ".xml", "shotcut": ".mlt"}.get(export_format, ".mp4")
    out = output_path or input_path.with_name(f"{input_path.stem}_nosilence{ext}")
    out.parent.mkdir(parents=True, exist_ok=True)

    before = probe_media(input_path)
    if auto_editor:
        cmd = [
            auto_editor,
            str(input_path),
            "--edit", f"audio:{threshold}",
            "--margin", f"{margin_sec}sec",
            "--no-open",
            "-o", str(out),
        ]
        if export_format in ("resolve", "premiere", "shotcut"):
            export_map = {"resolve": "resolve", "premiere": "premiere", "shotcut": "shotcut"}
            cmd.extend(["--export", export_map[export_format]])
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            raise RuntimeError(f"auto-editor failed ({proc.returncode}): {(proc.stderr or proc.stdout)[-600:]}")
        after = probe_media(out) if export_format == "mp4" and out.is_file() else None
        return {
            "ok": True,
            "engine": "auto-editor",
            "export": export_format,
            "input": str(input_path.resolve()),
            "output": str(out.resolve()),
            "before_sec": before["duration_sec"],
            "after_sec": after["duration_sec"] if after else None,
            "saved_sec": round(before["duration_sec"] - after["duration_sec"], 2) if after else None,
        }

    ffmpeg = find_ffmpeg_binary("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("Neither auto-editor nor ffmpeg found.")
    db = -35
    detect_cmd = [
        ffmpeg, "-i", str(input_path),
        "-af", f"silencedetect=noise={db}dB:d=0.6",
        "-f", "null", "-",
    ]
    proc = subprocess.run(detect_cmd, capture_output=True, text=True)
    silences: list[tuple[float, float]] = []
    cur_start: float | None = None
    for line in proc.stderr.splitlines():
        m_s = re.search(r"silence_start:\s*([0-9.]+)", line)
        m_e = re.search(r"silence_end:\s*([0-9.]+)", line)
        if m_s:
            cur_start = float(m_s.group(1))
        elif m_e and cur_start is not None:
            silences.append((cur_start, float(m_e.group(1))))
            cur_start = None
    total_dur = float(before["duration_sec"] or 0.0)
    if cur_start is not None:
        silences.append((cur_start, total_dur))

    kept: list[dict] = []
    cursor = 0.0
    for s_start, s_end in silences:
        seg_end = min(total_dur, s_start + margin_sec)
        if seg_end - cursor > 0.12:
            kept.append({"start": round(cursor, 3), "end": round(seg_end, 3)})
        cursor = max(cursor, s_end - margin_sec)
    if total_dur - cursor > 0.12:
        kept.append({"start": round(cursor, 3), "end": round(total_dur, 3)})
    if not kept:
        kept = [{"start": 0.0, "end": total_dur}]

    render_segments_ffmpeg(input_path, kept, out)
    after = probe_media(out)
    return {
        "ok": True,
        "engine": "ffmpeg-silencedetect",
        "export": "mp4",
        "input": str(input_path.resolve()),
        "output": str(out.resolve()),
        "segments_kept": len(kept),
        "before_sec": before["duration_sec"],
        "after_sec": after["duration_sec"],
        "saved_sec": round(before["duration_sec"] - after["duration_sec"], 2),
    }
