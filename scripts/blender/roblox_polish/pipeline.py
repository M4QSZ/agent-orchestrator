"""Orquestador principal `run_pipeline` y CLI headless para Blender -> Roblox."""

import argparse
import json
import sys

from .audit_polish import audit_mesh, polish_mesh, separate_mesh_parts
from .core import bpy, export_asset, import_external_mesh, mesh_objects, scene_checkpoint, scene_undo
from .materials_bake import bake_cage_atlas, bake_pbr_maps
from .modeling import spawn_kit_part
from .renders import render_contact_sheet, render_four_views, render_quad_view, topology_xray
from .rigging import build_roblox_r15_rig, retarget_to_r15, setup_r15_ik
from .roblox_pbr import blender_to_roblox_pbr
from .scene_ops import articulate_mechanical, generate_lods, layout_ground_and_resolve


def run_pipeline(
    mode="audit",
    max_tris=10_000,
    export_path=None,
    render_dir=None,
    retopo_quads=False,
    target_faces=None,
    separate_parts=None,
    material_preset=None,
    bake_pbr_dir=None,
    bake_res=1024,
    rig_r15=False,
    import_mesh=None,
):
    """Ejecuta el flujo completo de auditoría o pulido/exportación para Roblox."""
    if bpy is None:
        return {"error": "Must be executed inside Blender's Python environment."}

    imported = import_external_mesh(import_mesh, clear_scene=True) if import_mesh else None

    if mode == "polish" and separate_parts in ("loose", "material"):
        for obj in list(mesh_objects()):
            separate_mesh_parts(obj, separate_parts)

    meshes = mesh_objects()
    polish_log = {}
    baked_maps = {}
    if mode == "polish":
        for obj in meshes:
            polish_log[obj.name] = polish_mesh(
                obj,
                max_tris=max_tris,
                retopo_quads=retopo_quads,
                target_faces=target_faces,
                material_preset=material_preset,
            )
            if bake_pbr_dir:
                baked_maps[obj.name] = bake_pbr_maps(obj, bake_pbr_dir, res=int(bake_res))

    rig_name = build_roblox_r15_rig(meshes) if (mode == "polish" and rig_r15) else None

    reports = [audit_mesh(obj, max_tris=max_tris) for obj in mesh_objects()]
    total_tris = sum(r["tris"] for r in reports)
    all_pass = all(r["pass"] for r in reports) if reports else False

    exported = export_asset(export_path) if (mode == "polish" and export_path) else None
    renders = render_four_views(render_dir) if render_dir else []

    return {
        "mode": mode,
        "imported": imported,
        "mesh_count": len(reports),
        "total_tris": total_tris,
        "all_pass": all_pass,
        "polished": polish_log,
        "baked_pbr": baked_maps,
        "r15_rig": rig_name,
        "exported": exported,
        "renders": renders,
        "scene_graph": reports,
    }


def main_cli():
    """Punto de entrada CLI cuando Blender ejecuta el script tras `--`."""
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--mode",
        choices=[
            "audit",
            "polish",
            "blender_to_roblox_pbr",
            "setup_ik",
            "contact_sheet",
            "retarget_r15",
            "articulate",
            "cage_atlas",
            "layout_fix",
            "lods",
            "place_relative",
            "scene_measure",
            "quad_view",
            "topology_xray",
            "mesh_op",
            "checkpoint",
            "undo",
            "spawn_kit",
        ],
        default="audit",
    )
    parser.add_argument("--import-mesh", default=None)
    parser.add_argument("--max-tris", type=int, default=10_000)
    parser.add_argument("--export", default=None)
    parser.add_argument("--render-dir", default=None)
    parser.add_argument("--retopo-quads", action="store_true")
    parser.add_argument("--target-faces", type=int, default=None)
    parser.add_argument("--separate-parts", choices=["loose", "material"], default=None)
    parser.add_argument("--material-preset", default=None)
    parser.add_argument("--bake-pbr-dir", default=None)
    parser.add_argument("--bake-res", type=int, default=1024)
    parser.add_argument("--target-studs", type=float, default=None)
    parser.add_argument("--studs-to-meters", action="store_true")
    parser.add_argument("--rig-r15", action="store_true")
    parser.add_argument("--source-anim", default=None)
    parser.add_argument("--contact-sheet", default=None)
    parser.add_argument("--object-name", default=None)
    parser.add_argument("--joint-type", choices=["hinge", "prismatic"], default="hinge")
    parser.add_argument("--joint-axis", default="Z")
    parser.add_argument("--hinge-edge", default="min_x")
    parser.add_argument("--min-limit", type=float, default=0.0)
    parser.add_argument("--max-limit", type=float, default=90.0)
    args = parser.parse_args(argv)
    if args.import_mesh and args.mode not in ("audit", "polish", "blender_to_roblox_pbr"):
        import_external_mesh(args.import_mesh, clear_scene=True)
    if args.mode == "blender_to_roblox_pbr":
        result = blender_to_roblox_pbr(
            export_path=args.export,
            bake_pbr_dir=args.bake_pbr_dir,
            bake_res=args.bake_res,
            max_tris=args.max_tris,
            target_studs=args.target_studs,
            studs_to_meters=args.studs_to_meters,
            material_preset=args.material_preset,
            import_mesh=args.import_mesh,
        )
    elif args.mode == "setup_ik":
        result = setup_r15_ik()
    elif args.mode == "contact_sheet":
        result = render_contact_sheet(args.contact_sheet or "contact_sheet_2x3.jpg")
    elif args.mode == "retarget_r15":
        result = retarget_to_r15(args.source_anim, export_path=args.export)
    elif args.mode == "articulate":
        result = articulate_mechanical(
            obj_name=args.object_name,
            joint_type=args.joint_type,
            axis=args.joint_axis,
            hinge_edge=args.hinge_edge,
            min_limit=args.min_limit,
            max_limit=args.max_limit,
        )
    elif args.mode == "cage_atlas":
        result = bake_cage_atlas(atlas_dir=args.bake_pbr_dir or "atlas_out", res=args.bake_res)
    elif args.mode == "layout_fix":
        result = layout_ground_and_resolve()
    elif args.mode == "lods":
        result = generate_lods(out_dir=args.render_dir or "lods_out", base_name=args.object_name or "asset")
    elif args.mode == "quad_view":
        result = render_quad_view(out_path=args.contact_sheet or "quad_view.jpg")
    elif args.mode == "topology_xray":
        result = topology_xray(out_path=args.contact_sheet or "topology_xray.jpg", obj_name=args.object_name)
    elif args.mode == "checkpoint":
        result = scene_checkpoint(tag=args.object_name or "default")
    elif args.mode == "undo":
        result = scene_undo(tag=args.object_name or "default")
    elif args.mode == "spawn_kit":
        result = spawn_kit_part(part_kind=args.joint_type or "wheel", name=args.object_name)
    else:
        result = run_pipeline(
            mode=args.mode,
            max_tris=args.max_tris,
            export_path=args.export,
            render_dir=args.render_dir,
            retopo_quads=args.retopo_quads,
            target_faces=args.target_faces,
            separate_parts=args.separate_parts,
            material_preset=args.material_preset,
            bake_pbr_dir=args.bake_pbr_dir,
            bake_res=args.bake_res,
            rig_r15=args.rig_r15,
            import_mesh=args.import_mesh,
        )
    print("COCKPIT_BLENDER_JSON:" + json.dumps(result, ensure_ascii=False))
