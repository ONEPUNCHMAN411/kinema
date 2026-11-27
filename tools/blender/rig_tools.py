"""Kinema rigging for Blender (step 14: `kin rig`; the teardown's mocap-retarget and root-motion skills).
Kinema's own code. Runs on the render server.

  blender -b --factory-startup --python rig_tools.py -- --mannequin 1.75 --out mannequin.glb
  blender -b --factory-startup --python rig_tools.py -- --retarget --in source.(glb|bvh|fbx)
      --target target.glb --out out.glb [--clips Dance,Wave|all] [--root keep|in-place] [--map map.json]

--mannequin H  a CC0 human mannequin H metres tall: 19 bones with standard names (hips, spine, chest,
               neck, head, shoulder/upper_arm/forearm/hand, thigh/shin/foot/toe per side) and one
               rigidly skinned mesh, for previs and as a retarget target.
--retarget     moves each source clip onto the target rig. Bones are matched by normalised name
               (sides, prefixes such as mixamorig:/DEF-, and synonyms: thigh = upper leg, shin = lower
               leg, forearm = lower arm, chest = torso ...), or by --map {"source": "target"}. Motion is
               transferred as world rotation relative to each rig's rest pose, so rigs whose rest poses
               differ still match; the hips' travel is scaled by the ratio of hip heights. Clips are
               baked to keys and exported as named animations.
               --root in-place removes the hips' horizontal travel (for figures moved by the shot).

Writes the GLB and <out>.json: bones matched and unmatched, per clip the frames, hip travel, and a
foot-slide estimate (the fastest sideways speed of a foot within 4 cm of its lowest point, m/s), so a
bad retarget shows before it reaches a shot (FOOT-SLIDE in `kin check` measures the shot itself).
"""
import bpy
import json
import math
import os
import re
import sys
import time
from mathutils import Matrix, Quaternion, Vector

T0 = time.time()


def log(msg):
    print(f"[rig_tools {time.time() - T0:7.1f}s] {msg}", flush=True)


def args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    a = {"mannequin": None, "retarget": False, "in": None, "target": None, "out": None, "clips": "all", "root": "keep", "map": None}
    i = 0
    while i < len(argv):
        k = argv[i].lstrip("-")
        if k == "retarget":
            a["retarget"] = True
            # Tolerate a value after the flag (kin passes flags as pairs).
            if i + 1 < len(argv) and not argv[i + 1].startswith("--"):
                i += 1
            i += 1
            continue
        a[k] = argv[i + 1] if i + 1 < len(argv) else None
        i += 2
    if not a["out"] or not (a["mannequin"] or a["retarget"]):
        raise SystemExit("usage: -- --mannequin 1.75 --out m.glb | -- --retarget --in src --target tgt.glb --out out.glb")
    if a["retarget"] and not (a["in"] and a["target"]):
        raise SystemExit("--retarget needs --in <source> and --target <target.glb>")
    if a["root"] not in ("keep", "in-place"):
        raise SystemExit("--root is keep or in-place")
    return a


A = args()
REPORT = {"tool": "kinema rig_tools.py", "blender": bpy.app.version_string, "settings": A}

# ------------------------------------------------------------------------------------------ mannequin

