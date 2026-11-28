"""Operaciones FFmpeg compartidas: extracción de WAV y concatenación de segmentos."""
from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path

from media_studio import find_ffmpeg_binary, probe_media


def find_auto_editor(script_dir: Path) -> str | None:
    """Localiza `auto-editor` en PATH o en el entorno virtual local `.venv`."""
    direct = shutil.which("auto-editor")
    if direct:
        return direct
    venv_bin = script_dir / ".venv" / ("Scripts" if os.name == "nt" else "bin")
    cand = venv_bin / ("auto-editor.exe" if os.name == "nt" else "auto-editor")
    return str(cand) if cand.is_file() else None


def extract_wav(input_media: Path, wav_out: Path) -> None:
    """Extrae audio mono 16 kHz PCM desde un archivo de video o audio."""
    ffmpeg = find_ffmpeg_binary("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg not found.")
    cmd = [
        ffmpeg, "-y", "-i", str(input_media),
        "-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le",
        str(wav_out),
    ]
    subprocess.run(cmd, check=True, capture_output=True)


def render_segments_ffmpeg(input_path: Path, segments: list[dict], output_path: Path) -> None:
    """Renderiza y concatena una lista de segmentos `{start, end}` a MP4 H.264."""
    ffmpeg = find_ffmpeg_binary("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg not found.")
    if not segments:
        raise RuntimeError("No kept segments to render.")

    info = probe_media(input_path)
    has_audio = bool(info.get("audio_codec"))
    parts: list[str] = []
    concat_inputs: list[str] = []
    for idx, seg in enumerate(segments):
        s, e = seg["start"], seg["end"]
        parts.append(f"[0:v]trim=start={s}:end={e},setpts=PTS-STARTPTS[v{idx}]")
        if has_audio:
            parts.append(f"[0:a]atrim=start={s}:end={e},asetpts=PTS-STARTPTS[a{idx}]")
            concat_inputs.append(f"[v{idx}][a{idx}]")
        else:
            concat_inputs.append(f"[v{idx}]")

    n = len(segments)
    if has_audio:
        parts.append(f"{''.join(concat_inputs)}concat=n={n}:v=1:a=1[vout][aout]")
        maps = ["-map", "[vout]", "-map", "[aout]", "-c:a", "aac", "-b:a", "192k"]
    else:
        parts.append(f"{''.join(concat_inputs)}concat=n={n}:v=1:a=0[vout]")
        maps = ["-map", "[vout]"]

    filter_complex = ";".join(parts)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        ffmpeg, "-y", "-i", str(input_path),
        "-filter_complex", filter_complex,
        *maps,
        "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p",
        "-movflags", "+faststart",
        str(output_path),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError(f"FFmpeg segment render failed: {proc.stderr[-600:]}")
