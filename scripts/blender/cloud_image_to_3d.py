"""CLI principal del pipeline Cloud Image -> Roblox-ready 3D GLB con ranking S -> D.

Uso:
  Individual: uv run --with gradio_client python3 scripts/blender/cloud_image_to_3d.py prop.png out_roblox.glb
  Héroe:      uv run --with gradio_client python3 scripts/blender/cloud_image_to_3d.py prop.png out_roblox.glb --min-tier A
  Lote:       uv run --with gradio_client python3 scripts/blender/cloud_image_to_3d.py --batch-dir ./pngs ./out_glbs
  Ranking:    uv run --with gradio_client python3 scripts/blender/cloud_image_to_3d.py --show-ranking
"""

import argparse
import glob
import json
import os
import sys
from pathlib import Path

from cloud_3d_lib.pipeline import convert_one, default_hf_token
from cloud_3d_lib.ranking import ALL_PROVIDERS, PROVIDER_RANKING


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Ranked S->D $0 Cloud Image -> Roblox-ready 3D GLB (best quality first, worst last)"
    )
    parser.add_argument("input", nargs="?", help="Input PNG/JPG image path (or input folder with --batch-dir)")
    parser.add_argument("output", nargs="?", help="Output .glb/.fbx path (or output folder with --batch-dir)")
    parser.add_argument("--show-ranking", action="store_true", help="Print the S->D provider quality ranking JSON and exit")
    parser.add_argument("--batch-dir", action="store_true", help="Convert all PNG/JPG/WEBP images in input folder to output folder")
    parser.add_argument(
        "--provider",
        choices=["auto", *ALL_PROVIDERS],
        default="auto",
        help="HF Space provider (default: auto ranked S->D cascade)",
    )
    parser.add_argument(
        "--min-tier",
        choices=["S", "A", "B", "C", "D"],
        default="D",
        help="Minimum acceptable quality tier in auto mode (Hero: A, Normal: B, Any/Fallback: D)",
    )
    parser.add_argument("--max-tris", type=int, default=10_000)
    parser.add_argument("--texture-size", type=int, default=1024)
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument("--no-polish", action="store_true", help="Skip local Blender Roblox polish")
    parser.add_argument("--retopo-quads", action="store_true", help="Force Quadriflow quad retopo in Blender (auto-enabled for Tier C/D)")
    parser.add_argument("--render-dir", default=None, help="Optional dir for 4-view Blender audit renders")
    parser.add_argument("--hf-token", default=default_hf_token(), help="Optional free HF token for extra S/A ZeroGPU quota")
    args = parser.parse_args()

    if args.show_ranking:
        print(json.dumps(PROVIDER_RANKING, indent=2, ensure_ascii=False))
        sys.exit(0)

    if not args.input or not args.output:
        parser.error("input and output are required unless --show-ranking is set")

    polish_script = Path(__file__).resolve().parent / "asset_polish_roblox.py"

    if args.batch_dir:
        in_dir = os.path.abspath(args.input)
        out_dir = os.path.abspath(args.output)
        if not os.path.isdir(in_dir):
            print(json.dumps({"ok": False, "error": f"Batch dir not found: {in_dir}"}))
            sys.exit(1)
        imgs = []
        for ext in ("*.png", "*.jpg", "*.jpeg", "*.webp", "*.PNG", "*.JPG"):
            imgs.extend(glob.glob(os.path.join(in_dir, ext)))
        imgs = sorted(set(imgs))
        os.makedirs(out_dir, exist_ok=True)
        results = []
        for img in imgs:
            stem = Path(img).stem
            out_glb = os.path.join(out_dir, f"{stem}_roblox.glb")
            results.append(convert_one(img, out_glb, args, polish_script))
        ok_count = sum(1 for r in results if r.get("ok"))
        summary = {"ok": ok_count > 0, "total": len(results), "succeeded": ok_count, "items": results}
        print("COCKPIT_CLOUD_3D_JSON:" + json.dumps(summary, ensure_ascii=False))
        sys.exit(0 if ok_count == len(results) and results else 2)

    img_path = os.path.abspath(args.input)
    out_path = os.path.abspath(args.output)
    if not os.path.isfile(img_path):
        print(json.dumps({"ok": False, "error": f"Image not found: {img_path}"}))
        sys.exit(1)
    result = convert_one(img_path, out_path, args, polish_script)
    print("COCKPIT_CLOUD_3D_JSON:" + json.dumps(result, ensure_ascii=False))
    sys.exit(0 if result.get("ok") else 2)


if __name__ == "__main__":
    main()
