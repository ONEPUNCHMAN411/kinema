"""
Kinema Procedural Hair Curves Grooming (tools/character/hair_groom.py).
Builds real tapered, wavy hair strands using Blender 3D Bezier/NURBS curves parented to the
character's head bone — replacing primitive sphere hair with real strand silhouettes.
"""
import bpy
import math
import random
from mathutils import Vector


def create_hair_groom(
    rig,
    head_bone="head",
    name="Hero_HairGroom",
    strand_count=120,
    length_m=0.38,
    curl_amp=0.018,
    topknot=True,
    color_rgb=(0.025, 0.020, 0.018),
    seed=108,
):
    """Generate a dense flowing strand-curve hair groom (plus optional topknot) parented to head_bone."""
    rng = random.Random(seed)
    bpy.context.view_layer.update()
    pb = rig.pose.bones[head_bone]
    head_c = rig.matrix_world @ (0.5 * (pb.head + pb.tail))

    curve_data = bpy.data.curves.new(name=f"{name}_Data", type="CURVE")
    curve_data.dimensions = "3D"
    curve_data.bevel_depth = 0.0045
    curve_data.bevel_resolution = 2
    curve_data.resolution_u = 6

    # Flowing back & side locks radiating from the scalp crown
    for i in range(strand_count):
        az = rng.uniform(-math.pi * 0.72, math.pi * 0.72)  # back & sides (+Y is back!)
        el = rng.uniform(0.10, 1.15)
        r_scalp = 0.108
        sx = head_c.x + r_scalp * math.sin(az) * math.cos(el)
        sy = head_c.y + r_scalp * math.cos(az) * math.cos(el) + 0.012
        sz = head_c.z + 0.03 + r_scalp * math.sin(el)

        spline = curve_data.splines.new("POLY")
        segs = 8
        spline.points.add(segs)
        l_var = length_m * rng.uniform(0.72, 1.18)
        phase = rng.uniform(0.0, 2.0 * math.pi)
        flare = rng.uniform(0.03, 0.09)
        for k in range(segs + 1):
            t = k / segs
            px = sx + math.sin(az) * flare * t + curl_amp * math.sin(t * 7.5 + phase) * t
            py = sy + abs(math.cos(az)) * flare * 1.1 * t + 0.02 * t + curl_amp * math.cos(t * 6.0 + phase) * t
            pz = sz - l_var * (t ** 1.15)
            spline.points[k].co = (px, py, pz, 1.0)
            # Natural tapered strand radius from root (1.0) to tip (0.15)
            spline.points[k].radius = 1.0 - 0.85 * t

    # Optional sculpted Jatamukuta coiled topknot strands!
    if topknot:
        for i in range(28):
            spline = curve_data.splines.new("POLY")
            segs = 10
            spline.points.add(segs)
            a0 = (i / 28.0) * 2.0 * math.pi
            for k in range(segs + 1):
                t = k / segs
                ang = a0 + t * 2.4 * math.pi
                rad = 0.056 * math.sin(t * math.pi * 0.88 + 0.2)
                px = head_c.x + rad * math.cos(ang)
                py = head_c.y + 0.022 + rad * math.sin(ang)
                pz = head_c.z + 0.115 + 0.095 * t
                spline.points[k].co = (px, py, pz, 1.0)
                spline.points[k].radius = 1.1 - 0.6 * t

    obj = bpy.data.objects.new(name, curve_data)
    bpy.context.scene.collection.objects.link(obj)

    # Rich anisotropic hair material
    mat = bpy.data.materials.new(f"{name}_Mat")
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.inputs["Base Color"].default_value = (*color_rgb, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.28
    bsdf.inputs["Specular IOR Level"].default_value = 0.65
    if "Coat Weight" in bsdf.inputs:
        bsdf.inputs["Coat Weight"].default_value = 0.35
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    obj.data.materials.append(mat)

    obj.parent = rig
    obj.parent_type = "BONE"
    obj.parent_bone = head_bone
    obj.matrix_parent_inverse = (rig.matrix_world @ pb.matrix).inverted()
    return obj
