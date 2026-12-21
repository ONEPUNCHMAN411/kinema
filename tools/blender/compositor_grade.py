"""
Kinema Universal Compositor & Color Management Pipeline (Blender 4.x & 5.2+ compatible).
"""
import bpy


def setup_agx_and_motion_blur(
    scene=None,
    look="AgX - Punchy",
    exposure=0.0,
    motion_blur=True,
    shutter=0.5,
):
    """Configure modern AgX color management and physical 180-degree motion blur."""
    scene = scene or bpy.context.scene
    scene.view_settings.view_transform = "AgX"
    try:
        scene.view_settings.look = look
    except Exception:
        try:
            scene.view_settings.look = "AgX - High Contrast"
        except Exception:
            scene.view_settings.look = "None"
    scene.view_settings.exposure = exposure
    scene.render.use_motion_blur = bool(motion_blur)
    scene.render.motion_blur_shutter = float(shutter)
    scene.render.motion_blur_position = "CENTER"


def setup_studio_compositor(
    scene=None,
    glare_threshold=1.35,
    glare_mix=-0.35,
    glare_size=7,
    enable_cryptomatte=False,
):
    """Wire Blender Compositor: Render Layers -> Optical Fog Glow Glare -> Output (4.x & 5.x)."""
    scene = scene or bpy.context.scene
    if enable_cryptomatte:
        scene.view_layers[0].use_pass_cryptomatte_object = True
        scene.view_layers[0].use_pass_cryptomatte_material = True
        scene.view_layers[0].use_pass_mist = True

    scene.render.use_compositing = True

    if hasattr(scene, "compositing_node_group"):
        # Blender 5.0+ CompositorNodeTree
        nt = scene.compositing_node_group
        if nt is None:
            nt = bpy.data.node_groups.new("Kinema_Studio_Compositor", "CompositorNodeTree")
            scene.compositing_node_group = nt
        nt.nodes.clear()
        # Ensure Image output socket exists on the node group interface
        if hasattr(nt, "interface"):
            has_out = any(
                getattr(it, "in_out", None) == "OUTPUT" and it.name == "Image"
                for it in nt.interface.items_tree
            )
            if not has_out:
                nt.interface.new_socket(name="Image", in_out="OUTPUT", socket_type="NodeSocketColor")
        rl = nt.nodes.new("CompositorNodeRLayers")
        glare = nt.nodes.new("CompositorNodeGlare")
        out = nt.nodes.new("NodeGroupOutput")
    else:
        # Blender 4.x legacy scene.node_tree
        scene.use_nodes = True
        nt = scene.node_tree
        nt.nodes.clear()
        rl = nt.nodes.new("CompositorNodeRLayers")
        glare = nt.nodes.new("CompositorNodeGlare")
        out = nt.nodes.new("CompositorNodeComposite")

    # Configure Optical Fog Glow Glare (handle both 4.x props and 5.x socket inputs)
    if hasattr(glare, "glare_type"):
        try:
            glare.glare_type = "FOG_GLOW"
        except Exception:
            pass
    if "Type" in glare.inputs:
        try:
            glare.inputs["Type"].default_value = "Fog Glow"
        except Exception:
            pass
    if hasattr(glare, "quality"):
        try:
            glare.quality = "HIGH"
        except Exception:
            pass
    if "Threshold" in glare.inputs:
        glare.inputs["Threshold"].default_value = float(glare_threshold)
    elif hasattr(glare, "threshold"):
        glare.threshold = float(glare_threshold)
    if "Mix" in glare.inputs:
        glare.inputs["Mix"].default_value = float(glare_mix)
    elif hasattr(glare, "mix"):
        glare.mix = float(glare_mix)
    if "Size" in glare.inputs:
        try:
            glare.inputs["Size"].default_value = float(glare_size)
        except Exception:
            pass
    elif hasattr(glare, "size"):
        glare.size = int(glare_size)

    nt.links.new(rl.outputs["Image"], glare.inputs["Image"])
    nt.links.new(glare.outputs["Image"], out.inputs["Image"])
    print("[compositor_grade] Wired AgX + Optical Fog Glow Glare compositor")
    return nt


def render_fast_playblast(scene=None, out_path="/tmp/playblast.mp4", res_x=640, res_y=360):
    """Fast 640p EEVEE/Workbench playblast for motion verification."""
    scene = scene or bpy.context.scene
    scene.render.resolution_x = res_x
    scene.render.resolution_y = res_y
    scene.render.filepath = out_path
    bpy.ops.render.render(animation=True)
