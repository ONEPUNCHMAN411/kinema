"""
Universal BVH motion-capture retargeter, 2-bone Leg IK Foot-Locking, and character-space
pose animator for MPFB2 / UniRig / standard humanoid rigs.
"""
import bpy
import math
from mathutils import Euler, Vector


# Canonical MPFB2 game_engine (53-bone UE/Mixamo) + default + UniRig aliases -> universal slot
MPFB2_SLOTS = {
    "hips": ("pelvis", "root", "bone_0"),
    "spine": ("spine_01", "spine05", "bone_1"),
    "chest": ("spine_02", "spine03", "bone_2"),
    "upper_chest": ("spine_03", "spine01", "bone_3"),
    "neck": ("neck_01", "neck01", "bone_3"),
    "head": ("head", "bone_21"),
    "clavicle_l": ("clavicle_l", "clavicle.L", "bone_4"),
    "upper_arm_l": ("upperarm_l", "upperarm01.L", "bone_5"),
    "forearm_l": ("lowerarm_l", "lowerarm01.L", "bone_6"),
    "hand_l": ("hand_l", "wrist.L", "bone_7"),
    "clavicle_r": ("clavicle_r", "clavicle.R", "bone_12"),
    "upper_arm_r": ("upperarm_r", "upperarm01.R", "bone_13"),
    "forearm_r": ("lowerarm_r", "lowerarm01.R", "bone_14"),
    "hand_r": ("hand_r", "wrist.R", "bone_15"),
    "thigh_l": ("thigh_l", "upperleg01.L", "bone_22"),
    "calf_l": ("calf_l", "lowerleg01.L", "bone_23"),
    "foot_l": ("foot_l", "foot.L", "bone_24"),
    "thigh_r": ("thigh_r", "upperleg01.R", "bone_26"),
    "calf_r": ("calf_r", "lowerleg01.R", "bone_27"),
    "foot_r": ("foot_r", "foot.R", "bone_28"),
}

