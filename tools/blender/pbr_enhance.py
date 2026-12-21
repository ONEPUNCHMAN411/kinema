"""
Kinema Universal Look-Dev Material Enhancer (tools/blender/pbr_enhance.py).
Upgrades raw imported/AI-generated GLB materials with studio surface realism:
  - Ambient Occlusion crevice darkening (patina/dirt in carved recesses)
  - Procedural micro-roughness breakup (eliminates uniform CG plastic sheen)
  - Subtle procedural micro-bump for close-up tactile grain
  - Presets: 'bronze', 'stone', 'skin', 'gold', 'fabric'
"""
import bpy


def enhance_material(mat, preset="stone", ao_strength=0.45, roughness_var=0.14, micro_bump=0.08):
    """Inject AO crevice patina, roughness breakup, and micro-bump into any Principled BSDF material."""
    if not mat or not mat.use_nodes:
        return False
    nt = mat.node_tree
    bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
    if bsdf is None:
        return False

    # 1. Ambient Occlusion crevice darkening multiplied into Base Color
    base_inp = bsdf.inputs["Base Color"]
    ao = nt.nodes.new("ShaderNodeAmbientOcclusion")
    ao.samples = 8
    ao.inputs["Distance"].default_value = 0.25 if preset in ("stone", "bronze") else 0.08

    mix_ao = nt.nodes.new("ShaderNodeMix")
    mix_ao.data_type = "RGBA"
    mix_ao.blend_type = "MULTIPLY"
    mix_ao.inputs["Factor"].default_value = ao_strength

    if base_inp.is_linked:
        src_sock = base_inp.links[0].from_socket
        nt.links.remove(base_inp.links[0])
        nt.links.new(src_sock, mix_ao.inputs["A"])
    else:
        mix_ao.inputs["A"].default_value = tuple(base_inp.default_value)
    nt.links.new(ao.outputs["Color"], mix_ao.inputs["B"])
    nt.links.new(mix_ao.outputs["Result"], base_inp)

    # 2. Procedural micro-roughness breakup (Noise -> Map Range -> Roughness)
    tc = nt.nodes.new("ShaderNodeTexCoord")
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 45.0 if preset in ("stone", "bronze") else 180.0
    noise.inputs["Detail"].default_value = 8.0
    noise.inputs["Roughness"].default_value = 0.65
    nt.links.new(tc.outputs["Object"], noise.inputs["Vector"])

    r_inp = bsdf.inputs["Roughness"]
    if not r_inp.is_linked:
        base_r = float(r_inp.default_value)
        if preset == "gold":
            base_r = 0.20
            bsdf.inputs["Metallic"].default_value = max(0.90, bsdf.inputs["Metallic"].default_value)
        elif preset == "bronze":
            base_r = 0.34
            bsdf.inputs["Metallic"].default_value = max(0.75, bsdf.inputs["Metallic"].default_value)
        elif preset == "skin":
            base_r = 0.40
            if "Subsurface Weight" in bsdf.inputs:
                bsdf.inputs["Subsurface Weight"].default_value = max(0.14, bsdf.inputs["Subsurface Weight"].default_value)
        mr = nt.nodes.new("ShaderNodeMapRange")
        mr.inputs["From Min"].default_value = 0.25
        mr.inputs["From Max"].default_value = 0.75
        mr.inputs["To Min"].default_value = max(0.05, base_r - roughness_var)
        mr.inputs["To Max"].default_value = min(0.95, base_r + roughness_var)
        nt.links.new(noise.outputs["Fac"], mr.inputs["Value"])
        nt.links.new(mr.outputs["Result"], r_inp)

    # 3. Subtle micro-bump if Normal isn't already linked
    n_inp = bsdf.inputs["Normal"]
    if not n_inp.is_linked and micro_bump > 0:
        bump = nt.nodes.new("ShaderNodeBump")
        bump.inputs["Strength"].default_value = micro_bump
        bump.inputs["Distance"].default_value = 0.004
        nt.links.new(noise.outputs["Fac"], bump.inputs["Height"])
        nt.links.new(bump.outputs["Normal"], n_inp)

    return True


def enhance_object(obj, preset="stone", **kwargs):
    """Apply studio look-dev enhancement to every material slot on `obj`."""
    count = 0
    if obj and obj.type == "MESH":
        for mat in obj.data.materials:
            if enhance_material(mat, preset=preset, **kwargs):
                count += 1
    return count
