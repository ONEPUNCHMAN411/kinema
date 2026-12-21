"""
Kinema High-to-Low Poly Detail Transfer & 4K PBR Cage Baker (tools/character/bake_transfer.py).
Bakes Diffuse (Albedo), Tangent-Space Normal, and Ambient Occlusion maps from a high-poly
hero sculpt/scan onto a clean, animation-ready rigged quad mesh using Cycles Selected-to-Active.
"""
import bpy
import os


def bake_high_to_low(
    high_obj,
    low_obj,
    out_dir: str,
    prefix: str = "hero_baked",
    res: int = 2048,
    cage_extrusion: float = 0.03,
    max_ray_distance: float = 0.08,
    maps=("DIFFUSE", "NORMAL", "AO"),
):
    """Bake 2K/4K Normal, Diffuse, and AO maps from high_obj onto low_obj's UV layout."""
    os.makedirs(out_dir, exist_ok=True)
    scene = bpy.context.scene
    orig_engine = scene.render.engine
    orig_samples = scene.cycles.samples
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 16

    # Ensure low_obj has a UV map and a Principled BSDF material
    if not low_obj.data.uv_layers:
        bpy.ops.object.select_all(action="DESELECT")
        low_obj.select_set(True)
        bpy.context.view_layer.objects.active = low_obj
        bpy.ops.object.mode_set(mode="EDIT")
        bpy.ops.mesh.select_all(action="SELECT")
        bpy.ops.uv.smart_project(angle_limit=1.15, island_margin=0.01)
        bpy.ops.object.mode_set(mode="OBJECT")

    if not low_obj.data.materials:
        mat = bpy.data.materials.new(f"{prefix}_BakedMat")
        low_obj.data.materials.append(mat)
    mat = low_obj.data.materials[0]
    nt = mat.node_tree
    bsdf = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)

    saved = {}
    for btype in maps:
        img_name = f"{prefix}_{btype.lower()}"
        img = bpy.data.images.new(img_name, width=res, height=res, alpha=False)
        img.colorspace_settings.name = "sRGB" if btype == "DIFFUSE" else "Non-Color"
        tex_node = nt.nodes.new("ShaderNodeTexImage")
        tex_node.image = img
        nt.nodes.active = tex_node

        bpy.ops.object.select_all(action="DESELECT")
        high_obj.select_set(True)
        low_obj.select_set(True)
        bpy.context.view_layer.objects.active = low_obj

        scene.render.bake.use_selected_to_active = True
        scene.render.bake.cage_extrusion = cage_extrusion
        scene.render.bake.max_ray_distance = max_ray_distance
        scene.render.bake.margin = 8
        if btype == "DIFFUSE":
            scene.render.bake.use_pass_direct = False
            scene.render.bake.use_pass_indirect = False
            scene.render.bake.use_pass_color = True

        bpy.ops.object.bake(type=btype)
        out_path = os.path.join(out_dir, f"{img_name}.png")
        img.filepath_raw = out_path
        img.file_format = "PNG"
        img.save()
        saved[btype.lower()] = out_path

        # Auto-wire baked maps into low_obj's Principled BSDF!
        if bsdf is not None:
            if btype == "DIFFUSE":
                nt.links.new(tex_node.outputs["Color"], bsdf.inputs["Base Color"])
            elif btype == "NORMAL":
                nmap = nt.nodes.new("ShaderNodeNormalMap")
                nt.links.new(tex_node.outputs["Color"], nmap.inputs["Color"])
                nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])

    scene.render.engine = orig_engine
    scene.cycles.samples = orig_samples
    return saved
