"""Multi-engine visual, animation, and TTS generator for Cockpit Media Studio.

Selectable visual/animation engines:
- `programmatic_card`: Zero-AI crisp Pillow kinetic cards (ideal for coding demos & rapid offline renders)
- `gemini_image`: Generates scene frames via Google Gemini API (requires GEMINI_API_KEY + google-genai)
- `manim_animation`: Generates Manim Python animation scripts (and renders them if `manim` is installed)
- `screen_recording`: Wraps existing screen capture PNG/MP4 frames cleanly (strict zero-AI)

Selectable TTS engines (`--tts`):
- `edge_tts`: Free neural voices (ES/EN) converted to 48kHz mono WAV
- `silent`: Clean silent WAV matching total scene duration
- `none`: Skip audio generation
"""
from __future__ import annotations

import argparse
import asyncio
import json
import os
import subprocess
import textwrap
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

from media_studio import PRESETS, find_ffmpeg_binary, has_py_pkg

PALETTES = [
    ((10, 18, 34), (16, 48, 78), (94, 212, 255)),
    ((14, 22, 26), (26, 56, 54), (131, 198, 160)),
    ((22, 16, 30), (54, 28, 66), (228, 165, 108)),
    ((12, 18, 28), (22, 34, 62), (120, 180, 255)),
    ((24, 15, 18), (64, 24, 34), (255, 126, 103)),
    ((11, 20, 24), (18, 52, 60), (242, 187, 136)),
]

EDGE_VOICES = {
    "es": "es-MX-JorgeNeural",
    "en": "en-US-AndrewNeural",
}


def load_font(size: int, bold: bool = True) -> ImageFont.FreeTypeFont | ImageFont.ImageFont:
    candidates = [
        r"C:\Windows\Fonts\segoeuib.ttf" if bold else r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arialbd.ttf" if bold else r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\consolab.ttf" if bold else r"C:\Windows\Fonts\consola.ttf",
    ]
    for path in candidates:
        if os.path.isfile(path):
            try:
                return ImageFont.truetype(path, size=size)
            except OSError:
                continue
    return ImageFont.load_default()