# (name, parent, head, tail) in metres for a 1.75 m figure, Z up, facing -Y; sides by x.
MANNEQUIN = [
    ("hips", None, (0, 0, 0.95), (0, 0, 1.08)),
    ("spine", "hips", (0, 0, 1.08), (0, 0, 1.22)),
    ("chest", "spine", (0, 0, 1.22), (0, 0, 1.42)),
    ("neck", "chest", (0, 0, 1.42), (0, 0, 1.52)),
    ("head", "neck", (0, 0, 1.52), (0, 0, 1.75)),
]
for s, x in (("L", 1), ("R", -1)):
    MANNEQUIN += [
        (f"shoulder.{s}", "chest", (0.03 * x, 0, 1.40), (0.17 * x, 0, 1.40)),
        (f"upper_arm.{s}", f"shoulder.{s}", (0.17 * x, 0, 1.40), (0.45 * x, 0, 1.40)),
        (f"forearm.{s}", f"upper_arm.{s}", (0.45 * x, 0, 1.40), (0.70 * x, 0, 1.40)),
        (f"hand.{s}", f"forearm.{s}", (0.70 * x, 0, 1.40), (0.80 * x, 0, 1.40)),
        (f"thigh.{s}", "hips", (0.10 * x, 0, 0.95), (0.10 * x, 0, 0.52)),
        (f"shin.{s}", f"thigh.{s}", (0.10 * x, 0, 0.52), (0.10 * x, 0, 0.09)),
        (f"foot.{s}", f"shin.{s}", (0.10 * x, 0, 0.09), (0.10 * x, -0.14, 0.03)),
    ]
RADIUS = {"hips": 0.13, "spine": 0.12, "chest": 0.15, "neck": 0.05, "head": 0.10, "shoulder": 0.05, "upper_arm": 0.05,
          "forearm": 0.042, "hand": 0.04, "thigh": 0.075, "shin": 0.055, "foot": 0.045}


def mannequin(height):
    k = height / 1.75
    arm_data = bpy.data.armatures.new("mannequin")
    arm = bpy.data.objects.new("mannequin", arm_data)
    bpy.context.scene.collection.objects.link(arm)
    bpy.context.view_layer.objects.active = arm
    bpy.ops.object.mode_set(mode="EDIT")
    for name, parent, head, tail in MANNEQUIN:
        b = arm_data.edit_bones.new(name)
        b.head = Vector(head) * k
        b.tail = Vector(tail) * k
        if parent:
            b.parent = arm_data.edit_bones[parent]
            b.use_connect = (b.parent.tail - b.head).length < 1e-6
    bpy.ops.object.mode_set(mode="OBJECT")
    parts = []
    for name, _p, head, tail in MANNEQUIN:
        h, t = Vector(head) * k, Vector(tail) * k
        r = RADIUS[name.split(".")[0]] * k
        mid, axis = (h + t) / 2, (t - h)
        if name == "head":
            bpy.ops.mesh.primitive_uv_sphere_add(radius=axis.length * 0.55, location=mid, segments=24, ring_count=12)
        else:
            bpy.ops.mesh.primitive_cylinder_add(radius=r, depth=max(axis.length, 1e-3), location=mid, vertices=16)
            o = bpy.context.active_object
            o.rotation_euler = axis.to_track_quat("Z", "Y").to_euler()
        o = bpy.context.active_object
        vg = o.vertex_groups.new(name=name)
        vg.add(list(range(len(o.data.vertices))), 1.0, "REPLACE")
        parts.append(o)
    bpy.ops.object.select_all(action="DESELECT")
    for o in parts:
        o.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    bpy.ops.object.join()
    body = bpy.context.active_object
    body.name = "mannequin-body"
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    mat = bpy.data.materials.new("mannequin")
    mat.diffuse_color = (0.72, 0.70, 0.66, 1)
    body.data.materials.append(mat)
    mod = body.modifiers.new("armature", "ARMATURE")
    mod.object = arm
    body.parent = arm
    return arm, body


# ------------------------------------------------------------------------------------------ names

SYN = [
    (r"hips?|pelvis|root_?hips", "hips"),
    (r"spine2|spine_?02|chest|torso|upper_?chest", "chest"),
    (r"spine1?|spine_?01|abdomen|lower_?back", "spine"),
    (r"neck", "neck"),
    (r"head", "head"),
    (r"shoulder|clavicle|collar", "shoulder"),
    (r"upper_?arm|arm_?upper|^arm$", "upper_arm"),
    (r"fore_?arm|lower_?arm|elbow", "forearm"),
    (r"hand|palm2?|wrist", "hand"),
    (r"up_?leg|upper_?leg|thigh", "thigh"),
    (r"lower_?leg|shin|calf|knee|^leg$", "shin"),
    (r"foot|ankle", "foot"),
    (r"toe", "toe"),
]


