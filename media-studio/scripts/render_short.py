"""Deterministic multi-format FFmpeg video compositor & quick video editor for Cockpit Media Studio.

Supports:
1. Full episode rendering (`--episode episode.json`) with selectable:
   - `--preset shorts_9x16|youtube_16x9|square_1x1|gif_loop`
   - `--transition fade|wipeleft|slideup|smoothleft|circleopen|cut`
   - `--audio-mode ducking|mix|voice_only|silent`
   - `--subtitles auto|none|<file.ass>`
   - `--quality draft|standard|high`
2. Standalone quick edits (`--quick trim|concat|speed|resize|burn-subs|to-gif|extract-audio`)
   for editing any existing video file without an episode.json.
"""
from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from media_studio import PRESETS, QUALITY_PRESETS, TRANSITIONS, find_ffmpeg_binary, probe_media


def run_ffmpeg(args: list[str]) -> None:
    ffmpeg = find_ffmpeg_binary("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg not found; install Gyan.FFmpeg first.")
    proc = subprocess.run([ffmpeg, "-y", *args], capture_output=True, text=True)
    if proc.returncode != 0:
        tail = "\n".join(proc.stderr.strip().splitlines()[-12:])
        raise RuntimeError(f"ffmpeg failed (exit {proc.returncode}):\n{tail}")


def escape_ass_filter_path(ass_path: Path) -> str:
    """Escapes Windows paths like `C:\\foo\\bar.ass` for ffmpeg's `ass=` filter."""
    posix = ass_path.resolve().as_posix()
    return posix.replace(":", "\\:").replace("'", "\\'")


def zoompan_filter(motion: str, frames: int, w: int, h: int, fps: int) -> str:
    base_scale = f"scale={w * 2}:{h * 2}:force_original_aspect_ratio=increase,crop={w * 2}:{h * 2}"
    if motion == "zoom_out_slow":
        zp = f"zoompan=z='max(1.0,1.18-0.18*on/{frames})':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d={frames}:s={w}x{h}:fps={fps}"
    elif motion == "pan_left":
        zp = f"zoompan=z='1.12':x='(iw-iw/zoom)*(1-on/{frames})':y='ih/2-(ih/zoom/2)':d={frames}:s={w}x{h}:fps={fps}"
    elif motion == "pan_right":
        zp = f"zoompan=z='1.12':x='(iw-iw/zoom)*(on/{frames})':y='ih/2-(ih/zoom/2)':d={frames}:s={w}x{h}:fps={fps}"
    elif motion == "static":
        zp = f"scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},fps={fps}"
        return f"{zp},setsar=1"
    else:  # zoom_in_slow default
        zp = f"zoompan=z='min(1.18,1.0+0.18*on/{frames})':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d={frames}:s={w}x{h}:fps={fps}"
    return f"{base_scale},{zp},setsar=1"


