#!/usr/bin/env python3
"""Zero-key Poly Haven PBR texture searcher/downloader & Blender bpy material binder.

Caches real PBR maps (Albedo/Diffuse, Normal OpenGL Y+, Roughness, AO) under
`.cockpit/pbr_cache/<asset_id>_<res>/` so both live Blender MCP and headless bpy
pipelines never fall back to flat untextured (imgs=0) geometry.
"""

from __future__ import annotations

import argparse
import json
import sys
import urllib.error
import urllib.request
from pathlib import Path

API_BASE = "https://api.polyhaven.com"
HEADERS = {"User-Agent": "cockpit-blender-pbr/1.0"}


def _get_json(url: str, timeout: int = 20) -> dict:
    req = urllib.request.Request(url, headers=HEADERS)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def _download_file(url: str, dest: Path, timeout: int = 45) -> Path:
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.is_file() and dest.stat().st_size > 256:
        return dest
    req = urllib.request.Request(url, headers=HEADERS)
    tmp = dest.with_suffix(dest.suffix + ".tmp")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        tmp.write_bytes(resp.read())
    tmp.replace(dest)
    return dest


def search_pbr(query: str, limit: int = 10) -> list[dict]:
    """Search Poly Haven CC0 PBR textures by keyword (e.g. 'asphalt', 'granite', 'wood')."""
    assets = _get_json(f"{API_BASE}/assets?t=textures")
    terms = [t.strip().lower() for t in query.split() if t.strip()]
    scored: list[tuple[int, str, dict]] = []
    for asset_id, meta in assets.items():
        hay = " ".join(
            [
                asset_id.lower(),
                str(meta.get("name", "")).lower(),
                " ".join(str(c).lower() for c in meta.get("categories", [])),
                " ".join(str(t).lower() for t in meta.get("tags", [])),
            ]
        )
        score = sum(3 if t in asset_id.lower() else (1 if t in hay else 0) for t in terms) if terms else 1
        if score > 0:
            scored.append((score, asset_id, meta))
    scored.sort(key=lambda item: (-item[0], -int(item[2].get("download_count", 0)), item[1]))
    return [
        {
            "id": aid,
            "name": meta.get("name", aid),
            "categories": meta.get("categories", []),
            "downloads": meta.get("download_count", 0),
        }
        for _, aid, meta in scored[: max(1, min(limit, 25))]
    ]


def _pick_map_url(files_json: dict, candidates: tuple[str, ...], resolution: str) -> tuple[str, str] | None:
    for key in candidates:
        block = files_json.get(key)
        if not isinstance(block, dict):
            continue
        res_block = block.get(resolution) or block.get("1k") or block.get("2k")
        if not isinstance(res_block, dict):
            continue
        for fmt in ("png", "jpg"):
            entry = res_block.get(fmt)
            if isinstance(entry, dict) and entry.get("url"):
                return str(entry["url"]), fmt
    return None


def fetch_pbr(asset_id: str, resolution: str = "1k", cache_root: Path | None = None) -> dict:
    """Download and cache CC0 Poly Haven PBR maps (Diffuse, NormalGL, Roughness, AO)."""
    aid = asset_id.strip()
    if not aid:
        raise ValueError("Missing Poly Haven asset_id")
    res = resolution.strip().lower() if resolution else "1k"
    if res not in ("1k", "2k", "4k"):
        res = "1k"
    base = (cache_root or (Path.cwd() / ".cockpit" / "pbr_cache")) / f"{aid}_{res}"
    base.mkdir(parents=True, exist_ok=True)
    meta_path = base / "manifest.json"
    if meta_path.is_file():
        cached = json.loads(meta_path.read_text(encoding="utf-8"))
        if cached.get("maps") and all(Path(p).is_file() for p in cached["maps"].values()):
            cached["cached"] = True
            return cached

    files_json = _get_json(f"{API_BASE}/files/{aid}")
    map_specs = {
        "albedo": ("Diffuse", "diff", "col", "albedo"),
        "normal_gl": ("nor_gl", "Normal"),
        "roughness": ("Rough", "roughness", "arm"),
        "ao": ("AO", "ao"),
    }
    maps: dict[str, str] = {}
    for slot, keys in map_specs.items():
        picked = _pick_map_url(files_json, keys, res)
        if not picked:
            continue
        url, fmt = picked
        dest = _download_file(url, base / f"{aid}_{slot}.{fmt}")
        maps[slot] = str(dest.resolve())

    if not maps:
        raise RuntimeError(f"No downloadable PBR texture maps found for Poly Haven id '{aid}'.")

    result = {
        "asset_id": aid,
        "resolution": res,
        "dir": str(base.resolve()),
        "maps": maps,
        "cached": False,
        "license": "CC0 (Poly Haven)",
    }
    meta_path.write_text(json.dumps(result, indent=2), encoding="utf-8")
    return result


