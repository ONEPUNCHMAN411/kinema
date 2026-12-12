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
import mathutils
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


def glass_demo():
    """A glass prism and a chrome ball on a dark floor under one narrow spot: a quick proof of
    dispersion, caustics and light linking (the ball is linked out of the spot)."""
    bpy.ops.mesh.primitive_plane_add(size=20, location=(0, 0, 0))
    floor = bpy.context.active_object
    floor.name = "floor"
    m = bpy.data.materials.new("floor")
    m.use_nodes = True
    m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.5, 0.5, 0.5, 1)
    floor.data.materials.append(m)
    bpy.ops.mesh.primitive_cylinder_add(vertices=3, radius=0.8, depth=2.0, location=(0, 0, 0.75), rotation=(1.5708, 0, 0.3))
    prism = bpy.context.active_object
    prism.name = "prism"
    g = bpy.data.materials.new("glass_prism")
    g.use_nodes = True
    p = g.node_tree.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = (1, 1, 1, 1)
    p.inputs["Roughness"].default_value = 0.0
    p.inputs["IOR"].default_value = 1.6
    p.inputs["Transmission Weight"].default_value = 1.0
    prism.data.materials.append(g)
    bpy.ops.mesh.primitive_uv_sphere_add(radius=0.5, location=(1.8, 0.6, 0.5))
    ball = bpy.context.active_object
    ball.name = "ball"
    bpy.ops.object.shade_smooth()
    c = bpy.data.materials.new("chrome")
    c.use_nodes = True
    q = c.node_tree.nodes["Principled BSDF"]
    q.inputs["Metallic"].default_value = 1.0
    q.inputs["Roughness"].default_value = 0.08
    ball.data.materials.append(c)
    bpy.ops.object.light_add(type="SPOT", location=(-4, -2, 4))
    spot = bpy.context.active_object
    spot.name = "spot"
    spot.data.energy = 25000
    spot.data.spot_size = 0.35
    spot.data.shadow_soft_size = 0.02
    d = mathutils.Vector((0, 0, 0.7)) - spot.location
    spot.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()
    return True


def prism_demo():
    """Dispersion proof: an upright glass prism in front of thin white emissive bars. Seen through
    the prism, each bar splits into a spectrum when dispersion is on. Camera: three.js position
    [0, 0.75, 5] looking at [0, 0.75, 0]."""
    bpy.ops.mesh.primitive_cylinder_add(vertices=3, radius=0.9, depth=2.4, location=(0, 0, 0.75))
    prism = bpy.context.active_object
    prism.name = "prism"
    g = bpy.data.materials.new("glass_prism")
    g.use_nodes = True
    p = g.node_tree.nodes["Principled BSDF"]
    p.inputs["Roughness"].default_value = 0.0
    p.inputs["IOR"].default_value = 1.6
    p.inputs["Transmission Weight"].default_value = 1.0
    prism.data.materials.append(g)
    e = bpy.data.materials.new("bar")
    e.use_nodes = True
    nt = e.node_tree
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs["Strength"].default_value = 6.0
    nt.links.new(em.outputs[0], nt.nodes["Material Output"].inputs["Surface"])
    # Bars span about +-70 degrees: a 60-degree prism bends the view through it by ~45 degrees.
    for i in range(-20, 21):
        bpy.ops.mesh.primitive_cube_add(size=1, location=(i * 0.45, 3.0, 0.75))
        bar = bpy.context.active_object
        bar.scale = (0.03, 0.03, 3.0)
        bar.data.materials.append(e)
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
    # Blender's default far clip is 100 m; Kinema scenes (cities, explosions in space) are larger.
    cam.clip_start = float(camera.get("clip_start", 0.1))
    cam.clip_end = float(camera.get("clip_end", 20000.0))
    obj = bpy.data.objects.new("camera", cam)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.scene.camera = obj
    loc = Vector(camera.get("location", [0.0, -12.0, 4.0]))
    look = Vector(camera.get("look_at", [0.0, 0.0, 2.0]))
    obj.location = loc
    obj.rotation_euler = (loc - look).to_track_quat("Z", "Y").to_euler()


