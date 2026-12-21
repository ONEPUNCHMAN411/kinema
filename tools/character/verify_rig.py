"""
Universal Pre-Render Rig Stress-Test Gate (RIG-STRETCH) for Kinema.
Poses any rigged character in 3 extreme stress poses (Rest, 130-deg Overhead Arms, 80-deg High Kick)
and measures deformed edge stretch ratios & unweighted vertices. Blocks rendering if a mesh glitches.

CLI usage:
  blender -b character.blend -P tools/character/verify_rig.py -- --max-stretch 2.5 --out report.json
"""
import bpy
import sys
import json
import math
from mathutils import Euler


def _eval_edge_lengths(mesh_obj):
    depsgraph = bpy.context.evaluated_depsgraph_get()
    eval_obj = mesh_obj.evaluated_get(depsgraph)
    me = eval_obj.to_mesh()
    verts = me.vertices
    lens = [max(1e-6, (verts[e.vertices[0]].co - verts[e.vertices[1]].co).length) for e in me.edges]
    eval_obj.to_mesh_clear()
    return lens


def _measure_stretch(mesh_obj, rest_lens):
    cur_lens = _eval_edge_lengths(mesh_obj)
    n = min(len(cur_lens), len(rest_lens))
    ratios = []
    spikes = 0
    for idx in range(n):
        r = cur_lens[idx] / rest_lens[idx]
        ratios.append(r)
        if r > 3.5:
            spikes += 1
    ratios.sort()
    p995 = ratios[int(len(ratios) * 0.995)] if ratios else 1.0
    max_r = ratios[-1] if ratios else 1.0
    return round(p995, 3), round(max_r, 3), spikes


def verify_rig(rig, body_obj, max_p995_stretch=2.5, max_spikes=20):
    """Run 3-pose automated stress test and return structured RIG-STRETCH QC report."""
    # Disable Subsurf temporarily so evaluation is fast & deterministic
    sub_states = []
    for m in body_obj.modifiers:
        if m.type == "SUBSURF":
            sub_states.append((m, m.show_viewport))
            m.show_viewport = False
    bpy.context.view_layer.update()

    unweighted = sum(1 for v in body_obj.data.vertices if sum(g.weight for g in v.groups) < 1e-4)
    rest_mats = {b.name: b.matrix_local.to_3x3() for b in rig.data.bones}

    def reset_pose():
        for pb in rig.pose.bones:
            pb.rotation_mode = "XYZ"
            pb.rotation_euler = (0.0, 0.0, 0.0)
            pb.location = (0.0, 0.0, 0.0)

    reset_pose()
    bpy.context.view_layer.update()
    rest_lens = _eval_edge_lengths(body_obj)

    def set_char_rot(bone_name, rx, ry, rz):
        if bone_name in rig.pose.bones:
            pb = rig.pose.bones[bone_name]
            pb.rotation_mode = "XYZ"
            R_char = Euler((math.radians(rx), math.radians(ry), math.radians(rz)), "XYZ").to_matrix()
            R_rest = rest_mats[bone_name]
            pb.rotation_euler = (R_rest.inverted() @ R_char @ R_rest).to_euler("XYZ")

    # Resolve bone names (supports MPFB2 game_engine 53-bone UE/Mixamo standard, default, or generic rigs)
    bnames = {b.name for b in rig.data.bones}
    def pick(*opts):
        return next((o for o in opts if o in bnames), opts[-1])
    u_arm_l = pick("upperarm_l", "upperarm01.L", "bone_5")
    u_arm_r = pick("upperarm_r", "upperarm01.R", "bone_13")
    thigh_l = pick("thigh_l", "upperleg01.L", "bone_22")
    calf_l  = pick("calf_l", "lowerleg01.L", "bone_23")
    thigh_r = pick("thigh_r", "upperleg01.R", "bone_26")
    calf_r  = pick("calf_r", "lowerleg01.R", "bone_27")

    tests = {
        "rest": [],
        "arms_overhead_120": [(u_arm_l, 20, -110, 0), (u_arm_r, 20, 110, 0)],
        "tandava_high_kick": [(thigh_l, 75, -18, 0), (calf_l, -85, 0, 0), (thigh_r, 30, 15, 0), (calf_r, -50, 0, 0), (u_arm_l, 35, -75, 0), (u_arm_r, 30, 65, 0)],
    }

    results = {}
    worst_p995 = 1.0
    worst_spikes = 0
    for label, rots in tests.items():
        reset_pose()
        for bn, rx, ry, rz in rots:
            set_char_rot(bn, rx, ry, rz)
        bpy.context.view_layer.update()
        p995, max_r, spikes = _measure_stretch(body_obj, rest_lens)
        results[label] = {"p995_stretch": p995, "max_stretch": max_r, "spike_edges_gt_3_5x": spikes}
        worst_p995 = max(worst_p995, p995)
        worst_spikes = max(worst_spikes, spikes)

    reset_pose()
    for m, st in sub_states:
        m.show_viewport = st
    bpy.context.view_layer.update()

    passed = (unweighted == 0) and (worst_p995 <= max_p995_stretch) and (worst_spikes <= max_spikes)
    return {
        "code": "RIG-STRETCH",
        "pass": passed,
        "rig": rig.name,
        "mesh": body_obj.name,
        "verts": len(body_obj.data.vertices),
        "unweighted_verts": unweighted,
        "worst_p995_stretch": worst_p995,
        "worst_spike_edges": worst_spikes,
        "thresholds": {"max_p995_stretch": max_p995_stretch, "max_spikes": max_spikes},
        "poses": results,
    }


