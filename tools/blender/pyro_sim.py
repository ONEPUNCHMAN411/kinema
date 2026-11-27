"""Kinema hero fire for Blender (tune-up C7, Workstream E). Kinema's own code.

Simulates fire with Blender's gas solver (Mantaflow) and writes an OpenVDB frame sequence that
`kin blender render` draws as fire and smoke (blackbody emission from the flame grid). Runs on the
render server: the frames are large, so they stay there.

  blender -b --factory-startup --python pyro_sim.py -- --out <dir>
      [--emitter ring|sphere|plane|mesh] [--in mesh.glb] [--radius 1.0] [--thickness 0.06]
      [--res 160] [--frames 96] [--radial 0] [--gravity 1.0] [--vorticity 0.5]
      [--flame-vorticity 1.0] [--burn 0.6] [--fuel 1.5] [--noise 0] [--dissolve 40]

Emitters (Blender Z-up, centred on the origin):
  ring    a torus of --radius and tube --thickness, standing upright in the XZ plane (facing -Y),
          the prabhamandala shape; pair it with --radial so the tongues radiate out from it
  sphere  a ball of --radius; plane  a --radius-wide square on the ground; mesh  --in, as given
Forces: --gravity scales Earth gravity (buoyancy pulls flames up; 0 = none); --radial adds a
point force at the centre pushing outwards (flame tongues around a ring), 0 = off.
--res is the solver resolution on the domain's longest side; --noise 2 adds wavelet detail at twice
that resolution (slower, sharper licks). --dissolve fades smoke over that many frames (0 = keep).
--report-only 1 rebuilds pyro.json from an existing cache without baking (same flags as the bake).

Writes <out>/data/*.vdb (and <out>/noise/*.vdb with --noise), and <out>/pyro.json: settings, the
grids in the files, the domain bounds, seconds per frame, and a ready `volumes` entry for a scene
spec (positions in three.js coordinates, as the bridge expects).
"""
import bpy
import json
import math
import os
import sys
import time

T0 = time.time()


def log(msg):
    print(f"[pyro_sim {time.time() - T0:7.1f}s] {msg}", flush=True)


def args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    a = {"out": None, "in": None, "emitter": "ring", "radius": 1.0, "thickness": 0.06, "res": 160, "frames": 96,
         "radial": 0.0, "gravity": 1.0, "vorticity": 0.5, "flame-vorticity": 1.0, "burn": 0.6, "fuel": 1.5,
         "noise": 0, "dissolve": 40, "report-only": 0}
    for i in range(0, len(argv) - 1, 2):
        a[argv[i].lstrip("-")] = argv[i + 1]
    if not a["out"]:
        raise SystemExit("usage: -- --out <dir> [--emitter ring|sphere|plane|mesh] ...")
    for k in ("radius", "thickness", "radial", "gravity", "vorticity", "flame-vorticity", "burn", "fuel"):
        a[k] = float(a[k])
    for k in ("res", "frames", "noise", "dissolve", "report-only"):
        a[k] = int(float(a[k]))
    if a["emitter"] not in ("ring", "sphere", "plane", "mesh"):
        raise SystemExit(f"unknown emitter {a['emitter']}")
    if a["emitter"] == "mesh" and not a["in"]:
        raise SystemExit("--emitter mesh needs --in mesh.glb")
    if not (16 <= a["res"] <= 512):
        raise SystemExit("--res must be 16-512")
    return a


A = args()


def emitter():
    R, t = A["radius"], A["thickness"]
    kind = A["emitter"]
    if kind == "ring":
        bpy.ops.mesh.primitive_torus_add(major_radius=R, minor_radius=t, major_segments=96, minor_segments=12,
                                         rotation=(math.pi / 2, 0, 0))
        reach = (R * 0.9, t * 6 + R * 0.35, R * 0.9)  # flames grow out of the ring; little depth
    elif kind == "sphere":
        bpy.ops.mesh.primitive_uv_sphere_add(radius=R, segments=48, ring_count=24)
        reach = (R * 0.8, R * 0.8, R * 2.5)
    elif kind == "plane":
        bpy.ops.mesh.primitive_plane_add(size=2 * R)
        reach = (R * 0.4, R * 0.4, R * 3.0)
    else:
        bpy.ops.import_scene.gltf(filepath=A["in"])
        objs = [o for o in bpy.context.selected_objects if o.type == "MESH"]
        bpy.context.view_layer.objects.active = objs[0]
        if len(objs) > 1:
            bpy.ops.object.join()
        reach = None
    obj = bpy.context.active_object
    obj.name = "kinema-emitter"
    bpy.context.view_layer.update()
    pts = [obj.matrix_world @ v.co for v in obj.data.vertices]
    lo = [min(p[i] for p in pts) for i in range(3)]
    hi = [max(p[i] for p in pts) for i in range(3)]
    if reach is None:
        size = max(hi[i] - lo[i] for i in range(3))
        reach = (size * 0.4, size * 0.4, size * 1.5)
    # The domain: the emitter's box grown by how far the flames can reach (more above for buoyancy).
    up = reach[2] if A["gravity"] > 0 else reach[0]
    dlo = [lo[0] - reach[0], lo[1] - reach[1], lo[2] - (reach[0] if A["radial"] > 0 else reach[0] * 0.25)]
    dhi = [hi[0] + reach[0], hi[1] + reach[1], hi[2] + up]
    return obj, dlo, dhi


