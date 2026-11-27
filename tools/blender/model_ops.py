"""Kinema modelling bridge for Blender (docs/SKILLS-VIDEO-TOOLING.md section 4). Kinema's own code.

Runs a list of granular modelling operations on a mesh, one at a time, and reports what each did,
so an agent models step by step and sees every result (no mega-recipe):

  blender -b --factory-startup --python model_ops.py -- --in mesh.glb --ops ops.json --out out.glb
      [--render out.png | dir] [--silhouette side,front,top,shot] [--camera camera.json]

Renders (all need --render; a dir collects them, with model.png the grey clay three-quarter view):
  --silhouette  flat black on white, orthographic, per view: front, back, side (= right), left, top;
                "shot" adds one from the --camera view. Each reports the silhouette's pixel box, its
                aspect and how much of the frame it fills, so proportions can be compared with the
                reference before any detail goes in.
  --camera      the shot's camera, to see the model as the shot will (shot.png, grey clay). Either
                {"location": [x,y,z], "look_at": [x,y,z], "focal_mm": 35} in Blender Z-up metres, or a
                Kinema motion-manifest key {"eye": [...], "look": [...], "fov": deg} in three.js Y-up,
                or a list of such keys (the one closest to the model is used: the shot's worst case).
                Optional "place": {"at": [x,y,z], "scale": 1, "yaw_deg": 0} puts the model in the
                camera's space (default: centred on the look point); optional "resolution": [w, h].

`--in` may be omitted to start from a primitive given as the first op ({"op": "primitive", ...}).
ops.json is a JSON list. Every op may carry "select" to set the selection first:
  {"select": "all" | "none" | {"normal": [x,y,z], "min_dot": 0.9} | {"box": [[x0,y0,z0],[x1,y1,z1]]}
            | {"material": 0} | {"sharp": 30} | {"boundary": true}}
Ops (Blender Z-up units):
  primitive   {"shape": "cube"|"cylinder"|"uv_sphere"|"plane"|"torus", "size": 2, "vertices": 32}
  bevel       {"width": 0.02, "segments": 3, "profile": 0.5, "affect": "edges"|"vertices", "limit": "selection"|"angle"|"weight", "angle": 30}
  crease      {"value": 1.0}                      (selected edges; subdivision keeps them sharp)
  bevel_weight {"value": 1.0}                     (selected edges; for bevel limit "weight")
  mirror      {"axis": "x"|"y"|"z", "clip": true, "merge": true, "bisect": false, "threshold": 0.001}
  extrude     {"offset": 0.1}                     (selected faces along their normals)
  inset       {"thickness": 0.02, "depth": 0.0, "individual": false}
  bridge_loops {}                                  (two selected edge loops)
  grid_fill   {"span": 1}                          (a selected boundary loop)
  subdivide   {"cuts": 1}
  shrinkwrap  {"target": "<object name>", "offset": 0.001, "normals_from_target": true}
  origin      {"to": "geometry" | "bounds_bottom"}
  normals     {"outside": true}                    (recalculate; reports flipped faces before/after)
  weighted_normals {"keep_sharp": true}
  smooth      {"auto_angle": 30}
  modifier_order {"name": "<modifier>", "index": 0} (pin a modifier, e.g. bevel ahead of a late mirror)
  apply       {}                                   (apply every modifier in order)
  decimate    {"ratio": 0.5}
Each step reports: op, ok, error (if any), selected vertices/edges/faces, totals after, flipped faces,
non-manifold edges and open (boundary) edges, so problems show at the step that caused them.
"""
import bmesh
import bpy
import json
import math
import os
import sys
import time

T0 = time.time()


def args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    a = {"in": None, "ops": None, "out": None, "render": None, "silhouette": None, "camera": None}
    for i in range(0, len(argv) - 1, 2):
        a[argv[i].lstrip("-")] = argv[i + 1]
    if a["ops"] is None and OPS_INLINE is not None:
        a["ops"] = "inline"
    if a["camera"] is None and CAMERA_INLINE is not None:
        a["camera"] = "inline"
    if (a["silhouette"] or a["camera"]) and not a["render"]:
        raise SystemExit("--silhouette and --camera need --render <dir>")
    if not a["ops"] or not a["out"]:
        raise SystemExit("usage: -- [--in mesh.glb] --ops ops.json --out out.glb [--render out.png]")
    return a


