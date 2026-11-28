"""Renders de diagnóstico: 4 vistas, hoja de contactos 2x3, quad-view 2x2 y rayos-X de topología."""

import os

from .core import Vector, bmesh, bpy, mesh_objects


def render_four_views(render_dir):
    """Renderiza 4 vistas (front, back, left, iso) centradas en la escena."""
    os.makedirs(render_dir, exist_ok=True)
    scene = bpy.context.scene
    meshes = mesh_objects()
    if not meshes:
        return []

    all_pts = [obj.matrix_world @ Vector(c) for obj in meshes for c in obj.bound_box]
    center = sum(all_pts, Vector((0.0, 0.0, 0.0))) / float(len(all_pts))
    radius = max((p - center).length for p in all_pts) if all_pts else 1.0
    dist = max(radius * 2.6, 1.5)

    cam_data = bpy.data.cameras.new("CockpitAuditCam")
    cam_data.clip_start = max(0.1, dist * 0.001)
    cam_data.clip_end = max(1000.0, dist * 4.0)
    cam_obj = bpy.data.objects.new("CockpitAuditCam", cam_data)
    scene.collection.objects.link(cam_obj)
    prev_cam = scene.camera
    prev_res_x, prev_res_y = scene.render.resolution_x, scene.render.resolution_y
    scene.camera = cam_obj
    scene.render.resolution_x = 512
    scene.render.resolution_y = 512
    scene.render.image_settings.file_format = "JPEG"

    angles = [
        ("front", Vector((0.0, -dist, 0.0))),
        ("back", Vector((0.0, dist, 0.0))),
        ("left", Vector((-dist, 0.0, 0.0))),
        ("iso", Vector((dist * 0.75, -dist * 0.75, dist * 0.55))),
    ]
    rendered = []
    try:
        for label, offset in angles:
            cam_obj.location = center + offset
            direction = center - cam_obj.location
            cam_obj.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
            out_path = os.path.join(render_dir, f"audit_{label}.jpg")
            scene.render.filepath = out_path
            bpy.ops.render.render(write_still=True)
            rendered.append(out_path)
    finally:
        scene.camera = prev_cam
        scene.render.resolution_x = prev_res_x
        scene.render.resolution_y = prev_res_y
        bpy.data.objects.remove(cam_obj, do_unlink=True)
        bpy.data.cameras.remove(cam_data, do_unlink=True)
    return rendered