def apply_pbr_to_material(mat, maps: dict[str, str], uv_scale: tuple[float, float] = (1.0, 1.0)):
    """Wire cached PBR texture files into a Blender Principled BSDF material (OpenGL Y+ normal)."""
    import bpy  # type: ignore

    mat.use_nodes = True
    nt = mat.node_tree
    nodes = nt.nodes
    links = nt.links
    nodes.clear()

    out = nodes.new("ShaderNodeOutputMaterial")
    out.location = (520, 0)
    bsdf = nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.location = (220, 0)
    links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])

    tex_coord = nodes.new("ShaderNodeTexCoord")
    tex_coord.location = (-720, 0)
    mapping = nodes.new("ShaderNodeMapping")
    mapping.location = (-500, 0)
    mapping.inputs["Scale"].default_value = (float(uv_scale[0]), float(uv_scale[1]), 1.0)
    links.new(tex_coord.outputs["UV"], mapping.inputs["Vector"])

    def load_tex(path: str, colorspace: str, y_pos: int):
        img = bpy.data.images.load(path, check_existing=True)
        try:
            img.colorspace_settings.name = colorspace
        except Exception:
            pass
        tex = nodes.new("ShaderNodeTexImage")
        tex.image = img
        tex.location = (-220, y_pos)
        links.new(mapping.outputs["Vector"], tex.inputs["Vector"])
        return tex

    if maps.get("albedo"):
        albedo_tex = load_tex(maps["albedo"], "sRGB", 260)
        if maps.get("ao"):
            ao_tex = load_tex(maps["ao"], "Non-Color", 520)
            mix = nodes.new("ShaderNodeMix")
            mix.data_type = "RGBA"
            mix.blend_type = "MULTIPLY"
            mix.inputs["Factor"].default_value = 0.45
            mix.location = (20, 320)
            links.new(albedo_tex.outputs["Color"], mix.inputs["A"])
            links.new(ao_tex.outputs["Color"], mix.inputs["B"])
            links.new(mix.outputs["Result"], bsdf.inputs["Base Color"])
        else:
            links.new(albedo_tex.outputs["Color"], bsdf.inputs["Base Color"])

    if maps.get("roughness"):
        rough_tex = load_tex(maps["roughness"], "Non-Color", -40)
        links.new(rough_tex.outputs["Color"], bsdf.inputs["Roughness"])

    if maps.get("normal_gl"):
        nor_tex = load_tex(maps["normal_gl"], "Non-Color", -320)
        nor_map = nodes.new("ShaderNodeNormalMap")
        nor_map.location = (20, -320)
        links.new(nor_tex.outputs["Color"], nor_map.inputs["Color"])
        links.new(nor_map.outputs["Normal"], bsdf.inputs["Normal"])

    return mat


def main() -> int:
    ap = argparse.ArgumentParser(description="Poly Haven CC0 PBR texture search & cache for Cockpit")
    ap.add_argument("--search", help="Keyword search against Poly Haven CC0 textures")
    ap.add_argument("--asset", help="Exact Poly Haven texture id to download & cache")
    ap.add_argument("--res", default="1k", help="Resolution: 1k, 2k, or 4k (default: 1k)")
    ap.add_argument("--cache-dir", help="Optional cache directory (default: .cockpit/pbr_cache)")
    ap.add_argument("--limit", type=int, default=8, help="Max search results")
    args = ap.parse_args()

    try:
        if args.search:
            out = {"query": args.search, "results": search_pbr(args.search, args.limit)}
        elif args.asset:
            cache_root = Path(args.cache_dir) if args.cache_dir else None
            out = fetch_pbr(args.asset, args.res, cache_root)
        else:
            ap.error("Pass either --search <query> or --asset <polyhaven_id>")
            return 2
        print(json.dumps(out, ensure_ascii=False))
        return 0
    except Exception as exc:
        print(json.dumps({"error": str(exc)}), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
