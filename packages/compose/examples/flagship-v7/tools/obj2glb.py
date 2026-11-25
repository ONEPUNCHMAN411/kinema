"""Blender (headless): convert one OBJ (with its MTL and texture) to a GLB, and report what came in.

    blender --background --factory-startup --python tools/obj2glb.py -- <in.obj> <texture.png> <out.glb>

3d-asset-craft: real scale is set later in the film (these packs are unit-less), transforms are
applied, the base colour texture is tagged sRGB by the exporter, and the GLB is re-imported by the
film and checked on a still before it is used.
"""

import sys

import bpy

argv = sys.argv[sys.argv.index("--") + 1 :]
src, tex, out = argv[0], argv[1], argv[2]

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.obj_import(filepath=src, forward_axis="NEGATIVE_Z", up_axis="Y")
objs = [o for o in bpy.context.scene.objects if o.type == "MESH"]
img = bpy.data.images.load(tex)
for o in objs:
    for slot in o.material_slots:
        m = slot.material
        if m is None:
            continue
        m.use_nodes = True
        nt = m.node_tree
        bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
        if bsdf is None:
            continue
        has_tex = any(l.to_node == bsdf and l.to_socket.name == "Base Color" for l in nt.links)
        if not has_tex:
            node = nt.nodes.new("ShaderNodeTexImage")
            node.image = img
            nt.links.new(node.outputs["Color"], bsdf.inputs["Base Color"])
        bsdf.inputs["Metallic"].default_value = 0.6
        bsdf.inputs["Roughness"].default_value = 0.45
for o in objs:
    o.select_set(True)
    bpy.context.view_layer.objects.active = o
bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
tris = sum(sum(len(p.vertices) - 2 for p in o.data.polygons) for o in objs)
mins = [min(v.co[i] for o in objs for v in o.data.vertices) for i in range(3)]
maxs = [max(v.co[i] for o in objs for v in o.data.vertices) for i in range(3)]
bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_apply=True, export_yup=True)
print(f"OBJ2GLB {out} meshes={len(objs)} tris={tris} size=" + " ".join(f"{maxs[i]-mins[i]:.2f}" for i in range(3)))
