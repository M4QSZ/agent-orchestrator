"""Materiales procedurales, bake PBR delighted y Cage Atlas OpenGL Y+ para Roblox SurfaceAppearance."""

import math
import os

from .core import bpy, mesh_objects, select_only


def apply_procedural_material(obj, preset):
    """Asigna un material procedural (`metal`, `wood`, `stone` o `stylized_roblox`) a `obj`."""
    preset_low = preset.strip().lower()
    mat_name = f"CockpitMat_{preset_low}"
    mat = bpy.data.materials.new(name=mat_name)
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()

    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])

    tex_coord = nt.nodes.new("ShaderNodeTexCoord")
    noise = nt.nodes.new("ShaderNodeTexNoise")
    bump = nt.nodes.new("ShaderNodeBump")
    nt.links.new(tex_coord.outputs["Object"], noise.inputs["Vector"])

    if preset_low == "metal":
        bsdf.inputs["Base Color"].default_value = (0.62, 0.65, 0.70, 1.0)
        bsdf.inputs["Metallic"].default_value = 0.92
        noise.inputs["Scale"].default_value = 18.0
        noise.inputs["Detail"].default_value = 8.0
        ramp = nt.nodes.new("ShaderNodeValToRGB")
        ramp.color_ramp.elements[0].color = (0.18, 0.18, 0.18, 1.0)
        ramp.color_ramp.elements[1].color = (0.42, 0.42, 0.42, 1.0)
        nt.links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
        nt.links.new(ramp.outputs["Color"], bsdf.inputs["Roughness"])
        bump.inputs["Strength"].default_value = 0.08
    elif preset_low == "wood":
        mapping = nt.nodes.new("ShaderNodeMapping")
        mapping.inputs["Scale"].default_value = (2.0, 12.0, 2.0)
        nt.links.new(tex_coord.outputs["Object"], mapping.inputs["Vector"])
        nt.links.new(mapping.outputs["Vector"], noise.inputs["Vector"])
        noise.inputs["Scale"].default_value = 8.0
        noise.inputs["Distortion"].default_value = 1.6
        ramp = nt.nodes.new("ShaderNodeValToRGB")
        ramp.color_ramp.elements[0].color = (0.16, 0.08, 0.03, 1.0)
        ramp.color_ramp.elements[1].color = (0.38, 0.21, 0.09, 1.0)
        nt.links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
        nt.links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])
        bsdf.inputs["Roughness"].default_value = 0.68
        bump.inputs["Strength"].default_value = 0.18
    elif preset_low == "stone":
        vor = nt.nodes.new("ShaderNodeTexVoronoi")
        vor.inputs["Scale"].default_value = 12.0
        nt.links.new(tex_coord.outputs["Object"], vor.inputs["Vector"])
        ramp = nt.nodes.new("ShaderNodeValToRGB")
        ramp.color_ramp.elements[0].color = (0.22, 0.23, 0.25, 1.0)
        ramp.color_ramp.elements[1].color = (0.46, 0.47, 0.49, 1.0)
        nt.links.new(vor.outputs["Distance"], ramp.inputs["Fac"])
        nt.links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])
        bsdf.inputs["Roughness"].default_value = 0.85
        bump.inputs["Strength"].default_value = 0.28
    else:
        ramp = nt.nodes.new("ShaderNodeValToRGB")
        ramp.color_ramp.elements[0].color = (0.20, 0.42, 0.78, 1.0)
        ramp.color_ramp.elements[1].color = (0.32, 0.56, 0.90, 1.0)
        noise.inputs["Scale"].default_value = 6.0
        nt.links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
        nt.links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])
        bsdf.inputs["Roughness"].default_value = 0.52
        bump.inputs["Strength"].default_value = 0.05

    nt.links.new(noise.outputs["Fac"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])

    obj.data.materials.clear()
    obj.data.materials.append(mat)
    return mat_name


