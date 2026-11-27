"""UniRig output check (Blender, server): bone count and positions, unweighted vertices, influences
per vertex, and a posed Workbench render (arms swung, knees bent) to see the weights deform.
blender -b --factory-startup --python unirig_inspect.py -- <rigged.glb> <posed.png>"""
import bpy, sys, json, math
from mathutils import Vector
src, out = sys.argv[sys.argv.index("--") + 1:][:2]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=src)
arm = [o for o in bpy.data.objects if o.type == "ARMATURE"]
meshes = [o for o in bpy.data.objects if o.type == "MESH"]
a = arm[0]
bones = a.data.bones
rep = {"armatures": len(arm), "bones": len(bones), "roots": [b.name for b in bones if not b.parent]}
nv = unw = 0; maxinf = 0
for m in meshes:
    for v in m.data.vertices:
        nv += 1
        ws = [g.weight for g in v.groups if g.weight > 1e-4]
        if not ws: unw += 1
        maxinf = max(maxinf, len(ws))
rep.update(vertices=nv, unweighted=unw, max_influences=maxinf)
mw = a.matrix_world
heads = {b.name: mw @ b.head_local for b in bones}
zs = [h.z for h in heads.values()]; xs = [h.x for h in heads.values()]
H = max(zs) - min(zs)
rep["height"] = round(H, 3)
rep["bone_heads"] = {n: [round(c, 2) for c in h] for n, h in list(heads.items())}
# Pose: raise the arm chains (bones above 60% height and far from the centre line), bend the knees.
bpy.context.view_layer.objects.active = a
bpy.ops.object.mode_set(mode="POSE")
z0 = min(zs)
posed = []
for pb in a.pose.bones:
    h = heads[pb.name]
    rel = (h.z - z0) / max(H, 1e-6)
    if abs(h.x) > 0.12 * H and rel > 0.6 and pb.parent and abs(heads[pb.parent.name].x) < abs(h.x) and abs(heads[pb.parent.name].x) < 0.12 * H:
        pb.rotation_mode = "XYZ"; pb.rotation_euler = (0, 0, 0); pb.rotation_mode = "QUATERNION"
        from mathutils import Quaternion
        pb.rotation_quaternion = Quaternion((0, 0, 1), math.radians(55))
        posed.append(pb.name)
from mathutils import Quaternion
for pb in a.pose.bones:
    h = heads[pb.name]
    if 0.25 * H < h.z - z0 < 0.4 * H and abs(h.x) < 0.2 * H:
        pb.rotation_mode = "QUATERNION"; pb.rotation_quaternion = Quaternion((1, 0, 0), math.radians(-50)); posed.append(pb.name)
rep["posed"] = posed
bpy.ops.object.mode_set(mode="OBJECT")
scn = bpy.context.scene
scn.render.engine = "BLENDER_WORKBENCH"
scn.render.resolution_x, scn.render.resolution_y = 600, 800
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); scn.collection.objects.link(cam); scn.camera = cam
c = Vector((sum(xs) / len(xs), 0, z0 + H / 2))
cam.location = c + Vector((2.2 * H, -2.4 * H, 0)); cam.rotation_euler = (math.radians(90), 0, math.radians(42))
scn.render.filepath = out; bpy.ops.render.render(write_still=True)
print("KINEMA_REPORT " + json.dumps(rep))