def simulate(src, dlo, dhi, cache):
    """Flow, domain, optional radial force, then bake. Returns the bake seconds."""
    # Flow: fire from the emitter's volume.
    m = src.modifiers.new("fluid", "FLUID")
    m.fluid_type = "FLOW"
    fs = m.flow_settings
    fs.flow_type = "FIRE"
    fs.flow_behavior = "INFLOW"
    fs.flow_source = "MESH"
    fs.fuel_amount = A["fuel"]
    fs.surface_distance = max(A["thickness"] * 0.5, 0.01)
    fs.subframes = 1

    # Domain.
    bpy.ops.mesh.primitive_cube_add()
    dom = bpy.context.active_object
    dom.name = "kinema-domain"
    dom.location = [(dlo[i] + dhi[i]) / 2 for i in range(3)]
    dom.scale = [(dhi[i] - dlo[i]) / 2 for i in range(3)]
    # Bake the size into the mesh so the domain object has an identity transform.
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    dm = dom.modifiers.new("fluid", "FLUID")
    dm.fluid_type = "DOMAIN"
    ds = dm.domain_settings
    ds.domain_type = "GAS"
    ds.resolution_max = A["res"]
    os.makedirs(cache, exist_ok=True)
    ds.cache_directory = cache
    ds.cache_type = "ALL"
    ds.cache_data_format = "OPENVDB"
    ds.cache_frame_start, ds.cache_frame_end = 1, A["frames"]
    ds.vorticity = A["vorticity"]
    ds.flame_vorticity = A["flame-vorticity"]
    ds.burning_rate = A["burn"]
    ds.use_adaptive_domain = False
    if A["dissolve"] > 0:
        ds.use_dissolve_smoke = True
        ds.dissolve_speed = A["dissolve"]
    if A["noise"] > 0:
        ds.use_noise = True
        ds.noise_scale = A["noise"]
    # Radial push from the centre: flame tongues radiate out of a ring instead of only rising.
    if A["radial"] > 0:
        bpy.ops.object.effector_add(type="FORCE", location=(0, 0, 0))
        f = bpy.context.active_object
        f.name = "kinema-radial"
        f.field.strength = A["radial"]
        f.field.flow = 0.0
        f.field.shape = "POINT"
    log(f"domain {[round(x, 3) for x in dlo]} to {[round(x, 3) for x in dhi]}, res {A['res']}, {A['frames']} frames")

    bpy.ops.object.select_all(action="DESELECT")
    dom.select_set(True)
    bpy.context.view_layer.objects.active = dom
    t = time.time()
    with bpy.context.temp_override(active_object=dom, object=dom, selected_objects=[dom]):
        res = bpy.ops.fluid.bake_all()
    secs = time.time() - t
    log(f"bake {res} in {secs:.1f}s")
    return secs