OPS_INLINE = None  # `kin model` writes the op list here when it ships the script
CAMERA_INLINE = None  # and the --camera file here

A = args()


def log(msg):
    print(f"[model_ops {time.time() - T0:6.1f}s] {msg}", flush=True)


def active():
    return bpy.context.view_layer.objects.active


def ensure_object_mode():
    if bpy.context.object and bpy.context.object.mode != "OBJECT":
        bpy.ops.object.mode_set(mode="OBJECT")


def import_mesh(path):
    ext = os.path.splitext(path)[1].lower()
    if ext in (".glb", ".gltf"):
        bpy.ops.import_scene.gltf(filepath=path)
    elif ext == ".obj":
        bpy.ops.wm.obj_import(filepath=path)
    elif ext == ".blend":
        bpy.ops.wm.open_mainfile(filepath=path)
    else:
        raise SystemExit(f"cannot read {ext}")
    meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    bpy.ops.object.select_all(action="DESELECT")
    for o in meshes:
        o.select_set(True)
    bpy.context.view_layer.objects.active = meshes[0]
    if len(meshes) > 1:
        bpy.ops.object.join()
    obj = active()
    bpy.ops.object.parent_clear(type="CLEAR_KEEP_TRANSFORM")
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    return obj


def stats(obj):
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.normal_update()
    nonman = sum(1 for e in bm.edges if len(e.link_faces) > 2)
    open_e = sum(1 for e in bm.edges if e.is_boundary)
    flipped = 0
    # Consistency: faces whose winding disagrees with a neighbour across a manifold edge.
    for e in bm.edges:
        if len(e.link_faces) == 2:
            f1, f2 = e.link_faces
            v1, v2 = e.verts
            def order(f):
                vs = list(f.verts)
                i = vs.index(v1)
                return vs[(i + 1) % len(vs)] == v2
            if order(f1) == order(f2):
                flipped += 1
    sel = (sum(v.select for v in bm.verts), sum(e.select for e in bm.edges), sum(f.select for f in bm.faces))
    out = {"verts": len(bm.verts), "edges": len(bm.edges), "faces": len(bm.faces), "selected": sel,
           "nonmanifold_edges": nonman, "open_edges": open_e, "inconsistent_edges": flipped}
    bm.free()
    return out


def apply_selection(obj, spec):
    if spec is None:
        return
    ensure_object_mode()
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.normal_update()
    for el in list(bm.verts) + list(bm.edges) + list(bm.faces):
        el.select = False
    if spec == "all":
        for f in bm.faces:
            f.select = True
        for e in bm.edges:
            e.select = True
        for v in bm.verts:
            v.select = True
    elif spec == "none":
        pass
    elif "normal" in spec:
        n = spec["normal"]
        nl = math.sqrt(sum(c * c for c in n)) or 1
        for f in bm.faces:
            if (f.normal.x * n[0] + f.normal.y * n[1] + f.normal.z * n[2]) / nl >= spec.get("min_dot", 0.9):
                f.select = True
    elif "box" in spec:
        (x0, y0, z0), (x1, y1, z1) = spec["box"]
        for v in bm.verts:
            if x0 <= v.co.x <= x1 and y0 <= v.co.y <= y1 and z0 <= v.co.z <= z1:
                v.select = True
        for e in bm.edges:
            e.select = all(v.select for v in e.verts)
        for f in bm.faces:
            f.select = all(v.select for v in f.verts)
    elif "material" in spec:
        for f in bm.faces:
            if f.material_index == spec["material"]:
                f.select = True
    elif "sharp" in spec:
        lim = math.radians(spec["sharp"])
        for e in bm.edges:
            if len(e.link_faces) == 2 and e.calc_face_angle(0) > lim:
                e.select = True
    elif spec.get("boundary"):
        for e in bm.edges:
            if e.is_boundary:
                e.select = True
    # Faces select their edges and verts; edges select their verts.
    for f in bm.faces:
        if f.select:
            for e in f.edges:
                e.select = True
    for e in bm.edges:
        if e.select:
            for v in e.verts:
                v.select = True
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.update()


def edit(fn):
    bpy.ops.object.mode_set(mode="EDIT")
    try:
        fn()
    finally:
        bpy.ops.object.mode_set(mode="OBJECT")


