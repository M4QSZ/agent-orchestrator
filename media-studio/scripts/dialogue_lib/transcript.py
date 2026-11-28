"""Corte de diálogo por transcripción palabra a palabra (muletillas, retakes y EDL JSON)."""
from __future__ import annotations

import json
import os
import re
import tempfile
from pathlib import Path

from media_studio import has_py_pkg, probe_media
from transcribe_to_ass import transcribe_faster_whisper, transcribe_groq

from .ffmpeg_ops import extract_wav, render_segments_ffmpeg

FILLER_WORDS_ES = {"eh", "ehh", "ehhh", "em", "emm", "mmm", "mm", "amm", "am", "aaa", "este", "estee"}
FILLER_WORDS_EN = {"um", "umm", "uh", "uhh", "uhhh", "erm", "hmm", "hm"}
ALL_FILLERS = FILLER_WORDS_ES | FILLER_WORDS_EN


def _norm_tok(word: str) -> str:
    return re.sub(r"[^\wáéíóúüñ]+", "", word.lower())


def flag_fillers_and_retakes(
    words: list[dict],
    remove_fillers: bool = True,
    remove_retakes: bool = True,
) -> list[dict]:
    """Marca muletillas (eh/um/uh/este) y tomas repetidas conservando siempre la última limpia."""
    annotated: list[dict] = []
    for idx, w in enumerate(words):
        annotated.append({
            "id": idx,
            "start": round(float(w["start"]), 3),
            "end": round(float(w["end"]), 3),
            "word": str(w["word"]).strip(),
            "keep": True,
            "reason": "",
        })

    if remove_fillers:
        for item in annotated:
            if _norm_tok(item["word"]) in ALL_FILLERS:
                item["keep"] = False
                item["reason"] = "filler"

    if remove_retakes and len(annotated) >= 8:
        utterances: list[tuple[int, int]] = []
        u_start = 0
        for i in range(len(annotated)):
            gap_next = (annotated[i + 1]["start"] - annotated[i]["end"]) if i + 1 < len(annotated) else 9.9
            ends_sent = annotated[i]["word"].endswith((".", "!", "?"))
            if gap_next >= 0.45 or ends_sent or i + 1 == len(annotated):
                utterances.append((u_start, i + 1))
                u_start = i + 1

        for u_ix in range(len(utterances) - 1):
            a_s, a_e = utterances[u_ix]
            a_kept = [(k, _norm_tok(annotated[k]["word"])) for k in range(a_s, a_e) if annotated[k]["keep"]]
            if len(a_kept) < 3:
                continue
            a_end_t = annotated[a_e - 1]["end"]
            for next_ix in range(u_ix + 1, min(len(utterances), u_ix + 4)):
                b_s, b_e = utterances[next_ix]
                if annotated[b_s]["start"] - a_end_t > 25.0:
                    break
                b_toks = [_norm_tok(annotated[k]["word"]) for k in range(b_s, b_e) if annotated[k]["keep"]]
                if len(b_toks) < 3:
                    continue
                b_stem = b_toks[:3]
                match_pos = next(
                    (pos for pos in range(len(a_kept) - 2) if [t for _, t in a_kept[pos : pos + 3]] == b_stem),
                    None,
                )
                if match_pos is not None:
                    cut_from_idx = a_kept[match_pos][0]
                    for k in range(cut_from_idx, a_e):
                        if annotated[k]["keep"]:
                            annotated[k]["keep"] = False
                            annotated[k]["reason"] = "retake"
                    break

    return annotated


def segments_from_edl(words: list[dict], max_silence: float, pad: float, total_dur: float) -> list[dict]:
    """Convierte palabras activas del EDL en rangos de tiempo fusionados."""
    kept_words = [w for w in words if w.get("keep", True)]
    if not kept_words:
        return []
    raw_segs: list[list[float]] = []
    for w in kept_words:
        s = max(0.0, float(w["start"]) - pad)
        e = min(total_dur, float(w["end"]) + pad)
        if not raw_segs:
            raw_segs.append([s, e])
        else:
            prev_e = raw_segs[-1][1]
            if s - prev_e <= max(0.05, max_silence - 2 * pad):
                raw_segs[-1][1] = max(prev_e, e)
            else:
                raw_segs.append([s, e])
    return [{"start": round(s, 3), "end": round(e, 3)} for s, e in raw_segs if e - s >= 0.06]