def render_episode(args: argparse.Namespace) -> dict:
    ep_path: Path = args.episode.resolve()
    ep_dir = ep_path.parent
    episode = json.loads(ep_path.read_text(encoding="utf-8"))
    preset = PRESETS[args.preset]
    qual = QUALITY_PRESETS[args.quality]
    w, h, fps = preset["width"], preset["height"], preset["fps"]
    scenes_dir = ep_dir / "scenes"
    scenes = episode.get("scenes", [])
    if not scenes:
        raise RuntimeError("episode.json has no scenes.")

    lang_block = episode.get("languages", {}).get(args.lang, {})
    voice_rel = lang_block.get("voice_file")
    voice_path = (ep_dir / voice_rel) if voice_rel else None
    if voice_path and not voice_path.is_file():
        voice_path = None

    music_cfg = episode.get("music") or {}
    music_rel = music_cfg.get("track")
    music_path = (ep_dir / music_rel) if music_rel else None
    if music_path and not music_path.is_file():
        music_path = None
    music_db = float(music_cfg.get("volume_db", -18))

    out_dir = ep_dir / "out"
    out_dir.mkdir(parents=True, exist_ok=True)
    ext = "gif" if args.preset == "gif_loop" else "mp4"
    out_path = args.output or (out_dir / f"final_{args.lang}_{args.preset}.{ext}")

    with tempfile.TemporaryDirectory(prefix="cockpit_render_") as tmp:
        tmp_dir = Path(tmp)
        clip_paths: list[tuple[Path, float]] = []
        tdur = max(0.05, min(0.5, float(args.transition_dur)))
        raw_durs = [max(0.8, float(sc.get("duration_sec", 3.5))) for sc in scenes]
        if args.fit_audio and voice_path:
            voice_dur = probe_media(voice_path)["duration_sec"]
            target_total = voice_dur + 0.35 + (tdur * max(0, len(scenes) - 1) if args.transition != "cut" else 0.0)
            sum_raw = sum(raw_durs) or 1.0
            if voice_dur > 0.5 and abs(sum_raw - target_total) > 0.4:
                scale_factor = target_total / sum_raw
                raw_durs = [max(1.2, round(d * scale_factor, 2)) for d in raw_durs]

        # 1. Normalize every scene (PNG -> zoompan MP4, or MP4 -> scaled/cropped MP4).
        for sc, dur in zip(scenes, raw_durs):
            idx = int(sc.get("index", 1))
            motion = sc.get("motion", "zoom_in_slow")
            mp4_src = scenes_dir / f"scene_{idx:02d}.mp4"
            png_src = scenes_dir / f"scene_{idx:02d}.png"
            clip_out = tmp_dir / f"clip_{idx:02d}.mp4"

            if mp4_src.is_file():
                vf = f"scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},fps={fps},setsar=1"
                run_ffmpeg([
                    "-i", str(mp4_src), "-t", f"{dur:.3f}",
                    "-vf", vf, "-an",
                    "-c:v", "libx264", "-preset", "veryfast", "-crf", "16", "-pix_fmt", "yuv420p",
                    str(clip_out),
                ])
            elif png_src.is_file():
                frames = max(1, int(round(dur * fps)))
                vf = zoompan_filter(motion, frames, w, h, fps)
                run_ffmpeg([
                    "-loop", "1", "-i", str(png_src), "-t", f"{dur:.3f}",
                    "-vf", vf, "-an",
                    "-c:v", "libx264", "-preset", "veryfast", "-crf", "16", "-pix_fmt", "yuv420p",
                    str(clip_out),
                ])
            else:
                raise RuntimeError(f"Missing scene_{idx:02d}.png or scene_{idx:02d}.mp4 in {scenes_dir}")
            clip_paths.append((clip_out, dur))

        # 2. Stitch clips with selectable xfade transitions or hard cuts.
        stitched_v = tmp_dir / "video_stitched.mp4"
        if len(clip_paths) == 1:
            stitched_v = clip_paths[0][0]
            total_video_dur = clip_paths[0][1]
        elif args.transition == "cut":
            concat_file = tmp_dir / "concat.txt"
            concat_file.write_text(
                "\n".join(f"file '{p.resolve().as_posix()}'" for p, _ in clip_paths) + "\n",
                encoding="utf-8",
            )
            run_ffmpeg(["-f", "concat", "-safe", "0", "-i", str(concat_file), "-c", "copy", str(stitched_v)])
            total_video_dur = sum(d for _, d in clip_paths)
        else:
            inputs = []
            for p, _ in clip_paths:
                inputs.extend(["-i", str(p)])
            fc_parts = []
            offset = clip_paths[0][1] - tdur
            prev = "[0:v]"
            for i in range(1, len(clip_paths)):
                nxt = f"[{i}:v]"
                out_lbl = f"[v{i}]"
                fc_parts.append(f"{prev}{nxt}xfade=transition={args.transition}:duration={tdur:.3f}:offset={max(0.1, offset):.3f}{out_lbl}")
                prev = out_lbl
                if i < len(clip_paths) - 1:
                    offset += clip_paths[i][1] - tdur
            total_video_dur = sum(d for _, d in clip_paths) - tdur * (len(clip_paths) - 1)
            run_ffmpeg([
                *inputs,
                "-filter_complex", ";".join(fc_parts),
                "-map", prev,
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "16", "-pix_fmt", "yuv420p",
                str(stitched_v),
            ])

        # 3. Burn-in ASS subtitles if selected.
        sub_path: Path | None = None
        if args.subtitles == "auto":
            cand = ep_dir / f"subtitles_{args.lang}.ass"
            if cand.is_file():
                sub_path = cand
        elif args.subtitles != "none":
            cand = Path(args.subtitles)
            if cand.is_file():
                sub_path = cand

        vf_final = f"ass='{escape_ass_filter_path(sub_path)}'" if sub_path else None

        # 4. GIF export shortcut.
        if args.preset == "gif_loop":
            gif_vf = f"{vf_final + ',' if vf_final else ''}fps={fps},scale={w}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
            run_ffmpeg(["-i", str(stitched_v), "-vf", gif_vf, str(out_path)])
            return {"ok": True, "preset": args.preset, "probe": probe_media(out_path)}

        # 5. Audio mixing / sidechain ducking + final H.264/AAC export.
        audio_mode = args.audio_mode
        if audio_mode == "ducking" and voice_path and music_path:
            fc = (
                f"[1:a]aresample=48000,asplit=2[v_out][v_sc];"
                f"[2:a]aloop=loop=-1:size=2e+09,aresample=48000,volume={music_db}dB[m_raw];"
                f"[m_raw][v_sc]sidechaincompress=threshold=0.04:ratio=6:attack=25:release=250[m_duck];"
                f"[v_out][m_duck]amix=inputs=2:duration=first:dropout_transition=2[a_mix]"
            )
            cmd = ["-i", str(stitched_v), "-i", str(voice_path), "-i", str(music_path), "-filter_complex", fc, "-map", "0:v:0", "-map", "[a_mix]"]
        elif audio_mode in ("ducking", "mix", "voice_only") and voice_path:
            cmd = ["-i", str(stitched_v), "-i", str(voice_path), "-map", "0:v:0", "-map", "1:a:0"]
        elif audio_mode in ("ducking", "mix") and music_path:
            cmd = ["-i", str(stitched_v), "-stream_loop", "-1", "-i", str(music_path), "-map", "0:v:0", "-map", "1:a:0", "-af", f"volume={music_db}dB"]
        else:
            cmd = [
                "-i", str(stitched_v),
                "-f", "lavfi", "-t", f"{total_video_dur:.3f}", "-i", "anullsrc=r=48000:cl=stereo",
                "-map", "0:v:0", "-map", "1:a:0",
            ]

        if vf_final:
            cmd.extend(["-vf", vf_final])
        cmd.extend([
            "-shortest",
            "-c:v", "libx264", "-preset", qual["preset"], "-crf", str(qual["crf"]), "-pix_fmt", "yuv420p",
            "-movflags", "+faststart",
            "-c:a", "aac", "-b:a", "192k", "-ar", "48000",
            str(out_path),
        ])
        run_ffmpeg(cmd)

    return {
        "ok": True,
        "preset": args.preset,
        "transition": args.transition,
        "audio_mode": args.audio_mode,
        "quality": args.quality,
        "subtitles": str(sub_path) if sub_path else "none",
        "probe": probe_media(out_path),
    }


