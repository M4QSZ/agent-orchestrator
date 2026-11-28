"""Operadores atómicos de malla seguros por versión y librería paramétrica de kitbashing."""

import math

from .audit_polish import polish_mesh
from .core import Vector, bmesh, bpy, select_only, tri_count, world_bbox


def mesh_op(op, obj_name, target_name=None, bevel_width=0.02, bevel_segments=2, axis="X"):
    """Ejecuta operaciones de malla seguras (booleans, bevel, mirror, transforms, normals, pivot)."""
    obj = bpy.data.objects.get(obj_name) if obj_name else None
    if obj is None or obj.type != "MESH":
        return {"error": f"Mesh object not found: {obj_name}"}
    op_low = op.strip().lower()
    select_only(obj)

    if op_low in ("boolean_union", "boolean_diff", "boolean_intersect"):
        cutter = bpy.data.objects.get(target_name) if target_name else None
        if cutter is None or cutter.type != "MESH":
            return {"error": f"Boolean cutter object not found: {target_name}"}
        mode_map = {
            "boolean_union": "UNION",
            "boolean_diff": "DIFFERENCE",
            "boolean_intersect": "INTERSECT",
        }
        mod = obj.modifiers.new(name="CockpitBool", type="BOOLEAN")
        mod.operation = mode_map[op_low]
        mod.object = cutter
        if hasattr(mod, "solver"):
            mod.solver = "EXACT"
        bpy.ops.object.modifier_apply(modifier=mod.name)
        bpy.ops.object.mode_set(mode="EDIT")
        bpy.ops.mesh.select_all(action="SELECT")
        bpy.ops.mesh.remove_doubles(threshold=1e-4)
        bpy.ops.mesh.normals_make_consistent(inside=False)
        bpy.ops.object.mode_set(mode="OBJECT")
        return {"op": op_low, "object": obj.name, "cutter": cutter.name, "tris": tri_count(obj)}

    if op_low == "bevel_safe":
        mod = obj.modifiers.new(name="CockpitBevel", type="BEVEL")
        mod.width = float(bevel_width)
        mod.segments = max(1, min(6, int(bevel_segments)))
        mod.limit_method = "ANGLE"
        mod.use_clamp_overlap = True
        bpy.ops.object.modifier_apply(modifier=mod.name)
        return {"op": "bevel_safe", "object": obj.name, "tris": tri_count(obj)}

    if op_low == "mirror_symmetrize":
        bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
        ax = axis.strip().upper()
        mod = obj.modifiers.new(name="CockpitMirror", type="MIRROR")
        mod.use_axis = (ax == "X", ax == "Y", ax == "Z")
        mod.use_bisect_axis = (ax == "X", ax == "Y", ax == "Z")
        mod.use_clip = True
        bpy.ops.object.modifier_apply(modifier=mod.name)
        return {"op": "mirror_symmetrize", "object": obj.name, "axis": ax, "tris": tri_count(obj)}

    if op_low == "apply_transforms":
        bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
        return {"op": "apply_transforms", "object": obj.name}

    if op_low == "fix_normals":
        bpy.ops.object.mode_set(mode="EDIT")
        bpy.ops.mesh.select_all(action="SELECT")
        bpy.ops.mesh.remove_doubles(threshold=1e-4)
        bpy.ops.mesh.normals_make_consistent(inside=False)
        bpy.ops.object.mode_set(mode="OBJECT")
        return {"op": "fix_normals", "object": obj.name}

    if op_low == "snap_pivot_bottom":
        pts = [obj.matrix_world @ Vector(c) for c in obj.bound_box]
        cx = sum(v.x for v in pts) / 8.0
        cy = sum(v.y for v in pts) / 8.0
        min_z = min(v.z for v in pts)
        prev = bpy.context.scene.cursor.location.copy()
        bpy.context.scene.cursor.location = Vector((cx, cy, min_z))
        bpy.ops.object.origin_set(type="ORIGIN_CURSOR", center="MEDIAN")
        bpy.context.scene.cursor.location = prev
        return {"op": "snap_pivot_bottom", "object": obj.name}

    return {"error": f"Unknown mesh_op `{op}`."}


