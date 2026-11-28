"""Auto-rigging Roblox R15, objetivos IK en espacio de mundo y retargeting Mixamo/BVH."""

import os

from .core import Vector, bpy, export_asset, mesh_objects, select_only

R15_BONE_ALIASES = {
    "LowerTorso": ["mixamorig:Hips", "Hips", "pelvis", "Pelvis", "hip", "root"],
    "UpperTorso": ["mixamorig:Spine2", "mixamorig:Spine1", "Spine2", "Spine1", "spine_02", "chest", "Chest"],
    "Head": ["mixamorig:Head", "Head", "head"],
    "LeftUpperArm": ["mixamorig:LeftArm", "LeftArm", "upperarm_l", "L_UpperArm", "left_shoulder"],
    "LeftLowerArm": ["mixamorig:LeftForeArm", "LeftForeArm", "lowerarm_l", "L_ForeArm", "left_elbow"],
    "LeftHand": ["mixamorig:LeftHand", "LeftHand", "hand_l", "L_Hand", "left_wrist"],
    "RightUpperArm": ["mixamorig:RightArm", "RightArm", "upperarm_r", "R_UpperArm", "right_shoulder"],
    "RightLowerArm": ["mixamorig:RightForeArm", "RightForeArm", "lowerarm_r", "R_ForeArm", "right_elbow"],
    "RightHand": ["mixamorig:RightHand", "RightHand", "hand_r", "R_Hand", "right_wrist"],
    "LeftUpperLeg": ["mixamorig:LeftUpLeg", "LeftUpLeg", "thigh_l", "L_Thigh", "left_hip"],
    "LeftLowerLeg": ["mixamorig:LeftLeg", "LeftLeg", "calf_l", "L_Shin", "left_knee"],
    "LeftFoot": ["mixamorig:LeftFoot", "LeftFoot", "foot_l", "L_Foot", "left_ankle"],
    "RightUpperLeg": ["mixamorig:RightUpLeg", "RightUpLeg", "thigh_r", "R_Thigh", "right_hip"],
    "RightLowerLeg": ["mixamorig:RightLeg", "RightLeg", "calf_r", "R_Shin", "right_knee"],
    "RightFoot": ["mixamorig:RightFoot", "RightFoot", "foot_r", "R_Foot", "right_ankle"],
}


def build_roblox_r15_rig(mesh_objs):
    """Genera una armadura estándar Roblox R15 ajustada al AABB y asigna pesos automáticos."""
    if not mesh_objs:
        return None
    all_pts = [o.matrix_world @ Vector(c) for o in mesh_objs for c in o.bound_box]
    min_x = min(p.x for p in all_pts)
    max_x = max(p.x for p in all_pts)
    min_z = min(p.z for p in all_pts)
    max_z = max(p.z for p in all_pts)
    cx = (min_x + max_x) * 0.5
    cy = sum(p.y for p in all_pts) / float(len(all_pts))
    h = max(max_z - min_z, 0.5)
    w = max(max_x - min_x, 0.3)

    arm_data = bpy.data.armatures.new("RobloxR15Rig")
    arm_obj = bpy.data.objects.new("RobloxR15Rig", arm_data)
    bpy.context.scene.collection.objects.link(arm_obj)
    select_only(arm_obj)
    bpy.ops.object.mode_set(mode="EDIT")
    eb = arm_data.edit_bones

    def add_bone(name, head, tail, parent=None):
        b = eb.new(name)
        b.head = Vector(head)
        b.tail = Vector(tail)
        if parent is not None:
            b.parent = parent
        return b

    hip_z = min_z + h * 0.48
    chest_z = min_z + h * 0.72
    neck_z = min_z + h * 0.82
    head_top = min_z + h * 0.98
    sh_x = w * 0.24
    hip_x = w * 0.11

    lower_torso = add_bone("LowerTorso", (cx, cy, hip_z), (cx, cy, min_z + h * 0.58))
    upper_torso = add_bone("UpperTorso", (cx, cy, min_z + h * 0.58), (cx, cy, neck_z), lower_torso)
    add_bone("Head", (cx, cy, neck_z), (cx, cy, head_top), upper_torso)

    for side, sgn in [("Left", -1.0), ("Right", 1.0)]:
        ua = add_bone(
            f"{side}UpperArm",
            (cx + sgn * sh_x, cy, chest_z),
            (cx + sgn * (sh_x + w * 0.13), cy, min_z + h * 0.58),
            upper_torso,
        )
        la = add_bone(
            f"{side}LowerArm",
            ua.tail,
            (cx + sgn * (sh_x + w * 0.22), cy, min_z + h * 0.45),
            ua,
        )
        add_bone(
            f"{side}Hand",
            la.tail,
            (cx + sgn * (sh_x + w * 0.27), cy, min_z + h * 0.39),
            la,
        )
        ul = add_bone(
            f"{side}UpperLeg",
            (cx + sgn * hip_x, cy, hip_z),
            (cx + sgn * hip_x, cy, min_z + h * 0.25),
            lower_torso,
        )
        ll = add_bone(
            f"{side}LowerLeg",
            ul.tail,
            (cx + sgn * hip_x, cy, min_z + h * 0.06),
            ul,
        )
        add_bone(
            f"{side}Foot",
            ll.tail,
            (cx + sgn * hip_x, cy - h * 0.06, min_z),
            ll,
        )

    bpy.ops.object.mode_set(mode="OBJECT")
    bpy.ops.object.select_all(action="DESELECT")
    for m in mesh_objs:
        m.select_set(True)
    arm_obj.select_set(True)
    bpy.context.view_layer.objects.active = arm_obj
    try:
        bpy.ops.object.parent_set(type="ARMATURE_AUTO")
    except Exception:
        bpy.ops.object.parent_set(type="ARMATURE_ENVELOPE")
    return arm_obj.name