def render_contact_sheet(out_path, frame_start=None, frame_end=None, tile_size=384):
    """Renderiza 6 fotogramas equiespaciados (0%..100%) en una sola cuadrícula 2x3."""
    scene = bpy.context.scene
    f0 = int(frame_start) if frame_start is not None else int(scene.frame_start)
    f1 = int(frame_end) if frame_end is not None else int(scene.frame_end)
    if f1 <= f0:
        f1 = f0 + 25
    sample_frames = [round(f0 + (f1 - f0) * (i / 5.0)) for i in range(6)]

    meshes = mesh_objects()
    all_pts = [o.matrix_world @ Vector(c) for o in meshes for c in o.bound_box] if meshes else [Vector((0, 0, 1))]
    center = sum(all_pts, Vector((0.0, 0.0, 0.0))) / float(len(all_pts))
    radius = max((p - center).length for p in all_pts) if all_pts else 1.2
    dist = max(radius * 2.8, 2.0)

    cam_data = bpy.data.cameras.new("CockpitSheetCam")
    cam_data.clip_start = max(0.1, dist * 0.001)
    cam_data.clip_end = max(1000.0, dist * 4.0)
    cam_obj = bpy.data.objects.new("CockpitSheetCam", cam_data)
    scene.collection.objects.link(cam_obj)
    cam_obj.location = center + Vector((dist * 0.65, -dist * 0.85, dist * 0.35))
    cam_obj.rotation_euler = (center - cam_obj.location).to_track_quat("-Z", "Y").to_euler()

    prev_cam = scene.camera
    prev_rx, prev_ry = scene.render.resolution_x, scene.render.resolution_y
    prev_fmt = scene.render.image_settings.file_format
    prev_frame = scene.frame_current

    ts = max(192, min(512, int(tile_size)))
    scene.camera = cam_obj
    scene.render.resolution_x = ts
    scene.render.resolution_y = ts
    scene.render.image_settings.file_format = "PNG"

    os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)
    tmp_dir = os.path.dirname(os.path.abspath(out_path))
    cols, rows = 3, 2
    sheet_w, sheet_h = ts * cols, ts * rows
    sheet_pixels = [0.12] * (sheet_w * sheet_h * 4)

    try:
        for idx, fr in enumerate(sample_frames):
            scene.frame_set(fr)
            tmp_tile = os.path.join(tmp_dir, f"_cockpit_tile_{idx}.png")
            scene.render.filepath = tmp_tile
            bpy.ops.render.render(write_still=True)
            img = bpy.data.images.load(tmp_tile)
            try:
                tile_px = list(img.pixels)
                col = idx % cols
                row = 1 - (idx // cols)
                for y in range(ts):
                    dst_y = row * ts + y
                    src_off = y * ts * 4
                    dst_off = (dst_y * sheet_w + col * ts) * 4
                    sheet_pixels[dst_off : dst_off + ts * 4] = tile_px[src_off : src_off + ts * 4]
            finally:
                bpy.data.images.remove(img)
                if os.path.exists(tmp_tile):
                    os.remove(tmp_tile)

        sheet_img = bpy.data.images.new("CockpitContactSheet", width=sheet_w, height=sheet_h, alpha=False)
        try:
            sheet_img.pixels = sheet_pixels
            sheet_img.filepath_raw = out_path
            sheet_img.file_format = "JPEG" if out_path.lower().endswith((".jpg", ".jpeg")) else "PNG"
            sheet_img.save()
        finally:
            bpy.data.images.remove(sheet_img)
    finally:
        scene.frame_set(prev_frame)
        scene.camera = prev_cam
        scene.render.resolution_x = prev_rx
        scene.render.resolution_y = prev_ry
        scene.render.image_settings.file_format = prev_fmt
        bpy.data.objects.remove(cam_obj, do_unlink=True)
        bpy.data.cameras.remove(cam_data, do_unlink=True)

    return {
        "contact_sheet": out_path,
        "frames": sample_frames,
        "grid": "2x3",
        "size": [sheet_w, sheet_h],
    }


def render_quad_view(out_path, tile_size=448, wireframe=True):
    """Combina 4 vistas (front, iso, left, back) en una sola imagen 2x2 con wireframe opcional."""
    scene = bpy.context.scene
    meshes = mesh_objects()
    if not meshes:
        return {"error": "No meshes in scene to render quad view."}

    all_pts = [o.matrix_world @ Vector(c) for o in meshes for c in o.bound_box]
    center = sum(all_pts, Vector((0.0, 0.0, 0.0))) / float(len(all_pts))
    radius = max((p - center).length for p in all_pts) if all_pts else 1.0
    dist = max(radius * 2.7, 1.6)

    cam_data = bpy.data.cameras.new("CockpitQuadCam")
    cam_data.clip_start = max(0.1, dist * 0.001)
    cam_data.clip_end = max(1000.0, dist * 4.0)
    cam_obj = bpy.data.objects.new("CockpitQuadCam", cam_data)
    scene.collection.objects.link(cam_obj)

    prev_cam = scene.camera
    prev_rx, prev_ry = scene.render.resolution_x, scene.render.resolution_y
    prev_fmt = scene.render.image_settings.file_format
    prev_freestyle = getattr(scene.render, "use_freestyle", False)
    ts = max(256, min(512, int(tile_size)))

    scene.camera = cam_obj
    scene.render.resolution_x = ts
    scene.render.resolution_y = ts
    scene.render.image_settings.file_format = "PNG"
    if wireframe and hasattr(scene.render, "use_freestyle"):
        scene.render.use_freestyle = True

    os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)
    tmp_dir = os.path.dirname(os.path.abspath(out_path))
    sheet_w, sheet_h = ts * 2, ts * 2
    sheet_pixels = [0.15] * (sheet_w * sheet_h * 4)

    views = [
        ("front", Vector((0.0, -dist, 0.0)), 0, 1),
        ("iso", Vector((dist * 0.72, -dist * 0.72, dist * 0.52)), 1, 1),
        ("left", Vector((-dist, 0.0, 0.0)), 0, 0),
        ("back", Vector((0.0, dist, 0.0)), 1, 0),
    ]
    try:
        for label, offset, col, row in views:
            cam_obj.location = center + offset
            cam_obj.rotation_euler = (center - cam_obj.location).to_track_quat("-Z", "Y").to_euler()
            tmp_tile = os.path.join(tmp_dir, f"_quad_{label}.png")
            scene.render.filepath = tmp_tile
            bpy.ops.render.render(write_still=True)
            img = bpy.data.images.load(tmp_tile)
            try:
                px = list(img.pixels)
                for y in range(ts):
                    dst_y = row * ts + y
                    s_off = y * ts * 4
                    d_off = (dst_y * sheet_w + col * ts) * 4
                    sheet_pixels[d_off : d_off + ts * 4] = px[s_off : s_off + ts * 4]
            finally:
                bpy.data.images.remove(img)
                if os.path.exists(tmp_tile):
                    os.remove(tmp_tile)

        grid_img = bpy.data.images.new("CockpitQuadGrid", width=sheet_w, height=sheet_h, alpha=False)
        try:
            grid_img.pixels = sheet_pixels
            grid_img.filepath_raw = out_path
            grid_img.file_format = "JPEG" if out_path.lower().endswith((".jpg", ".jpeg")) else "PNG"
            grid_img.save()
        finally:
            bpy.data.images.remove(grid_img)
    finally:
        scene.camera = prev_cam
        scene.render.resolution_x = prev_rx
        scene.render.resolution_y = prev_ry
        scene.render.image_settings.file_format = prev_fmt
        if hasattr(scene.render, "use_freestyle"):
            scene.render.use_freestyle = prev_freestyle
        bpy.data.objects.remove(cam_obj, do_unlink=True)
        bpy.data.cameras.remove(cam_data, do_unlink=True)

    return {
        "quad_view": out_path,
        "layout": "2x2 (TL=front, TR=iso, BL=left, BR=back)",
        "wireframe": bool(wireframe),
        "size": [sheet_w, sheet_h],
    }


