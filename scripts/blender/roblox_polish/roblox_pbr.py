"""Pipeline 1-clic `blender_to_roblox_pbr`: Realize Instances, escala 1 stud=0.28m, Z=0, PBR<=1K y GLB."""

import os

from .audit_polish import audit_mesh, polish_mesh
from .core import Vector, bpy, export_asset, import_external_mesh, mesh_objects, select_only, world_bbox
from .materials_bake import apply_procedural_material

ROBLOX_STUD_METERS = 0.28
ROBLOX_MAX_MESH_PARTS = 175
ROBLOX_MAX_GLB_MB = 20.0
ROBLOX_MAX_STUDS = 2048.0
ROBLOX_MAX_PBR_RES = 1024


def _ensure_geonodes_realize_instances(obj):
    """Inserta `Realize Instances` antes de Group Output en modificadores Geometry Nodes si falta."""
    realized = 0
    for mod in list(obj.modifiers):
        if mod.type != "NODES" or getattr(mod, "node_group", None) is None:
            continue
        ng = mod.node_group
        if any(n.bl_idname == "GeometryNodeRealizeInstances" for n in ng.nodes):
            continue
        out_node = next((n for n in ng.nodes if n.bl_idname == "NodeGroupOutput"), None)
        if out_node is None or not out_node.inputs:
            continue
        geo_in = out_node.inputs[0]
        if not geo_in.is_linked:
            continue
        src_socket = geo_in.links[0].from_socket
        realize = ng.nodes.new("GeometryNodeRealizeInstances")
        ng.links.remove(geo_in.links[0])
        ng.links.new(src_socket, realize.inputs[0])
        ng.links.new(realize.outputs[0], geo_in)
        realized += 1
    return realized


def realize_scene_instances():
    """Convierte instancias, Geometry Nodes, curvas y mallas compartidas en mallas reales editables."""
    log = {"geonodes_realized": 0, "converted_to_mesh": 0, "single_user_meshes": 0}
    convertible = {"MESH", "CURVE", "SURFACE", "FONT", "META"}
    bpy.ops.object.select_all(action="DESELECT")
    for obj in list(bpy.context.scene.objects):
        if obj.instance_type != "NONE":
            obj.select_set(True)
    if bpy.context.selected_objects:
        try:
            bpy.ops.object.duplicates_make_real()
        except Exception:
            pass

    for obj in list(bpy.context.scene.objects):
        if obj.type not in convertible:
            continue
        if obj.type == "MESH" and obj.data is not None and obj.data.users > 1:
            obj.data = obj.data.copy()
            log["single_user_meshes"] += 1
        log["geonodes_realized"] += _ensure_geonodes_realize_instances(obj)
        if obj.type != "MESH" or len(obj.modifiers) > 0:
            select_only(obj)
            try:
                bpy.ops.object.convert(target="MESH")
                log["converted_to_mesh"] += 1
            except Exception:
                pass
    return log


def _scene_bounds(meshes):
    """Devuelve `(min_xyz, max_xyz)` combinado de todas las mallas en coordenadas de mundo."""
    mins = [float("inf")] * 3
    maxs = [float("-inf")] * 3
    for obj in meshes:
        mn, mx = world_bbox(obj)
        for i in range(3):
            mins[i] = min(mins[i], mn[i])
            maxs[i] = max(maxs[i], mx[i])
    return mins, maxs


def _scale_scene_for_roblox(meshes, target_studs=None, studs_to_meters=False):
    """Configura métrica estándar y aplica escala Roblox (`1 stud = 0.28m`) si se solicita."""
    scene = bpy.context.scene
    scene.unit_settings.system = "METRIC"
    scene.unit_settings.scale_length = 1.0
    if not meshes:
        return {"factor": 1.0, "reason": "no_meshes"}

    factor = 1.0
    reason = "metric_preserved"
    if studs_to_meters:
        factor = ROBLOX_STUD_METERS
        reason = "studs_to_meters_0.28"
    elif target_studs is not None and float(target_studs) > 0.0:
        mins, maxs = _scene_bounds(meshes)
        cur_height = max(maxs[2] - mins[2], 1e-5)
        desired_m = float(target_studs) * ROBLOX_STUD_METERS
        factor = desired_m / cur_height
        reason = f"target_height_{float(target_studs):.2f}_studs"

    if abs(factor - 1.0) > 1e-4:
        roots = [o for o in meshes if o.parent is None or o.parent.type != "MESH"]
        for obj in roots:
            obj.scale = (obj.scale.x * factor, obj.scale.y * factor, obj.scale.z * factor)
            obj.location = (obj.location.x * factor, obj.location.y * factor, obj.location.z * factor)
        for obj in meshes:
            select_only(obj)
            bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)

    return {"factor": round(factor, 5), "reason": reason, "stud_meters": ROBLOX_STUD_METERS}


