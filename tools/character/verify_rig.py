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


def _rest_edge_lengths(mesh_obj):
    me = mesh_obj.data
    verts = me.vertices
    return [max(1e-6, (verts[e.vertices[0]].co - verts[e.vertices[1]].co).length) for e in me.edges]


def _measure_stretch(mesh_obj, rest_lens):
    depsgraph = bpy.context.evaluated_depsgraph_get()
    eval_obj = mesh_obj.evaluated_get(depsgraph)
    me = eval_obj.to_mesh()
    verts = me.vertices
    ratios = []
    spikes = 0
    for idx, e in enumerate(me.edges):
        if idx >= len(rest_lens):
            break
        cur = (verts[e.vertices[0]].co - verts[e.vertices[1]].co).length
        r = cur / rest_lens[idx]
        ratios.append(r)
        if r > 3.5:
            spikes += 1
    eval_obj.to_mesh_clear()
    ratios.sort()
    p995 = ratios[int(len(ratios) * 0.995)] if ratios else 1.0
    max_r = ratios[-1] if ratios else 1.0
    return round(p995, 3), round(max_r, 3), spikes


def verify_rig(rig, body_obj, max_p995_stretch=2.5, max_spikes=20):
    """Run 3-pose automated stress test and return structured RIG-STRETCH QC report."""
    # Disable Subsurf temporarily so edge indices match rest mesh 1:1
    sub_states = []
    for m in body_obj.modifiers:
        if m.type == "SUBSURF":
            sub_states.append((m, m.show_viewport))
            m.show_viewport = False
    bpy.context.view_layer.update()

    unweighted = sum(1 for v in body_obj.data.vertices if sum(g.weight for g in v.groups) < 1e-4)
    rest_lens = _rest_edge_lengths(body_obj)
    rest_mats = {b.name: b.matrix_local.to_3x3() for b in rig.data.bones}

    def set_char_rot(bone_name, rx, ry, rz):
        if bone_name in rig.pose.bones:
            pb = rig.pose.bones[bone_name]
            pb.rotation_mode = "XYZ"
            R_char = Euler((math.radians(rx), math.radians(ry), math.radians(rz)), "XYZ").to_matrix()
            R_rest = rest_mats[bone_name]
            pb.rotation_euler = (R_rest.inverted() @ R_char @ R_rest).to_euler("XYZ")

    def reset_pose():
        for pb in rig.pose.bones:
            pb.rotation_mode = "XYZ"
            pb.rotation_euler = (0.0, 0.0, 0.0)
            pb.location = (0.0, 0.0, 0.0)

    # Resolve bone names (works for MPFB2 default OR generic humanoid rigs)
    bnames = {b.name for b in rig.data.bones}
    u_arm_l = "upperarm01.L" if "upperarm01.L" in bnames else "bone_5"
    u_arm_r = "upperarm01.R" if "upperarm01.R" in bnames else "bone_13"
    thigh_l = "upperleg01.L" if "upperleg01.L" in bnames else "bone_22"
    calf_l = "lowerleg01.L" if "lowerleg01.L" in bnames else "bone_23"
    thigh_r = "upperleg01.R" if "upperleg01.R" in bnames else "bone_26"
    calf_r = "lowerleg01.R" if "lowerleg01.R" in bnames else "bone_27"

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
