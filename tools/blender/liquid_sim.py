"""Kinema liquids for Blender (UPGRADE-PLAN P16; RealFlow-type shots). Kinema's own code.

Simulates liquid with Blender's FLIP solver (Mantaflow) on the render server and writes the liquid
surface as one Alembic file (a meshed liquid changes topology every frame, which Alembic stores and
vertex-animation textures cannot), plus the set pieces it collided with as a GLB. `kin blender render`
draws both (`gltf` for the set, `alembic` for the water).

  blender -b --factory-startup --python liquid_sim.py -- --out <dir> [--scene dam|pour|drop]
      [--res 96] [--frames 72] [--fps 24] [--size 1.0] [--viscosity 0] [--report-only 1]

Scenes (Blender Z-up, metres times --size, floor at z = 0):
  dam   a block of water released at one end of a long tank, running into a pillar (a wave hit)
  pour  a stream from a spout high on one side, filling the tank (a pour)
  drop  a ball of water falling into a shallow pool (a splash)
--res is the solver resolution on the tank's longest side. --report-only 1 rebuilds report.json
from an existing bake without touching the fluid modifiers (building a domain on an existing cache
frees the bake).

Writes <out>/liquid.abc, <out>/set.glb, <out>/cache/ and <out>/report.json (frames, triangle count
on a middle frame, seconds, and a ready `alembic` entry and camera for a scene spec).
"""
import bpy
import json
import math
import os
import sys
import time

T0 = time.time()


def log(msg):
    print(f"[liquid_sim {time.time() - T0:7.1f}s] {msg}", flush=True)


def args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    a = {"out": None, "scene": "dam", "res": 96, "frames": 72, "fps": 24, "size": 1.0, "viscosity": 0.0, "report-only": 0}
    for i in range(0, len(argv) - 1, 2):
        a[argv[i].lstrip("-")] = argv[i + 1]
    if not a["out"]:
        raise SystemExit("usage: -- --out <dir> [--scene dam|pour|drop] [--res 96] [--frames 72]")
    for k in ("res", "frames", "fps", "report-only"):
        a[k] = int(float(a[k]))
    for k in ("size", "viscosity"):
        a[k] = float(a[k])
    if a["scene"] not in ("dam", "pour", "drop"):
        raise SystemExit(f"unknown scene {a['scene']}")
    if not (24 <= a["res"] <= 384):
        raise SystemExit("--res must be 24-384")
    return a


A = args()
S = A["size"]


def box(name, lo, hi):
    bpy.ops.mesh.primitive_cube_add()
    o = bpy.context.active_object
    o.name = name
    o.location = [(lo[i] + hi[i]) / 2 for i in range(3)]
    o.scale = [(hi[i] - lo[i]) / 2 for i in range(3)]
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    return o


def fluid(obj, kind, **kw):
    m = obj.modifiers.new("fluid", "FLUID")
    m.fluid_type = kind
    s = m.flow_settings if kind == "FLOW" else m.effector_settings if kind == "EFFECTOR" else m.domain_settings
    for k, v in kw.items():
        setattr(s, k, v)
    return m


def build():
    """The tank (domain), the liquid sources and obstacles for the chosen scene. Returns the domain,
    the set pieces to export, and a camera that frames the action."""
    sc = A["scene"]
    set_pieces = []
    if sc == "dam":
        lo, hi = (-2.0 * S, -0.6 * S, 0.0), (2.0 * S, 0.6 * S, 1.6 * S)
        water = box("kinema-water", (-2.0 * S, -0.6 * S, 0.0), (-1.1 * S, 0.6 * S, 1.0 * S))
        fluid(water, "FLOW", flow_type="LIQUID", flow_behavior="GEOMETRY", flow_source="MESH")
        bpy.ops.mesh.primitive_cylinder_add(radius=0.22 * S, depth=1.6 * S, location=(0.9 * S, 0.0, 0.8 * S), vertices=48)
        pillar = bpy.context.active_object
        pillar.name = "kinema-pillar"
        fluid(pillar, "EFFECTOR", effector_type="COLLISION")
        set_pieces.append(pillar)
        cam = {"location": [0.9 * S, -4.2 * S, 1.5 * S], "look_at": [0.2 * S, 0.0, 0.45 * S], "focal_mm": 35}
    elif sc == "pour":
        lo, hi = (-1.0 * S, -0.7 * S, 0.0), (1.0 * S, 0.7 * S, 2.0 * S)
        bpy.ops.mesh.primitive_cylinder_add(radius=0.07 * S, depth=0.12 * S, location=(-0.6 * S, 0.0, 1.75 * S), vertices=24)
        spout = bpy.context.active_object
        spout.name = "kinema-spout"
        fluid(spout, "FLOW", flow_type="LIQUID", flow_behavior="INFLOW", flow_source="MESH", use_initial_velocity=True)
        spout.modifiers["fluid"].flow_settings.velocity_coord = (1.2 * S, 0.0, -0.5 * S)
        cam = {"location": [1.6 * S, -3.4 * S, 1.6 * S], "look_at": [0.0, 0.0, 0.7 * S], "focal_mm": 32}
    else:  # drop
        lo, hi = (-1.0 * S, -1.0 * S, 0.0), (1.0 * S, 1.0 * S, 1.8 * S)
        pool = box("kinema-pool", (-1.0 * S, -1.0 * S, 0.0), (1.0 * S, 1.0 * S, 0.3 * S))
        fluid(pool, "FLOW", flow_type="LIQUID", flow_behavior="GEOMETRY", flow_source="MESH")
        bpy.ops.mesh.primitive_uv_sphere_add(radius=0.22 * S, location=(0.0, 0.0, 1.3 * S), segments=32, ring_count=16)
        ball = bpy.context.active_object
        ball.name = "kinema-ball"
        fluid(ball, "FLOW", flow_type="LIQUID", flow_behavior="GEOMETRY", flow_source="MESH")
        cam = {"location": [1.9 * S, -2.6 * S, 1.0 * S], "look_at": [0.0, 0.0, 0.35 * S], "focal_mm": 35}
    # The tank: a visible floor and walls for the render (the domain itself is the liquid surface).
    floor = box("kinema-floor", (lo[0] - 0.4 * S, lo[1] - 0.4 * S, -0.05 * S), (hi[0] + 0.4 * S, hi[1] + 0.4 * S, 0.0))
    set_pieces.append(floor)
    dom = box("kinema-liquid", lo, hi)
    return dom, set_pieces, cam, lo, hi