def _bake_metalness_emit(obj, img):
    """Hornea el canal Metallic exacto de Principled BSDF vía shader Emission temporal."""
    restorations = []
    for mat in obj.data.materials:
        if mat is None or not mat.use_nodes:
            continue
        nt = mat.node_tree
        out_node = next((n for n in nt.nodes if n.type == "OUTPUT_MATERIAL"), None)
        bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
        if out_node is None or bsdf is None:
            continue
        orig_links = [(l.from_socket, l.to_socket) for l in out_node.inputs["Surface"].links]
        emit = nt.nodes.new("ShaderNodeEmission")
        met_in = bsdf.inputs.get("Metallic")
        if met_in is not None and met_in.is_linked:
            nt.links.new(met_in.links[0].from_socket, emit.inputs["Color"])
        else:
            val = float(met_in.default_value) if met_in is not None else 0.0
            emit.inputs["Color"].default_value = (val, val, val, 1.0)
        for l in list(out_node.inputs["Surface"].links):
            nt.links.remove(l)
        nt.links.new(emit.outputs["Emission"], out_node.inputs["Surface"])
        tex = nt.nodes.new("ShaderNodeTexImage")
        tex.image = img
        nt.nodes.active = tex
        restorations.append((nt, out_node, orig_links, emit, tex))
    try:
        bpy.ops.object.bake(type="EMIT")
    finally:
        for nt, out_node, orig_links, emit, tex in restorations:
            for l in list(out_node.inputs["Surface"].links):
                nt.links.remove(l)
            for src, dst in orig_links:
                nt.links.new(src, dst)
            nt.nodes.remove(emit)
            nt.nodes.remove(tex)


def _rebind_roblox_pbr_material(obj, map_paths):
    """Asigna un material Principled BSDF limpio con los PNGs horneados para exportar en GLB."""
    mat = bpy.data.materials.new(name=f"RobloxPBR_{obj.name}")
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])

    def _load_tex(path, colorspace):
        img = bpy.data.images.load(path, check_existing=True)
        img.colorspace_settings.name = colorspace
        node = nt.nodes.new("ShaderNodeTexImage")
        node.image = img
        return node

    if "ColorMap" in map_paths:
        tex = _load_tex(map_paths["ColorMap"], "sRGB")
        nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    if "RoughnessMap" in map_paths:
        tex = _load_tex(map_paths["RoughnessMap"], "Non-Color")
        nt.links.new(tex.outputs["Color"], bsdf.inputs["Roughness"])
    if "MetalnessMap" in map_paths:
        tex = _load_tex(map_paths["MetalnessMap"], "Non-Color")
        nt.links.new(tex.outputs["Color"], bsdf.inputs["Metallic"])
    if "NormalMap" in map_paths:
        tex = _load_tex(map_paths["NormalMap"], "Non-Color")
        nmap = nt.nodes.new("ShaderNodeNormalMap")
        nt.links.new(tex.outputs["Color"], nmap.inputs["Color"])
        nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])

    obj.data.materials.clear()
    obj.data.materials.append(mat)
    return mat.name


def _bake_roblox_pbr_for_mesh(obj, bake_dir, res):
    """Hornea ColorMap, NormalMap (OpenGL Y+), RoughnessMap y MetalnessMap <= 1024px y los reconecta."""
    os.makedirs(bake_dir, exist_ok=True)
    scene = bpy.context.scene
    prev_engine = scene.render.engine
    prev_samples = getattr(scene.cycles, "samples", 16) if hasattr(scene, "cycles") else 16
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 16
    scene.render.bake.margin = 8
    scene.render.bake.normal_space = "TANGENT"
    scene.render.bake.normal_r = "POS_X"
    scene.render.bake.normal_g = "POS_Y"
    scene.render.bake.normal_b = "POS_Z"

    if len(obj.data.materials) == 0:
        apply_procedural_material(obj, "stylized_roblox")

    select_only(obj)
    saved = {}
    channels = [
        ("ColorMap", "DIFFUSE", {"COLOR"}, "sRGB"),
        ("NormalMap", "NORMAL", set(), "Non-Color"),
        ("RoughnessMap", "ROUGHNESS", set(), "Non-Color"),
        ("MetalnessMap", "METAL_EMIT", set(), "Non-Color"),
    ]
    try:
        for label, bake_type, pass_filter, cs in channels:
            img = bpy.data.images.new(f"{obj.name}_{label}", width=res, height=res, alpha=False)
            img.colorspace_settings.name = cs
            temp_nodes = []
            try:
                if bake_type == "METAL_EMIT":
                    _bake_metalness_emit(obj, img)
                else:
                    for mat in obj.data.materials:
                        if mat is None or not mat.use_nodes:
                            continue
                        nt = mat.node_tree
                        node = nt.nodes.new("ShaderNodeTexImage")
                        node.image = img
                        nt.nodes.active = node
                        temp_nodes.append((nt, node))
                    if pass_filter:
                        bpy.ops.object.bake(type=bake_type, pass_filter=pass_filter)
                    else:
                        bpy.ops.object.bake(type=bake_type)
                out_path = os.path.abspath(os.path.join(bake_dir, f"{obj.name}_{label}.png"))
                img.filepath_raw = out_path
                img.file_format = "PNG"
                img.save()
                saved[label] = out_path
            finally:
                for nt, node in temp_nodes:
                    nt.nodes.remove(node)
                bpy.data.images.remove(img)
    finally:
        scene.render.engine = prev_engine
        if hasattr(scene, "cycles"):
            scene.cycles.samples = prev_samples

    mat_name = _rebind_roblox_pbr_material(obj, saved)
    saved["_material"] = mat_name
    return saved


