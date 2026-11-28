"""Operaciones de escena: articulación mecánica, layout sin colisiones, LODs, colocación y medidas."""

import math
import os
import shutil
import subprocess

from .core import Vector, bmesh, bpy, export_asset, mesh_objects, select_only, tri_count, world_bbox


def articulate_mechanical(
    obj_name=None,
    joint_type="hinge",
    axis="Z",
    hinge_edge="min_x",
    min_limit=0.0,
    max_limit=90.0,
):
    """Ajusta el pivote a un borde exacto, aplica límites en Blender y genera Luau de Roblox."""
    meshes = mesh_objects()
    target = bpy.data.objects.get(obj_name) if obj_name else (meshes[0] if meshes else None)
    if target is None or target.type != "MESH":
        return {"error": f"Mesh object not found: {obj_name}"}

    select_only(target)
    pts = [target.matrix_world @ Vector(c) for c in target.bound_box]
    xs, ys, zs = [p.x for p in pts], [p.y for p in pts], [p.z for p in pts]
    cx, cy, cz = (min(xs) + max(xs)) * 0.5, (min(ys) + max(ys)) * 0.5, (min(zs) + max(zs)) * 0.5
    edge_map = {
        "min_x": Vector((min(xs), cy, cz)),
        "max_x": Vector((max(xs), cy, cz)),
        "min_y": Vector((cx, min(ys), cz)),
        "max_y": Vector((cx, max(ys), cz)),
        "min_z": Vector((cx, cy, min(zs))),
        "max_z": Vector((cx, cy, max(zs))),
    }
    pivot = edge_map.get(hinge_edge, edge_map["min_x"])
    prev_cursor = bpy.context.scene.cursor.location.copy()
    bpy.context.scene.cursor.location = pivot
    bpy.ops.object.origin_set(type="ORIGIN_CURSOR", center="MEDIAN")
    bpy.context.scene.cursor.location = prev_cursor

    ax = axis.strip().upper()
    if joint_type == "prismatic":
        con = target.constraints.new("LIMIT_LOCATION")
        con.owner_space = "LOCAL"
        setattr(con, f"use_min_{ax.lower()}", True)
        setattr(con, f"use_max_{ax.lower()}", True)
        setattr(con, f"min_{ax.lower()}", float(min_limit))
        setattr(con, f"max_{ax.lower()}", float(max_limit))
        luau = (
            f"-- Roblox PrismaticConstraint for {target.name}\n"
            f"local c = Instance.new('PrismaticConstraint')\n"
            f"c.Attachment0 = frameAttachment; c.Attachment1 = partAttachment\n"
            f"c.LimitsEnabled = true; c.LowerLimit = {min_limit}; c.UpperLimit = {max_limit}\n"
            f"c.Parent = {target.name}"
        )
    else:
        con = target.constraints.new("LIMIT_ROTATION")
        con.owner_space = "LOCAL"
        setattr(con, f"use_limit_{ax.lower()}", True)
        setattr(con, f"min_{ax.lower()}", math.radians(float(min_limit)))
        setattr(con, f"max_{ax.lower()}", math.radians(float(max_limit)))
        luau = (
            f"-- Roblox HingeConstraint for {target.name} (pivot on {hinge_edge}, axis {ax})\n"
            f"local c = Instance.new('HingeConstraint')\n"
            f"c.Attachment0 = frameAttachment; c.Attachment1 = partAttachment\n"
            f"c.LimitsEnabled = true; c.LowerAngle = {min_limit}; c.UpperAngle = {max_limit}\n"
            f"c.Parent = {target.name}"
        )

    return {
        "object": target.name,
        "joint_type": joint_type,
        "axis": ax,
        "pivot_world": [round(float(v), 3) for v in pivot],
        "limits": [min_limit, max_limit],
        "roblox_luau": luau,
    }


