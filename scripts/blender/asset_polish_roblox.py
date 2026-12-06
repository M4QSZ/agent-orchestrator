"""Fachada y CLI del pipeline determinista Blender -> Roblox 3D.

Re-exporta toda la API desde `roblox_polish/` para mantener compatibilidad total
con ejecuciones `--python asset_polish_roblox.py` e importaciones dinámicas vía MCP.
"""

import sys
from pathlib import Path

_THIS_DIR = str(Path(__file__).resolve().parent)
if _THIS_DIR not in sys.path:
    sys.path.insert(0, _THIS_DIR)

from roblox_polish.audit_polish import audit_mesh, polish_mesh, separate_mesh_parts
from roblox_polish.core import (
    export_asset,
    import_external_mesh,
    scene_checkpoint,
    scene_undo,
)
from roblox_polish.materials_bake import apply_procedural_material, bake_cage_atlas, bake_pbr_maps
from roblox_polish.modeling import mesh_op, spawn_kit_part
from roblox_polish.pipeline import main_cli as _main_cli
from roblox_polish.pipeline import run_pipeline
from roblox_polish.renders import render_contact_sheet, render_four_views, render_quad_view, topology_xray
from roblox_polish.rigging import (
    R15_BONE_ALIASES,
    build_roblox_r15_rig,
    retarget_to_r15,
    setup_r15_ik,
)
from roblox_polish.roblox_pbr import blender_to_roblox_pbr
from roblox_polish.scene_ops import (
    articulate_mechanical,
    generate_lods,
    layout_ground_and_resolve,
    place_relative,
    scene_measure,
)

__all__ = [
    "R15_BONE_ALIASES",
    "apply_procedural_material",
    "articulate_mechanical",
    "audit_mesh",
    "bake_cage_atlas",
    "bake_pbr_maps",
    "blender_to_roblox_pbr",
    "build_roblox_r15_rig",
    "export_asset",
    "generate_lods",
    "import_external_mesh",
    "layout_ground_and_resolve",
    "mesh_op",
    "place_relative",
    "polish_mesh",
    "render_contact_sheet",
    "render_four_views",
    "render_quad_view",
    "retarget_to_r15",
    "run_pipeline",
    "scene_checkpoint",
    "scene_measure",
    "scene_undo",
    "separate_mesh_parts",
    "setup_r15_ik",
    "spawn_kit_part",
    "topology_xray",
]

if __name__ == "__main__":
    _main_cli()