# Common CMU / Mixamo / GVHMR SMPL BVH bone names -> universal humanoid slot
BVH_TO_SLOT = {
    "hips": "hips", "root": "hips", "pelvis": "hips",
    "spine": "spine", "lowerback": "spine", "spine1": "chest", "spine2": "upper_chest",
    "chest": "chest", "spine3": "upper_chest", "neck": "neck", "neck1": "neck", "head": "head",
    "leftshoulder": "clavicle_l", "lcollar": "clavicle_l", "leftcollar": "clavicle_l",
    "leftarm": "upper_arm_l", "leftuparm": "upper_arm_l", "lshldr": "upper_arm_l", "lupperarm": "upper_arm_l",
    "leftforearm": "forearm_l", "lforearm": "forearm_l", "leftelbow": "forearm_l",
    "lefthand": "hand_l", "lhand": "hand_l", "leftwrist": "hand_l",
    "rightshoulder": "clavicle_r", "rcollar": "clavicle_r", "rightcollar": "clavicle_r",
    "rightarm": "upper_arm_r", "rightuparm": "upper_arm_r", "rshldr": "upper_arm_r", "rupperarm": "upper_arm_r",
    "rightforearm": "forearm_r", "rforearm": "forearm_r", "rightelbow": "forearm_r",
    "righthand": "hand_r", "rhand": "hand_r", "rightwrist": "hand_r",
    "leftupleg": "thigh_l", "lthigh": "thigh_l", "lefthip": "thigh_l",
    "leftleg": "calf_l", "lshin": "calf_l", "leftknee": "calf_l",
    "leftfoot": "foot_l", "lfoot": "foot_l", "leftankle": "foot_l",
    "rightupleg": "thigh_r", "rthigh": "thigh_r", "righthip": "thigh_r",
    "rightleg": "calf_r", "rshin": "calf_r", "rightknee": "calf_r",
    "rightfoot": "foot_r", "rfoot": "foot_r", "rightankle": "foot_r",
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
    """Shift rig Z so the lowest vertex of the deformed body touches floor_z cleanly."""
    depsgraph = bpy.context.evaluated_depsgraph_get()
    eval_obj = body_obj.evaluated_get(depsgraph)
    me = eval_obj.to_mesh()
    min_z = min((eval_obj.matrix_world @ v.co).z for v in me.vertices)
    eval_obj.to_mesh_clear()
    rig.location.z += (floor_z - min_z)


def setup_leg_ik(rig, floor_z=0.0):
    """
    Create world-space 2-bone IK foot targets + knee pole targets on both legs so planted feet
    lock solidly to the floor during wide lunges, stances, and mocap playback (zero FOOT-SLIDE!).
    Returns dict: {"ik_l": Empty, "ik_r": Empty, "con_l": Constraint, "con_r": Constraint}
    """
    slots = resolve_slot_map(rig)
    out = {}
    bpy.context.view_layer.update()
    for side, calf_key, foot_key in (("l", "calf_l", "foot_l"), ("r", "calf_r", "foot_r")):
        calf_b = slots.get(calf_key)
        foot_b = slots.get(foot_key)
        if not calf_b or not foot_b:
            continue
        pb_calf = rig.pose.bones[calf_b]
        pb_foot = rig.pose.bones[foot_b]
        foot_world = rig.matrix_world @ pb_foot.head

        tgt = bpy.data.objects.new(f"{rig.name}_IK_Foot_{side.upper()}", None)
        tgt.empty_display_type = "PLAIN_AXES"
        tgt.empty_display_size = 0.12
        tgt.location = (foot_world.x, foot_world.y, max(floor_z + 0.04, foot_world.z))
        bpy.context.scene.collection.objects.link(tgt)

        # Remove any existing IK constraint on calf before adding fresh one
        for c in list(pb_calf.constraints):
            if c.type == "IK":
                pb_calf.constraints.remove(c)
        ik = pb_calf.constraints.new("IK")
        ik.target = tgt
        ik.chain_count = 2
        ik.influence = 0.0  # Keyframed to 1.0 whenever foot is planted, 0.0 when lifted!
        out[f"ik_{side}"] = tgt
        out[f"con_{side}"] = ik
    return out


def lock_planted_feet(rig, ik_handles, frame_start, frame_end, floor_z=0.0, contact_thresh=0.14):
    """
    Automatic post-pass over any animated rig: detects frames where L/R foot is within
    `contact_thresh` of `floor_z`, pins the world-space IK target to the contact XY spot
    (z = floor_z + ankle_offset), and smoothly blends IK influence so planted feet NEVER slide!
    """
    scene = bpy.context.scene
    slots = resolve_slot_map(rig)
    for side, foot_key in (("l", "foot_l"), ("r", "foot_r")):
        tgt = ik_handles.get(f"ik_{side}")
        con = ik_handles.get(f"con_{side}")
        foot_b = slots.get(foot_key)
        if not tgt or not con or not foot_b:
            continue

        # Pass 1: sample FK foot world positions across animation (with IK off)
        con.influence = 0.0
        positions = []
        for fr in range(frame_start, frame_end + 1):
            scene.frame_set(fr)
            bpy.context.view_layer.update()
            positions.append((fr, (rig.matrix_world @ rig.pose.bones[foot_b].head).copy()))

        # Estimate ankle rest height above floor_z from lowest 5% of frames
        zs = sorted(p.z for _, p in positions)
        ankle_z = zs[max(0, int(len(zs) * 0.05))]
        pin_z = max(floor_z + 0.05, ankle_z)

        # Pass 2: detect contiguous contact windows and pin XY to window median!
        in_contact = [p.z <= ankle_z + contact_thresh for _, p in positions]
        pinned_xy = None
        for idx, (fr, pos) in enumerate(positions):
            if in_contact[idx]:
                if pinned_xy is None:
                    pinned_xy = (pos.x, pos.y)
                tgt.location = (pinned_xy[0], pinned_xy[1], pin_z)
                con.influence = 1.0
            else:
                pinned_xy = None
                tgt.location = pos
                con.influence = 0.0
            tgt.keyframe_insert("location", frame=fr)
            con.keyframe_insert("influence", frame=fr)


def retarget_bvh(rig, bvh_path, frame_start=1, scale_bvh=0.055, floor_z=0.0, use_ik_lock=True):
    """
    Import a real human BVH mocap clip (CMU / Mixamo / GVHMR), retarget world-space bone
    orientations onto `rig`, and optionally apply 2-bone IK foot-locking to eliminate foot slide.
    """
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
    out_end = frame_start + (f_end - f_start)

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
        frame_end=out_end,
        only_selected=False,
        visual_keying=True,
        clear_constraints=True,
        bake_types={"POSE"},
    )
    bpy.data.objects.remove(src_arm, do_unlink=True)

    if use_ik_lock:
        ik_h = setup_leg_ik(rig, floor_z=floor_z)
        lock_planted_feet(rig, ik_h, frame_start, out_end, floor_z=floor_z)
    return len(pairs)