def layout_ground_and_resolve(floor_z=0.0, max_iters=20):
    """Apoya objetos flotantes sobre `floor_z` o superficies inferiores y separa colisiones AABB."""
    meshes = [m for m in mesh_objects() if m.parent is None]
    if not meshes:
        return {"grounded": 0, "resolved_overlaps": 0, "objects": 0}

    grounded = 0
    for obj in meshes:
        mn, mx = world_bbox(obj)
        support_z = float(floor_z)
        for other in meshes:
            if other == obj:
                continue
            omn, omx = world_bbox(other)
            overlap_xy = mn[0] < omx[0] and mx[0] > omn[0] and mn[1] < omx[1] and mx[1] > omn[1]
            if overlap_xy and omx[2] <= mn[2] + 0.05 and omx[2] > support_z:
                support_z = omx[2]
        gap = mn[2] - support_z
        if abs(gap) > 0.015:
            obj.location.z -= gap
            grounded += 1

    resolved = 0
    for _ in range(int(max_iters)):
        moved_any = False
        for i in range(len(meshes)):
            for j in range(i + 1, len(meshes)):
                a, b = meshes[i], meshes[j]
                amn, amx = world_bbox(a)
                bmn, bmx = world_bbox(b)
                ox = min(amx[0], bmx[0]) - max(amn[0], bmn[0])
                oy = min(amx[1], bmx[1]) - max(amn[1], bmn[1])
                oz = min(amx[2], bmx[2]) - max(amn[2], bmn[2])
                if ox > 0.01 and oy > 0.01 and oz > 0.02:
                    if oz < 0.04:
                        continue
                    push = (min(ox, oy) * 0.5) + 0.01
                    if ox <= oy:
                        sgn = -1.0 if (amn[0] + amx[0]) <= (bmn[0] + bmx[0]) else 1.0
                        a.location.x += sgn * push
                        b.location.x -= sgn * push
                    else:
                        sgn = -1.0 if (amn[1] + amx[1]) <= (bmn[1] + bmx[1]) else 1.0
                        a.location.y += sgn * push
                        b.location.y -= sgn * push
                    resolved += 1
                    moved_any = True
        if not moved_any:
            break

    return {
        "objects": len(meshes),
        "grounded": grounded,
        "resolved_overlaps": resolved,
        "floor_z": float(floor_z),
    }


def generate_lods(out_dir, base_name="asset", run_gltfpack=True):
    """Genera cadena LOD0/LOD1/LOD2 en GLB y optimiza vértices con `gltfpack` si está instalado."""
    os.makedirs(out_dir, exist_ok=True)
    meshes = mesh_objects()
    if not meshes:
        return {"error": "No meshes found for LOD generation."}

    gltfpack_bin = shutil.which("gltfpack") if run_gltfpack else None
    outputs = {}
    for label, ratio in [("LOD0", 1.0), ("LOD1", 0.5), ("LOD2", 0.2)]:
        added_mods = []
        if ratio < 0.99:
            for m in meshes:
                mod = m.modifiers.new(name=f"Cockpit_{label}", type="DECIMATE")
                mod.ratio = ratio
                added_mods.append((m, mod))
        raw_glb = os.path.join(out_dir, f"{base_name}_{label}.glb")
        export_asset(raw_glb)
        tris = sum(tri_count(m) for m in meshes)
        for m, mod in added_mods:
            m.modifiers.remove(mod)

        final_path = raw_glb
        if gltfpack_bin:
            opt_glb = os.path.join(out_dir, f"{base_name}_{label}_opt.glb")
            cp = subprocess.run([gltfpack_bin, "-i", raw_glb, "-o", opt_glb], capture_output=True)
            if cp.returncode == 0 and os.path.isfile(opt_glb):
                os.replace(opt_glb, raw_glb)
                final_path = raw_glb
        outputs[label] = {"path": final_path, "tris": tris, "gltfpack_used": bool(gltfpack_bin)}

    return {"out_dir": out_dir, "lods": outputs}


