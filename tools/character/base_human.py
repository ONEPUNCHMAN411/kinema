"""
Universal clean A-pose quad-topology humanoid builder powered by MPFB2 (MakeHuman for Blender 2).
Eliminates fused-statue deformation glitches by always starting from a clean, concentric-loop
quad body with industry-standard bone weights and Dual Quaternion volume preservation.
"""
import bpy
import math
import addon_utils
from mathutils import Vector


def ensure_mpfb2():
    for mod in ("bl_ext.blender_org.mpfb", "mpfb"):
        try:
            addon_utils.enable(mod, default_set=True)
            from bl_ext.blender_org.mpfb.services.humanservice import HumanService
            return HumanService
        except Exception:
            continue
    raise RuntimeError(
        "MPFB2 extension is not installed. Install via: "
        "blender --online-mode --command extension install mpfb --enable"
    )


def create_base_human(
    name="KinemaHero",
    target_height_m=1.95,
    gender=1.0,       # 1.0 = male, 0.0 = female
    muscle=0.82,      # 0..1 athletic definition
    weight=0.42,      # 0..1 lean to heavy
    age=0.35,         # 0..1 young adult ~25-30
    rig_type="game_engine",  # "game_engine" (53-bone UE/Mixamo standard), "default" (163 bones), "mixamo"
    skin_rgb=(0.34, 0.56, 0.78),
    roughness=0.42,
    subsurface=0.18,
    subdiv_levels=2,
):
    """Create a clean A-pose quad humanoid with studio weights, Dual Quaternion skinning, and PBR skin."""
    HumanService = ensure_mpfb2()
    from bl_ext.blender_org.mpfb.services.targetservice import TargetService
    from bl_ext.blender_org.mpfb.services.humanservice import HumanService as HS

    human = HumanService.create_human(
        mask_helpers=True,
        detailed_helpers=False,
        extra_vertex_groups=True,
        feet_on_ground=False,
        scale=0.1,
    )
    human.name = f"{name}_Body"

    # Apply anatomical macro proportions cleanly via MPFB2 HumanObjectProperties + TargetService
    try:
        from bl_ext.blender_org.mpfb.entities.objectproperties import HumanObjectProperties
        HumanObjectProperties.set_value("gender", float(gender), entity_reference=human)
        HumanObjectProperties.set_value("muscle", float(muscle), entity_reference=human)
        HumanObjectProperties.set_value("weight", float(weight), entity_reference=human)
        HumanObjectProperties.set_value("age", float(age), entity_reference=human)
        HumanObjectProperties.set_value("height", 0.78, entity_reference=human)
        HumanObjectProperties.set_value("proportions", 0.75, entity_reference=human)
        TargetService.reapply_macro_details(human)
    except Exception as e:
        print(f"[base_human] macro tweak skipped ({e}); using default proportions")

    # Add industry-standard MPFB2 skeleton with studio-grade weights & refit to morphed mesh!
    rig = HS.add_builtin_rig(human, rig_type, import_weights=True)
    rig.name = f"{name}_Rig"
    HS.refit(rig)

    # Enable Dual Quaternion skinning (Preserve Volume) + clean smooth shading + Subdivision Surface
    for mod in human.modifiers:
        if mod.type == "ARMATURE":
            mod.use_deform_preserve_volume = True

    for poly in human.data.polygons:
        poly.use_smooth = True

    if subdiv_levels > 0:
        sub = human.modifiers.new("Subsurf", "SUBSURF")
        sub.levels = 1
        sub.render_levels = subdiv_levels

    # Normalize exact height to target_height_m with feet resting at z = 0
    bpy.context.view_layer.update()
    pts = [human.matrix_world @ Vector(c) for c in human.bound_box]
    min_z = min(p.z for p in pts)
    max_z = max(p.z for p in pts)
    raw_h = max(1e-4, max_z - min_z)
    scale_f = target_height_m / raw_h
    rig.scale = (rig.scale.x * scale_f, rig.scale.y * scale_f, rig.scale.z * scale_f)
    rig.location.z -= min_z * scale_f
    bpy.context.view_layer.update()

    # Clean Principled PBR skin shader with subtle subsurface scattering
    mat = bpy.data.materials.new(f"{name}_SkinMat")
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.inputs["Base Color"].default_value = (*skin_rgb, 1.0)
    bsdf.inputs["Roughness"].default_value = roughness
    bsdf.inputs["Specular IOR Level"].default_value = 0.52
    if "Subsurface Weight" in bsdf.inputs:
        bsdf.inputs["Subsurface Weight"].default_value = subsurface
    if "Subsurface Radius" in bsdf.inputs:
        bsdf.inputs["Subsurface Radius"].default_value = (0.35, 0.55, 0.85)
    if "Subsurface Scale" in bsdf.inputs:
        bsdf.inputs["Subsurface Scale"].default_value = 0.015

    # Subtle micro-skin pore bump so close-ups look photographic, never plastic
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 260.0
    noise.inputs["Detail"].default_value = 6.0
    bump = nt.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.06
    bump.inputs["Distance"].default_value = 0.002
    nt.links.new(noise.outputs["Fac"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])

    human.data.materials.clear()
    human.data.materials.append(mat)

    return rig, human
