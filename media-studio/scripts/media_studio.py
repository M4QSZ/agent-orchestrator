"""Unified environment probe, FFmpeg locator, and selectable option catalog for Cockpit Media Studio."""
from __future__ import annotations

import argparse
import glob
import importlib.util
import json
import os
import shutil
import subprocess
from pathlib import Path

PRESETS: dict[str, dict] = {
    "shorts_9x16": {"width": 1080, "height": 1920, "fps": 30, "label": "Vertical Shorts / Reels / TikTok (1080x1920, 30fps)"},
    "youtube_16x9": {"width": 1920, "height": 1080, "fps": 30, "label": "Horizontal YouTube / Demo (1920x1080, 30fps)"},
    "square_1x1": {"width": 1080, "height": 1080, "fps": 30, "label": "Square Feed / LinkedIn / IG (1080x1080, 30fps)"},
    "gif_loop": {"width": 480, "height": 854, "fps": 15, "label": "Compact Animated GIF Loop (480x854, 15fps)"},
}

VISUAL_ENGINES: dict[str, str] = {
    "programmatic_card": "Zero-AI Pillow kinetic cards, metric callouts, depth bars & code frames (ideal for coding demos & instant previews)",
    "ken_burns_image": "Animate existing PNG/JPG frames with smooth ffmpeg zoompan curves",
    "gemini_image": "Generate 9:16/16:9 visuals via Google Gemini API (requires GEMINI_API_KEY + optional [ai])",
    "gemini_video": "Image-to-Video / Text-to-Video via gemini-omni-1.2-flash (requires GEMINI_API_KEY)",
    "manim_animation": "Programmatic 2D math/architecture/diagram animations in Python (requires optional [anim] manim)",
    "remotion_react": "Programmatic HTML/CSS/React motion graphics via Node/npx Remotion",
    "blender_3d": "3D motion graphics & camera animations via Blender headless / Cockpit Blender MCP",
    "screen_recording": "Frame real IDE/browser captures with rounded corners & gradient backdrop (strict zero-AI for coding demos)",
}

SUBTITLE_BACKENDS: dict[str, str] = {
    "auto": "Use faster-whisper if installed, else Groq Whisper if GROQ_API_KEY set, else deterministic script-align",
    "script-align": "Offline zero-cost alignment of episode.json script to exact audio duration (always available)",
    "faster-whisper": "Local offline word-level Whisper timestamps (install with `uv sync --extra ai`)",
    "groq": "Groq Cloud whisper-large-v3-turbo word timestamps (requires GROQ_API_KEY)",
}

SUBTITLE_STYLES: dict[str, str] = {
    "shorts_yellow_pop": "Bold uppercase white text with active yellow word pop & thick black outline (safe above Shorts/Reels UI)",
    "minimal_white": "Clean modern white captions with subtle shadow",
    "dev_terminal": "Monospace dark pill captions tuned for coding tutorials (coding demos)",
    "karaoke_box": "High-contrast dark background box with mint/amber active word highlight",
    "none": "Disable burned-in subtitles",
}

TRANSITIONS: list[str] = ["fade", "wipeleft", "slideup", "smoothleft", "circleopen", "cut"]
MOTIONS: list[str] = ["zoom_in_slow", "zoom_out_slow", "pan_left", "pan_right", "static"]
TTS_ENGINES: dict[str, str] = {
    "edge_tts": "Free neural voices via edge-tts (ES: es-MX-JorgeNeural / es-ES-AlvaroNeural, EN: en-US-AndrewNeural)",
    "recorded_wav": "Use existing human-recorded voice_es.wav / voice_en.wav",
    "gemini_tts": "Gemini API TTS (requires GEMINI_API_KEY)",
    "silent": "Generate clean silent audio track matching scene durations (for music-only or dry tests)",
}
AUDIO_MODES: list[str] = ["ducking", "mix", "voice_only", "silent"]
QUALITY_PRESETS: dict[str, dict] = {
    "draft": {"crf": 24, "preset": "veryfast", "label": "Fast draft preview (CRF 24)"},
    "standard": {"crf": 18, "preset": "medium", "label": "Production Shorts/YouTube (CRF 18, yuv420p)"},
    "high": {"crf": 15, "preset": "slow", "label": "Archival master quality (CRF 15)"},
}
QUICK_EDITS: dict[str, str] = {
    "trim": "Cut a video between --start and --end seconds",
    "concat": "Join multiple MP4/MOV clips into one normalized MP4",
    "speed": "Speed up or slow down video+audio (--factor 0.5..4.0)",
    "resize": "Convert/crop/pad any video to a target --preset (9:16, 16:9, 1:1)",
    "burn-subs": "Burn an .ass or .srt subtitle file onto any video",
    "to-gif": "Export a palette-optimized animated GIF from any video",
    "extract-audio": "Extract 48kHz mono WAV narration from a video",
}
DIALOGUE_EDITS: dict[str, str] = {
    "silence_cut": "Remove silent pauses via auto-editor (with DaVinci Resolve/Premiere/Shotcut XML export) or FFmpeg fallback",
    "dialogue_cut": "Word-level transcript cut -> non-destructive .edl.json removing silences, fillers (eh/um/este), and duplicate retakes",
    "preview_cut": "Render instant ~3s splice preview around a single cut boundary from .edl.json without re-encoding full video",
}