def place_relative(obj_name, relation="snap_floor", target_name=None, margin=0.0):
    """Coloca `obj_name` respecto a `target_name` o al suelo Z=0 usando AABBs exactos."""
    obj = bpy.data.objects.get(obj_name) if obj_name else None
    if obj is None:
        return {"error": f"Object not found: {obj_name}"}
    mn, mx = world_bbox(obj)
    cx, cy = (mn[0] + mx[0]) * 0.5, (mn[1] + mx[1]) * 0.5
    m = float(margin)
    rel = relation.strip().lower()

    if rel == "snap_floor" or target_name is None:
        obj.location.z -= (mn[2] - m)
        nmn, nmx = world_bbox(obj)
        return {"object": obj.name, "relation": "snap_floor", "bbox_min": nmn, "bbox_max": nmx}

    tgt = bpy.data.objects.get(target_name)
    if tgt is None:
        return {"error": f"Target object not found: {target_name}"}
    tmn, tmx = world_bbox(tgt)
    tcx, tcy, tcz = (tmn[0] + tmx[0]) * 0.5, (tmn[1] + tmx[1]) * 0.5, (tmn[2] + tmx[2]) * 0.5

    if rel == "on_top_of":
        obj.location.x += tcx - cx
        obj.location.y += tcy - cy
        obj.location.z += (tmx[2] + m) - mn[2]
    elif rel == "underneath":
        obj.location.x += tcx - cx
        obj.location.y += tcy - cy
        obj.location.z += (tmn[2] - m) - mx[2]
    elif rel == "centered_on":
        obj.location.x += tcx - cx
        obj.location.y += tcy - cy
        obj.location.z += tcz - ((mn[2] + mx[2]) * 0.5)
    elif rel in ("flush_right", "flush_against", "beside"):
        obj.location.x += (tmx[0] + m) - mn[0]
        obj.location.y += tcy - cy
        obj.location.z += tmn[2] - mn[2]
    elif rel == "flush_left":
        obj.location.x += (tmn[0] - m) - mx[0]
        obj.location.y += tcy - cy
        obj.location.z += tmn[2] - mn[2]
    elif rel == "flush_front":
        obj.location.x += tcx - cx
        obj.location.y += (tmn[1] - m) - mx[1]
        obj.location.z += tmn[2] - mn[2]
    elif rel == "flush_back":
        obj.location.x += tcx - cx
        obj.location.y += (tmx[1] + m) - mn[1]
        obj.location.z += tmn[2] - mn[2]
    else:
        return {"error": f"Unknown relation `{relation}`."}

    nmn, nmx = world_bbox(obj)
    return {
        "object": obj.name,
        "target": tgt.name,
        "relation": rel,
        "margin": m,
        "bbox_min": nmn,
        "bbox_max": nmx,
    }


def scene_measure(obj_a, obj_b=None):
    """Mide dimensiones, volumen, altura mínima y holguras/solapamientos exactos entre dos objetos."""
    a = bpy.data.objects.get(obj_a) if obj_a else None
    if a is None:
        return {"error": f"Object not found: {obj_a}"}
    amn, amx = world_bbox(a)
    vol_a = 0.0
    if a.type == "MESH" and a.data is not None:
        bm = bmesh.new()
        bm.from_mesh(a.data)
        vol_a = round(abs(float(bm.calc_volume())), 4)
        bm.free()

    res = {
        "object_a": a.name,
        "dimensions_m": [round(float(d), 4) for d in a.dimensions],
        "bbox_min": amn,
        "bbox_max": amx,
        "z_min": amn[2],
        "volume_m3": vol_a,
    }
    if obj_b:
        b = bpy.data.objects.get(obj_b)
        if b is None:
            return {"error": f"Target object not found: {obj_b}"}
        bmn, bmx = world_bbox(b)
        ac = Vector([(amn[i] + amx[i]) * 0.5 for i in range(3)])
        bc = Vector([(bmn[i] + bmx[i]) * 0.5 for i in range(3)])
        gaps = [round(max(0.0, max(amn[i] - bmx[i], bmn[i] - amx[i])), 4) for i in range(3)]
        overlaps = [round(max(0.0, min(amx[i], bmx[i]) - max(amn[i], bmn[i])), 4) for i in range(3)]
        is_overlapping = all(o > 1e-4 for o in overlaps)
        clearance = round(math.sqrt(sum(g * g for g in gaps)), 4)
        res.update(
            {
                "object_b": b.name,
                "center_distance_m": round(float((ac - bc).length), 4),
                "axis_gaps_m": {"x": gaps[0], "y": gaps[1], "z": gaps[2]},
                "surface_clearance_m": 0.0 if is_overlapping else clearance,
                "aabb_overlap": is_overlapping,
                "overlap_depth_m": {"x": overlaps[0], "y": overlaps[1], "z": overlaps[2]},
            }
        )
    return res
