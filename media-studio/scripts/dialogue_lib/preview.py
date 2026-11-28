"""Vista previa instantánea de empalmes y grabación de pantalla multiplataforma (Windows/macOS/Linux)."""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from media_studio import find_ffmpeg_binary, probe_media

from .ffmpeg_ops import render_segments_ffmpeg


def run_preview_cut(
    edl_path: Path | None,
    cut_index: int,
    input_path: Path | None,
    at_sec: float | None,
    window_sec: float,
    output_path: Path | None,
) -> dict:
    """Genera una vista previa rápida (~3s) alrededor de un punto de corte sin recodificar todo el video."""
    if edl_path and edl_path.is_file():
        edl = json.loads(edl_path.read_text(encoding="utf-8"))
        src = Path(edl["source"])
        segs = edl.get("segments", [])
        if len(segs) < 2:
            raise RuntimeError("EDL has fewer than 2 segments; no cut boundary to preview.")
        idx = max(0, min(cut_index, len(segs) - 2))
        left, right = segs[idx], segs[idx + 1]
        half = max(0.5, window_sec / 2.0)
        preview_segs = [
            {"start": round(max(left["start"], left["end"] - half), 3), "end": left["end"]},
            {"start": right["start"], "end": round(min(right["end"], right["start"] + half), 3)},
        ]
        out = output_path or src.with_name(f"{src.stem}_preview_cut_{idx}.mp4")
        render_segments_ffmpeg(src, preview_segs, out)
        return {
            "ok": True,
            "source": str(src.resolve()),
            "cut_index": idx,
            "removed_gap_sec": round(right["start"] - left["end"], 2),
            "preview_segments": preview_segs,
            "output": str(out.resolve()),
        }

    if not input_path or not input_path.is_file():
        raise FileNotFoundError("Provide --edl <edl.json> or --input <video> + --at <seconds>.")
    center = float(at_sec or 0.0)
    half = max(0.5, window_sec / 2.0)
    total = float(probe_media(input_path)["duration_sec"] or 0.0)
    seg = [{"start": round(max(0.0, center - half), 3), "end": round(min(total, center + half), 3)}]
    out = output_path or input_path.with_name(f"{input_path.stem}_preview_{int(center)}s.mp4")
    render_segments_ffmpeg(input_path, seg, out)
    return {
        "ok": True,
        "source": str(input_path.resolve()),
        "preview_segments": seg,
        "output": str(out.resolve()),
    }


def _parse_region(region: str | None) -> tuple[int, int, int, int] | None:
    if not region:
        return None
    parts = [p.strip() for p in region.split(",")]
    if len(parts) != 4:
        return None
    x, y, w, h = (int(p) for p in parts)
    return x, y, w - (w % 2), h - (h % 2)


def run_record_screen(
    output_path: Path | None,
    duration_sec: float = 10.0,
    fps: int = 30,
    window_title: str | None = None,
    region: str | None = None,
) -> dict:
    """Graba escritorio, ventana o región a MP4 H.264 usando gdigrab (Win), avfoundation (macOS) o x11grab (Linux)."""
    ffmpeg = find_ffmpeg_binary("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg not found.")
    dur = max(1.0, min(float(duration_sec), 300.0))
    fps = max(10, min(int(fps), 60))
    out = output_path or (Path(tempfile.gettempdir()) / f"cockpit_rec_{int(os.getpid())}.mp4")
    out.parent.mkdir(parents=True, exist_ok=True)
    reg = _parse_region(region)

    if os.name == "nt":
        cmd = [ffmpeg, "-y", "-f", "gdigrab", "-framerate", str(fps)]
        if reg:
            x, y, w, h = reg
            cmd.extend(["-offset_x", str(x), "-offset_y", str(y), "-video_size", f"{w}x{h}"])
        source = f"title={window_title}" if window_title else "desktop"
        vf = "pad=ceil(iw/2)*2:ceil(ih/2)*2"
    elif sys.platform == "darwin":
        cmd = [ffmpeg, "-y", "-f", "avfoundation", "-framerate", str(fps)]
        source = os.environ.get("COCKPIT_MACOS_SCREEN_INPUT", "1:none")
        vf = f"crop={reg[2]}:{reg[3]}:{reg[0]}:{reg[1]},pad=ceil(iw/2)*2:ceil(ih/2)*2" if reg else "pad=ceil(iw/2)*2:ceil(ih/2)*2"
    else:
        display = os.environ.get("DISPLAY", ":0.0")
        cmd = [ffmpeg, "-y", "-f", "x11grab", "-framerate", str(fps)]
        if reg:
            x, y, w, h = reg
            cmd.extend(["-video_size", f"{w}x{h}"])
            source = f"{display}+{x},{y}"
        else:
            source = display
        vf = "pad=ceil(iw/2)*2:ceil(ih/2)*2"

    cmd.extend([
        "-t", f"{dur:.2f}",
        "-i", source,
        "-vf", vf,
        "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p",
        "-movflags", "+faststart",
        str(out),
    ])
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError(f"FFmpeg screen capture failed: {proc.stderr[-600:]}")
    info = probe_media(out)
    return {
        "ok": True,
        "source": source,
        "fps": fps,
        "duration_sec": info["duration_sec"],
        "width": info["width"],
        "height": info["height"],
        "output": str(out.resolve()),
    }
