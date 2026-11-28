"""Generate dynamic word-highlighted .ass subtitles from audio or episode.json.

Selectable backends:
- `auto`: faster-whisper -> Groq Whisper -> script-align
- `faster-whisper`: local offline word timestamps
- `groq`: Groq Cloud whisper-large-v3-turbo (requires GROQ_API_KEY)
- `script-align`: deterministic zero-cost alignment using ffprobe audio duration + episode.json text
"""
from __future__ import annotations

import argparse
import json
import os
import re
from pathlib import Path

from media_studio import PRESETS, has_py_pkg, probe_media

STYLES_ASS: dict[str, dict[str, str | int]] = {
    "shorts_yellow_pop": {
        "font": "Segoe UI",
        "size": 76,
        "primary": "&H00FFFFFF",
        "highlight": "&H0000EAFF",
        "outline_color": "&H00000000",
        "back_color": "&H64000000",
        "border_style": 1,
        "outline": 6,
        "shadow": 2,
        "margin_v": 380,
        "uppercase": True,
    },
    "minimal_white": {
        "font": "Segoe UI",
        "size": 62,
        "primary": "&H00F5F5F5",
        "highlight": "&H0088E8B0",
        "outline_color": "&H00121212",
        "back_color": "&H40000000",
        "border_style": 1,
        "outline": 3,
        "shadow": 1,
        "margin_v": 340,
        "uppercase": False,
    },
    "dev_terminal": {
        "font": "Consolas",
        "size": 52,
        "primary": "&H00E8F2E8",
        "highlight": "&H006CA5E4",
        "outline_color": "&H00101413",
        "back_color": "&HD0141918",
        "border_style": 3,
        "outline": 12,
        "shadow": 0,
        "margin_v": 300,
        "uppercase": False,
    },
    "karaoke_box": {
        "font": "Segoe UI",
        "size": 68,
        "primary": "&H00FFFFFF",
        "highlight": "&H006CE4FF",
        "outline_color": "&H00111614",
        "back_color": "&HC0111614",
        "border_style": 3,
        "outline": 14,
        "shadow": 0,
        "margin_v": 370,
        "uppercase": True,
    },
}