def find_ffmpeg_binary(name: str) -> str | None:
    """Locate ffmpeg or ffprobe on PATH or in WinGet's Gyan.FFmpeg package dir."""
    direct = shutil.which(name)
    if direct:
        return direct
    local_app = os.environ.get("LOCALAPPDATA", "")
    if local_app:
        patterns = [
            os.path.join(local_app, "Microsoft", "WinGet", "Packages", "Gyan.FFmpeg*", "**", f"{name}.exe"),
            os.path.join(local_app, "Microsoft", "WinGet", "Links", f"{name}.exe"),
        ]
        for pat in patterns:
            matches = glob.glob(pat, recursive=True)
            if matches:
                return matches[0]
    return None


def probe_media(media_path: str | Path) -> dict:
    ffprobe = find_ffmpeg_binary("ffprobe")
    if not ffprobe:
        raise RuntimeError("ffprobe not found; install Gyan.FFmpeg first.")
    cmd = [
        ffprobe,
        "-v", "error",
        "-print_format", "json",
        "-show_format",
        "-show_streams",
        str(media_path),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True, check=True)
    raw = json.loads(proc.stdout)
    v_stream = next((s for s in raw.get("streams", []) if s.get("codec_type") == "video"), None)
    a_stream = next((s for s in raw.get("streams", []) if s.get("codec_type") == "audio"), None)
    fmt = raw.get("format", {})
    fps = None
    if v_stream and v_stream.get("avg_frame_rate"):
        num, _, den = v_stream["avg_frame_rate"].partition("/")
        try:
            fps = round(float(num) / float(den or 1), 2)
        except (ValueError, ZeroDivisionError):
            fps = None
    return {
        "path": str(media_path),
        "width": v_stream.get("width") if v_stream else None,
        "height": v_stream.get("height") if v_stream else None,
        "fps": fps,
        "video_codec": v_stream.get("codec_name") if v_stream else None,
        "pix_fmt": v_stream.get("pix_fmt") if v_stream else None,
        "audio_codec": a_stream.get("codec_name") if a_stream else None,
        "duration_sec": round(float(fmt.get("duration", 0.0)), 2),
        "size_bytes": int(fmt.get("size", 0)),
    }


def has_py_pkg(module_name: str) -> bool:
    try:
        return importlib.util.find_spec(module_name) is not None
    except (ModuleNotFoundError, ValueError):
        return False


def check_env() -> dict:
    ffmpeg = find_ffmpeg_binary("ffmpeg")
    ffprobe = find_ffmpeg_binary("ffprobe")
    return {
        "binaries": {
            "ffmpeg": ffmpeg or "MISSING",
            "ffprobe": ffprobe or "MISSING",
            "uv": shutil.which("uv") or "MISSING",
            "node": shutil.which("node") or "MISSING",
            "blender": shutil.which("blender") or "MISSING",
            "yt-dlp": shutil.which("yt-dlp") or "MISSING",
            "auto-editor": shutil.which("auto-editor") or "MISSING",
        },
        "python_packages": {
            "pillow": has_py_pkg("PIL"),
            "edge_tts": has_py_pkg("edge_tts"),
            "httpx": has_py_pkg("httpx"),
            "google_genai": has_py_pkg("google.genai"),
            "faster_whisper": has_py_pkg("faster_whisper"),
            "manim": has_py_pkg("manim"),
        },
        "env_keys": {
            "GEMINI_API_KEY": bool(os.environ.get("GEMINI_API_KEY")),
            "GROQ_API_KEY": bool(os.environ.get("GROQ_API_KEY")),
        },
        "ready_for_offline_render": bool(ffmpeg and ffprobe and has_py_pkg("PIL")),
    }


def list_options() -> dict:
    return {
        "presets": PRESETS,
        "visual_engines": VISUAL_ENGINES,
        "subtitle_backends": SUBTITLE_BACKENDS,
        "subtitle_styles": SUBTITLE_STYLES,
        "transitions": TRANSITIONS,
        "motions": MOTIONS,
        "tts_engines": TTS_ENGINES,
        "audio_modes": AUDIO_MODES,
        "quality_presets": QUALITY_PRESETS,
        "quick_edits": QUICK_EDITS,
        "dialogue_edits": DIALOGUE_EDITS,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Cockpit Media Studio capability checker & selectable option catalog")
    parser.add_argument("--check-env", action="store_true", help="Inspect binaries, Python packages, and API keys")
    parser.add_argument("--list-options", action="store_true", help="List all selectable presets, engines, styles, and quick edits")
    parser.add_argument("--probe", type=str, help="Run ffprobe on a media file and print normalized JSON")
    args = parser.parse_args()

    if args.probe:
        print(json.dumps(probe_media(args.probe), indent=2, ensure_ascii=False))
        return
    if args.list_options:
        print(json.dumps(list_options(), indent=2, ensure_ascii=False))
        return
    print(json.dumps(check_env(), indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