def run_quick_edit(args: argparse.Namespace) -> dict:
    op = args.quick
    if not args.output:
        raise RuntimeError("--output is required for --quick operations.")
    out = args.output.resolve()
    out.parent.mkdir(parents=True, exist_ok=True)
    qual = QUALITY_PRESETS[args.quality]

    if op == "trim":
        cmd = ["-i", str(args.input)]
        if args.start is not None:
            cmd.extend(["-ss", str(args.start)])
        if args.end is not None:
            cmd.extend(["-to", str(args.end)])
        cmd.extend(["-c:v", "libx264", "-crf", str(qual["crf"]), "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", str(out)])
        run_ffmpeg(cmd)
    elif op == "concat":
        if not args.inputs or len(args.inputs) < 2:
            raise RuntimeError("--inputs requires >=2 files for concat.")
        with tempfile.TemporaryDirectory(prefix="cockpit_cat_") as tmp:
            lst = Path(tmp) / "list.txt"
            lst.write_text("\n".join(f"file '{Path(p).resolve().as_posix()}'" for p in args.inputs) + "\n", encoding="utf-8")
            run_ffmpeg(["-f", "concat", "-safe", "0", "-i", str(lst), "-c:v", "libx264", "-crf", str(qual["crf"]), "-pix_fmt", "yuv420p", "-c:a", "aac", str(out)])
    elif op == "speed":
        f = max(0.5, min(4.0, float(args.factor or 1.25)))
        v_pts = f"setpts={1.0 / f:.4f}*PTS"
        a_tempo = f"atempo={f:.4f}" if f <= 2.0 else f"atempo=2.0,atempo={f / 2.0:.4f}"
        run_ffmpeg(["-i", str(args.input), "-vf", v_pts, "-af", a_tempo, "-c:v", "libx264", "-crf", str(qual["crf"]), "-pix_fmt", "yuv420p", "-c:a", "aac", str(out)])
    elif op == "resize":
        p = PRESETS[args.preset]
        vf = f"scale={p['width']}:{p['height']}:force_original_aspect_ratio=increase,crop={p['width']}:{p['height']},fps={p['fps']},setsar=1"
        run_ffmpeg(["-i", str(args.input), "-vf", vf, "-c:v", "libx264", "-crf", str(qual["crf"]), "-pix_fmt", "yuv420p", "-c:a", "aac", str(out)])
    elif op == "burn-subs":
        if not args.subtitles or args.subtitles in ("auto", "none"):
            raise RuntimeError("Pass --subtitles <file.ass|srt> for burn-subs.")
        sub_p = Path(args.subtitles)
        flt = f"ass='{escape_ass_filter_path(sub_p)}'" if sub_p.suffix.lower() == ".ass" else f"subtitles='{escape_ass_filter_path(sub_p)}'"
        run_ffmpeg(["-i", str(args.input), "-vf", flt, "-c:v", "libx264", "-crf", str(qual["crf"]), "-pix_fmt", "yuv420p", "-c:a", "copy", str(out)])
    elif op == "to-gif":
        p = PRESETS["gif_loop"]
        vf = f"fps={p['fps']},scale={p['width']}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
        run_ffmpeg(["-i", str(args.input), "-vf", vf, str(out)])
    elif op == "extract-audio":
        run_ffmpeg(["-i", str(args.input), "-vn", "-ar", "48000", "-ac", "1", "-c:a", "pcm_s16le", str(out)])
    else:
        raise RuntimeError(f"Unsupported quick edit: {op}")

    return {"ok": True, "quick": op, "probe": probe_media(out)}


