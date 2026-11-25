"""Kinema VFX benchmark for the Blender bridge (owner-approved 2026-11-25).

Run headless:  blender -b --factory-startup --python vfx_bench.py -- <out_dir> [resolution] [frames]

1. Lists the Cycles devices (CUDA / OptiX) Blender can see.
2. Bakes a Mantaflow gas domain (fire + smoke from a burst emitter) on the CPU, cached as OpenVDB.
3. Renders one mid-blast frame at 1920x1080 in Cycles on every CUDA GPU, with Open Image Denoise.
Writes timings and settings to <out_dir>/bench.json. Deterministic: fixed seeds, no randomised UI.
"""
import bpy, json, os, sys, time

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
out = os.path.abspath(argv[0] if argv else "vfx_bench_out")
res = int(argv[1]) if len(argv) > 1 else 128
frames = int(argv[2]) if len(argv) > 2 else 60
os.makedirs(out, exist_ok=True)
report = {"blender": bpy.app.version_string, "resolution": res, "frames": frames}

# ---- 1. devices
prefs = bpy.context.preferences.addons["cycles"].preferences
found = {}
for kind in ("OPTIX", "CUDA"):
    try:
        prefs.compute_device_type = kind
        prefs.get_devices()
        found[kind] = [d.name for d in prefs.devices if d.type == kind]
    except Exception as e:  # noqa: BLE001
        found[kind] = f"unavailable: {e}"
report["devices"] = found
prefs.compute_device_type = "CUDA"
prefs.get_devices()
for d in prefs.devices:
    d.use = d.type == "CUDA"
report["using"] = [d.name for d in prefs.devices if d.use]

# ---- 2. scene: domain + burst emitter
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.frame_start, scene.frame_end = 1, frames
bpy.ops.mesh.primitive_cube_add(size=8, location=(0, 0, 3.5))
domain = bpy.context.active_object
domain.name = "Domain"
mod = domain.modifiers.new("Fluid", "FLUID")
mod.fluid_type = "DOMAIN"
ds = mod.domain_settings
ds.domain_type = "GAS"
ds.resolution_max = res
ds.use_adaptive_domain = True
ds.cache_type = "ALL"
ds.cache_data_format = "OPENVDB"
ds.cache_directory = os.path.join(out, "cache")
ds.cache_frame_start, ds.cache_frame_end = 1, frames
ds.vorticity = 0.25
ds.use_noise = False
ds.burning_rate = 0.75
ds.flame_smoke = 1.0
ds.flame_vorticity = 0.5
ds.alpha = 1.0
ds.beta = 1.5  # temperature buoyancy

bpy.ops.mesh.primitive_ico_sphere_add(radius=0.6, subdivisions=2, location=(0, 0, 0.6))
emit = bpy.context.active_object
emit.name = "Burst"
fm = emit.modifiers.new("Fluid", "FLUID")
fm.fluid_type = "FLOW"
fs = fm.flow_settings
fs.flow_type = "BOTH"
fs.flow_behavior = "INFLOW"
fs.fuel_amount = 1.6
fs.temperature = 2.0
fs.use_initial_velocity = True
fs.velocity_normal = 3.0
# A burst: the emitter only flows for the first 12 frames.
fs.flow_source = "MESH"
fs.subframes = 1
fm.flow_settings.flow_type = "BOTH"
for f, on in ((1, 1.0), (12, 1.0), (13, 0.0)):
    fs.fuel_amount = 1.6 * on
    fs.keyframe_insert(data_path="fuel_amount", frame=f)
    fs.density = 1.0 * on
    fs.keyframe_insert(data_path="density", frame=f)

t0 = time.time()
with bpy.context.temp_override(object=domain, active_object=domain, selected_objects=[domain]):
    bpy.ops.fluid.bake_all()
report["bake_s"] = round(time.time() - t0, 1)
report["bake_s_per_frame"] = round(report["bake_s"] / frames, 2)
cache_bytes = 0
for root, _, files in os.walk(ds.cache_directory):
    cache_bytes += sum(os.path.getsize(os.path.join(root, f)) for f in files)
report["cache_mb"] = round(cache_bytes / 1e6, 1)

# ---- 3. render one frame in Cycles on the GPUs
mat = bpy.data.materials.new("Pyro")
mat.use_nodes = True
nt = mat.node_tree
nt.nodes.clear()
vol = nt.nodes.new("ShaderNodeVolumePrincipled")
vol.inputs["Density"].default_value = 6.0
vol.inputs["Color"].default_value = (0.05, 0.045, 0.04, 1.0)
# Fire: the sim's flame field drives blackbody emission; temperature from the sim's temperature
# field, mapped into 1000-2600 K (dark red to yellow-white).
flame = nt.nodes.new("ShaderNodeAttribute")
flame.attribute_name = "flame"
boost = nt.nodes.new("ShaderNodeMath")
boost.operation = "MULTIPLY"
boost.inputs[1].default_value = 12.0
nt.links.new(flame.outputs["Fac"], boost.inputs[0])
nt.links.new(boost.outputs["Value"], vol.inputs["Blackbody Intensity"])
temp = nt.nodes.new("ShaderNodeAttribute")
temp.attribute_name = "temperature"
kelvin = nt.nodes.new("ShaderNodeMapRange")
kelvin.inputs["From Min"].default_value = 0.0
kelvin.inputs["From Max"].default_value = 2.0
kelvin.inputs["To Min"].default_value = 1000.0
kelvin.inputs["To Max"].default_value = 2600.0
nt.links.new(temp.outputs["Fac"], kelvin.inputs["Value"])
nt.links.new(kelvin.outputs["Result"], vol.inputs["Temperature"])
outn = nt.nodes.new("ShaderNodeOutputMaterial")
nt.links.new(vol.outputs["Volume"], outn.inputs["Volume"])
domain.data.materials.append(mat)
emit.hide_render = True

bpy.ops.object.camera_add(location=(0, -11, 3.8), rotation=(1.5, 0, 0))
scene.camera = bpy.context.active_object
scene.render.engine = "CYCLES"
scene.cycles.device = "GPU"
scene.cycles.samples = 128
scene.cycles.use_denoising = True
scene.cycles.denoiser = "OPENIMAGEDENOISE"
scene.cycles.seed = 7
scene.render.resolution_x, scene.render.resolution_y = 1920, 1080
scene.render.film_transparent = True
scene.world = bpy.data.worlds.new("Night")
scene.world.color = (0.002, 0.002, 0.004)
mid = max(1, int(frames * 0.45))
scene.frame_set(mid)
scene.render.filepath = os.path.join(out, f"frame_{mid:03d}.png")
t0 = time.time()
bpy.ops.render.render(write_still=True)
report["render_frame"] = mid
report["render_s"] = round(time.time() - t0, 1)
report["render_samples"] = scene.cycles.samples
with open(os.path.join(out, "bench.json"), "w") as fh:
    json.dump(report, fh, indent=1)
print("KINEMA_BENCH", json.dumps(report))
