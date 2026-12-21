"""
Universal rigid prop extractor and bone attachment helper for Kinema characters.
Never skins weapons/props with the body — always parents rigidly to the target hand bone.
"""
import bpy
import bmesh
import math
from mathutils import Vector


def attach_prop_to_bone(prop_obj, rig, bone_name, local_offset=(0.0, 0.0, 0.0), local_rot_deg=(0.0, 0.0, 0.0), scale=1.0):
    """Parent a rigid prop cleanly to a rig bone so it moves 100% rigidly with zero mesh bending."""
    if bone_name not in rig.data.bones:
        raise ValueError(f"Bone '{bone_name}' not found in rig '{rig.name}'")
    prop_obj.parent = rig
    prop_obj.parent_type = "BONE"
    prop_obj.parent_bone = bone_name
    prop_obj.matrix_parent_inverse.identity()
    prop_obj.location = local_offset
    prop_obj.rotation_euler = tuple(math.radians(a) for a in local_rot_deg)
    prop_obj.scale = (scale, scale, scale)
    return prop_obj


def extract_trishul_from_glb(glb_path, target_length_m=2.25, name="Hero_Trishul"):
    """Extract the golden Trishul cleanly from a hero GLB (or load standalone) as a rigid prop centered at grip."""
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=glb_path)
    added = [o for o in bpy.data.objects if o not in before]
    mesh_obj = next(o for o in added if o.type == "MESH")
    for o in added:
        if o != mesh_obj:
            bpy.data.objects.remove(o, do_unlink=True)

    bpy.ops.object.select_all(action="DESELECT")
    mesh_obj.select_set(True)
    bpy.context.view_layer.objects.active = mesh_obj
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)

    # Keep only the Trishul shaft & trident head (strictly x < -0.118 below hand or x < -0.108 above hand)
    bm = bmesh.new()
    bm.from_mesh(mesh_obj.data)
    del_verts = [v for v in bm.verts if not ((v.co.x < -0.118 and v.co.z < 0.14) or (v.co.x < -0.108 and v.co.z >= 0.14))]
    bmesh.ops.delete(bm, geom=del_verts, context="VERTS")
    bm.to_mesh(mesh_obj.data)
    bm.free()
    mesh_obj.data.update()

    # Center origin at grip point (~65% up the shaft) and normalize length to target_length_m
    pts = [v.co for v in mesh_obj.data.vertices]
    min_x, max_x = min(p.x for p in pts), max(p.x for p in pts)
    min_y, max_y = min(p.y for p in pts), max(p.y for p in pts)
    min_z, max_z = min(p.z for p in pts), max(p.z for p in pts)
    cx = 0.5 * (min_x + max_x)
    cy = 0.5 * (min_y + max_y)
    grip_z = min_z + 0.62 * (max_z - min_z)
    scale = target_length_m / max(1e-4, max_z - min_z)

    for v in mesh_obj.data.vertices:
        v.co = Vector(((v.co.x - cx) * scale, (v.co.y - cy) * scale, (v.co.z - grip_z) * scale))
    mesh_obj.data.update()
    for p in mesh_obj.data.polygons:
        p.use_smooth = True
    mesh_obj.name = name
    return mesh_obj
