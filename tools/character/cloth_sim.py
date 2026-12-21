"""
Universal layered cloth attachment and Blender Cloth Physics simulator for Kinema characters.
Garments are separate meshes pinned at waist/shoulders and simulated against the moving rigged
body's Collision modifier — eliminating cloth tearing during high kicks and 360-degree spins.
"""
import bpy
import bmesh
import math
from mathutils import Vector


def enable_body_collision(body_obj, thickness_outer=0.014):
    """Add a Collision modifier BEFORE Subsurf so cloth collides against the fast base quad mesh."""
    for m in body_obj.modifiers:
        if m.type == "COLLISION":
            return m
    col = body_obj.modifiers.new("BodyCollision", "COLLISION")
    body_obj.collision.thickness_outer = thickness_outer
    body_obj.collision.thickness_inner = 0.01
    body_obj.collision.damping = 0.25
    body_obj.collision.cloth_friction = 12.0
    # Move Collision right after Armature (BEFORE Subsurf) for 10x faster cloth baking!
    bpy.context.view_layer.objects.active = body_obj
    arm_idx = next((i for i, m in enumerate(body_obj.modifiers) if m.type == "ARMATURE"), 0)
    try:
        bpy.ops.object.modifier_move_to_index(modifier=col.name, index=arm_idx + 1)
    except Exception:
        pass
    return col


def _make_fabric_mat(name, color_rgb, sheen=0.45, roughness=0.68, border_rgb=None):
    mat = bpy.data.materials.new(name)
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.inputs["Roughness"].default_value = roughness
    if "Sheen Weight" in bsdf.inputs:
        bsdf.inputs["Sheen Weight"].default_value = sheen

    tex_coord = nt.nodes.new("ShaderNodeTexCoord")
    # Subtle woven silk/cotton micro-texture
    wave = nt.nodes.new("ShaderNodeTexWave")
    wave.wave_type = "BANDS"
    wave.inputs["Scale"].default_value = 90.0
    wave.inputs["Distortion"].default_value = 1.5
    bump = nt.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.08
    bump.inputs["Distance"].default_value = 0.002
    nt.links.new(tex_coord.outputs["Generated"], wave.inputs["Vector"])
    nt.links.new(wave.outputs["Fac"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])

    if border_rgb is not None:
        sep = nt.nodes.new("ShaderNodeSeparateXYZ")
        ramp = nt.nodes.new("ShaderNodeValToRGB")
        ramp.color_ramp.interpolation = "CONSTANT"
        ramp.color_ramp.elements[0].position = 0.0
        ramp.color_ramp.elements[0].color = (*border_rgb, 1.0)
        ramp.color_ramp.elements[1].position = 0.11
        ramp.color_ramp.elements[1].color = (*color_rgb, 1.0)
        nt.links.new(tex_coord.outputs["Generated"], sep.inputs["Vector"])
        nt.links.new(sep.outputs["Z"], ramp.inputs["Fac"])
        nt.links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])
    else:
        bsdf.inputs["Base Color"].default_value = (*color_rgb, 1.0)

    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    return mat


def create_simulated_dhoti(
    rig,
    body_obj,
    waist_bone="root",
    name="Hero_Dhoti",
    color_rgb=(0.92, 0.86, 0.74),
    border_rgb=(0.82, 0.56, 0.12),
    quality=7,
):
    """Build a pleated, flowing silk dhoti pinned to the waist bone with real Cloth Physics."""
    enable_body_collision(body_obj)
    bpy.context.view_layer.update()

    # Measure body waist & ankle height from world bounding box
    pts = [body_obj.matrix_world @ Vector(c) for c in body_obj.bound_box]
    min_z = min(p.z for p in pts)
    max_z = max(p.z for p in pts)
    h = max_z - min_z
    waist_z = min_z + h * 0.53
    hem_z = min_z + h * 0.11
    waist_r = h * 0.105
    hem_r = h * 0.195

    me = bpy.data.meshes.new(name)
    obj = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(obj)

    bm = bmesh.new()
    segs_u = 48
    segs_v = 20
    rings = []
    for iv in range(segs_v + 1):
        v = iv / segs_v  # 0 = waist, 1 = hem
        z = waist_z * (1.0 - v) + hem_z * v
        r_base = waist_r * (1.0 - v) + hem_r * v
        ring = []
        for iu in range(segs_u):
            ang = (iu / segs_u) * 2.0 * math.pi
            # Natural front pleats!
            pleat = 0.012 * v * math.sin(ang * 10.0)
            r = r_base + pleat
            # Slightly wider in X than Y to match human pelvis
            x = r * 1.12 * math.cos(ang)
            y = r * 0.86 * math.sin(ang)
            ring.append(bm.verts.new((x, y, z)))
        rings.append(ring)

    for iv in range(segs_v):
        for iu in range(segs_u):
            iu_next = (iu + 1) % segs_u
            bm.faces.new((rings[iv][iu], rings[iv][iu_next], rings[iv + 1][iu_next], rings[iv + 1][iu]))

    bm.to_mesh(me)
    bm.free()
    for p in me.polygons:
        p.use_smooth = True

    # Pin top 2 waist rows to waist_bone via vertex group + Hook/ChildOf!
    pin_vg = obj.vertex_groups.new(name="PinWaist")
    for iv in range(2):
        w = 1.0 if iv == 0 else 0.75
        pin_vg.add([iv * segs_u + iu for iu in range(segs_u)], w, "REPLACE")

    # Parent dhoti to rig's waist bone so the pinned waist moves & spins with hips!
    bone_name = waist_bone if waist_bone in rig.data.bones else rig.data.bones[0].name
    obj.parent = rig
    obj.parent_type = "BONE"
    obj.parent_bone = bone_name
    obj.matrix_parent_inverse = (rig.matrix_world @ rig.pose.bones[bone_name].matrix).inverted()

    # Add Cloth Physics modifier (silk/cotton preset tuned for energetic dance!)
    cloth = obj.modifiers.new("ClothSim", "CLOTH")
    cs = cloth.settings
    cs.quality = quality
    cs.mass = 0.28
    cs.air_damping = 1.6
    cs.tension_stiffness = 18.0
    cs.compression_stiffness = 18.0
    cs.shear_stiffness = 12.0
    cs.bending_stiffness = 0.8
    cs.vertex_group_mass = "PinWaist"

    cc = cloth.collision_settings
    cc.use_collision = True
    cc.distance_min = 0.012
    cc.use_self_collision = True
    cc.self_distance_min = 0.008

    # Add subtle thickness + smooth subdiv AFTER cloth sim!
    sol = obj.modifiers.new("Solidify", "SOLIDIFY")
    sol.thickness = 0.005
    sub = obj.modifiers.new("Subsurf", "SUBSURF")
    sub.levels = 1
    sub.render_levels = 1

    obj.data.materials.append(_make_fabric_mat(f"{name}_Mat", color_rgb, sheen=0.5, roughness=0.62, border_rgb=border_rgb))
    return obj