def verify_animation_gates(rig, body_obj, frame_start=1, frame_end=240, floor_z=0.0, step=8):
    """
    Run automated animation QC gates across a shot:
      - FOOT-CLIP: detects vertices penetrating > 4cm below floor_z
      - MOTION-RANGE: flags stiff/barely-moving character performances (wrist excursion < 0.25m)
    """
    scene = bpy.context.scene
    max_penetration = 0.0
    hand_positions = []
    bnames = {b.name for b in rig.data.bones}
    hand_b = next((b for b in ("hand_r", "wrist.R", "bone_15") if b in bnames), None)

    for fr in range(frame_start, frame_end + 1, step):
        scene.frame_set(fr)
        bpy.context.view_layer.update()
        deps = bpy.context.evaluated_depsgraph_get()
        ev = body_obj.evaluated_get(deps)
        me = ev.to_mesh()
        min_z = min((ev.matrix_world @ v.co).z for v in me.vertices)
        ev.to_mesh_clear()
        if min_z < floor_z:
            max_penetration = max(max_penetration, floor_z - min_z)
        if hand_b:
            hand_positions.append((rig.matrix_world @ rig.pose.bones[hand_b].head).copy())

    excursion = 0.0
    if len(hand_positions) >= 2:
        xs = [p.x for p in hand_positions]
        ys = [p.y for p in hand_positions]
        zs = [p.z for p in hand_positions]
        excursion = math.sqrt((max(xs) - min(xs)) ** 2 + (max(ys) - min(ys)) ** 2 + (max(zs) - min(zs)) ** 2)

    return {
        "FOOT-CLIP": {"pass": max_penetration <= 0.04, "max_penetration_m": round(max_penetration, 4)},
        "MOTION-RANGE": {"pass": excursion >= 0.25, "hand_excursion_m": round(excursion, 3)},
    }


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    max_s = 2.5
    out_json = None
    for i, a in enumerate(argv):
        if a == "--max-stretch" and i + 1 < len(argv):
            max_s = float(argv[i + 1])
        elif a == "--out" and i + 1 < len(argv):
            out_json = argv[i + 1]
    arm = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    body = next(o for o in bpy.data.objects if o.type == "MESH" and any(m.type == "ARMATURE" for m in o.modifiers))
    report = verify_rig(arm, body, max_p995_stretch=max_s)
    txt = json.dumps(report, indent=2)
    print(txt)
    if out_json:
        with open(out_json, "w") as f:
            f.write(txt)
    if not report["pass"]:
        sys.exit(2)
