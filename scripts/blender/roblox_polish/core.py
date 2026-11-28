"""Utilidades base de escena Blender, importación/exportación y checkpoints atómicos."""

import os
import tempfile

try:
    import bpy
    import bmesh
    from mathutils import Vector
except ImportError:
    bpy = None
    bmesh = None
    Vector = None


def mesh_objects():
    """Devuelve todos los objetos MESH con geometría válida en la escena activa."""
    return [obj for obj in bpy.context.scene.objects if obj.type == "MESH" and obj.data is not None]


def select_only(obj):
    """Selecciona únicamente `obj` y lo establece como objeto activo."""
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj


def tri_count(obj):
    """Cuenta triángulos evaluados (incluyendo modificadores) de un objeto MESH."""
    depsgraph = bpy.context.evaluated_depsgraph_get()
    eval_obj = obj.evaluated_get(depsgraph)
    mesh = eval_obj.to_mesh()
    try:
        mesh.calc_loop_triangles()
        return len(mesh.loop_triangles)
    finally:
        eval_obj.to_mesh_clear()


def world_bbox(obj):
    """Calcula la caja delimitadora AABB en coordenadas de mundo `(min, max)`."""
    pts = [obj.matrix_world @ Vector(c) for c in obj.bound_box]
    mn = [round(min(p[i] for p in pts), 3) for i in range(3)]
    mx = [round(max(p[i] for p in pts), 3) for i in range(3)]
    return mn, mx


def check_uv_quality(obj):
    """Verifica existencia de mapa UV y cuenta coordenadas fuera de `[0, 1]`."""
    if len(obj.data.uv_layers) == 0:
        return False, 0, True
    uv_layer = obj.data.uv_layers.active.data
    oob = 0
    for loop_uv in uv_layer:
        u, v = loop_uv.uv.x, loop_uv.uv.y
        if u < -0.02 or u > 1.02 or v < -0.02 or v > 1.02:
            oob += 1
    return True, oob, False


def export_asset(export_path):
    """Exporta la escena en formato `.glb` o `.fbx` con texturas incrustadas."""
    os.makedirs(os.path.dirname(os.path.abspath(export_path)), exist_ok=True)
    ext = os.path.splitext(export_path)[1].lower()
    if ext == ".fbx":
        bpy.ops.export_scene.fbx(
            filepath=export_path,
            use_selection=False,
            apply_scale_options="FBX_SCALE_ALL",
            path_mode="COPY",
            embed_textures=True,
        )
    else:
        bpy.ops.export_scene.gltf(
            filepath=export_path,
            export_format="GLB",
            export_apply=True,
        )
    return export_path


def import_external_mesh(mesh_path, clear_scene=True):
    """Importa una malla externa `.glb/.gltf/.obj/.fbx/.stl` para pulido en un paso."""
    if bpy is None or not mesh_path:
        return None
    abs_path = os.path.abspath(mesh_path)
    if not os.path.isfile(abs_path):
        raise FileNotFoundError(f"Mesh not found: {abs_path}")
    if clear_scene:
        bpy.ops.object.select_all(action="SELECT")
        bpy.ops.object.delete(use_global=False)
    ext = os.path.splitext(abs_path)[1].lower()
    if ext in (".glb", ".gltf"):
        bpy.ops.import_scene.gltf(filepath=abs_path)
    elif ext == ".obj":
        if hasattr(bpy.ops.wm, "obj_import"):
            bpy.ops.wm.obj_import(filepath=abs_path)
        else:
            bpy.ops.import_scene.obj(filepath=abs_path)
    elif ext == ".fbx":
        bpy.ops.import_scene.fbx(filepath=abs_path)
    elif ext == ".stl":
        if hasattr(bpy.ops.wm, "stl_import"):
            bpy.ops.wm.stl_import(filepath=abs_path)
        else:
            bpy.ops.import_mesh.stl(filepath=abs_path)
    else:
        raise ValueError(f"Unsupported mesh format '{ext}' (use .glb/.gltf/.obj/.fbx/.stl)")
    return abs_path


def scene_checkpoint(tag="default"):
    """Guarda un snapshot rápido del archivo `.blend` activo antes de operaciones destructivas."""
    safe_tag = "".join(c if c.isalnum() or c in "-_" else "_" for c in str(tag))[:40] or "default"
    cp_dir = os.path.join(tempfile.gettempdir(), "cockpit_blend_checkpoints")
    os.makedirs(cp_dir, exist_ok=True)
    cp_path = os.path.join(cp_dir, f"{safe_tag}.blend")
    bpy.ops.wm.save_as_mainfile(filepath=cp_path, copy=True)
    return {"checkpoint": cp_path, "tag": safe_tag, "ok": True}


def scene_undo(tag="default"):
    """Restaura un snapshot `.blend` guardado previamente con `scene_checkpoint`."""
    safe_tag = "".join(c if c.isalnum() or c in "-_" else "_" for c in str(tag))[:40] or "default"
    cp_path = os.path.join(tempfile.gettempdir(), "cockpit_blend_checkpoints", f"{safe_tag}.blend")
    if not os.path.isfile(cp_path):
        return {"error": f"Checkpoint `{safe_tag}` not found at {cp_path}"}
    bpy.ops.wm.open_mainfile(filepath=cp_path)
    return {"restored": cp_path, "tag": safe_tag, "ok": True}