def topology_xray(out_path, obj_name=None):
    """Pinta quads (verde), tris/ngons (amarillo) y defectos (rojo) sobre un clon temporal."""
    meshes = mesh_objects()
    src = bpy.data.objects.get(obj_name) if obj_name else (meshes[0] if meshes else None)
    if src is None or src.type != "MESH":
        return {"error": f"Mesh not found for topology_xray: {obj_name}"}

    clone = src.copy()
    clone.data = src.data.copy()
    clone.name = f"_CockpitXray_{src.name}"
    bpy.context.scene.collection.objects.link(clone)

    def make_emit_mat(name, rgba):
        m = bpy.data.materials.new(name)
        m.use_nodes = True
        nt = m.node_tree
        nt.nodes.clear()
        out = nt.nodes.new("ShaderNodeOutputMaterial")
        em = nt.nodes.new("ShaderNodeEmission")
        em.inputs["Color"].default_value = rgba
        em.inputs["Strength"].default_value = 1.2
        nt.links.new(em.outputs["Emission"], out.inputs["Surface"])
        return m

    mat_ok = make_emit_mat("_XrayQuad", (0.12, 0.72, 0.30, 1.0))
    mat_warn = make_emit_mat("_XrayNgon", (0.95, 0.78, 0.12, 1.0))
    mat_err = make_emit_mat("_XrayDefect", (1.0, 0.08, 0.10, 1.0))
    clone.data.materials.clear()
    clone.data.materials.append(mat_ok)
    clone.data.materials.append(mat_warn)
    clone.data.materials.append(mat_err)

    bm = bmesh.new()
    bm.from_mesh(clone.data)
    bm.edges.ensure_lookup_table()
    bm.faces.ensure_lookup_table()
    counts = {"quads": 0, "tris_or_ngons": 0, "defects": 0}
    for f in bm.faces:
        has_nm = any(not e.is_manifold for e in f.edges)
        if has_nm or f.calc_area() < 1e-7:
            f.material_index = 2
            counts["defects"] += 1
        elif len(f.verts) != 4:
            f.material_index = 1
            counts["tris_or_ngons"] += 1
        else:
            f.material_index = 0
            counts["quads"] += 1
    bm.to_mesh(clone.data)
    bm.free()

    hidden = []
    for o in mesh_objects():
        if o != clone and not o.hide_render:
            o.hide_render = True
            hidden.append(o)
    try:
        render_info = render_quad_view(out_path, tile_size=384, wireframe=False)
    finally:
        for o in hidden:
            o.hide_render = False
        bpy.data.objects.remove(clone, do_unlink=True)
        for m in (mat_ok, mat_warn, mat_err):
            bpy.data.materials.remove(m, do_unlink=True)

    return {
        "object": src.name,
        "xray_image": render_info.get("quad_view", out_path),
        "legend": "green=quad, yellow=tri/ngon, red=non-manifold/degenerate",
        "counts": counts,
    }