def run_op(obj, op):
    kind = op["op"]
    if kind == "primitive":
        ensure_object_mode()
        for o in list(bpy.context.scene.objects):
            bpy.data.objects.remove(o)
        s = op.get("size", 2.0)
        shape = op.get("shape", "cube")
        if shape == "cube":
            bpy.ops.mesh.primitive_cube_add(size=s)
        elif shape == "cylinder":
            bpy.ops.mesh.primitive_cylinder_add(radius=s / 2, depth=s, vertices=op.get("vertices", 32))
        elif shape == "uv_sphere":
            bpy.ops.mesh.primitive_uv_sphere_add(radius=s / 2, segments=op.get("vertices", 32), ring_count=op.get("vertices", 32) // 2)
        elif shape == "plane":
            bpy.ops.mesh.primitive_plane_add(size=s)
        elif shape == "torus":
            bpy.ops.mesh.primitive_torus_add(major_radius=s / 2, minor_radius=s / 8)
        else:
            raise ValueError(f"unknown shape {shape}")
        return active()
    apply_selection(obj, op.get("select"))
    if kind == "bevel":
        affect = op.get("affect", "edges").upper()
        limit = op.get("limit", "selection")
        if limit == "selection":
            edit(lambda: bpy.ops.mesh.bevel(offset=op.get("width", 0.02), segments=op.get("segments", 3), profile=op.get("profile", 0.5), affect=affect))
        else:
            m = obj.modifiers.new("bevel", "BEVEL")
            m.width = op.get("width", 0.02)
            m.segments = op.get("segments", 3)
            m.profile = op.get("profile", 0.5)
            m.limit_method = "ANGLE" if limit == "angle" else "WEIGHT"
            m.angle_limit = math.radians(op.get("angle", 30))
    elif kind in ("crease", "bevel_weight"):
        bm = bmesh.new()
        bm.from_mesh(obj.data)
        name = "crease_edge" if kind == "crease" else "bevel_weight_edge"
        layer = bm.edges.layers.float.get(name) or bm.edges.layers.float.new(name)
        for e in bm.edges:
            if e.select:
                e[layer] = op.get("value", 1.0)
        bm.to_mesh(obj.data)
        bm.free()
    elif kind == "mirror":
        m = obj.modifiers.new("mirror", "MIRROR")
        ax = "xyz".index(op.get("axis", "x"))
        m.use_axis = [i == ax for i in range(3)]
        m.use_clip = op.get("clip", True)
        m.use_mirror_merge = op.get("merge", True)
        m.merge_threshold = op.get("threshold", 0.001)
        m.use_bisect_axis = [op.get("bisect", False) and i == ax for i in range(3)]
    elif kind == "extrude":
        edit(lambda: bpy.ops.mesh.extrude_region_shrink_fatten(TRANSFORM_OT_shrink_fatten={"value": op.get("offset", 0.1)}))
    elif kind == "inset":
        edit(lambda: bpy.ops.mesh.inset(thickness=op.get("thickness", 0.02), depth=op.get("depth", 0.0), use_individual=op.get("individual", False)))
    elif kind == "bridge_loops":
        edit(lambda: bpy.ops.mesh.bridge_edge_loops())
    elif kind == "grid_fill":
        edit(lambda: bpy.ops.mesh.fill_grid(span=op.get("span", 1)))
    elif kind == "subdivide":
        edit(lambda: bpy.ops.mesh.subdivide(number_cuts=op.get("cuts", 1)))
    elif kind == "shrinkwrap":
        target = bpy.data.objects.get(op["target"])
        if target is None:
            raise ValueError(f"no object {op['target']}")
        m = obj.modifiers.new("shrinkwrap", "SHRINKWRAP")
        m.target = target
        m.offset = op.get("offset", 0.001)
        if op.get("normals_from_target", True):
            dt = obj.modifiers.new("normals", "DATA_TRANSFER")
            dt.object = target
            dt.use_loop_data = True
            dt.data_types_loops = {"CUSTOM_NORMAL"}
    elif kind == "origin":
        if op.get("to", "geometry") == "geometry":
            bpy.ops.object.origin_set(type="ORIGIN_GEOMETRY", center="BOUNDS")
        else:
            lo = min((obj.matrix_world @ v.co).z for v in obj.data.vertices)
            bpy.context.scene.cursor.location = (obj.location.x, obj.location.y, lo)
            bpy.ops.object.origin_set(type="ORIGIN_CURSOR")
    elif kind == "normals":
        before = stats(obj)["inconsistent_edges"]
        apply_selection(obj, "all")
        edit(lambda: bpy.ops.mesh.normals_make_consistent(inside=not op.get("outside", True)))
        return {"inconsistent_before": before}
    elif kind == "weighted_normals":
        m = obj.modifiers.new("weighted", "WEIGHTED_NORMAL")
        m.keep_sharp = op.get("keep_sharp", True)
    elif kind == "smooth":
        bpy.ops.object.shade_smooth_by_angle(angle=math.radians(op.get("auto_angle", 30)))
    elif kind == "modifier_order":
        bpy.ops.object.modifier_move_to_index(modifier=op["name"], index=op.get("index", 0))
    elif kind == "apply":
        for m in list(obj.modifiers):
            bpy.ops.object.modifier_apply(modifier=m.name)
    elif kind == "decimate":
        m = obj.modifiers.new("decimate", "DECIMATE")
        m.ratio = op.get("ratio", 0.5)
    else:
        raise ValueError(f"unknown op {kind}")
    return None


def world_bounds(obj):
    import mathutils
    pts = [obj.matrix_world @ v.co for v in obj.data.vertices]
    lo = mathutils.Vector([min(p[i] for p in pts) for i in range(3)])
    hi = mathutils.Vector([max(p[i] for p in pts) for i in range(3)])
    return lo, hi


def scene_camera(name):
    sc = bpy.context.scene
    old = bpy.data.objects.get(name)
    if old is not None:
        bpy.data.objects.remove(old, do_unlink=True)
    cam = bpy.data.objects.new(name, bpy.data.cameras.new(name))
    sc.collection.objects.link(cam)
    cam.data.clip_start, cam.data.clip_end = 0.001, 20000.0
    sc.camera = cam
    return cam


def setup_clay(obj):
    """Grey clay, one sun and a dark world: the look every clay render shares."""
    sc = bpy.context.scene
    if not obj.data.materials:
        grey = bpy.data.materials.new("kinema-clay")
        grey.diffuse_color = (0.6, 0.6, 0.62, 1)
        obj.data.materials.append(grey)
    if bpy.data.objects.get("key") is None:
        key = bpy.data.objects.new("key", bpy.data.lights.new("key", "SUN"))
        key.data.energy = 3
        key.rotation_euler = (math.radians(50), 0, math.radians(30))
        sc.collection.objects.link(key)
    w = bpy.data.worlds.get("w") or bpy.data.worlds.new("w")
    w.use_nodes = True
    w.node_tree.nodes["Background"].inputs[0].default_value = (0.05, 0.05, 0.06, 1)
    sc.world = w


def render_clay(obj, path, res=(640, 480)):
    sc = bpy.context.scene
    setup_clay(obj)
    sc.render.engine = "BLENDER_EEVEE_NEXT" if "BLENDER_EEVEE_NEXT" in {e.identifier for e in bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items} else "CYCLES"
    if sc.render.engine == "CYCLES":
        sc.cycles.samples = 16
    sc.view_settings.view_transform = "Filmic" if "Filmic" in {e.identifier for e in sc.view_settings.bl_rna.properties["view_transform"].enum_items} else "AgX"
    sc.render.resolution_x, sc.render.resolution_y = res
    sc.render.film_transparent = False
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)