def find_r15_armature(armature_name=None):
    """Localiza una armadura por nombre o devuelve la primera armadura presente en la escena."""
    if armature_name and armature_name in bpy.data.objects:
        obj = bpy.data.objects[armature_name]
        if obj.type == "ARMATURE":
            return obj
    for obj in bpy.context.scene.objects:
        if obj.type == "ARMATURE":
            return obj
    return None


def setup_r15_ik(armature_name=None):
    """Configura objetivos IK Empty (manos, pies, cadera y LookAt) sobre un rig R15."""
    arm = find_r15_armature(armature_name)
    if arm is None:
        meshes = mesh_objects()
        if not meshes:
            return {"error": "No armature or mesh found to build Roblox R15 IK rig."}
        arm_name = build_roblox_r15_rig(meshes)
        arm = bpy.data.objects.get(arm_name)

    select_only(arm)
    bpy.ops.object.mode_set(mode="POSE")
    created_targets = {}

    ik_specs = [
        ("IK_Hand_L", "LeftLowerArm", 2),
        ("IK_Hand_R", "RightLowerArm", 2),
        ("IK_Foot_L", "LeftLowerLeg", 2),
        ("IK_Foot_R", "RightLowerLeg", 2),
    ]
    for tgt_name, bone_name, chain_len in ik_specs:
        pb = arm.pose.bones.get(bone_name)
        if pb is None:
            continue
        world_tail = arm.matrix_world @ pb.tail
        empty = bpy.data.objects.get(tgt_name)
        if empty is None:
            empty = bpy.data.objects.new(tgt_name, None)
            empty.empty_display_type = "SPHERE"
            empty.empty_display_size = 0.08
            bpy.context.scene.collection.objects.link(empty)
        empty.location = world_tail
        con = pb.constraints.new("IK")
        con.name = f"Cockpit_{tgt_name}"
        con.target = empty
        con.chain_count = chain_len
        created_targets[tgt_name] = [round(float(v), 3) for v in world_tail]

    if (hip_pb := arm.pose.bones.get("LowerTorso")) is not None:
        wpos = arm.matrix_world @ hip_pb.head
        hip_e = bpy.data.objects.get("IK_Hip") or bpy.data.objects.new("IK_Hip", None)
        if hip_e.name not in bpy.context.scene.collection.objects:
            bpy.context.scene.collection.objects.link(hip_e)
        hip_e.location = wpos
        c = hip_pb.constraints.new("COPY_LOCATION")
        c.target = hip_e
        created_targets["IK_Hip"] = [round(float(v), 3) for v in wpos]

    if (head_pb := arm.pose.bones.get("Head")) is not None:
        wpos = (arm.matrix_world @ head_pb.head) + Vector((0.0, -1.5, 0.0))
        look_e = bpy.data.objects.get("IK_LookAt") or bpy.data.objects.new("IK_LookAt", None)
        if look_e.name not in bpy.context.scene.collection.objects:
            bpy.context.scene.collection.objects.link(look_e)
        look_e.location = wpos
        c = head_pb.constraints.new("DAMPED_TRACK")
        c.target = look_e
        c.track_axis = "TRACK_NEGATIVE_Z"
        created_targets["IK_LookAt"] = [round(float(v), 3) for v in wpos]

    bpy.ops.object.mode_set(mode="OBJECT")
    return {
        "armature": arm.name,
        "ik_targets": created_targets,
        "hint": "Animate by keyframing .location (x,y,z) on IK_Hand_L/R, IK_Foot_L/R, IK_Hip, IK_LookAt, then render_contact_sheet() to verify.",
    }