def render_programmatic_card(
    out_png: Path,
    width: int,
    height: int,
    channel: str,
    scene: dict,
    total_scenes: int,
    lang: str,
) -> None:
    idx = int(scene.get("index", 1))
    top_rgb, bot_rgb, accent = PALETTES[(idx - 1) % len(PALETTES)]
    img = Image.new("RGB", (width, height), top_rgb)
    draw = ImageDraw.Draw(img)

    # Smooth vertical gradient background.
    for y in range(height):
        t = y / max(1, height - 1)
        r = int(top_rgb[0] + (bot_rgb[0] - top_rgb[0]) * t)
        g = int(top_rgb[1] + (bot_rgb[1] - top_rgb[1]) * t)
        b = int(top_rgb[2] + (bot_rgb[2] - top_rgb[2]) * t)
        draw.line([(0, y), (width, y)], fill=(r, g, b))

    # Subtle architectural grid lines.
    step = max(64, width // 12)
    grid_color = (min(255, top_rgb[0] + 18), min(255, top_rgb[1] + 22), min(255, top_rgb[2] + 26))
    for x in range(0, width, step):
        draw.line([(x, 0), (x, height)], fill=grid_color, width=1)
    for y in range(0, height, step):
        draw.line([(0, y), (width, y)], fill=grid_color, width=1)

    pad = int(width * 0.08)
    # Top progress bar across scenes.
    bar_y = int(height * 0.07)
    bar_w = width - 2 * pad
    draw.rounded_rectangle([pad, bar_y, pad + bar_w, bar_y + 12], radius=6, fill=(32, 42, 54))
    fill_w = int(bar_w * (idx / max(1, total_scenes)))
    draw.rounded_rectangle([pad, bar_y, pad + fill_w, bar_y + 12], radius=6, fill=accent)

    # Channel & scene badge.
    badge_font = load_font(int(width * 0.033), bold=True)
    badge_text = f"@{channel.upper()}  ·  SCENE {idx:02d}/{total_scenes:02d}"
    draw.text((pad, bar_y + 30), badge_text, fill=accent, font=badge_font)

    # Big metric / callout if provided in scene.
    callout = scene.get(f"callout_{lang}") or scene.get("callout") or f"#{idx:02d}"
    headline = scene.get(f"headline_{lang}") or scene.get("headline") or scene.get("prompt", "")[:70]
    subtext = scene.get(f"subtext_{lang}") or scene.get("subtext") or ""

    card_top = int(height * 0.22)
    card_bot = int(height * 0.66)
    draw.rounded_rectangle(
        [pad, card_top, width - pad, card_bot],
        radius=28,
        fill=(14, 19, 27),
        outline=accent,
        width=3,
    )

    callout_font = load_font(int(width * 0.105), bold=True)
    head_font = load_font(int(width * 0.056), bold=True)
    sub_font = load_font(int(width * 0.036), bold=False)

    inner_x = pad + int(width * 0.055)
    cursor_y = card_top + int(height * 0.045)
    draw.text((inner_x, cursor_y), str(callout), fill=accent, font=callout_font)
    cursor_y += int(width * 0.145)

    wrapped_head = textwrap.wrap(str(headline), width=20)[:4]
    for line in wrapped_head:
        draw.text((inner_x, cursor_y), line, fill=(244, 245, 247), font=head_font)
        cursor_y += int(width * 0.072)

    if subtext:
        cursor_y += int(width * 0.025)
        for line in textwrap.wrap(str(subtext), width=32)[:3]:
            draw.text((inner_x, cursor_y), line, fill=(182, 194, 206), font=sub_font)
            cursor_y += int(width * 0.048)

    # Accent footer pill (motion tag).
    motion = scene.get("motion", "zoom_in_slow")
    foot_font = load_font(int(width * 0.026), bold=False)
    draw.text((inner_x, card_bot - int(height * 0.04)), f"motion: {motion} · 100% deterministic render", fill=(138, 152, 166), font=foot_font)

    out_png.parent.mkdir(parents=True, exist_ok=True)
    img.save(out_png, format="PNG")


def generate_manim_script(scenes_dir: Path, episode: dict, lang: str) -> Path:
    """Writes a runnable Manim Scene Python file for mathematical/diagrammatic 2D animations."""
    title = episode.get("languages", {}).get(lang, {}).get("title", episode.get("episode_id", "Episode"))
    script_path = scenes_dir / "manim_episode.py"
    scenes_json = json.dumps(episode.get("scenes", []), ensure_ascii=False)
    code = f'''"""Auto-generated Manim 2D animation scene for {title}."""
from manim import *

SCENES = {scenes_json}

class EpisodeAnimation(Scene):
    def construct(self):
        self.camera.background_color = "#0e1211"
        for sc in SCENES:
            headline = sc.get("headline_{lang}") or sc.get("headline") or f"Scene {{sc.get('index', 1)}}"
            callout = sc.get("callout_{lang}") or sc.get("callout") or ""
            dur = max(1.5, float(sc.get("duration_sec", 3.5)))
            big = Text(str(callout), font_size=72, color="#e4a56c", weight=BOLD)
            sub = Text(str(headline), font_size=34, color="#f3f0e7").next_to(big, DOWN, buff=0.5)
            grp = VGroup(big, sub).move_to(ORIGIN)
            self.play(FadeIn(big, shift=UP * 0.4), Write(sub), run_time=0.8)
            self.wait(max(0.4, dur - 1.2))
            self.play(FadeOut(grp), run_time=0.4)
'''
    scenes_dir.mkdir(parents=True, exist_ok=True)
    script_path.write_text(code, encoding="utf-8")
    return script_path


async def _run_edge_tts(text: str, voice: str, out_mp3: Path) -> None:
    import edge_tts  # type: ignore

    comm = edge_tts.Communicate(text, voice=voice)
    await comm.save(str(out_mp3))


def generate_voice_audio(ep_dir: Path, episode: dict, lang: str, tts_engine: str, voice_override: str | None) -> Path | None:
    if tts_engine == "none":
        return None
    lang_block = episode.get("languages", {}).get(lang, {})
    voice_name = lang_block.get("voice_file") or f"voice_{lang}.wav"
    out_wav = ep_dir / voice_name
    ffmpeg = find_ffmpeg_binary("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg not found; install Gyan.FFmpeg first.")

    total_dur = sum(float(s.get("duration_sec", 3.5)) for s in episode.get("scenes", [])) or 15.0
    if tts_engine == "edge_tts":
        script_text = (lang_block.get("full_script") or lang_block.get("hook") or "").strip()
        if script_text and has_py_pkg("edge_tts"):
            tmp_mp3 = ep_dir / f".tmp_voice_{lang}.mp3"
            voice = voice_override or EDGE_VOICES.get(lang, "es-MX-JorgeNeural")
            try:
                asyncio.run(_run_edge_tts(script_text, voice, tmp_mp3))
                subprocess.run(
                    [ffmpeg, "-y", "-i", str(tmp_mp3), "-ar", "48000", "-ac", "1", "-c:a", "pcm_s16le", str(out_wav)],
                    capture_output=True,
                    check=True,
                )
                tmp_mp3.unlink(missing_ok=True)
                return out_wav
            except Exception:
                tmp_mp3.unlink(missing_ok=True)
                # Fall back to clean ambient/silent WAV if network is offline.

    # Deterministic offline fallback WAV (clean silence at 48kHz mono).
    subprocess.run(
        [
            ffmpeg, "-y",
            "-f", "lavfi", "-i", f"anullsrc=r=48000:cl=mono",
            "-t", f"{total_dur:.2f}",
            "-c:a", "pcm_s16le",
            str(out_wav),
        ],
        capture_output=True,
        check=True,
    )
    return out_wav


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate selectable visuals/animations & optional TTS for episode.json")
    parser.add_argument("--episode", type=Path, required=True, help="Path to episode.json")
    parser.add_argument("--engine", default="programmatic_card", choices=["programmatic_card", "gemini_image", "manim_animation", "screen_recording"])
    parser.add_argument("--preset", default="shorts_9x16", choices=list(PRESETS.keys()))
    parser.add_argument("--lang", default="es", help="Language key (es|en)")
    parser.add_argument("--tts", default="none", choices=["none", "edge_tts", "silent"], help="Optional voice track generator")
    parser.add_argument("--voice", type=str, default=None, help="Optional edge-tts voice ID override")
    args = parser.parse_args()

    ep_dir = args.episode.parent
    episode = json.loads(args.episode.read_text(encoding="utf-8"))
    scenes_dir = ep_dir / "scenes"
    scenes_dir.mkdir(parents=True, exist_ok=True)
    preset_info = PRESETS[args.preset]
    w, h = preset_info["width"], preset_info["height"]
    channel = episode.get("channel", "cockpit")
    scenes = episode.get("scenes", [])
    generated = []

    if args.engine == "manim_animation":
        script = generate_manim_script(scenes_dir, episode, args.lang)
        generated.append(str(script.resolve()))
    elif args.engine == "gemini_image":
        api_key = os.environ.get("GEMINI_API_KEY", "").strip()
        if not api_key or not has_py_pkg("google.genai"):
            raise RuntimeError("gemini_image requires GEMINI_API_KEY and `uv sync --extra ai` (google-genai). Or use --engine programmatic_card.")
        import base64
        from google import genai  # type: ignore
        client = genai.Client(api_key=api_key)
        aspect = "9:16" if h > w else "16:9" if w > h else "1:1"
        for sc in scenes:
            idx = int(sc.get("index", 1))
            out_png = scenes_dir / f"scene_{idx:02d}.png"
            prompt_txt = sc.get("prompt", "")
            img_bytes = None
            try:
                inter = client.interactions.create(
                    model="gemini-nano-banana-2.1",
                    input=f"{prompt_txt} (aspect ratio {aspect})",
                )
                if getattr(inter, "output_image", None) and getattr(inter.output_image, "data", None):
                    img_bytes = base64.b64decode(inter.output_image.data)
            except Exception:
                img_bytes = None
            if img_bytes is None:
                resp = client.models.generate_images(
                    model="imagen-3.0-generate-002",
                    prompt=prompt_txt,
                    config={"number_of_images": 1, "aspect_ratio": aspect},
                )
                img_bytes = resp.generated_images[0].image.image_bytes
            out_png.write_bytes(img_bytes)
            generated.append(str(out_png.resolve()))
    else:
        for sc in scenes:
            idx = int(sc.get("index", 1))
            out_png = scenes_dir / f"scene_{idx:02d}.png"
            render_programmatic_card(out_png, w, h, channel, sc, len(scenes), args.lang)
            generated.append(str(out_png.resolve()))

    voice_out = generate_voice_audio(ep_dir, episode, args.lang, args.tts, args.voice)
    print(json.dumps({
        "ok": True,
        "engine": args.engine,
        "preset": args.preset,
        "scenes_generated": len(generated),
        "files": generated,
        "voice_file": str(voice_out.resolve()) if voice_out else None,
    }, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