def render_still(obj, path):
    """The default three-quarter grey clay view."""
    lo, hi = world_bounds(obj)
    c = (lo + hi) / 2
    size = max(hi - lo) or 1
    cam = scene_camera("cam")
    import mathutils
    cam.location = c + mathutils.Vector((1.6, -1.9, 1.2)) * size
    cam.rotation_euler = (c - cam.location).to_track_quat("-Z", "Y").to_euler()
    render_clay(obj, path)


def render_silhouette(obj, path, res):
    """Flat black on white (Workbench, no lighting, Standard view so white stays white), then measure it."""
    sc = bpy.context.scene
    sc.render.engine = "BLENDER_WORKBENCH"
    sh = sc.display.shading
    sh.light = "FLAT"
    sh.color_type = "SINGLE"
    sh.single_color = (0.0, 0.0, 0.0)
    sh.background_type = "WORLD"
    for attr in ("show_shadows", "show_cavity", "show_object_outline", "show_specular_highlight"):
        if hasattr(sh, attr):
            setattr(sh, attr, False)
    w = bpy.data.worlds.get("silhouette-white") or bpy.data.worlds.new("silhouette-white")
    w.color = (1.0, 1.0, 1.0)
    sc.world = w
    sc.view_settings.view_transform = "Standard"
    sc.view_settings.look = "None"
    sc.render.film_transparent = False
    sc.render.resolution_x, sc.render.resolution_y = res
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    return measure_silhouette(path)