def retarget_to_r15(source_anim_path, export_path=None, floor_clamp=True):
    """Importa animaciones Mixamo/BVH/FBX, mapea huesos a R15, hornea keyframes y sujeta Z>=0."""
    if not source_anim_path or not os.path.isfile(source_anim_path):
        return {"error": f"Animation source not found: {source_anim_path}"}

    target_arm = find_r15_armature()
    if target_arm is None:
        meshes = mesh_objects()
        if not meshes:
            return {"error": "No Roblox R15 armature or mesh in scene to retarget onto."}
        target_arm = bpy.data.objects.get(build_roblox_r15_rig(meshes))

    before_objs = set(bpy.context.scene.objects)
    ext = os.path.splitext(source_anim_path)[1].lower()
    if ext == ".bvh":
        bpy.ops.import_anim.bvh(filepath=source_anim_path)
    else:
        bpy.ops.import_scene.fbx(filepath=source_anim_path)

    new_objs = [o for o in bpy.context.scene.objects if o not in before_objs]
    src_arm = next((o for o in new_objs if o.type == "ARMATURE"), None)
    if src_arm is None:
        return {"error": "Imported animation file did not contain an Armature."}

    src_bones_low = {b.name.lower(): b.name for b in src_arm.pose.bones}
    mapped = {}
    select_only(target_arm)
    bpy.ops.object.mode_set(mode="POSE")

    for r15_bone, aliases in R15_BONE_ALIASES.items():
        pb = target_arm.pose.bones.get(r15_bone)
        if pb is None:
            continue
        match_name = next((src_bones_low[a.lower()] for a in aliases if a.lower() in src_bones_low), None)
        if match_name is None:
            continue
        c_rot = pb.constraints.new("COPY_ROTATION")
        c_rot.target = src_arm
        c_rot.subtarget = match_name
        c_rot.target_space = "WORLD"
        c_rot.owner_space = "WORLD"
        if r15_bone == "LowerTorso":
            c_loc = pb.constraints.new("COPY_LOCATION")
            c_loc.target = src_arm
            c_loc.subtarget = match_name
            c_loc.target_space = "WORLD"
            c_loc.owner_space = "WORLD"
        mapped[r15_bone] = match_name

    f0, f1 = int(bpy.context.scene.frame_start), int(bpy.context.scene.frame_end)
    if src_arm.animation_data and src_arm.animation_data.action:
        fr = src_arm.animation_data.action.frame_range
        f0, f1 = int(fr[0]), max(int(fr[1]), int(fr[0]) + 1)

    bpy.ops.nla.bake(
        frame_start=f0,
        frame_end=f1,
        only_selected=False,
        visual_keying=True,
        clear_constraints=True,
        bake_types={"POSE"},
    )
    bpy.ops.object.mode_set(mode="OBJECT")

    if floor_clamp and target_arm.animation_data and target_arm.animation_data.action:
        for fc in target_arm.animation_data.action.fcurves:
            if fc.data_path.endswith("location") and fc.array_index == 2:
                for kp in fc.keyframe_points:
                    if kp.co[1] < 0.0:
                        kp.co[1] = 0.0
                fc.update()

    for obj in new_objs:
        bpy.data.objects.remove(obj, do_unlink=True)

    exported = export_asset(export_path) if export_path else None
    return {
        "target_armature": target_arm.name,
        "mapped_bones": mapped,
        "frame_range": [f0, f1],
        "floor_clamped": floor_clamp,
        "exported": exported,
    }
