"""Auditoría geométrica para Roblox, separación de piezas y pulido determinista de mallas."""

import math

from .core import Vector, bmesh, bpy, check_uv_quality, select_only, tri_count, world_bbox
from .materials_bake import apply_procedural_material


def audit_mesh(obj, max_tris=10_000):
    """Audita topología, escala real, UVs y apoyo Z=0 frente a las reglas de Roblox."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.edges.ensure_lookup_table()
    bm.verts.ensure_lookup_table()
    bm.faces.ensure_lookup_table()

    non_manifold_edges = sum(1 for e in bm.edges if not e.is_manifold)
    loose_verts = sum(1 for v in bm.verts if len(v.link_edges) == 0)
    zero_area_faces = sum(1 for f in bm.faces if f.calc_area() < 1e-7)
    quad_faces = sum(1 for f in bm.faces if len(f.verts) == 4)
    total_faces = len(bm.faces)
    quad_ratio = round((quad_faces / float(total_faces)) * 100.0, 1) if total_faces else 0.0
    tris = tri_count(obj)
    bm.free()

    dims = [round(float(d), 3) for d in obj.dimensions]
    scale = [round(float(s), 4) for s in obj.scale]
    unapplied_scale = any(abs(s - 1.0) > 1e-3 for s in scale)
    has_uv, uv_oob, _ = check_uv_quality(obj)
    bbox_min, bbox_max = world_bbox(obj)

    issues = []
    if tris > max_tris:
        issues.append(f"polycount {tris} > Roblox limit {max_tris}")
    if non_manifold_edges > 0:
        issues.append(f"{non_manifold_edges} non-manifold edges")
    if loose_verts > 0:
        issues.append(f"{loose_verts} loose vertices")
    if zero_area_faces > 0:
        issues.append(f"{zero_area_faces} degenerate faces")
    if unapplied_scale:
        issues.append(f"unapplied scale {scale}")
    if not has_uv:
        issues.append("missing UV map")
    elif uv_oob > 0:
        issues.append(f"{uv_oob} UV coords outside [0,1]")
    if abs(bbox_min[2]) > 0.05:
        issues.append(f"bottom not grounded at Z=0 (min_z={bbox_min[2]})")
    if max(dims) > 50.0 or max(dims) < 0.01:
        issues.append(f"suspicious real-world scale (meters): {dims}")

    return {
        "name": obj.name,
        "parent": obj.parent.name if obj.parent else None,
        "materials": [m.name for m in obj.data.materials if m is not None],
        "tris": tris,
        "quad_pct": quad_ratio,
        "non_manifold_edges": non_manifold_edges,
        "loose_verts": loose_verts,
        "zero_area_faces": zero_area_faces,
        "has_uv": has_uv,
        "uv_out_of_bounds": uv_oob,
        "dimensions_m": dims,
        "bbox_min": bbox_min,
        "bbox_max": bbox_max,
        "scale": scale,
        "pass": len(issues) == 0,
        "issues": issues,
    }


def separate_mesh_parts(obj, mode):
    """Separa una malla monolítica en MeshParts por islas sueltas (`loose`) o material (`material`)."""
    select_only(obj)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    sep_type = "MATERIAL" if mode == "material" else "LOOSE"
    bpy.ops.mesh.separate(type=sep_type)
    bpy.ops.object.mode_set(mode="OBJECT")
    parts = [o for o in bpy.context.selected_objects if o.type == "MESH"]
    base = obj.name
    for idx, part in enumerate(parts, start=1):
        part.name = f"{base}_Part{idx:02d}"
    return parts


def polish_mesh(obj, max_tris=10_000, retopo_quads=False, target_faces=None, material_preset=None):
    """Aplica transformaciones, limpia geometría, decima/retopologiza, genera UVs y centra pivote en Z=0."""
    actions = []
    select_only(obj)

    bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
    actions.append("applied_rot_scale")

    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.remove_doubles(threshold=1e-4)
    bpy.ops.mesh.delete_loose()
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    actions.append("cleaned_and_recalc_normals")

    tris = tri_count(obj)
    if retopo_quads:
        quad_target = int(target_faces) if target_faces else max(500, min(max_tris // 2, 4500))
        try:
            bpy.ops.object.quadriflow_remesh(
                use_mesh_symmetry=True,
                use_preserve_sharp=True,
                use_preserve_boundary=True,
                target_faces=quad_target,
            )
            actions.append(f"quadriflow_retopo({tris}->{tri_count(obj)})")
        except Exception as exc:
            actions.append(f"quadriflow_skipped({exc})")

    tris = tri_count(obj)
    if tris > max_tris and tris > 0:
        ratio = max(0.05, min(0.95, (max_tris * 0.94) / float(tris)))
        mod = obj.modifiers.new(name="CockpitRobloxDecimate", type="DECIMATE")
        mod.ratio = ratio
        bpy.ops.object.modifier_apply(modifier=mod.name)
        actions.append(f"decimated({tris}->{tri_count(obj)})")

    if len(obj.data.uv_layers) == 0:
        bpy.ops.object.mode_set(mode="EDIT")
        bpy.ops.mesh.select_all(action="SELECT")
        bpy.ops.uv.smart_project(angle_limit=math.radians(66.0), island_margin=0.02)
        try:
            bpy.ops.uv.average_islands_scale()
            bpy.ops.uv.pack_islands(margin=0.02)
        except Exception:
            pass
        bpy.ops.object.mode_set(mode="OBJECT")
        actions.append("smart_uv_equalized_packed")

    if material_preset:
        mat_name = apply_procedural_material(obj, material_preset)
        actions.append(f"material:{mat_name}")

    bbox_world = [obj.matrix_world @ Vector(corner) for corner in obj.bound_box]
    cx = sum(v.x for v in bbox_world) / 8.0
    cy = sum(v.y for v in bbox_world) / 8.0
    min_z = min(v.z for v in bbox_world)
    cursor_prev = bpy.context.scene.cursor.location.copy()
    bpy.context.scene.cursor.location = Vector((cx, cy, min_z))
    bpy.ops.object.origin_set(type="ORIGIN_CURSOR", center="MEDIAN")
    bpy.context.scene.cursor.location = cursor_prev
    obj.location.z = 0.0
    actions.append("pivot_bottom_center_z0")

    return actions