def run_dialogue_cut(
    input_path: Path | None,
    edl_path: Path | None,
    output_path: Path | None,
    lang: str = "es",
    backend: str = "auto",
    max_silence: float = 0.6,
    pad: float = 0.08,
    remove_fillers: bool = True,
    remove_retakes: bool = True,
    render: bool = True,
) -> dict:
    """Genera o aplica un EDL no destructivo eliminando silencios, muletillas y retakes."""
    if edl_path and edl_path.is_file() and input_path is None:
        edl = json.loads(edl_path.read_text(encoding="utf-8"))
        src = Path(edl["source"])
        total_dur = float(edl.get("duration_sec") or probe_media(src)["duration_sec"])
        words = edl.get("words", [])
        segments = segments_from_edl(words, max_silence, pad, total_dur)
        edl["segments"] = segments
        kept_sec = round(sum(s["end"] - s["start"] for s in segments), 2)
        edl["kept_duration_sec"] = kept_sec
        edl["removed_sec"] = round(max(0.0, total_dur - kept_sec), 2)
        edl_path.write_text(json.dumps(edl, indent=2, ensure_ascii=False), encoding="utf-8")
        out = output_path or src.with_name(f"{src.stem}_dialogue_cut.mp4")
        if render and segments:
            render_segments_ffmpeg(src, segments, out)
        return {
            "ok": True,
            "mode": "apply_edl",
            "edl": str(edl_path.resolve()),
            "output": str(out.resolve()) if render and segments else None,
            "segments": len(segments),
            "before_sec": round(total_dur, 2),
            "after_sec": kept_sec,
            "saved_sec": edl["removed_sec"],
        }

    if not input_path or not input_path.is_file():
        raise FileNotFoundError("Provide --input <video> or an existing --edl <edl.json>.")

    info = probe_media(input_path)
    total_dur = float(info["duration_sec"] or 0.0)
    chosen = backend
    if chosen == "auto":
        if has_py_pkg("faster_whisper"):
            chosen = "faster-whisper"
        elif os.environ.get("GROQ_API_KEY", "").strip():
            chosen = "groq"
        else:
            raise RuntimeError(
                "dialogue_cut needs word timestamps: set GROQ_API_KEY or install faster-whisper (`uv sync --extra ai`). For silence-only cuts with zero API/model, use `silence_cut`."
            )

    with tempfile.TemporaryDirectory(prefix="cockpit_dial_") as td:
        wav = Path(td) / "audio.wav"
        extract_wav(input_path, wav)
        if chosen == "faster-whisper":
            raw_words = transcribe_faster_whisper(wav, lang)
        else:
            raw_words = transcribe_groq(wav, lang)

    words = flag_fillers_and_retakes(raw_words, remove_fillers=remove_fillers, remove_retakes=remove_retakes)
    segments = segments_from_edl(words, max_silence, pad, total_dur)
    kept_sec = round(sum(s["end"] - s["start"] for s in segments), 2)
    edl_out = edl_path or input_path.with_suffix(".edl.json")
    edl_doc = {
        "source": str(input_path.resolve()),
        "lang": lang,
        "backend": chosen,
        "duration_sec": round(total_dur, 2),
        "kept_duration_sec": kept_sec,
        "removed_sec": round(max(0.0, total_dur - kept_sec), 2),
        "fillers_removed": sum(1 for w in words if w["reason"] == "filler"),
        "retake_words_removed": sum(1 for w in words if w["reason"] == "retake"),
        "segments": segments,
        "words": words,
    }
    edl_out.parent.mkdir(parents=True, exist_ok=True)
    edl_out.write_text(json.dumps(edl_doc, indent=2, ensure_ascii=False), encoding="utf-8")

    out = output_path or input_path.with_name(f"{input_path.stem}_dialogue_cut.mp4")
    if render and segments:
        render_segments_ffmpeg(input_path, segments, out)

    return {
        "ok": True,
        "mode": "transcribe_and_cut",
        "backend": chosen,
        "edl": str(edl_out.resolve()),
        "output": str(out.resolve()) if render and segments else None,
        "words_total": len(words),
        "fillers_removed": edl_doc["fillers_removed"],
        "retake_words_removed": edl_doc["retake_words_removed"],
        "segments": len(segments),
        "before_sec": edl_doc["duration_sec"],
        "after_sec": kept_sec,
        "saved_sec": edl_doc["removed_sec"],
    }