def create_simulated_sash(
    rig,
    body_obj,
    shoulder_bone="shoulder01.L",
    name="Hero_SaffronSash",
    color_rgb=(0.90, 0.42, 0.04),
    border_rgb=(0.95, 0.72, 0.16),
    quality=7,
):
    """Build a flowing saffron silk shoulder sash pinned to the left shoulder with real Cloth Physics."""
    enable_body_collision(body_obj)
    bpy.context.view_layer.update()
    pts = [body_obj.matrix_world @ Vector(c) for c in body_obj.bound_box]
    min_z = min(p.z for p in pts)
    max_z = max(p.z for p in pts)
    h = max_z - min_z

    me = bpy.data.meshes.new(name)
    obj = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(obj)

    bm = bmesh.new()
    segs_u = 8
    segs_v = 24
    width = h * 0.10
    length = h * 0.62
    x0 = h * 0.11
    y0 = h * 0.075
    z_top = min_z + h * 0.80

    rows = []
    for iv in range(segs_v + 1):
        v = iv / segs_v
        z = z_top - v * length
        y = y0 + 0.05 * math.sin(v * math.pi)
        row = []
        for iu in range(segs_u + 1):
            u = (iu / segs_u) - 0.5
            row.append(bm.verts.new((x0 + u * width, y, z)))
        rows.append(row)
    for iv in range(segs_v):
        for iu in range(segs_u):
            bm.faces.new((rows[iv][iu], rows[iv][iu + 1], rows[iv + 1][iu + 1], rows[iv + 1][iu]))
    bm.to_mesh(me)
    bm.free()
    for p in me.polygons:
        p.use_smooth = True

    pin_vg = obj.vertex_groups.new(name="PinShoulder")
    for iv in range(2):
        pin_vg.add([iv * (segs_u + 1) + iu for iu in range(segs_u + 1)], 1.0, "REPLACE")

    bone_name = shoulder_bone if shoulder_bone in rig.data.bones else "spine03" if "spine03" in rig.data.bones else rig.data.bones[0].name
    obj.parent = rig
    obj.parent_type = "BONE"
    obj.parent_bone = bone_name
    obj.matrix_parent_inverse = (rig.matrix_world @ rig.pose.bones[bone_name].matrix).inverted()

    cloth = obj.modifiers.new("ClothSim", "CLOTH")
    cs = cloth.settings
    cs.quality = quality
    cs.mass = 0.14
    cs.air_damping = 1.2
    cs.tension_stiffness = 12.0
    cs.bending_stiffness = 0.35
    cs.vertex_group_mass = "PinShoulder"
    cloth.collision_settings.use_collision = True
    cloth.collision_settings.distance_min = 0.012

    sol = obj.modifiers.new("Solidify", "SOLIDIFY")
    sol.thickness = 0.003
    obj.data.materials.append(_make_fabric_mat(f"{name}_Mat", color_rgb, sheen=0.65, roughness=0.55, border_rgb=border_rgb))
    return obj


def bake_all_cloth(frame_start=1, frame_end=250):
    """Bake all Cloth Physics caches cleanly across the shot frame range."""
    scene = bpy.context.scene
    scene.frame_start = frame_start
    scene.frame_end = frame_end
    for obj in bpy.data.objects:
        for mod in obj.modifiers:
            if mod.type == "CLOTH":
                mod.point_cache.frame_start = frame_start
                mod.point_cache.frame_end = frame_end
    bpy.ops.ptcache.bake_all(bake=True)


def export_cloth_alembic(cloth_objs, out_abc: str, frame_start: int = 1, frame_end: int = 250):
    """Export baked cloth simulation to Alembic (.abc) so multi-GPU/Colab renders never jitter."""
    bpy.ops.object.select_all(action="DESELECT")
    for o in cloth_objs:
        o.select_set(True)
    if cloth_objs:
        bpy.context.view_layer.objects.active = cloth_objs[0]
    bpy.ops.wm.alembic_export(
        filepath=out_abc,
        start=frame_start,
        end=frame_end,
        selected=True,
        uvs=True,
        normals=True,
    )
    return out_abc