def measure_silhouette(path):
    """Pixel box (x, y from the top-left), its width/height aspect, and the share of the frame covered."""
    img = bpy.data.images.load(path, check_existing=False)
    w, h = img.size
    px = [0.0] * (w * h * 4)
    img.pixels.foreach_get(px)
    bpy.data.images.remove(img)
    xs, ys, n = [], [], 0
    for y in range(h):
        row = (h - 1 - y) * w * 4  # Blender stores rows bottom-up
        for x in range(w):
            if px[row + x * 4] < 0.5:
                n += 1
                xs.append(x)
                ys.append(y)
    if not n:
        return {"file": os.path.basename(path), "empty": True, "coverage": 0.0}
    x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
    bw, bh = x1 - x0 + 1, y1 - y0 + 1
    return {"file": os.path.basename(path), "box_px": [x0, y0, bw, bh], "aspect": round(bw / bh, 4), "coverage": round(n / (w * h), 4),
            "fill_of_box": round(n / (bw * bh), 4), "touches_edge": x0 == 0 or y0 == 0 or x1 == w - 1 or y1 == h - 1}


ORTHO_VIEWS = {
    # view: (direction from the model to the camera, camera up, the two world axes seen across and up)
    "front": ((0, -1, 0), (0, 0, 1), (0, 2)),
    "back": ((0, 1, 0), (0, 0, 1), (0, 2)),
    "side": ((1, 0, 0), (0, 0, 1), (1, 2)),
    "right": ((1, 0, 0), (0, 0, 1), (1, 2)),
    "left": ((-1, 0, 0), (0, 0, 1), (1, 2)),
    "top": ((0, 0, 1), (0, 1, 0), (0, 1)),
}


def ortho_camera(obj, view, res):
    import mathutils
    d, up, (a, b) = ORTHO_VIEWS[view]
    lo, hi = world_bounds(obj)
    c = (lo + hi) / 2
    size = max(hi - lo) or 1
    cam = scene_camera("ortho")
    cam.data.type = "ORTHO"
    across, tall = (hi[a] - lo[a]) or 1e-3, (hi[b] - lo[b]) or 1e-3
    # ortho_scale spans the wider side of the frame; a 10% margin keeps the outline off the edges.
    cam.data.sensor_fit = "AUTO"
    cam.data.ortho_scale = 1.1 * max(across, tall * res[0] / res[1]) if res[0] >= res[1] else 1.1 * max(tall, across * res[1] / res[0])
    cam.location = c + mathutils.Vector(d) * size * 3
    # The camera looks down its -Z with +Y up; straight down is the one case track_quat cannot orient.
    cam.rotation_euler = (0.0, 0.0, 0.0) if view == "top" else mathutils.Vector(d).to_track_quat("Z", "Y").to_euler()
    return cam


def three_to_blender(v):
    """Kinema's three.js space is Y-up; Blender is Z-up (the glTF importer converts the same way)."""
    import mathutils
    return mathutils.Vector((float(v[0]), -float(v[2]), float(v[1])))