def blender_to_roblox_pbr(
    export_path=None,
    bake_pbr_dir=None,
    bake_res=1024,
    max_tris=10_000,
    target_studs=None,
    studs_to_meters=False,
    material_preset=None,
    import_mesh=None,
):
    """Pipeline 1-clic Blender -> Roblox PBR GLB listo para SurfaceAppearance."""
    if bpy is None:
        return {"error": "Must be executed inside Blender's Python environment."}

    imported = import_external_mesh(import_mesh, clear_scene=True) if import_mesh else None
    realize_log = realize_scene_instances()
    meshes = mesh_objects()
    if not meshes:
        return {"error": "No mesh objects found in scene after realizing instances."}

    scale_log = _scale_scene_for_roblox(
        meshes,
        target_studs=target_studs,
        studs_to_meters=bool(studs_to_meters),
    )

    clamped_res = max(256, min(int(bake_res or 1024), ROBLOX_MAX_PBR_RES))
    resolved_export = os.path.abspath(export_path or "roblox_ready.glb")
    if not bake_pbr_dir:
        stem = os.path.splitext(os.path.basename(resolved_export))[0]
        bake_pbr_dir = os.path.join(os.path.dirname(resolved_export), f"{stem}_pbr")
    bake_pbr_dir = os.path.abspath(bake_pbr_dir)

    polish_log = {}
    baked_maps = {}
    for obj in meshes:
        polish_log[obj.name] = polish_mesh(
            obj,
            max_tris=int(max_tris),
            material_preset=material_preset,
        )
        baked_maps[obj.name] = _bake_roblox_pbr_for_mesh(obj, bake_pbr_dir, res=clamped_res)

    exported = export_asset(resolved_export)
    file_size_mb = round(os.path.getsize(exported) / (1024.0 * 1024.0), 3) if os.path.isfile(exported) else 0.0

    reports = [audit_mesh(obj, max_tris=int(max_tris)) for obj in mesh_objects()]
    total_tris = sum(r["tris"] for r in reports)
    mins, maxs = _scene_bounds(mesh_objects())
    dims_m = [round(maxs[i] - mins[i], 3) for i in range(3)]
    dims_studs = [round(d / ROBLOX_STUD_METERS, 2) for d in dims_m]
    max_stud = max(dims_studs) if dims_studs else 0.0

    limits_check = {
        "mesh_parts_ok": len(reports) <= ROBLOX_MAX_MESH_PARTS,
        "tris_per_mesh_ok": all(r["tris"] <= int(max_tris) for r in reports),
        "glb_size_ok": file_size_mb < ROBLOX_MAX_GLB_MB,
        "stud_bounds_ok": max_stud <= ROBLOX_MAX_STUDS,
        "grounded_z0_ok": all(abs(r["bbox_min"][2]) <= 0.05 for r in reports),
        "pbr_res_ok": clamped_res <= ROBLOX_MAX_PBR_RES,
    }

    return {
        "mode": "blender_to_roblox_pbr",
        "roblox_ready": all(limits_check.values()) and all(r["pass"] for r in reports),
        "imported": imported,
        "realized": realize_log,
        "scale": scale_log,
        "pbr_resolution": clamped_res,
        "mesh_count": len(reports),
        "total_tris": total_tris,
        "dimensions_m": dims_m,
        "dimensions_studs": dims_studs,
        "file_size_mb": file_size_mb,
        "limits_check": limits_check,
        "baked_pbr": baked_maps,
        "polished": polish_log,
        "exported": exported,
        "scene_graph": reports,
    }