def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.frame_start, sc.frame_end = 1, A["frames"]
    sc.render.fps = 24
    sc.use_gravity = True
    sc.gravity = (0.0, 0.0, -9.81 * A["gravity"])
    src, dlo, dhi = emitter()

    cache = os.path.abspath(A["out"])
    if A["report-only"]:
        # Never build the fluid modifiers here: a domain on an existing cache frees the bake.
        old = os.path.join(cache, "pyro.json")
        secs = json.load(open(old)).get("bake_seconds", 0.0) if os.path.exists(old) else 0.0
        log("report only: reading the existing cache")
    else:
        secs = simulate(src, dlo, dhi, cache)

    data = os.path.join(cache, "noise" if A["noise"] > 0 else "data")
    if not os.path.isdir(data) or not any(f.endswith(".vdb") for f in os.listdir(data)):
        data = os.path.join(cache, "data")
    files = sorted(f for f in os.listdir(data) if f.endswith(".vdb")) if os.path.isdir(data) else []
    if not files:
        raise SystemExit(f"no VDB frames written under {cache}")
    # Grid names, read back from a middle frame.
    mid = files[len(files) // 2]
    bpy.ops.object.volume_import(filepath=os.path.join(data, mid))
    vol = bpy.context.active_object
    vol.data.grids.load()
    grids = [g.name for g in vol.data.grids]
    bpy.context.view_layer.update()
    from mathutils import Vector
    corners = [vol.matrix_world @ Vector(c) for c in vol.bound_box]
    blo = [min(c[i] for c in corners) for i in range(3)]
    bhi = [max(c[i] for c in corners) for i in range(3)]
    # The VDB's box should match the domain's; any difference becomes a position and scale for the bridge.
    ratios = [(dhi[i] - dlo[i]) / max(bhi[i] - blo[i], 1e-9) for i in range(3)]
    scale = sum(ratios) / 3
    shift = [dlo[i] - blo[i] * scale for i in range(3)]
    size = max(dhi[i] - dlo[i] for i in range(3))
    err = max(max(abs(dlo[i] - blo[i]), abs(dhi[i] - bhi[i])) for i in range(3)) / size
    sizes = sum(os.path.getsize(os.path.join(data, f)) for f in files)

    # Value ranges on that frame, so a render's blackbody and temperature range can be set from data.
    ranges = {}
    try:
        import openvdb
        for g in openvdb.readAllGridMetadata(os.path.join(data, mid)):
            if g.name.replace("_noise", "") in ("density", "flame", "temperature", "heat", "fuel"):
                grid = openvdb.read(os.path.join(data, mid), g.name)
                lo_v, hi_v = grid.evalMinMax()
                ranges[g.name] = [round(float(lo_v), 4), round(float(hi_v), 4)]
    except Exception as e:  # the module is optional; the render still works with defaults
        ranges = {"unavailable": str(e)[:120]}

    def pick(*names):
        return next((n for n in names if n in grids), None)

    flame = pick("flame", "flame_noise", "flames", "fire")
    density = pick("density", "density_noise", "smoke")
    temp = pick("temperature", "heat")
    # The noise pass stores only density and flame: colour the fire by the flame (hottest where it
    # burns strongest) rather than leaving every voxel at the coldest colour.
    temp_range = ranges.get(temp) if temp else None
    if temp is None and flame is not None:
        temp, temp_range = flame, ranges.get(flame)
    # Blender Z-up to three.js Y-up for the bridge: the VDB is in Blender coordinates already, so
    # the volume keeps its place at the origin.
    report = {
        "tool": "kinema pyro_sim.py",
        "blender": bpy.app.version_string,
        "settings": A,
        "frames_written": len(files),
        "frame_dir": data,
        "grids": grids,
        "grid_ranges_mid_frame": ranges,
        "bytes": sizes,
        "domain_blender": {"min": [round(x, 4) for x in dlo], "max": [round(x, 4) for x in dhi]},
        "vdb_box_blender": {"min": [round(x, 4) for x in blo], "max": [round(x, 4) for x in bhi]},
        "placement_error": round(err, 4),
        "bake_seconds": round(secs, 1),
        "seconds_per_frame": round(secs / max(1, A["frames"]), 2),
        # Bridge positions are three.js (Y up): Blender (x, y, z) is three (x, z, -y).
        "volume": {"dir": data, "density_grid": density, "flame_grid": flame, "temperature_grid": temp,
                   "position": [0, 0, 0] if err < 0.01 else [round(shift[0], 4), round(shift[2], 4), round(-shift[1], 4)],
                   "scale": 1.0 if err < 0.01 else round(scale, 5), "start_frame": 1,
                   "temperature_range": temp_range if isinstance(temp_range, list) else [0.0, 1.0]},
    }
    with open(os.path.join(cache, "pyro.json"), "w") as f:
        json.dump(report, f, indent=1)
    log(f"{len(files)} frames, {sizes / 1e6:.0f} MB, grids {grids}, placement error {err:.4f}")
    print("KINEMA_PYRO_REPORT " + json.dumps(report))
    log("volume " + json.dumps(report["volume"]))
    log(f"ranges {json.dumps(ranges)}; {report['seconds_per_frame']} s/frame")
    log("done")


main()