def canon(name):
    """('foot', 'L') from Foot.L, mixamorig:LeftFoot, DEF-foot_l, LeftFoot ..."""
    n = re.sub(r"^(mixamorig:?|def-|org-|mch-|bip0?1_?|armature_?)", "", name.strip().lower())
    side = ""
    m = re.search(r"(^|[._\- ])(l|left)$|^(l|left)[._\- ]|^left|[._\-]l$", n)
    if m or n.startswith("left"):
        side = "L"
    m2 = re.search(r"(^|[._\- ])(r|right)$|^(r|right)[._\- ]|^right|[._\-]r$", n)
    if m2 or n.startswith("right"):
        side = "R"
    core = re.sub(r"(^left|^right|[._\- ](l|r|left|right)$|^(l|r)[._\- ])", "", n)
    core = re.sub(r"[._\- ]+", "_", core).strip("_")
    # A side written without a separator (FootL, HandR): only when the rest is a known body word.
    if not side and len(core) > 2 and core[-1] in "lr" and any(re.fullmatch(p, core[:-1]) for p, _k in SYN):
        side, core = core[-1].upper(), core[:-1]
    for pat, key in SYN:
        if re.fullmatch(pat, core) or re.search(pat, core):
            # Finger and toe bones are left out: they would also match "hand".
            if re.search(r"thumb|index|middle|ring|pinky|finger|\d_?\d", core) and key == "hand":
                return None
            return (key, side)
    return None


PARENT_OF = {"spine": "hips", "chest": "spine", "neck": "chest", "head": "neck", "upper_arm": "shoulder", "forearm": "upper_arm",
             "hand": "forearm", "thigh": "hips", "shin": "thigh", "foot": "shin", "toe": "foot"}


def auto_map(src_bones, tgt_bones, src_parent=None, tgt_parent=None):
    """Match bones by canonical (part, side). A limb part counts only when the part above it in a body
    is among its ancestors (a foot somewhere under a shin): IK controls named like feet but hanging
    from the root (the robot's Foot.L) are left out, so they cannot drive a real foot."""
    def pick(bones, parent_of):
        keys = {b: canon(b) for b in bones}
        parts = {k[0] for k in keys.values() if k}

        def ancestors(b):
            out, cur = set(), parent_of(b) if parent_of else None
            while cur:
                c = keys.get(cur) or canon(cur)
                if c:
                    out.add(c[0])
                cur = parent_of(cur)
            return out
        best = {}
        for b in bones:
            c = keys[b]
            if not c:
                continue
            # Only end-of-limb parts need their parent part above them: that is where IK controls
            # stand in (pelvis bones vary too much: the robot's legs hang from "Body", not "Hips").
            need = PARENT_OF.get(c[0]) if c[0] in ("forearm", "hand", "shin", "foot", "toe") else None
            if need and parent_of and need in parts and need not in ancestors(b):
                continue
            best.setdefault(c, b)
        return best
    s, t = pick(src_bones, src_parent), pick(tgt_bones, tgt_parent)
    return {s[c]: t[c] for c in s if c in t}


# ------------------------------------------------------------------------------------------ retarget

def import_any(path):
    before = set(bpy.data.objects)
    ext = os.path.splitext(path)[1].lower()
    if ext in (".glb", ".gltf"):
        bpy.ops.import_scene.gltf(filepath=path)
    elif ext == ".bvh":
        bpy.ops.import_anim.bvh(filepath=path, update_scene_fps=False, update_scene_duration=False)
    elif ext == ".fbx":
        bpy.ops.import_scene.fbx(filepath=path)
    else:
        raise SystemExit(f"unsupported input {path}")
    new = [o for o in bpy.data.objects if o not in before]
    arms = [o for o in new if o.type == "ARMATURE"]
    if not arms:
        raise SystemExit(f"no armature in {path}")
    return arms[0], new