def spawn_kit_part(part_kind="wheel", name=None, scale=1.0):
    """Instancia piezas paramétricas limpias y apoyadas en Z=0 (`wheel`, `car_chassis`, `pillar`, `ramp`, `arch`, `crate`, `tree`)."""
    kind = part_kind.strip().lower()
    s = max(0.1, float(scale))
    part_name = name or f"Kit_{kind}"

    if kind == "wheel":
        bpy.ops.mesh.primitive_cylinder_add(vertices=24, radius=0.38 * s, depth=0.28 * s, location=(0, 0, 0.38 * s))
        obj = bpy.context.active_object
        obj.rotation_euler = (0.0, math.radians(90.0), 0.0)
        bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
        mod = obj.modifiers.new("TireBevel", "BEVEL")
        mod.width = 0.04 * s
        mod.segments = 2
        mod.use_clamp_overlap = True
        bpy.ops.object.modifier_apply(modifier=mod.name)
    elif kind == "car_chassis":
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1.0)
        for v in bm.verts:
            v.co.x *= 1.9 * s
            v.co.y *= 4.4 * s
            v.co.z = (v.co.z + 0.5) * 0.72 * s + 0.28 * s
            if v.co.y < 0 and v.co.z > 0.6 * s:
                v.co.z *= 0.78
        mesh = bpy.data.meshes.new(part_name)
        bm.to_mesh(mesh)
        bm.free()
        obj = bpy.data.objects.new(part_name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        select_only(obj)
        mod = obj.modifiers.new("BodyBevel", "BEVEL")
        mod.width = 0.09 * s
        mod.segments = 2
        mod.use_clamp_overlap = True
        bpy.ops.object.modifier_apply(modifier=mod.name)
    elif kind == "ramp":
        bm = bmesh.new()
        verts = [
            bm.verts.new((-1.5 * s, -2.5 * s, 0.0)),
            bm.verts.new((1.5 * s, -2.5 * s, 0.0)),
            bm.verts.new((1.5 * s, 2.5 * s, 0.0)),
            bm.verts.new((-1.5 * s, 2.5 * s, 0.0)),
            bm.verts.new((1.5 * s, 2.5 * s, 1.4 * s)),
            bm.verts.new((-1.5 * s, 2.5 * s, 1.4 * s)),
        ]
        bm.faces.new([verts[0], verts[1], verts[2], verts[3]])
        bm.faces.new([verts[0], verts[1], verts[4], verts[5]])
        bm.faces.new([verts[3], verts[2], verts[4], verts[5]])
        bm.faces.new([verts[1], verts[2], verts[4]])
        bm.faces.new([verts[0], verts[5], verts[3]])
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        mesh = bpy.data.meshes.new(part_name)
        bm.to_mesh(mesh)
        bm.free()
        obj = bpy.data.objects.new(part_name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        select_only(obj)
    elif kind == "pillar":
        bpy.ops.mesh.primitive_cylinder_add(vertices=12, radius=0.42 * s, depth=3.6 * s, location=(0, 0, 1.8 * s))
        obj = bpy.context.active_object
    elif kind == "arch":
        bpy.ops.mesh.primitive_torus_add(
            major_radius=1.8 * s, minor_radius=0.35 * s, major_segments=20, minor_segments=10, location=(0, 0, 1.8 * s)
        )
        obj = bpy.context.active_object
        obj.rotation_euler = (math.radians(90.0), 0.0, 0.0)
        bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
    elif kind == "tree":
        bpy.ops.mesh.primitive_cone_add(vertices=8, radius1=1.2 * s, depth=2.6 * s, location=(0, 0, 2.4 * s))
        obj = bpy.context.active_object
    else:
        bpy.ops.mesh.primitive_cube_add(size=1.2 * s, location=(0, 0, 0.6 * s))
        obj = bpy.context.active_object
        mod = obj.modifiers.new("CrateBevel", "BEVEL")
        mod.width = 0.05 * s
        mod.segments = 2
        mod.use_clamp_overlap = True
        bpy.ops.object.modifier_apply(modifier=mod.name)

    obj.name = part_name
    polish_mesh(obj, max_tris=10_000)
    mn, mx = world_bbox(obj)
    return {
        "spawned": obj.name,
        "kind": kind,
        "tris": tri_count(obj),
        "bbox_min": mn,
        "bbox_max": mx,
    }