def three_to_blender(v):
    """Kinema's three.js space is Y-up; Blender is Z-up (the glTF importer converts the same way)."""
    return Vector((float(v[0]), -float(v[2]), float(v[1])))


def build_camera_track(track, frame_base):
    """An animated camera from a Kinema bake's motion manifest: [{frame, eye, look, fov}], three.js
    coordinates, vertical field of view in degrees. Keys land on Blender frame = frame + frame_base."""
    cam = bpy.data.cameras.new("camera")
    cam.sensor_fit = "VERTICAL"
    cam.clip_start = 0.1
    cam.clip_end = 20000.0
    obj = bpy.data.objects.new("camera", cam)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.scene.camera = obj
    for key in track:
        f = int(key["frame"]) + frame_base
        loc = three_to_blender(key["eye"])
        look = three_to_blender(key["look"])
        obj.location = loc
        obj.rotation_euler = (loc - look).to_track_quat("Z", "Y").to_euler()
        obj.keyframe_insert(data_path="location", frame=f)
        obj.keyframe_insert(data_path="rotation_euler", frame=f)
        if key.get("fov"):
            cam.angle_y = math.radians(float(key["fov"]))
            cam.keyframe_insert(data_path="lens", frame=f)
    # Linear between the manifest's samples (every 3rd frame): the bake already shaped the move.
    if obj.animation_data and obj.animation_data.action:
        for fc in getattr(obj.animation_data.action, "fcurves", []):
            for kp in fc.keyframe_points:
                kp.interpolation = "LINEAR"