def shot_camera(obj, spec):
    """Set the shot's camera and put the model where the shot sees it. Returns render size and what was used."""
    import mathutils
    keys = spec if isinstance(spec, list) else spec.get("keys") if isinstance(spec, dict) and "keys" in spec else [spec]
    opts = spec if isinstance(spec, dict) else {}
    place = opts.get("place", {})

    def eye_look(k):
        if "eye" in k:
            return three_to_blender(k["eye"]), three_to_blender(k["look"])
        return mathutils.Vector(k.get("location", [0.0, -12.0, 4.0])), mathutils.Vector(k.get("look_at", [0.0, 0.0, 0.0]))

    if place.get("at") is not None:
        at = three_to_blender(place["at"]) if any("eye" in k for k in keys) else mathutils.Vector(place["at"])
    else:
        at = None
    # The key closest to the model is the shot's worst case for detail.
    best = min(keys, key=lambda k: ((eye_look(k)[0] - (at if at is not None else eye_look(k)[1])).length))
    eye, look = eye_look(best)
    target = at if at is not None else look
    s = float(place.get("scale", 1.0))
    obj.scale = (s, s, s)
    obj.rotation_euler = (0.0, 0.0, math.radians(float(place.get("yaw_deg", 0.0))))
    bpy.context.view_layer.update()
    lo, hi = world_bounds(obj)
    obj.location += target - (lo + hi) / 2
    bpy.context.view_layer.update()
    cam = scene_camera("shot")
    if "eye" in best:
        cam.data.sensor_fit = "VERTICAL"
        if best.get("fov"):
            cam.data.angle_y = math.radians(float(best["fov"]))
    else:
        cam.data.lens = float(best.get("focal_mm", 35.0))
    cam.location = eye
    cam.rotation_euler = (eye - look).to_track_quat("Z", "Y").to_euler()
    res = tuple(int(x) for x in opts.get("resolution", [960, 540]))
    used = {"frame": best.get("frame"), "distance_m": round((eye - target).length, 4), "keys": len(keys)}
    return res, used


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    ops = OPS_INLINE if A["ops"] == "inline" else json.load(open(A["ops"]))
    obj = import_mesh(A["in"]) if A["in"] else None
    report = {"tool": "kinema model_ops.py", "blender": bpy.app.version_string, "steps": []}
    for i, op in enumerate(ops):
        step = {"index": i, "op": op.get("op")}
        try:
            made = run_op(obj, op)
            if isinstance(made, bpy.types.Object):
                obj = made
            elif isinstance(made, dict):
                step.update(made)
            if obj is None:
                raise ValueError("no mesh: pass --in or start with a primitive op")
            step["ok"] = True
            step.update(stats(obj))
        except Exception as e:  # report and stop: later steps would build on a wrong state
            step["ok"] = False
            step["error"] = str(e)
            report["steps"].append(step)
            log(f"step {i} {op.get('op')} failed: {e}")
            break
        report["steps"].append(step)
        log(f"step {i} {op.get('op')}: {step.get('faces')} faces, {step.get('nonmanifold_edges')} non-manifold, {step.get('open_edges')} open")
    if obj is not None:
        os.makedirs(os.path.dirname(os.path.abspath(A["out"])) or ".", exist_ok=True)
        bpy.ops.object.select_all(action="DESELECT")
        obj.select_set(True)
        bpy.context.view_layer.objects.active = obj
        bpy.ops.export_scene.gltf(filepath=A["out"], export_format="GLB", use_selection=True, export_apply=True)
        report["out"] = A["out"]
        if A["render"]:
            single = A["render"].lower().endswith(".png")
            folder = os.path.dirname(os.path.abspath(A["render"])) if single else A["render"]
            path = A["render"] if single else os.path.join(folder, "model.png")
            os.makedirs(folder, exist_ok=True)
            render_still(obj, path)
            report["render"] = os.path.basename(path)  # file names: the folder is wherever --render pointed
            views = [v.strip() for v in (A["silhouette"] or "").split(",") if v.strip()]
            bad = [v for v in views if v != "shot" and v not in ORTHO_VIEWS]
            if bad:
                raise SystemExit(f"unknown silhouette view {bad}; use {sorted(ORTHO_VIEWS)} or shot")
            if views:
                report["silhouettes"] = {}
                for v in views:
                    if v == "shot":
                        continue
                    ortho_camera(obj, v, (640, 480))
                    report["silhouettes"][v] = render_silhouette(obj, os.path.join(folder, f"silhouette-{v}.png"), (640, 480))
                    log(f"silhouette {v}: {report['silhouettes'][v]}")
            if A["camera"]:
                spec = CAMERA_INLINE if A["camera"] == "inline" else json.load(open(A["camera"]))
                res, used = shot_camera(obj, spec)
                shot = os.path.join(folder, "shot.png")
                render_clay(obj, shot, res)
                report["shot"] = {"file": "shot.png", **used}
                if "shot" in views:
                    report["silhouettes"]["shot"] = render_silhouette(obj, os.path.join(folder, "silhouette-shot.png"), res)
                    report["shot"]["silhouette"] = report["silhouettes"]["shot"]
                log(f"shot: {report['shot']}")
            elif "shot" in views:
                raise SystemExit("the shot silhouette needs --camera")
    report["ok"] = all(s.get("ok") for s in report["steps"])
    with open(os.path.splitext(A["out"])[0] + ".json", "w") as f:
        json.dump(report, f, indent=1)
    print("KINEMA_MODEL_REPORT " + json.dumps(report))
    log("done")


main()
