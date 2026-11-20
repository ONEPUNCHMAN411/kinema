"""Build a Cycles scene from a kinema scene spec and render it.

Run by `kin blender render`: Blender is started headless and this file is its -P script, with the
spec path after `--`. It reads the same `assets/scenes/<name>.json` the three.js preview and the
LIGHT-* gate read, so the raster preview and the path-traced final describe one lighting setup.

What it does, in order: empty the scene, import the glTF, build the sky, put a physical sun in it
with the spec's elevation, azimuth, colour and intensity, add the bounce fill, set a camera, switch
Cycles to the GPU with a fixed seed and denoising, and render the requested frames.

The units are the spec's: elevation and azimuth in degrees, intensity in the same scale three.js
uses for a directional light (roughly irradiance / pi), camera in metres, focal length in mm.
"""

import json
import math
import os
import sys

import bpy
from mathutils import Vector


def argv_after_ddash():
    return sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def import_gltf(path):
    if not path or not os.path.exists(path):
        return False
    bpy.ops.import_scene.gltf(filepath=path)
    return True


def demo_scene():
    """A cube on a floor, so a machine can prove the whole path in seconds."""
    bpy.ops.mesh.primitive_plane_add(size=20, location=(0, 0, 0))
    floor = bpy.context.active_object
    mat = bpy.data.materials.new("floor")
    mat.use_nodes = True
    mat.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.32, 0.31, 0.29, 1)
    floor.data.materials.append(mat)
    bpy.ops.mesh.primitive_cube_add(size=2, location=(0, 0, 1))
    return True


def build_sky(sky):
    world = bpy.data.worlds.new("kinema-sky")
    bpy.context.scene.world = world
    world.use_nodes = True
    nodes, links = world.node_tree.nodes, world.node_tree.links
    bg = nodes["Background"]
    hdr = sky.get("hdr")
    if hdr and os.path.exists(hdr):
        tex = nodes.new("ShaderNodeTexEnvironment")
        tex.image = bpy.data.images.load(hdr)
        links.new(tex.outputs["Color"], bg.inputs["Color"])
    elif sky.get("model") in ("physical", "sky"):
        # A physical sky: a fine-weather blue, brighter near the horizon. Cycles' own sky texture
        # needs a location; the colour fallback is honest and reads as daylight.
        elev = float(sky.get("sun_elevation_deg", 35.0))
        t = max(0.0, min(1.0, elev / 90.0))
        bg.inputs["Color"].default_value = (
            0.52 - 0.18 * t,
            0.66 - 0.16 * t,
            0.88 - 0.14 * t,
            1.0,
        )
    else:
        bg.inputs["Color"].default_value = (0.05, 0.05, 0.06, 1.0)
    bg.inputs["Strength"].default_value = float(sky.get("strength", 1.0))


def build_sun(sun):
    data = bpy.data.lights.new("sun", type="SUN")
    data.energy = max(0.05, float(sun.get("intensity", 3.0)))
    data.angle = math.radians(float(sun.get("angle_deg", 0.53)))
    data.use_shadow = bool(sun.get("cast_shadow", True))
    colour = sun.get("colour", "#ffffff").lstrip("#")
    if len(colour) == 6:
        data.color = tuple(int(colour[i : i + 2], 16) / 255.0 for i in (0, 2, 4))
    obj = bpy.data.objects.new("sun", data)
    bpy.context.scene.collection.objects.link(obj)
    elev = math.radians(float(sun.get("elevation_deg", 35.0)))
    azim = math.radians(float(sun.get("azimuth_deg", 135.0)))
    # A sun points down its -Z: aim it from the sky position back to the origin.
    direction = Vector(
        (
            math.cos(elev) * math.cos(azim),
            math.cos(elev) * math.sin(azim),
            math.sin(elev),
        )
    )
    obj.rotation_euler = direction.to_track_quat("Z", "Y").to_euler()


def build_fill(fill):
    if not fill:
        return
    data = bpy.data.lights.new("fill", type="AREA")
    data.energy = max(0.0, float(fill.get("intensity", 0.3))) * 200.0
    data.size = 8.0
    obj = bpy.data.objects.new("fill", data)
    obj.location = (0, -6, 4)
    obj.rotation_euler = (math.radians(60), 0, 0)
    bpy.context.scene.collection.objects.link(obj)


def build_camera(camera):
    cam = bpy.data.cameras.new("camera")
    cam.lens = float(camera.get("focal_mm", 35.0))
    obj = bpy.data.objects.new("camera", cam)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.scene.camera = obj
    loc = Vector(camera.get("location", [0.0, -12.0, 4.0]))
    look = Vector(camera.get("look_at", [0.0, 0.0, 2.0]))
    obj.location = loc
    obj.rotation_euler = (loc - look).to_track_quat("Z", "Y").to_euler()


def configure_render(spec, out_dir, frames, samples):
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "GPU"
    scene.cycles.samples = int(samples)
    scene.cycles.use_denoising = True
    scene.cycles.seed = int(spec.get("seed", 7))
    scene.render.resolution_x = int(spec.get("width", 1920))
    scene.render.resolution_y = int(spec.get("height", 1080))
    scene.render.film_transparent = bool(spec.get("transparent", False))
    scene.view_settings.view_transform = spec.get("tone_mapping", "AgX")
    scene.view_settings.exposure = float(spec.get("exposure", 0.0))
    lo, hi = frames
    scene.frame_start = lo
    scene.frame_end = hi
    scene.render.image_settings.file_format = "PNG"
    scene.render.filepath = os.path.join(out_dir, "frame-")
    # OptiX when the machine has it; the fallback is Cycles' own GPU backend.
    try:
        prefs = bpy.context.preferences.addons["cycles"].preferences
        for backend in ("OPTIX", "CUDA", "HIP", "METAL", "ONEAPI"):
            try:
                prefs.compute_device_type = backend
                prefs.get_devices()
                if any(d.type == backend for d in prefs.devices):
                    for device in prefs.devices:
                        device.use = d_type_ok(device, backend)
                    break
            except Exception:
                continue
    except Exception:
        pass


def d_type_ok(device, backend):
    return device.type == backend


def main():
    args = argv_after_ddash()
    if not args:
        print("kinema: no spec given")
        sys.exit(2)
    spec_path, out_dir = args[0], args[1]
    with open(spec_path, "r", encoding="utf-8") as fh:
        spec = json.load(fh)

    clear()
    imported = import_gltf(spec.get("gltf"))
    if not imported:
        demo_scene()
    build_sky(spec.get("sky") or {})
    build_sun(spec.get("sun") or {})
    build_fill(spec.get("fill"))
    if spec.get("camera"):
        build_camera(spec["camera"])
    frames = spec.get("frames", [1, 1])
    samples = spec.get("samples", 64)
    configure_render(spec, out_dir, (int(frames[0]), int(frames[1])), samples)
    os.makedirs(out_dir, exist_ok=True)
    bpy.ops.render.render(animation=True)
    print("kinema: rendered frames %s-%s to %s" % (frames[0], frames[1], out_dir))


if __name__ == "__main__":
    main()
