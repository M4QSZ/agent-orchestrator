"""CLI del editor no destructivo de diálogo, corte de silencios y vista previa de empalmes.

Se ejecuta de forma aislada en el entorno virtual local usando `auto-editor`, FFmpeg y Whisper.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from dialogue_lib.preview import run_preview_cut, run_record_screen
from dialogue_lib.silence import run_silence_cut
from dialogue_lib.transcript import run_dialogue_cut

__all__ = [
    "run_silence_cut",
    "run_dialogue_cut",
    "run_preview_cut",
    "run_record_screen",
    "main",
]


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Non-destructive silence cut, dialogue EDL editor, and instant cut preview"
    )
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_sil = sub.add_parser("silence_cut")
    p_sil.add_argument("--input", type=Path, required=True)
    p_sil.add_argument("--output", type=Path)
    p_sil.add_argument("--margin", type=float, default=0.15)
    p_sil.add_argument("--threshold", type=float, default=0.04)
    p_sil.add_argument("--export", default="mp4", choices=["mp4", "resolve", "premiere", "shotcut"])

    p_dia = sub.add_parser("dialogue_cut")
    p_dia.add_argument("--input", type=Path)
    p_dia.add_argument("--edl", type=Path)
    p_dia.add_argument("--output", type=Path)
    p_dia.add_argument("--lang", default="es")
    p_dia.add_argument("--backend", default="auto", choices=["auto", "faster-whisper", "groq"])
    p_dia.add_argument("--max-silence", type=float, default=0.6)
    p_dia.add_argument("--pad", type=float, default=0.08)
    p_dia.add_argument("--keep-fillers", action="store_true")
    p_dia.add_argument("--keep-retakes", action="store_true")
    p_dia.add_argument("--plan-only", action="store_true")

    p_pre = sub.add_parser("preview_cut")
    p_pre.add_argument("--edl", type=Path)
    p_pre.add_argument("--cut-index", type=int, default=0)
    p_pre.add_argument("--input", type=Path)
    p_pre.add_argument("--at", type=float)
    p_pre.add_argument("--window", type=float, default=3.0)
    p_pre.add_argument("--output", type=Path)

    p_rec = sub.add_parser("record_screen")
    p_rec.add_argument("--output", type=Path)
    p_rec.add_argument("--duration", type=float, default=10.0)
    p_rec.add_argument("--fps", type=int, default=30)
    p_rec.add_argument("--window-title", type=str)
    p_rec.add_argument("--region", type=str)

    args = parser.parse_args()
    if args.cmd == "silence_cut":
        res = run_silence_cut(args.input, args.output, args.margin, args.threshold, args.export)
    elif args.cmd == "dialogue_cut":
        res = run_dialogue_cut(
            args.input,
            args.edl,
            args.output,
            lang=args.lang,
            backend=args.backend,
            max_silence=args.max_silence,
            pad=args.pad,
            remove_fillers=not args.keep_fillers,
            remove_retakes=not args.keep_retakes,
            render=not args.plan_only,
        )
    elif args.cmd == "record_screen":
        res = run_record_screen(args.output, args.duration, args.fps, args.window_title, args.region)
    else:
        res = run_preview_cut(args.edl, args.cut_index, args.input, args.at, args.window, args.output)
    print(json.dumps(res, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