def actions_for(arm):
    """Actions that animate this armature's bones (glTF import keeps them as separate actions)."""
    names = {b.name for b in arm.data.bones}
    out = []
    for act in bpy.data.actions:
        paths = []
        try:
            for fc in act.fcurves:
                paths.append(fc.data_path)
        except Exception:
            # Blender 5 slotted actions: walk layers/strips/channelbags.
            for layer in act.layers:
                for strip in layer.strips:
                    for cb in getattr(strip, "channelbags", []):
                        paths += [fc.data_path for fc in cb.fcurves]
        bones = {m.group(1) for p in paths for m in [re.match(r'pose\.bones\["(.+?)"\]', p)] if m}
        if bones & names:
            out.append(act)
    return out


def world_rest(arm, bone):
    return arm.matrix_world @ arm.data.bones[bone].matrix_local


def depth_order(arm, names):
    def depth(n):
        d, b = 0, arm.data.bones[n]
        while b.parent:
            d, b = d + 1, b.parent
        return d
    return sorted(names, key=depth)


def retarget():
    src, _ = import_any(A["in"])
    tgt, tgt_objs = import_any(A["target"])
    src_names = [b.name for b in src.data.bones]
    tgt_names = [b.name for b in tgt.data.bones]
    parent = lambda arm: (lambda n: arm.data.bones[n].parent.name if arm.data.bones[n].parent else None)
    mapping = json.load(open(A["map"])) if A["map"] else auto_map(src_names, tgt_names, parent(src), parent(tgt))
    mapping = {s: t for s, t in mapping.items() if s in src_names and t in tgt_names}
    REPORT["mapped"] = mapping
    REPORT["unmatched_target"] = [t for t in tgt_names if t not in mapping.values()]
    log(f"{len(mapping)} bones matched; target bones without a source: {len(REPORT['unmatched_target'])}")
    if not any(canon(t) == ("hips", "") for t in mapping.values()):
        log("warning: no hips matched; root travel will not transfer")
    src_hips = next((s for s, t in mapping.items() if canon(t) == ("hips", "")), None)
    tgt_hips = mapping.get(src_hips) if src_hips else None
    # Leg-length scale for the hips' travel.
    scale = 1.0
    if src_hips and tgt_hips:
        hs, ht = world_rest(src, src_hips).translation.z, world_rest(tgt, tgt_hips).translation.z
        if hs > 1e-4:
            scale = ht / hs
    REPORT["travel_scale"] = round(scale, 4)
    wanted = None if A["clips"] == "all" else set(A["clips"].split(","))
    acts = [a for a in actions_for(src) if wanted is None or any(w == a.name or a.name.startswith(w) for w in wanted)]
    if not acts:
        raise SystemExit(f"no clips to retarget (asked {A['clips']}; source has {[a.name for a in actions_for(src)]})")
    for pb in tgt.pose.bones:
        pb.rotation_mode = "QUATERNION"
    order = depth_order(tgt, [t for t in mapping.values()])
    inv = {t: s for s, t in mapping.items()}
    feet = [t for t in tgt_names if canon(t) and canon(t)[0] == "foot"]
    src.animation_data_create()
    tgt.animation_data_create()
    sc = bpy.context.scene
    REPORT["clips"] = []
    out_actions = []
    for act in acts:
        src.animation_data.action = act
        f0, f1 = int(act.frame_range[0]), int(act.frame_range[1])
        clip = re.sub(r"(\.\d+|_?armature.*)$", "", act.name, flags=re.I)
        # Free the name first: a new action named like the source's own got ".001" appended, and the
        # exported clip was then "Dance.001" instead of "Dance".
        act.name = clip + "__source"
        new = bpy.data.actions.new(clip)
        tgt.animation_data.action = new
        rest_root = world_rest(tgt, tgt_hips).translation.copy() if tgt_hips else None
        # Travel is measured from the clip's first frame, not the rig's rest pose: a rig's rest pose can
        # put the hips far from where its clips do (the robot's floated the target 2.4 m up).
        src_rest_root = None
        if src_hips:
            sc.frame_set(f0)
            src_rest_root = (src.matrix_world @ src.pose.bones[src_hips].matrix).translation.copy()
        foot_track = {f: [] for f in feet}
        hip_start = None
        for f in range(f0, f1 + 1):
            sc.frame_set(f)
            for tb in order:
                sb = inv[tb]
                spb = src.pose.bones[sb]
                sw = src.matrix_world @ spb.matrix
                delta = sw.to_quaternion() @ world_rest(src, sb).to_quaternion().inverted()
                trw = world_rest(tgt, tb)
                rot = delta @ trw.to_quaternion()
                tpb = tgt.pose.bones[tb]
                bpy.context.view_layer.update()
                head_now = (tgt.matrix_world @ tpb.matrix).translation
                loc = head_now
                if tb == tgt_hips and src_rest_root is not None:
                    move = (sw.translation - src_rest_root) * scale
                    if A["root"] == "in-place":
                        move.x = 0.0
                        move.y = 0.0
                    loc = rest_root + move
                tpb.matrix = tgt.matrix_world.inverted() @ Matrix.LocRotScale(loc, rot, trw.to_scale())
                bpy.context.view_layer.update()
                tpb.keyframe_insert("rotation_quaternion", frame=f)
                if tb == tgt_hips:
                    tpb.keyframe_insert("location", frame=f)
            for ft in feet:
                foot_track[ft].append((tgt.matrix_world @ tgt.pose.bones[ft].head).copy())
            if tgt_hips:
                hp = (tgt.matrix_world @ tgt.pose.bones[tgt_hips].head).copy()
                hip_start = hip_start or hp
        # Foot-slide estimate: sideways speed of a foot within 4 cm of its lowest point.
        fps = sc.render.fps / sc.render.fps_base
        slide = 0.0
        for ft, tr in foot_track.items():
            if len(tr) < 2:
                continue
            ground = min(p.z for p in tr)
            for a, b in zip(tr, tr[1:]):
                if a.z - ground < 0.04 and b.z - ground < 0.04:
                    slide = max(slide, math.hypot(b.x - a.x, b.y - a.y) * fps)
        hp_end = (tgt.matrix_world @ tgt.pose.bones[tgt_hips].head) if tgt_hips else Vector()
        travel = (hp_end - hip_start).length if hip_start is not None else 0.0
        REPORT["clips"].append({"clip": clip, "frames": [f0, f1], "hip_travel_m": round(travel, 3), "foot_slide_mps": round(slide, 3)})
        log(f"{clip}: frames {f0}-{f1}, hips travel {travel:.2f} m, foot slide {slide:.2f} m/s")
        out_actions.append(new)
    # Export the target with every new clip (one NLA track each so the exporter writes them all).
    tgt.animation_data.action = None
    for act in out_actions:
        tr = tgt.animation_data.nla_tracks.new()
        tr.name = act.name
        tr.strips.new(act.name, int(act.frame_range[0]), act)
    bpy.ops.object.select_all(action="DESELECT")
    for o in tgt_objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = tgt
    bpy.ops.export_scene.gltf(filepath=A["out"], export_format="GLB", use_selection=True, export_animations=True, export_animation_mode="NLA_TRACKS")


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    os.makedirs(os.path.dirname(os.path.abspath(A["out"])) or ".", exist_ok=True)
    if A["mannequin"]:
        arm, body = mannequin(float(A["mannequin"]))
        bpy.ops.object.select_all(action="DESELECT")
        arm.select_set(True)
        body.select_set(True)
        bpy.ops.export_scene.gltf(filepath=A["out"], export_format="GLB", use_selection=True)
        REPORT["bones"] = [b[0] for b in MANNEQUIN]
        log(f"mannequin {A['mannequin']} m, {len(MANNEQUIN)} bones -> {A['out']}")
    else:
        retarget()
    with open(os.path.splitext(A["out"])[0] + ".json", "w") as f:
        json.dump(REPORT, f, indent=1)
    log("done")


main()