def fmt_ass_time(sec: float) -> str:
    sec = max(0.0, sec)
    h = int(sec // 3600)
    m = int((sec % 3600) // 60)
    s = int(sec % 60)
    cs = int(round((sec - int(sec)) * 100))
    if cs >= 100:
        s += 1
        cs = 0
    return f"{h}:{m:02d}:{s:02d}.{cs:02d}"


def escape_ass(text: str) -> str:
    return text.replace("\\", "\\\\").replace("{", "\\{").replace("}", "\\}")


def align_script_words(script: str, total_duration: float) -> list[dict]:
    words = [w for w in re.split(r"\s+", script.strip()) if w]
    if not words:
        return []
    weights = [max(2, len(re.sub(r"[^\w]", "", w))) + (3 if w[-1:] in ".!?" else 1 if w[-1:] in ",;:" else 0) for w in words]
    total_w = sum(weights) or 1
    usable = max(0.5, total_duration - 0.3)
    cursor = 0.15
    out = []
    for word, wt in zip(words, weights):
        dur = usable * (wt / total_w)
        out.append({"word": word, "start": cursor, "end": cursor + dur})
        cursor += dur
    return out


def transcribe_faster_whisper(audio_path: Path, lang: str) -> list[dict]:
    from faster_whisper import WhisperModel  # type: ignore

    model = WhisperModel("small", device="auto", compute_type="int8")
    segments, _ = model.transcribe(str(audio_path), language=lang, word_timestamps=True)
    words = []
    for seg in segments:
        for w in getattr(seg, "words", []) or []:
            tok = (w.word or "").strip()
            if tok:
                words.append({"word": tok, "start": float(w.start), "end": float(w.end)})
    return words


def transcribe_groq(audio_path: Path, lang: str) -> list[dict]:
    import httpx

    api_key = os.environ.get("GROQ_API_KEY", "").strip()
    if not api_key:
        raise RuntimeError("GROQ_API_KEY is not set.")
    with open(audio_path, "rb") as fh:
        resp = httpx.post(
            "https://api.groq.com/openai/v1/audio/transcriptions",
            headers={"Authorization": f"Bearer {api_key}"},
            data={"model": "whisper-large-v3-turbo", "language": lang, "response_format": "verbose_json", "timestamp_granularities[]": "word"},
            files={"file": (audio_path.name, fh, "audio/wav")},
            timeout=90.0,
        )
    resp.raise_for_status()
    payload = resp.json()
    return [
        {"word": w["word"].strip(), "start": float(w["start"]), "end": float(w["end"])}
        for w in payload.get("words", [])
        if w.get("word", "").strip()
    ]


def build_ass(words: list[dict], style_name: str, width: int, height: int, words_per_block: int) -> str:
    st = STYLES_ASS.get(style_name, STYLES_ASS["shorts_yellow_pop"])
    scale = min(width, height) / 1080.0
    font_size = max(24, int(int(st["size"]) * scale))
    margin_v = int(int(st["margin_v"]) * (height / 1920.0))
    header = "\n".join([
        "[Script Info]",
        "ScriptType: v4.00+",
        f"PlayResX: {width}",
        f"PlayResY: {height}",
        "WrapStyle: 2",
        "ScaledBorderAndShadow: yes",
        "",
        "[V4+ Styles]",
        "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding",
        f"Style: Default,{st['font']},{font_size},{st['primary']},{st['highlight']},{st['outline_color']},{st['back_color']},-1,0,0,0,100,100,0,0,{st['border_style']},{st['outline']},{st['shadow']},2,60,60,{margin_v},1",
        "",
        "[Events]",
        "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text",
    ])
    lines = [header]
    hl = st["highlight"]
    pri = st["primary"]
    upper = bool(st["uppercase"])

    for i in range(0, len(words), max(1, words_per_block)):
        chunk = words[i : i + words_per_block]
        for active_idx, active_w in enumerate(chunk):
            rendered_tokens = []
            for j, tok in enumerate(chunk):
                txt = escape_ass(tok["word"].upper() if upper else tok["word"])
                if j == active_idx:
                    rendered_tokens.append(f"{{\\c{hl}&\\fscx108\\fscy108}}{txt}{{\\c{pri}&\\fscx100\\fscy100}}")
                else:
                    rendered_tokens.append(txt)
            start_t = fmt_ass_time(active_w["start"])
            end_t = fmt_ass_time(max(active_w["end"], active_w["start"] + 0.08))
            lines.append(f"Dialogue: 0,{start_t},{end_t},Default,,0,0,0,,{' '.join(rendered_tokens)}")
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Transcribe/align audio to dynamic word-highlighted .ass subtitles")
    parser.add_argument("--episode", type=Path, help="Path to episode.json")
    parser.add_argument("--audio", type=Path, help="Explicit audio path (overrides episode.json voice_file)")
    parser.add_argument("--text", type=str, help="Explicit script text (used by script-align)")
    parser.add_argument("--lang", default="es", help="Language key (es|en)")
    parser.add_argument("--backend", default="auto", choices=["auto", "script-align", "faster-whisper", "groq"])
    parser.add_argument("--style", default="shorts_yellow_pop", choices=list(STYLES_ASS.keys()))
    parser.add_argument("--preset", default="shorts_9x16", choices=list(PRESETS.keys()))
    parser.add_argument("--words-per-block", type=int, default=3)
    parser.add_argument("--output", type=Path, help="Output .ass path")
    args = parser.parse_args()

    ep_dir = args.episode.parent if args.episode else Path(".")
    ep_data = json.loads(args.episode.read_text(encoding="utf-8")) if args.episode else {}
    lang_block = ep_data.get("languages", {}).get(args.lang, {})

    audio_path = args.audio or (ep_dir / lang_block["voice_file"] if lang_block.get("voice_file") else None)
    script_text = args.text or lang_block.get("full_script") or lang_block.get("hook") or ""
    out_path = args.output or (ep_dir / f"subtitles_{args.lang}.ass")

    preset_info = PRESETS[args.preset]
    width, height = preset_info["width"], preset_info["height"]
    duration = sum(float(s.get("duration_sec", 3.5)) for s in ep_data.get("scenes", [])) or 15.0
    if audio_path and audio_path.is_file():
        duration = probe_media(audio_path)["duration_sec"] or duration

    backend = args.backend
    if backend == "auto":
        if audio_path and audio_path.is_file() and has_py_pkg("faster_whisper"):
            backend = "faster-whisper"
        elif audio_path and audio_path.is_file() and os.environ.get("GROQ_API_KEY"):
            backend = "groq"
        else:
            backend = "script-align"

    if backend == "faster-whisper" and audio_path and audio_path.is_file():
        words = transcribe_faster_whisper(audio_path, args.lang)
    elif backend == "groq" and audio_path and audio_path.is_file():
        words = transcribe_groq(audio_path, args.lang)
    else:
        words = align_script_words(script_text, duration)

    ass_content = build_ass(words, args.style, width, height, args.words_per_block)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(ass_content, encoding="utf-8")
    print(json.dumps({
        "ok": True,
        "backend": backend,
        "style": args.style,
        "words": len(words),
        "duration_sec": round(duration, 2),
        "output_ass": str(out_path.resolve()),
    }, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