def simulate(dom, cache):
    m = fluid(dom, "DOMAIN")
    ds = m.domain_settings
    ds.domain_type = "LIQUID"
    ds.resolution_max = A["res"]
    ds.use_mesh = True
    # Surface settings from review (dam test): meshing at the solver's own resolution with the default
    # particle radius and light jitter gives a clean free surface; a larger radius or strong jitter
    # meshed surface particles as separate balls, and no jitter showed the seed grid as a lattice.
    ds.mesh_scale = 1
    ds.mesh_particle_radius = 1.0
    ds.mesh_smoothen_pos = 2
    ds.mesh_smoothen_neg = 1
    ds.particle_randomness = 0.3
    try:
        ds.mesh_generator = "IMPROVED"
    except Exception:
        pass
    ds.cache_directory = cache
    ds.cache_type = "ALL"
    ds.cache_frame_start, ds.cache_frame_end = 1, A["frames"]
    if A["viscosity"] > 0:
        ds.use_viscosity = True
        ds.viscosity_value = A["viscosity"]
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
    sc.render.fps = A["fps"]
    out = os.path.abspath(A["out"])
    cache = os.path.join(out, "cache")
    os.makedirs(cache, exist_ok=True)
    dom, set_pieces, cam, lo, hi = build()
    log(f"scene {A['scene']}: tank {[round(x, 2) for x in lo]} to {[round(x, 2) for x in hi]}, res {A['res']}, {A['frames']} frames")
    if A["report-only"]:
        old = os.path.join(out, "report.json")
        secs = json.load(open(old)).get("bake_seconds", 0.0) if os.path.exists(old) else 0.0
        log("report only: reading the existing files")
    else:
        secs = simulate(dom, cache)
        # Sources and obstacles are not part of the liquid surface: hide them, export the surface.
        for o in bpy.context.scene.objects:
            if o is not dom:
                o.hide_set(True)
                o.hide_render = True
        bpy.ops.object.select_all(action="DESELECT")
        dom.hide_set(False)
        dom.select_set(True)
        bpy.context.view_layer.objects.active = dom
        abc = os.path.join(out, "liquid.abc")
        bpy.ops.wm.alembic_export(filepath=abc, start=1, end=A["frames"], selected=True, evaluation_mode="RENDER")
        # The set (floor and obstacles) for the render, as glTF.
        bpy.ops.object.select_all(action="DESELECT")
        for o in set_pieces:
            o.hide_set(False)
            o.hide_render = False
            o.select_set(True)
        bpy.ops.export_scene.gltf(filepath=os.path.join(out, "set.glb"), export_format="GLB", use_selection=True)
    # A middle frame's surface, for the report.
    sc.frame_set(max(1, A["frames"] // 2))
    ev = dom.evaluated_get(bpy.context.evaluated_depsgraph_get())
    me = ev.to_mesh()
    tris = sum(len(p.vertices) - 2 for p in me.polygons)
    ev.to_mesh_clear()
    abc = os.path.join(out, "liquid.abc")
    report = {
        "tool": "kinema liquid_sim.py",
        "blender": bpy.app.version_string,
        "settings": A,
        "bake_seconds": round(secs, 1),
        "seconds_per_frame": round(secs / max(1, A["frames"]), 2),
        "triangles_mid_frame": tris,
        "alembic": abc,
        "alembic_bytes": os.path.getsize(abc) if os.path.exists(abc) else 0,
        "set": os.path.join(out, "set.glb"),
        "spec": {"gltf": os.path.join(out, "set.glb"), "alembic": [{"path": abc, "material": "water"}], "camera": cam},
    }
    with open(os.path.join(out, "report.json"), "w") as f:
        json.dump(report, f, indent=1)
    log(f"surface {tris} triangles mid-shot, alembic {report['alembic_bytes'] / 1e6:.0f} MB")
    log("spec " + json.dumps(report["spec"]))
    log("done")


main()