def bake_pbr_maps(obj, bake_dir, res=1024):
    """Hornea mapas Albedo delighted (solo COLOR), Roughness, Normal y AO para Roblox."""
    os.makedirs(bake_dir, exist_ok=True)
    scene = bpy.context.scene
    prev_engine = scene.render.engine
    prev_samples = getattr(scene.cycles, "samples", 16) if hasattr(scene, "cycles") else 16
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 16
    scene.render.bake.margin = 8

    if len(obj.data.materials) == 0:
        apply_procedural_material(obj, "stylized_roblox")

    select_only(obj)
    saved = {}
    maps = [
        ("albedo", "DIFFUSE", {"COLOR"}, "sRGB"),
        ("roughness", "ROUGHNESS", set(), "Non-Color"),
        ("normal", "NORMAL", set(), "Non-Color"),
        ("ao", "AO", set(), "Non-Color"),
    ]
    try:
        for label, bake_type, pass_filter, colorspace in maps:
            img_name = f"{obj.name}_{label}"
            img = bpy.data.images.new(img_name, width=res, height=res, alpha=False)
            img.colorspace_settings.name = colorspace
            temp_nodes = []
            for mat in obj.data.materials:
                if mat is None or not mat.use_nodes:
                    continue
                nt = mat.node_tree
                node = nt.nodes.new("ShaderNodeTexImage")
                node.image = img
                nt.nodes.active = node
                temp_nodes.append((nt, node))
            try:
                if bake_type == "DIFFUSE":
                    bpy.ops.object.bake(type="DIFFUSE", pass_filter=pass_filter)
                else:
                    bpy.ops.object.bake(type=bake_type)
                out_path = os.path.join(bake_dir, f"{obj.name}_{label}.png")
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
    return saved


def bake_cage_atlas(atlas_dir, res=1024, cage_extrusion=0.05):
    """Empaqueta UVs en un atlas único y hornea mapas PBR con normales OpenGL Y+ (1 draw call)."""
    os.makedirs(atlas_dir, exist_ok=True)
    meshes = mesh_objects()
    if not meshes:
        return {"error": "No meshes in scene for cage atlas bake."}

    bpy.ops.object.select_all(action="DESELECT")
    for m in meshes:
        m.select_set(True)
    bpy.context.view_layer.objects.active = meshes[0]

    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(66.0), island_margin=0.025)
    try:
        bpy.ops.uv.average_islands_scale()
        bpy.ops.uv.pack_islands(margin=0.025)
    except Exception:
        pass
    bpy.ops.object.mode_set(mode="OBJECT")

    scene = bpy.context.scene
    prev_engine = scene.render.engine
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 16
    scene.render.bake.margin = 8
    scene.render.bake.use_cage = True
    scene.render.bake.cage_extrusion = float(cage_extrusion)
    scene.render.bake.normal_space = "TANGENT"
    scene.render.bake.normal_r = "POS_X"
    scene.render.bake.normal_g = "POS_Y"
    scene.render.bake.normal_b = "POS_Z"

    saved = {}
    channels = [
        ("ColorMap", "DIFFUSE", {"COLOR"}, "sRGB"),
        ("NormalMap", "NORMAL", set(), "Non-Color"),
        ("RoughnessMap", "ROUGHNESS", set(), "Non-Color"),
        ("MetalnessMap", "GLOSSY", {"COLOR"}, "Non-Color"),
    ]
    try:
        for label, bake_type, pass_filter, cs in channels:
            img = bpy.data.images.new(f"Atlas_{label}", width=int(res), height=int(res), alpha=False)
            img.colorspace_settings.name = cs
            temp_nodes = []
            for m in meshes:
                if len(m.data.materials) == 0:
                    apply_procedural_material(m, "stylized_roblox")
                for mat in m.data.materials:
                    if mat is None or not mat.use_nodes:
                        continue
                    nt = mat.node_tree
                    node = nt.nodes.new("ShaderNodeTexImage")
                    node.image = img
                    nt.nodes.active = node
                    temp_nodes.append((nt, node))
            try:
                if pass_filter:
                    bpy.ops.object.bake(type=bake_type, pass_filter=pass_filter)
                else:
                    bpy.ops.object.bake(type=bake_type)
                out_path = os.path.join(atlas_dir, f"Atlas_{label}.png")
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

    return {
        "atlas_dir": atlas_dir,
        "resolution": int(res),
        "normal_convention": "OpenGL (+X, +Y, +Z) for Roblox SurfaceAppearance",
        "cage_extrusion": float(cage_extrusion),
        "maps": saved,
    }
