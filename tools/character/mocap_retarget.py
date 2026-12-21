"""
Universal BVH motion-capture retargeter and character-space pose animator with automatic
foot-to-floor grounding for MPFB2 / standard humanoid rigs.
"""
import bpy
import math
from mathutils import Euler, Vector


# Canonical MPFB2 game_engine (53-bone UE/Mixamo) + default-rig aliases -> universal humanoid slot
MPFB2_SLOTS = {
    "hips": ("pelvis", "root"),
    "spine": ("spine_01", "spine05"),
    "chest": ("spine_02", "spine03"),
    "upper_chest": ("spine_03", "spine01"),
    "neck": ("neck_01", "neck01"),
    "head": ("head",),
    "clavicle_l": ("clavicle_l", "clavicle.L"),
    "upper_arm_l": ("upperarm_l", "upperarm01.L"),
    "forearm_l": ("lowerarm_l", "lowerarm01.L"),
    "hand_l": ("hand_l", "wrist.L"),
    "clavicle_r": ("clavicle_r", "clavicle.R"),
    "upper_arm_r": ("upperarm_r", "upperarm01.R"),
    "forearm_r": ("lowerarm_r", "lowerarm01.R"),
    "hand_r": ("hand_r", "wrist.R"),
    "thigh_l": ("thigh_l", "upperleg01.L"),
    "calf_l": ("calf_l", "lowerleg01.L"),
    "foot_l": ("foot_l", "foot.L"),
    "thigh_r": ("thigh_r", "upperleg01.R"),
    "calf_r": ("calf_r", "lowerleg01.R"),
    "foot_r": ("foot_r", "foot.R"),
}

# Common CMU / Mixamo BVH bone names -> universal humanoid slot
BVH_TO_SLOT = {
    "hips": "hips", "root": "hips", "pelvis": "hips",
    "spine": "spine", "lowerback": "spine", "spine1": "chest", "spine2": "upper_chest",
    "chest": "chest", "neck": "neck", "neck1": "neck", "head": "head",
    "leftshoulder": "clavicle_l", "lcollar": "clavicle_l",
    "leftarm": "upper_arm_l", "leftuparm": "upper_arm_l", "lshldr": "upper_arm_l",
    "leftforearm": "forearm_l", "lforearm": "forearm_l",
    "lefthand": "hand_l", "lhand": "hand_l",
    "rightshoulder": "clavicle_r", "rcollar": "clavicle_r",
    "rightarm": "upper_arm_r", "rightuparm": "upper_arm_r", "rshldr": "upper_arm_r",
    "rightforearm": "forearm_r", "rforearm": "forearm_r",
    "righthand": "hand_r", "rhand": "hand_r",
    "leftupleg": "thigh_l", "lthigh": "thigh_l",
    "leftleg": "calf_l", "lshin": "calf_l",
    "leftfoot": "foot_l", "lfoot": "foot_l",
    "rightupleg": "thigh_r", "rthigh": "thigh_r",
    "rightleg": "calf_r", "rshin": "calf_r",
    "rightfoot": "foot_r", "rfoot": "foot_r",
}


def resolve_slot_map(rig):
    """Map universal humanoid slot names to actual bone names in `rig`."""
    names = {b.name for b in rig.data.bones}
    out = {}
    for slot, aliases in MPFB2_SLOTS.items():
        for bname in aliases:
            if bname in names:
                out[slot] = bname
                break
    return out


def char_rot_to_bone_euler(rig, rest_mats, bone_name, rx_deg, ry_deg, rz_deg):
    """Convert intuitive character-space Euler (+X=Left, -Y=Forward, +Z=Up) into bone local space."""
    R_char = Euler((math.radians(rx_deg), math.radians(ry_deg), math.radians(rz_deg)), "XYZ").to_matrix()
    R_rest = rest_mats[bone_name]
    return (R_rest.inverted() @ R_char @ R_rest).to_euler("XYZ")


def ground_lowest_foot(rig, body_obj, floor_z=0.0):
    """Shift rig Z so the lowest vertex of the deformed body touches floor_z cleanly (no floating/clipping)."""
    depsgraph = bpy.context.evaluated_depsgraph_get()
    eval_obj = body_obj.evaluated_get(depsgraph)
    me = eval_obj.to_mesh()
    min_z = min((eval_obj.matrix_world @ v.co).z for v in me.vertices)
    eval_obj.to_mesh_clear()
    rig.location.z += (floor_z - min_z)


def retarget_bvh(rig, bvh_path, frame_start=1, scale_bvh=0.055):
    """Import a real human BVH mocap clip and retarget world-space bone orientations onto `rig`."""
    before = set(bpy.data.objects)
    bpy.ops.import_anim.bvh(filepath=bvh_path, global_scale=scale_bvh, use_fps_scale=True)
    src_arm = next(o for o in bpy.data.objects if o not in before and o.type == "ARMATURE")

    slot_map = resolve_slot_map(rig)
    pairs = []
    for sb in src_arm.data.bones:
        key = sb.name.lower().replace("mixamorig:", "").replace("_", "").replace(".", "")
        slot = BVH_TO_SLOT.get(key)
        if slot and slot in slot_map:
            pairs.append((sb.name, slot_map[slot]))

    if not src_arm.animation_data or not src_arm.animation_data.action:
        bpy.data.objects.remove(src_arm, do_unlink=True)
        return 0

    f_start = int(src_arm.animation_data.action.frame_range[0])
    f_end = int(src_arm.animation_data.action.frame_range[1])

    # Add Copy Rotation constraints in WORLD space, bake onto target rig, then remove helper BVH armature!
    for sb_name, tb_name in pairs:
        pb = rig.pose.bones[tb_name]
        c = pb.constraints.new("COPY_ROTATION")
        c.target = src_arm
        c.subtarget = sb_name
        c.target_space = "WORLD"
        c.owner_space = "WORLD"

    bpy.ops.object.select_all(action="DESELECT")
    rig.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.nla.bake(
        frame_start=frame_start,
        frame_end=frame_start + (f_end - f_start),
        only_selected=False,
        visual_keying=True,
        clear_constraints=True,
        bake_types={"POSE"},
    )
    bpy.data.objects.remove(src_arm, do_unlink=True)
    return len(pairs)