def build_volumes(volumes):
    """VDB sequences (EmberGen, Mantaflow, JangaFX packs) with a fire-and-smoke material: density
    from the density grid, blackbody emission driven by the flame grid, colour temperature from the
    temperature grid. Positions in three.js coordinates."""
    made = []
    for v in volumes or []:
        folder = v["dir"]
        files = sorted(f for f in os.listdir(folder) if f.lower().endswith(".vdb"))
        if not files:
            # Packs often nest the frames (Set/SetVDB/*.vdb): use the subfolder with the most frames.
            best = None
            for root, _dirs, names in os.walk(folder):
                n = sum(1 for f in names if f.lower().endswith(".vdb"))
                if n and (best is None or n > best[1]):
                    best = (root, n)
            if best:
                folder = best[0]
                files = sorted(f for f in os.listdir(folder) if f.lower().endswith(".vdb"))
                print("kinema: using the VDB sequence in %s (%d frames)" % (folder, len(files)))
        if not files:
            print("kinema: no .vdb files in %s" % folder)
            continue
        bpy.ops.object.volume_import(filepath=os.path.join(folder, files[0]), directory=folder,
                                     files=[{"name": f} for f in files], relative_path=False)
        obj = bpy.context.active_object
        obj.data.is_sequence = True
        obj.data.frame_duration = len(files)
        obj.data.frame_start = int(v.get("start_frame", 1))
        obj.data.frame_offset = int(v.get("frame_offset", 0))
        obj.data.sequence_mode = v.get("sequence_mode", "CLIP")
        # Retime (E7): "retime": [[render_frame, source_frame], ...] piecewise linear, e.g.
        # [[1, 1], [6, 16], [48, 58]] plays the first 15 source frames in 5 so the blast front
        # snaps out, then runs at normal speed. Keyed frame_offset with constant steps; whole source
        # frames only (no interpolation, so no blending artefacts).
        rt = v.get("retime")
        if rt:
            pts = sorted((float(a), float(b)) for a, b in rt)
            # Constant steps from the start (Blender 5 actions have no flat fcurves list to edit).
            edit = bpy.context.preferences.edit
            saved_interp = edit.keyframe_new_interpolation_type
            edit.keyframe_new_interpolation_type = "CONSTANT"
            lo_f, hi_f = int(pts[0][0]), int(pts[-1][0])
            for f in range(lo_f, hi_f + 1):
                for (a0, b0), (a1, b1) in zip(pts, pts[1:]):
                    if a0 <= f <= a1:
                        src = b0 + (b1 - b0) * (f - a0) / max(1e-9, a1 - a0)
                        break
                obj.data.frame_offset = int(round(src)) - f
                obj.data.keyframe_insert("frame_offset", frame=f)
            edit.keyframe_new_interpolation_type = saved_interp
        obj.location = three_to_blender(v.get("position", [0, 0, 0]))
        obj.scale = [float(v.get("scale", 1.0))] * 3
        obj.rotation_euler = [math.radians(a) for a in v.get("rotation_deg", [0, 0, 0])]
        # Fire and smoke from explicit nodes (2026-11-25: the Principled Volume route rendered a
        # saturated blue-white speckle whatever the blackbody strength): smoke = absorption plus
        # scatter from the density grid; fire = emission whose colour is a Blackbody node fed by
        # the temperature grid mapped to kelvin_min..kelvin_max, and whose strength is the flames
        # grid times `blackbody`.
        mat = bpy.data.materials.new("kinema-pyro")
        mat.use_nodes = True
        nt = mat.node_tree
        nt.nodes.clear()
        def attr(name):
            a = nt.nodes.new("ShaderNodeAttribute")
            a.attribute_type = "GEOMETRY"
            a.attribute_name = name
            return a.outputs["Fac"]
        def mul(x, k):
            m = nt.nodes.new("ShaderNodeMath")
            m.operation = "MULTIPLY"
            nt.links.new(x, m.inputs[0])
            m.inputs[1].default_value = float(k)
            return m.outputs[0]
        dens_in = attr(v.get("density_grid", "density"))
        # density_floor: wavelet noise leaves a faint haze everywhere, which shows the domain's box.
        dfloor = float(v.get("density_floor", 0.0))
        if dfloor > 0.0:
            dsub = nt.nodes.new("ShaderNodeMath")
            dsub.operation = "SUBTRACT"
            nt.links.new(dens_in, dsub.inputs[0])
            dsub.inputs[1].default_value = dfloor
            dmax = nt.nodes.new("ShaderNodeMath")
            dmax.operation = "MAXIMUM"
            nt.links.new(dsub.outputs[0], dmax.inputs[0])
            dmax.inputs[1].default_value = 0.0
            dens_in = dmax.outputs[0]
        dens = mul(dens_in, v.get("density", 1.0))
        smoke_rgb = tuple(v.get("smoke_color", [0.06, 0.05, 0.045])) + (1.0,)
        absorb = nt.nodes.new("ShaderNodeVolumeAbsorption")
        absorb.inputs["Color"].default_value = smoke_rgb
        nt.links.new(dens, absorb.inputs["Density"])
        scatter = nt.nodes.new("ShaderNodeVolumeScatter")
        scatter.inputs["Color"].default_value = (0.5, 0.48, 0.45, 1.0)
        nt.links.new(mul(dens, float(v.get("scatter", 0.6))), scatter.inputs["Density"])
        lo_t, hi_t = v.get("temperature_range", [0.0, 1.0])
        rng = nt.nodes.new("ShaderNodeMapRange")
        rng.data_type = "FLOAT"
        rng.clamp = True
        rng.inputs[1].default_value = float(lo_t)
        rng.inputs[2].default_value = float(hi_t)
        rng.inputs[3].default_value = float(v.get("kelvin_min", 900.0))
        rng.inputs[4].default_value = float(v.get("kelvin_max", 2800.0))
        nt.links.new(attr(v.get("temperature_grid", "temperature")), rng.inputs[0])
        bb = nt.nodes.new("ShaderNodeBlackbody")
        nt.links.new(rng.outputs[0], bb.inputs["Temperature"])
        emit = nt.nodes.new("ShaderNodeEmission")
        nt.links.new(bb.outputs["Color"], emit.inputs["Color"])
        flame = attr(v.get("flame_grid", "flames"))
        # Fire reads sharp when weak flame gives no light and the core climbs steeply (C7):
        # flame_floor cuts values below it, flame_gamma shapes the rest. Both off by default.
        floor, gamma = float(v.get("flame_floor", 0.0)), float(v.get("flame_gamma", 1.0))
        if floor > 0.0 or gamma != 1.0:
            sub = nt.nodes.new("ShaderNodeMath")
            sub.operation = "SUBTRACT"
            nt.links.new(flame, sub.inputs[0])
            sub.inputs[1].default_value = floor
            mx = nt.nodes.new("ShaderNodeMath")
            mx.operation = "MAXIMUM"
            nt.links.new(sub.outputs[0], mx.inputs[0])
            mx.inputs[1].default_value = 0.0
            pw = nt.nodes.new("ShaderNodeMath")
            pw.operation = "POWER"
            nt.links.new(mx.outputs[0], pw.inputs[0])
            pw.inputs[1].default_value = gamma
            flame = pw.outputs[0]
        nt.links.new(mul(flame, v.get("blackbody", 8.0)), emit.inputs["Strength"])
        add1 = nt.nodes.new("ShaderNodeAddShader")
        nt.links.new(absorb.outputs[0], add1.inputs[0])
        nt.links.new(scatter.outputs[0], add1.inputs[1])
        add2 = nt.nodes.new("ShaderNodeAddShader")
        nt.links.new(add1.outputs[0], add2.inputs[0])
        nt.links.new(emit.outputs[0], add2.inputs[1])
        out = nt.nodes.new("ShaderNodeOutputMaterial")
        nt.links.new(add2.outputs[0], out.inputs["Volume"])
        obj.data.materials.append(mat)
        made.append(obj.name)
    return made