def main() -> None:
    parser = argparse.ArgumentParser(description="Render episode.json or run standalone quick video edits")
    parser.add_argument("--episode", type=Path, help="Path to episode.json")
    parser.add_argument("--lang", default="es")
    parser.add_argument("--preset", default="shorts_9x16", choices=list(PRESETS.keys()))
    parser.add_argument("--transition", default="fade", choices=TRANSITIONS)
    parser.add_argument("--transition-dur", type=float, default=0.18)
    parser.add_argument("--audio-mode", default="ducking", choices=["ducking", "mix", "voice_only", "silent"])
    parser.add_argument("--subtitles", default="auto", help="auto | none | path/to/file.ass")
    parser.add_argument("--quality", default="standard", choices=list(QUALITY_PRESETS.keys()))
    parser.add_argument("--fit-audio", action=argparse.BooleanOptionalAction, default=True, help="Auto-scale scene durations to match narration audio length")
    parser.add_argument("--output", type=Path, help="Optional output path")
    # Quick edit standalone flags
    parser.add_argument("--quick", choices=["trim", "concat", "speed", "resize", "burn-subs", "to-gif", "extract-audio"])
    parser.add_argument("--input", type=Path, help="Input media file for --quick")
    parser.add_argument("--inputs", nargs="+", help="Multiple inputs for --quick concat")
    parser.add_argument("--start", type=float, help="Start seconds for trim")
    parser.add_argument("--end", type=float, help="End seconds for trim")
    parser.add_argument("--factor", type=float, help="Speed multiplier for --quick speed")
    args = parser.parse_args()

    result = run_quick_edit(args) if args.quick else render_episode(args)
    print(json.dumps(result, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
