"""Orquestación de cascada S->D, detección multiplataforma de Blender y pulido headless."""

import glob
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

from .providers import dispatch_provider
from .ranking import PROVIDER_META, providers_for_min_tier


def default_hf_token() -> str | None:
    """Lee el token de Hugging Face desde variables de entorno o caché local."""
    tok = os.environ.get("HF_TOKEN") or os.environ.get("HUGGING_FACE_HUB_TOKEN")
    if tok and tok.strip():
        return tok.strip()
    for p in (
        Path.home() / ".cache" / "huggingface" / "token",
        Path.home() / ".huggingface" / "token",
    ):
        try:
            if p.is_file():
                val = p.read_text(encoding="utf-8").strip()
                if val:
                    return val
        except OSError:
            pass
    return None


def find_blender() -> str | None:
    """Localiza el binario de Blender en Windows, macOS y Linux."""
    local = Path.home() / ".local" / "bin" / "blender"
    if local.is_file():
        return str(local)
    found = shutil.which("blender")
    if found:
        return found
    if os.name == "nt":
        for pat in (
            r"C:\Program Files\Blender Foundation\Blender *\blender.exe",
            r"C:\Program Files\Blender Foundation\*\blender.exe",
        ):
            hits = sorted(glob.glob(pat), reverse=True)
            if hits:
                return hits[0]
    elif sys.platform == "darwin":
        mac_cand = Path("/Applications/Blender.app/Contents/MacOS/Blender")
        if mac_cand.is_file():
            return str(mac_cand)
    else:
        for linux_cand in ("/usr/bin/blender", "/usr/local/bin/blender", "/snap/bin/blender"):
            if os.path.isfile(linux_cand):
                return linux_cand
    return None


def convert_one(img_path: str, out_path: str, args, polish_script: Path) -> dict:
    """Convierte una imagen en GLB usando la cascada S->D y pulido opcional con Blender."""
    order = providers_for_min_tier(args.min_tier) if args.provider == "auto" else [args.provider]
    raw_glb = None
    used_provider = None
    errors = []

    for prov in order:
        meta = PROVIDER_META[prov]
        try:
            print(
                f"[cloud_3d] {os.path.basename(img_path)} -> trying #{meta['rank']} [Tier {meta['tier']}] {prov}...",
                file=sys.stderr,
            )
            raw_glb = dispatch_provider(prov, img_path, args)
            used_provider = prov
            break
        except Exception as e:
            msg = f"#{meta['rank']}[{meta['tier']}] {prov}: {e}"
            print(f"[cloud_3d] Failed {msg}", file=sys.stderr)
            errors.append(msg)

    if not raw_glb:
        return {
            "ok": False,
            "input_image": img_path,
            "min_tier": args.min_tier,
            "error": (
                f"No provider >= Tier {args.min_tier} succeeded (ZeroGPU quota/busy). "
                "Tip: set free HF_TOKEN for more S/A quota, use Google Colab "
                "with scripts/colab/triposr_colab.ipynb, or lower --min-tier D for background props."
            ),
            "attempts": errors,
        }

    meta = PROVIDER_META[used_provider]
    os.makedirs(os.path.dirname(out_path) or ".", exist_ok=True)
    raw_ext = Path(raw_glb).suffix or ".glb"
    raw_copy = str(Path(out_path).with_name(Path(out_path).stem + "_raw" + raw_ext))
    shutil.copy2(raw_glb, raw_copy)

    polish_report = None
    if args.no_polish:
        shutil.copy2(raw_copy, out_path)
    else:
        blender_bin = find_blender()
        if blender_bin and polish_script.is_file():
            cmd = [
                blender_bin,
                "--background",
                "--python",
                str(polish_script),
                "--",
                "--mode",
                "polish",
                "--import-mesh",
                raw_copy,
                "--export",
                out_path,
                "--max-tris",
                str(args.max_tris),
            ]
            if args.retopo_quads or meta["tier"] in ("C", "D"):
                cmd.append("--retopo-quads")
            if args.render_dir:
                rdir = os.path.join(os.path.abspath(args.render_dir), Path(out_path).stem)
                cmd += ["--render-dir", rdir]
            proc = subprocess.run(cmd, capture_output=True, text=True)
            for line in reversed(proc.stdout.splitlines()):
                if line.strip().startswith("COCKPIT_BLENDER_JSON:"):
                    polish_report = json.loads(line.split("COCKPIT_BLENDER_JSON:", 1)[1].strip())
                    break
            if not os.path.isfile(out_path):
                shutil.copy2(raw_copy, out_path)
        else:
            shutil.copy2(raw_copy, out_path)

    return {
        "ok": True,
        "provider": used_provider,
        "rank": meta["rank"],
        "tier": meta["tier"],
        "best_for": meta["best_for"],
        "recommended_ai_action": meta["ai_action"],
        "input_image": img_path,
        "raw_mesh": raw_copy,
        "output_glb": out_path,
        "polished": polish_report,
    }