def water_material(spec):
    """Clear water: glass-like surface (IOR 1.333) with a faint blue-green absorption inside."""
    m = bpy.data.materials.new("kinema-water")
    m.use_nodes = True
    nt = m.node_tree
    pb = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    pb.inputs["Base Color"].default_value = (0.9, 0.96, 1.0, 1.0)
    pb.inputs["Roughness"].default_value = float(spec.get("roughness", 0.02))
    pb.inputs["IOR"].default_value = 1.333
    for name in ("Transmission Weight", "Transmission"):
        if name in pb.inputs:
            pb.inputs[name].default_value = 1.0
            break
    absorb = nt.nodes.new("ShaderNodeVolumeAbsorption")
    absorb.inputs["Color"].default_value = tuple(spec.get("tint", [0.55, 0.82, 0.86])) + (1.0,)
    absorb.inputs["Density"].default_value = float(spec.get("absorption", 0.35))
    out = next(n for n in nt.nodes if n.type == "OUTPUT_MATERIAL")
    nt.links.new(absorb.outputs[0], out.inputs["Volume"])
    return m


def build_alembics(items):
    """Alembic caches (liquids from `kin vfx liquid-sim`, any mesh sequence): imported as written
    (Blender coordinates), with `material: water` for liquids."""
    made = []
    for it in items or []:
        before = set(bpy.data.objects)
        bpy.ops.wm.alembic_import(filepath=it["path"], as_background_job=False)
        new = [o for o in bpy.data.objects if o not in before and o.type == "MESH"]
        mat = water_material(it) if it.get("material", "water") == "water" else None
        for o in new:
            # The cache modifier replaces the mesh every frame (and with it materials and smoothing),
            # so smoothing and the material are set by a geometry-nodes modifier after it.
            ng = bpy.data.node_groups.new("kinema-liquid-look", "GeometryNodeTree")
            ng.interface.new_socket(name="Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
            ng.interface.new_socket(name="Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
            gin = ng.nodes.new("NodeGroupInput")
            gout = ng.nodes.new("NodeGroupOutput")
            smooth = ng.nodes.new("GeometryNodeSetShadeSmooth")
            last = smooth.outputs["Geometry"]
            ng.links.new(gin.outputs[0], smooth.inputs["Geometry"])
            if mat is not None:
                setm = ng.nodes.new("GeometryNodeSetMaterial")
                setm.inputs["Material"].default_value = mat
                ng.links.new(last, setm.inputs["Geometry"])
                last = setm.outputs["Geometry"]
            ng.links.new(last, gout.inputs[0])
            # Smooth the solver's surface (FLIP at a few-cm cell size is lumpy; studios smooth after
            # meshing): a Laplacian smooth keeps the volume better than a plain smooth.
            if int(it.get("smooth", 8)) > 0:
                sm = o.modifiers.new("kinema-liquid-smooth", "LAPLACIANSMOOTH")
                sm.iterations = int(it.get("smooth", 8))
                sm.lambda_factor = float(it.get("smooth_factor", 2.5))
                sm.use_volume_preserve = True
                sm.use_normalized = True
            mod = o.modifiers.new("kinema-liquid-look", "NODES")
            mod.node_group = ng
            made.append(o.name)
        print("kinema: alembic %s -> %s" % (it["path"], made))
    return made


def build_world_color(rgb, strength):
    world = bpy.data.worlds.new("kinema-world")
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    bg.inputs["Color"].default_value = tuple(rgb) + (1.0,)
    bg.inputs["Strength"].default_value = float(strength)
    bpy.context.scene.world = world


def configure_render(spec, out_dir, frames, samples):
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "GPU"
    scene.cycles.samples = int(samples)
    scene.cycles.use_denoising = True
    scene.cycles.seed = int(spec.get("seed", 7))
    # Speed controls (E7: explosions must render fast). Volume step rate > 1 takes bigger steps
    # through volumes (Cycles' own setting); a hero explosion at 1080p/128 spp took 35 min on the
    # P100s with the defaults. resolution_percent renders a smaller test frame for look-dev.
    scene.cycles.volume_step_rate = float(spec.get("volume_step_rate", 1.0))
    scene.cycles.volume_max_steps = int(spec.get("volume_max_steps", 1024))
    scene.cycles.volume_bounces = int(spec.get("volume_bounces", 0))
    scene.cycles.use_denoising = bool(spec.get("denoise", True))
    configure_quality(scene, spec)
    scene.render.resolution_percentage = int(spec.get("resolution_percent", 100))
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
        order = ("OPTIX", "CUDA", "HIP", "METAL", "ONEAPI")
        if spec.get("backend"):
            order = (spec["backend"],) + tuple(b for b in order if b != spec["backend"])
        for backend in order:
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


def configure_quality(scene, spec):
    """Workstream G and S: denoiser choice, firefly clamps, glossy filter, light tree, bounces.

    denoiser: "oidn" (Open Image Denoise; runs on the CPU on Pascal cards) or "optix" (needs an
    RTX-class OptiX device; falls back to OIDN when the device has none). The albedo and normal
    guides keep texture detail. clamp_indirect (S8) caps indirect samples so one lucky caustic
    path cannot leave a white speck; filter_glossy (S5) softens sharp highlights that sparkle
    between frames. light_tree is Cycles' many-light sampling, for scenes with hundreds of
    emitters (G2)."""
    c = scene.cycles
    want = str(spec.get("denoiser", "oidn")).lower()
    try:
        c.denoiser = "OPTIX" if want == "optix" else "OPENIMAGEDENOISE"
    except Exception:
        c.denoiser = "OPENIMAGEDENOISE"
    for attr, value in (
        ("denoising_input_passes", "RGB_ALBEDO_NORMAL"),
        ("denoising_prefilter", str(spec.get("denoise_prefilter", "ACCURATE")).upper()),
        ("denoising_quality", str(spec.get("denoise_quality", "HIGH")).upper()),
        ("denoising_use_gpu", bool(spec.get("denoise_gpu", False))),
    ):
        try:
            setattr(c, attr, value)
        except Exception:
            pass
    c.sample_clamp_direct = float(spec.get("clamp_direct", 0.0))
    c.sample_clamp_indirect = float(spec.get("clamp_indirect", 10.0))
    c.blur_glossy = float(spec.get("filter_glossy", 1.0))
    if spec.get("adaptive_threshold") is not None:
        c.use_adaptive_sampling = True
        c.adaptive_threshold = float(spec["adaptive_threshold"])
    try:
        c.use_light_tree = bool(spec.get("light_tree", True))
    except Exception:
        pass
    b = spec.get("bounces")
    if isinstance(b, dict):
        for key in ("max", "diffuse", "glossy", "transmission", "transparent"):
            if key in b:
                setattr(c, "max_bounces" if key == "max" else key + "_bounces", int(b[key]))
    c.caustics_reflective = bool(spec.get("caustics", True))
    c.caustics_refractive = bool(spec.get("caustics", True))


def find_objects(names):
    """Objects by exact name, or by a trailing-* prefix ("lamp_*")."""
    out = []
    for n in names or []:
        if n.endswith("*"):
            out += [o for o in bpy.data.objects if o.name.startswith(n[:-1])]
        elif n in bpy.data.objects:
            out.append(bpy.data.objects[n])
    return out


def apply_light_links(links):
    """G1 light linking: [{"light": "Key", "include": [...]} | {"light": ..., "exclude": [...]},
    "shadow": true}]. include lights only those objects; exclude lights everything else. With
    shadow, the same set also decides which objects cast this light's shadows."""
    report = []
    for link in links or []:
        lights = find_objects([link.get("light", "")])
        targets = find_objects(link.get("include") or link.get("exclude") or [])
        if not lights or not targets:
            report.append({"light": link.get("light"), "status": "not found"})
            continue
        coll = bpy.data.collections.new("kinema_link_" + lights[0].name)
        for o in targets:
            coll.objects.link(o)
        state = "EXCLUDE" if link.get("exclude") else "INCLUDE"
        for light in lights:
            ll = light.light_linking
            ll.receiver_collection = coll
            if link.get("shadow"):
                ll.blocker_collection = coll
        # Blender 5 indexes collection_objects by position only (no name lookup).
        for i in range(len(coll.objects)):
            coll.collection_objects[i].light_linking.link_state = state
        report.append({"light": link.get("light"), "targets": len(targets), "state": state})
    if report:
        print("kinema: light links " + json.dumps(report))


def apply_dispersion(spec):
    """G3 dispersion for glass and gems. spec: {"abbe": 40} for every transmissive material, or
    {"materials": {"Diamond": 55, "glass*": 60}}; lower Abbe numbers split light more (crown glass
    ~60, flint ~35, diamond ~55 with a high IOR). Blender 5's Principled BSDF has no dispersion
    input, so a transmissive material's surface becomes three Glass BSDFs, one per primary, with
    IORs spread by (IOR - 1) / Abbe (the F-C line spread) and summed."""
    if not spec:
        return
    by_name = spec.get("materials") or {}
    default = spec.get("abbe")
    done = []
    for mat in bpy.data.materials:
        if not mat.use_nodes:
            continue
        abbe = None
        for pat, v in by_name.items():
            if (pat.endswith("*") and mat.name.startswith(pat[:-1])) or pat == mat.name:
                abbe = v
        nt = mat.node_tree
        out = next((n for n in nt.nodes if n.type == "OUTPUT_MATERIAL"), None)
        for node in list(nt.nodes):
            if node.type != "BSDF_PRINCIPLED" or out is None:
                continue
            tw = node.inputs.get("Transmission Weight")
            transmissive = tw is not None and tw.default_value > 0.5
            a = abbe if abbe is not None else (default if transmissive else None)
            if not a:
                continue
            ior = node.inputs["IOR"].default_value
            spread = (ior - 1.0) / max(float(a), 1.0)
            rough = node.inputs["Roughness"].default_value
            tint = node.inputs["Base Color"].default_value
            total = None
            for k, (col, off) in enumerate((((1, 0, 0), -0.5), ((0, 1, 0), 0.0), ((0, 0, 1), 0.5))):
                g = nt.nodes.new("ShaderNodeBsdfGlass")
                g.location = (node.location.x + 300, node.location.y - 160 * k)
                g.inputs["Color"].default_value = (col[0] * tint[0], col[1] * tint[1], col[2] * tint[2], 1)
                g.inputs["IOR"].default_value = ior + off * spread
                g.inputs["Roughness"].default_value = rough
                if total is None:
                    total = g
                else:
                    add = nt.nodes.new("ShaderNodeAddShader")
                    nt.links.new(total.outputs[0], add.inputs[0])
                    nt.links.new(g.outputs[0], add.inputs[1])
                    total = add
            nt.links.new(total.outputs[0], out.inputs["Surface"])
            done.append(mat.name)
    print("kinema: dispersion on " + json.dumps(sorted(set(done))))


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
    volumes = build_volumes(spec.get("volumes"))
    liquids = build_alembics(spec.get("alembic"))
    if not imported and not volumes and not liquids:
        {"glass": glass_demo, "prism": prism_demo}.get(spec.get("demo"), demo_scene)()
    if spec.get("world_color") is not None:
        build_world_color(spec["world_color"], spec.get("world_strength", 1.0))
    else:
        build_sky(spec.get("sky") or {})
    if spec.get("sun") is not False:
        build_sun(spec.get("sun") or {})
    build_fill(spec.get("fill"))
    if spec.get("camera_track"):
        build_camera_track(spec["camera_track"], int(spec.get("frame_base", 1)))
    elif spec.get("camera"):
        build_camera(spec["camera"])
    apply_light_links(spec.get("light_links"))
    apply_dispersion(spec.get("dispersion"))
    frames = spec.get("frames", [1, 1])
    samples = spec.get("samples", 64)
    configure_render(spec, out_dir, (int(frames[0]), int(frames[1])), samples)
    os.makedirs(out_dir, exist_ok=True)
    bpy.ops.render.render(animation=True)
    print("kinema: rendered frames %s-%s to %s" % (frames[0], frames[1], out_dir))
    if spec.get("depth_pass"):
        render_depth(out_dir)


def render_depth(out_dir):
    """E5: a second, cheap pass that writes the camera distance of every surface pixel as float EXR
    (out/depth/frame-####.exr), for depth-aware compositing in compose (depthPlate). Surfaces only:
    volumes have no single depth, so a volume plate uses a constant depth in compose instead.
    A material override (emission = view distance) works the same in every Blender version, with no
    compositor API involved."""
    sc = bpy.context.scene
    mat = bpy.data.materials.new("kinema-depth")
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    cam = nt.nodes.new("ShaderNodeCameraData")
    em = nt.nodes.new("ShaderNodeEmission")
    nt.links.new(cam.outputs["View Distance"], em.inputs["Strength"])
    em.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    nt.links.new(em.outputs[0], out.inputs["Surface"])
    sc.view_layers[0].material_override = mat
    for o in sc.objects:
        if o.type == "VOLUME":
            o.hide_render = True
    world = bpy.data.worlds.new("kinema-depth-world")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
    sc.world = world
    sc.cycles.samples = 1
    sc.cycles.use_denoising = False
    sc.view_settings.view_transform = "Standard"
    sc.view_settings.exposure = 0.0
    sc.render.film_transparent = True
    sc.render.image_settings.file_format = "OPEN_EXR"
    sc.render.image_settings.color_depth = "32"
    sc.render.filepath = os.path.join(out_dir, "depth", "frame-")
    bpy.ops.render.render(animation=True)
    print("kinema: depth pass written to %s" % os.path.join(out_dir, "depth"))


if __name__ == "__main__":
    main()
