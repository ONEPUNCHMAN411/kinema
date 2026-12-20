"""Kinema hero-ship treatment for Blender (UPGRADE-PLAN L1, docs/PLAN-HERO-QUALITY.md).

Turns a base ship model (GLB) into a hero asset that holds up in close-up, and exports a GLB with
baked textures for the raster and path tiers. Kinema's own code; no add-on is used or copied.

  blender -b --factory-startup --python hero_ship.py -- --in base.glb --out hero.glb
      [--seed 7] [--panel 0.08] [--greeble 1.0] [--tex 4096] [--forward -y]
      [--render <dir>] [--samples 64] [--before] [--res 50]

Steps:
  L1.1  Panelling: straight seams cut across the hull by seeded planes (bisect), regions split at
        the cuts and at sharp edges; each panel inset with a small seam and raised or recessed by a
        seeded amount; bevelled seams and weighted normals so highlights catch the edges.
  L1.2  Greebles at three scales (each about 1/4 the size of the one before), denser towards the
        hull's edges and tail, placed in mirrored pairs when the hull is symmetrical.
  L1.3  Baked masks (curvature from Cycles pointiness, ambient occlusion) drive a wear material:
        paint chipped to bare metal on convex edges, grime in crevices, per-panel tone (+-6%) and
        roughness breakup. Everything is baked into base colour, roughness and metallic maps.
  L1.5  Running lights (red port, green starboard, white tail, white strobe on top) and rows of
        tiny warm portholes on the flanks as human-scale cues, as separate emissive objects.
  L1.4  Decals are added at render time by Kinema's code-drawn decal atlas (compose decals.ts);
        this script does not repeat them.

--render writes three stills (wide, mid, close-up of the hull) in a hard-key studio (deep focus),
and with --before the same three of the untreated model, for the review loop (L5).
Writes <out>.json beside the GLB with every setting and measurement.
"""
import bmesh
import bpy
import json
import math
import os
import random
import sys
import time
from mathutils import Matrix, Vector
from mathutils.kdtree import KDTree


def args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    out = {"seed": 7, "panel": 0.08, "greeble": 1.0, "tex": 4096, "forward": "-y", "samples": 64, "res": 50,
           "before": False, "render": None, "in": None, "out": None}
    i = 0
    while i < len(argv):
        k = argv[i].lstrip("-")
        if k == "before":
            out["before"] = True
            i += 1
            continue
        v = argv[i + 1] if i + 1 < len(argv) else None
        out[k] = v
        i += 2
    for k in ("seed", "tex", "samples", "res"):
        out[k] = int(out[k])
    for k in ("panel", "greeble"):
        out[k] = float(out[k])
    if not out["in"] or not out["out"]:
        raise SystemExit("usage: -- --in base.glb --out hero.glb [--render dir] [--before]")
    return out


A = args()
RNG = random.Random(A["seed"])
REPORT = {"tool": "kinema hero_ship.py", "blender": bpy.app.version_string, "settings": dict(A)}
T0 = time.time()


def log(msg):
    print(f"[hero_ship {time.time() - T0:6.1f}s] {msg}", flush=True)


# ----------------------------------------------------------------------------- scene and import

def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def import_hull(path):
    bpy.ops.import_scene.gltf(filepath=path)
    meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    if not meshes:
        raise SystemExit(f"no mesh in {path}")
    bpy.ops.object.select_all(action="DESELECT")
    for o in meshes:
        o.select_set(True)
    bpy.context.view_layer.objects.active = meshes[0]
    if len(meshes) > 1:
        bpy.ops.object.join()
    hull = bpy.context.view_layer.objects.active
    # Unparent (glTF imports often sit under an empty) and apply every transform.
    bpy.ops.object.parent_clear(type="CLEAR_KEEP_TRANSFORM")
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    for o in list(bpy.context.scene.objects):
        if o.type == "EMPTY":
            bpy.data.objects.remove(o)
    hull.name = "kinema-hull"
    return hull


def bounds(obj):
    vs = [obj.matrix_world @ v.co for v in obj.data.vertices]
    lo = Vector((min(v.x for v in vs), min(v.y for v in vs), min(v.z for v in vs)))
    hi = Vector((max(v.x for v in vs), max(v.y for v in vs), max(v.z for v in vs)))
    return lo, hi


def is_symmetric(obj, size):
    """True when mirroring the hull across x = centre lands most vertices on other vertices."""
    lo, hi = bounds(obj)
    cx = (lo.x + hi.x) / 2
    verts = [v.co.copy() for v in obj.data.vertices]
    kd = KDTree(len(verts))
    for i, v in enumerate(verts):
        kd.insert(v, i)
    kd.balance()
    sample = verts if len(verts) < 4000 else RNG.sample(verts, 4000)
    hits = sum(1 for v in sample if kd.find(Vector((2 * cx - v.x, v.y, v.z)))[2] < 0.01 * size)
    return hits / max(1, len(sample)) > 0.85, cx


# ----------------------------------------------------------------------------- L1.1 panelling

def panelise(obj, size, sym, cx):
    me = obj.data
    bm = bmesh.new()
    bm.from_mesh(me)
    bmesh.ops.triangulate(bm, faces=bm.faces[:])
    # Layers first: adding a layer later would invalidate every face reference held below.
    tone_layer = bm.faces.layers.float.new("panel_tone")
    for f in bm.faces:
        f[tone_layer] = 1.0  # untouched faces keep their paint (the wear material multiplies by this)
    lo, hi = bounds(obj)
    cell = max(1e-6, A["panel"] * size)
    cuts = 0
    # Seeded planes along each axis; x cuts are mirrored about the centre for a symmetric hull.
    for axis in range(3):
        a, b = lo[axis], hi[axis]
        span = b - a
        n = max(1, int(span / cell))
        step = span / (n + 1)
        positions = []
        for k in range(1, n + 1):
            p = a + k * step + (RNG.random() - 0.5) * 0.35 * step
            positions.append(p)
        if axis == 0 and sym:
            half = [p for p in positions if p > cx]
            positions = sorted(set([round(p, 6) for p in half] + [round(2 * cx - p, 6) for p in half]))
        normal = Vector((1 if axis == 0 else 0, 1 if axis == 1 else 0, 1 if axis == 2 else 0))
        for p in positions:
            co = Vector((0, 0, 0))
            co[axis] = p
            res = bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=co, plane_no=normal)
            for e in res["geom_cut"]:
                if isinstance(e, bmesh.types.BMEdge):
                    e.seam = True
            cuts += 1
    bm.normal_update()
    bm.faces.index_update()
    # Regions: flood fill across edges that are neither cut nor sharp.
    sharp = math.radians(32)
    region = {}
    rid = 0
    for f in bm.faces:
        if f.index in region:
            continue
        stack = [f]
        region[f.index] = rid
        while stack:
            g = stack.pop()
            for e in g.edges:
                if e.seam or (len(e.link_faces) == 2 and e.calc_face_angle(0) > sharp):
                    continue
                for h in e.link_faces:
                    if h.index not in region:
                        region[h.index] = rid
                        stack.append(h)
        rid += 1
    bm.faces.ensure_lookup_table()
    groups = {}
    for f in bm.faces:
        groups.setdefault(region[f.index], []).append(f)
    # Per-panel tone attribute (read by the wear material) and inset.
    seam = 0.0035 * size
    insets = 0
    areas = {gid: sum(f.calc_area() for f in faces) for gid, faces in groups.items()}
    for gid, faces in groups.items():
        faces = [f for f in faces if f.is_valid]
        if not faces or areas[gid] < (seam * 14) ** 2:
            continue
        r = random.Random(A["seed"] * 7919 + gid)
        depth = (r.random() - 0.6) * 0.0025 * size
        tone = 0.94 + 0.12 * r.random()
        res = bmesh.ops.inset_region(bm, faces=faces, thickness=seam, depth=depth, use_even_offset=True, use_boundary=True)
        for f in faces:
            if f.is_valid:
                f[tone_layer] = tone
        for f in res.get("faces", []):
            f[tone_layer] = 0.85  # the seam floor reads darker
        insets += 1
    bm.to_mesh(me)
    bm.free()
    me.update()
    for p in me.polygons:
        p.use_smooth = True
    # Bevel the seams so they catch light, then weighted normals keep flat panels flat.
    bev = obj.modifiers.new("seams", "BEVEL")
    bev.width = 0.0012 * size
    bev.segments = 2
    bev.limit_method = "ANGLE"
    bev.angle_limit = math.radians(30)
    bev.harden_normals = True
    wn = obj.modifiers.new("normals", "WEIGHTED_NORMAL")
    wn.keep_sharp = True
    bpy.context.view_layer.objects.active = obj
    for m in list(obj.modifiers):
        bpy.ops.object.modifier_apply(modifier=m.name)
    return {"cuts": cuts, "panels": len(groups), "insets": insets}


# ----------------------------------------------------------------------------- L1.2 greebles

def frame_from_normal(n):
    z = n.normalized()
    t = Vector((0, 0, 1)) if abs(z.z) < 0.9 else Vector((1, 0, 0))
    x = t.cross(z).normalized()
    y = z.cross(x)
    return Matrix((x, y, z)).transposed()


def add_part(bm, kind, mat4, s, r):
    """One greeble primitive in local units of size s, placed by mat4 (z = surface normal)."""
    if kind == "box":
        w, d, h = s * (0.6 + r.random()), s * (0.4 + r.random() * 0.8), s * (0.08 + r.random() * 0.25)
        geo = bmesh.ops.create_cube(bm, size=1.0)
        verts = geo["verts"]
        edges = list({e for v in verts for e in v.link_edges})
        bev = bmesh.ops.bevel(bm, geom=edges, offset=0.1, segments=1, affect="EDGES", clamp_overlap=True)
        all_verts = list(set(verts) | set(bev.get("verts", [])))
        sc = Matrix.Diagonal((w, d, h, 1.0))
        tr = Matrix.Translation((0, 0, h / 2))
        bmesh.ops.transform(bm, matrix=mat4 @ tr @ sc, verts=all_verts)
        # Small top hatch plate so level-1 parts never read as plain slabs (T2 A1)
        cap = bmesh.ops.create_cube(bm, size=1.0)
        csc = Matrix.Diagonal((w * 0.65, d * 0.65, h * 0.18, 1.0))
        ctr = Matrix.Translation((0, 0, h + h * 0.09))
        bmesh.ops.transform(bm, matrix=mat4 @ ctr @ csc, verts=cap["verts"])
    elif kind == "pipe":
        L, rad = s * (1.5 + r.random() * 2.5), s * (0.06 + r.random() * 0.08)
        geo = bmesh.ops.create_cone(bm, cap_ends=True, segments=8, radius1=rad, radius2=rad, depth=L)
        rot = Matrix.Rotation(math.pi / 2, 4, "Y")
        tr = Matrix.Translation((0, 0, rad * 1.1))
        bmesh.ops.transform(bm, matrix=mat4 @ tr @ rot, verts=geo["verts"])
    elif kind == "dish":
        rad = s * (0.3 + r.random() * 0.3)
        geo = bmesh.ops.create_cone(bm, cap_ends=True, segments=12, radius1=rad, radius2=rad * 0.55, depth=rad * 0.35)
        tr = Matrix.Translation((0, 0, rad * 0.18))
        bmesh.ops.transform(bm, matrix=mat4 @ tr, verts=geo["verts"])
    elif kind == "antenna":
        h, rad = s * (1.5 + r.random() * 2.0), s * 0.025
        geo = bmesh.ops.create_cone(bm, cap_ends=True, segments=6, radius1=rad, radius2=rad * 0.4, depth=h)
        tr = Matrix.Translation((0, 0, h / 2))
        bmesh.ops.transform(bm, matrix=mat4 @ tr, verts=geo["verts"])
    elif kind == "vent":
        w, d = s * (0.5 + r.random() * 0.5), s * (0.3 + r.random() * 0.3)
        for k in range(4):
            geo = bmesh.ops.create_cube(bm, size=1.0)
            sc = Matrix.Diagonal((w, d * 0.14, s * 0.06, 1.0))
            tr = Matrix.Translation((0, (k - 1.5) * d * 0.25, s * 0.03))
            bmesh.ops.transform(bm, matrix=mat4 @ tr @ sc, verts=geo["verts"])


def greebles(hull, size, sym, cx):
    me = hull.data
    lo, hi = bounds(hull)
    polys = list(me.polygons)
    areas = [p.area for p in polys]
    fwd = A["forward"]
    axis = {"x": 0, "y": 1, "z": 2}[fwd[-1]]
    sign = -1 if fwd[0] == "-" else 1
    weights = []
    for p, a in zip(polys, areas):
        c = p.center
        # Density rises towards the hull's sides and its tail (engines).
        side = abs(c.x - cx) / max(1e-6, (hi.x - lo.x) / 2)
        t = (c[axis] - lo[axis]) / max(1e-6, hi[axis] - lo[axis])
        tail = (1 - t) if sign > 0 else t
        up = max(0.15, p.normal.z + 0.6)
        weights.append(a * (1 + 1.5 * side ** 2 + 2.0 * tail ** 3) * up)
    total = sum(weights)
    if total <= 0:
        return {"parts": 0}
    cum = []
    acc = 0
    for w in weights:
        acc += w
        cum.append(acc)

    def pick(r):
        x = r.random() * total
        lo_i, hi_i = 0, len(cum) - 1
        while lo_i < hi_i:
            m = (lo_i + hi_i) // 2
            if cum[m] < x:
                lo_i = m + 1
            else:
                hi_i = m
        return polys[lo_i]

    bm = bmesh.new()
    s1 = 0.022 * size
    levels = [(s1, int(22 * A["greeble"]), ("box", "box", "box", "vent", "dish")),
              (s1 / 4, int(110 * A["greeble"]), ("box", "box", "vent", "pipe")),
              (s1 / 16, int(380 * A["greeble"]), ("box", "box", "pipe"))]
    count = 0
    r = random.Random(A["seed"] * 31 + 5)
    for s, n, kinds in levels:
        for _ in range(n):
            p = pick(r)
            if p.normal.z < -0.55:
                continue  # nothing hangs under the belly at this pass
            if s == s1 and p.normal.z < 0.3:
                continue  # big parts sit on top decks, not on flanks or canopies
            # A random point inside the face (triangle fan from its first vertex).
            vs = [me.vertices[i].co for i in p.vertices]
            a, b = r.random(), r.random()
            if a + b > 1:
                a, b = 1 - a, 1 - b
            k = 1 + int(r.random() * max(1, len(vs) - 2))
            k = min(k, len(vs) - 2) if len(vs) >= 3 else 0
            pos = vs[0] + (vs[k] - vs[0]) * a + (vs[k + 1] - vs[0]) * b if len(vs) >= 3 else p.center
            basis = frame_from_normal(p.normal)
            spin = Matrix.Rotation(round(r.random() * 4) * math.pi / 2, 4, "Z")
            kind = kinds[int(r.random() * len(kinds))]
            seed = r.random()
            mat = Matrix.Translation(pos) @ basis.to_4x4() @ spin
            add_part(bm, kind, mat, s, random.Random(seed))
            count += 1
            if sym and abs(pos.x - cx) > s:
                mirror = Matrix.Translation((2 * cx, 0, 0)) @ Matrix.Scale(-1, 4, (1, 0, 0))
                before = set(bm.verts)
                add_part(bm, kind, mat, s, random.Random(seed))
                new = [v for v in bm.verts if v not in before]
                bmesh.ops.transform(bm, matrix=mirror, verts=new)
                count += 1
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    gm = bpy.data.meshes.new("kinema-greebles")
    bm.to_mesh(gm)
    bm.free()
    gobj = bpy.data.objects.new("kinema-greebles", gm)
    bpy.context.scene.collection.objects.link(gobj)
    mat = bpy.data.materials.new("greeble")
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (0.32, 0.33, 0.35, 1)
    bsdf.inputs["Metallic"].default_value = 0.6
    bsdf.inputs["Roughness"].default_value = 0.45
    gm.materials.append(mat)
    attr = gm.attributes.new("panel_tone", "FLOAT", "FACE")
    for i in range(len(gm.polygons)):
        attr.data[i].value = 0.9 + 0.2 * RNG.random()
    return {"parts": count, "object": gobj}


# ----------------------------------------------------------------------------- L1.5 lights

def emissive(name, rgb, strength):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    for n in list(nt.nodes):
        nt.nodes.remove(n)
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs["Color"].default_value = (*rgb, 1)
    em.inputs["Strength"].default_value = strength
    nt.links.new(em.outputs[0], out.inputs[0])
    return m


def lights(hull, size, cx):
    me = hull.data
    lo, hi = bounds(hull)
    verts = [v.co for v in me.vertices]
    fwd = A["forward"]
    axis = {"x": 0, "y": 1, "z": 2}[fwd[-1]]
    sign = -1 if fwd[0] == "-" else 1
    port = min(verts, key=lambda v: v.x)  # left when facing +y with z up
    star = max(verts, key=lambda v: v.x)
    if (axis == 1 and sign < 0):
        port, star = star, port
    tail = min(verts, key=lambda v: v[axis] * sign)
    top = max(verts, key=lambda v: v.z)
    made = []
    r = 0.004 * size
    for name, at, rgb, strength in (("navlight_red", port, (1, 0.05, 0.03), 6),
                                    ("navlight_green", star, (0.05, 1, 0.2), 6),
                                    ("navlight_white", tail, (1, 1, 1), 5),
                                    ("strobe_white", top, (1, 1, 1), 10)):
        bpy.ops.mesh.primitive_uv_sphere_add(radius=r, location=at, segments=12, ring_count=6)
        o = bpy.context.active_object
        o.name = name
        o.data.materials.append(emissive(name, rgb, strength))
        made.append(name)
    # Portholes: rows of small warm windows on flank faces in the middle height band.
    bm = bmesh.new()
    zmid = (lo.z + hi.z) / 2
    band = (hi.z - lo.z) * 0.18
    spacing = 0.011 * size
    win = 0.0028 * size
    holes = 0
    seen = KDTree(20000)
    placed = []
    def _is_canopy_or_glass(mat_idx):
        if mat_idx < 0 or mat_idx >= len(me.materials):
            return False
        m = me.materials[mat_idx]
        if not m:
            return False
        nm = m.name.lower()
        if any(k in nm for k in ("glass", "canopy", "cockpit", "window", "visor")):
            return True
        if m.use_nodes and m.node_tree:
            for nd in m.node_tree.nodes:
                if nd.type == "BSDF_PRINCIPLED":
                    bc = nd.inputs.get("Base Color")
                    rg = nd.inputs.get("Roughness")
                    if bc and rg and not bc.is_linked and not rg.is_linked:
                        c = bc.default_value
                        lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
                        if lum < 0.12 and float(rg.default_value) < 0.35:
                            return True
        return False

    for p in me.polygons:
        n = p.normal
        if abs(n.x) < 0.92 or abs(n.z) > 0.25 or abs(p.center.z - zmid) > band or p.area < (spacing * 3) ** 2:
            continue
        if _is_canopy_or_glass(p.material_index):
            continue
        basis = frame_from_normal(n)
        for k in range(-2, 3):
            pos = p.center.copy()
            pos.z = zmid + round((pos.z - zmid) / (spacing * 1.6)) * spacing * 1.6  # windows sit on decks
            pos[axis] += k * spacing
            if any((pos - q).length < spacing * 0.8 for q in placed[-40:]):
                continue
            if RNG.random() < 0.18:
                continue  # some windows are dark
            q = bmesh.ops.create_grid(bm, x_segments=1, y_segments=1, size=win / 2)
            mat = Matrix.Translation(pos + n * 0.0008 * size) @ basis.to_4x4()
            bmesh.ops.transform(bm, matrix=mat, verts=q["verts"])
            placed.append(pos)
            holes += 1
            if holes > 4000:
                break
    del seen
    pm = bpy.data.meshes.new("kinema-portholes")
    bm.to_mesh(pm)
    bm.free()
    po = bpy.data.objects.new("kinema-portholes", pm)
    bpy.context.scene.collection.objects.link(po)
    pm.materials.append(emissive("porthole", (1.0, 0.78, 0.5), 4))
    return {"nav": made, "portholes": holes}


# ----------------------------------------------------------------------------- L1.3 bake and wear

def new_image(name, px, data=False):
    img = bpy.data.images.new(name, px, px, alpha=False, float_buffer=False)
    if data:
        img.colorspace_settings.name = "Non-Color"
    return img


def target_node(mat, img):
    nt = mat.node_tree
    n = nt.nodes.get("kinema_target") or nt.nodes.new("ShaderNodeTexImage")
    n.name = "kinema_target"
    n.image = img
    nt.nodes.active = n
    for other in nt.nodes:
        other.select = other == n


def setup_cycles(samples):
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    sc.cycles.device = "GPU"
    sc.cycles.samples = samples
    try:
        prefs = bpy.context.preferences.addons["cycles"].preferences
        for backend in ("OPTIX", "CUDA"):
            try:
                prefs.compute_device_type = backend
                prefs.get_devices()
                if any(d.type == backend for d in prefs.devices):
                    for d in prefs.devices:
                        d.use = d.type == backend
                    break
            except Exception:
                continue
    except Exception:
        pass


def bake(obj, kind, img, mats, pass_filter=None, samples=16):
    for m in mats:
        target_node(m, img)
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    sc = bpy.context.scene
    sc.cycles.samples = samples
    sc.render.bake.margin = 8
    kw = {"type": kind}
    if pass_filter:
        kw["pass_filter"] = pass_filter
    bpy.ops.object.bake(**kw)


def wear_material(base, curv, ao, size):
    m = bpy.data.materials.new("kinema-wear")
    m.use_nodes = True
    nt = m.node_tree
    N, L = nt.nodes, nt.links
    for n in list(N):
        N.remove(n)
    out = N.new("ShaderNodeOutputMaterial")
    bsdf = N.new("ShaderNodeBsdfPrincipled")

    uvmap = N.new("ShaderNodeUVMap")
    uvmap.uv_map = "kinema_bake"

    def tex(img):
        t = N.new("ShaderNodeTexImage")
        t.image = img
        L.new(uvmap.outputs["UV"], t.inputs["Vector"])
        return t

    def math_node(op, a=None, b=None, clamp=True):
        n = N.new("ShaderNodeMath")
        n.operation = op
        n.use_clamp = clamp
        if a is not None:
            n.inputs[0].default_value = a
        if b is not None:
            n.inputs[1].default_value = b
        return n

    tb, tc, ta = tex(base), tex(curv), tex(ao)
    tone = N.new("ShaderNodeAttribute")
    tone.attribute_type = "GEOMETRY"
    tone.attribute_name = "panel_tone"
    noise = N.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 18.0 / max(1e-6, size) * 3
    noise.inputs["Detail"].default_value = 8
    noise2 = N.new("ShaderNodeTexNoise")
    noise2.inputs["Scale"].default_value = 60.0 / max(1e-6, size) * 3
    noise2.inputs["Detail"].default_value = 4
    # Edge wear: convex curvature (pointiness above 0.5) times a chip-shaped noise threshold.
    edge = N.new("ShaderNodeMapRange")
    edge.inputs["From Min"].default_value = 0.6
    edge.inputs["From Max"].default_value = 0.7
    L.new(tc.outputs["Color"], edge.inputs["Value"])
    chips = N.new("ShaderNodeMapRange")
    chips.inputs["From Min"].default_value = 0.55
    chips.inputs["From Max"].default_value = 0.66
    L.new(noise.outputs["Fac"], chips.inputs["Value"])
    wear = math_node("MULTIPLY")
    L.new(edge.outputs[0], wear.inputs[0])
    L.new(chips.outputs[0], wear.inputs[1])
    # Grime: occlusion (dark in crevices) broken up by a finer noise.
    dirt_ao = N.new("ShaderNodeMapRange")
    dirt_ao.inputs["From Min"].default_value = 0.85
    dirt_ao.inputs["From Max"].default_value = 0.35
    L.new(ta.outputs["Color"], dirt_ao.inputs["Value"])
    dirt = math_node("MULTIPLY")
    L.new(dirt_ao.outputs[0], dirt.inputs[0])
    L.new(noise2.outputs["Fac"], dirt.inputs[1])
    dirt2 = math_node("MULTIPLY", None, 0.9)
    L.new(dirt.outputs[0], dirt2.inputs[0])
    # Colour: base x panel tone, chipped edges to bare metal, then grime.
    toned = N.new("ShaderNodeMix")
    toned.data_type = "RGBA"
    toned.blend_type = "MULTIPLY"
    toned.inputs["Factor"].default_value = 1.0
    L.new(tb.outputs["Color"], toned.inputs[6])
    L.new(tone.outputs["Fac"], toned.inputs[7])
    metal = N.new("ShaderNodeMix")
    metal.data_type = "RGBA"
    wear75 = math_node("MULTIPLY", None, 0.75)
    L.new(wear.outputs[0], wear75.inputs[0])
    L.new(wear75.outputs[0], metal.inputs["Factor"])
    L.new(toned.outputs[2], metal.inputs[6])
    metal.inputs[7].default_value = (0.62, 0.62, 0.6, 1)
    grime = N.new("ShaderNodeMix")
    grime.data_type = "RGBA"
    L.new(dirt2.outputs[0], grime.inputs["Factor"])
    L.new(metal.outputs[2], grime.inputs[6])
    grime.inputs[7].default_value = (0.09, 0.08, 0.07, 1)
    L.new(grime.outputs[2], bsdf.inputs["Base Color"])
    # Metallic: paint 0.15, bare metal 1.0.
    metallic = N.new("ShaderNodeMapRange")
    metallic.inputs["To Min"].default_value = 0.15
    metallic.inputs["To Max"].default_value = 1.0
    L.new(wear.outputs[0], metallic.inputs["Value"])
    L.new(metallic.outputs[0], bsdf.inputs["Metallic"])
    # Roughness: 0.42 +- noise, grime rougher, bare metal smoother.
    rough_n = N.new("ShaderNodeMapRange")
    rough_n.inputs["To Min"].default_value = 0.34
    rough_n.inputs["To Max"].default_value = 0.56
    L.new(noise2.outputs["Fac"], rough_n.inputs["Value"])
    rough_d = math_node("ADD")
    L.new(rough_n.outputs[0], rough_d.inputs[0])
    dmul = math_node("MULTIPLY", None, 0.35)
    L.new(dirt2.outputs[0], dmul.inputs[0])
    L.new(dmul.outputs[0], rough_d.inputs[1])
    rough = N.new("ShaderNodeMix")
    rough.data_type = "FLOAT"
    L.new(wear.outputs[0], rough.inputs["Factor"])
    L.new(rough_d.outputs[0], rough.inputs[2])
    rough.inputs[3].default_value = 0.28
    L.new(rough.outputs[0], bsdf.inputs["Roughness"])
    L.new(bsdf.outputs[0], out.inputs[0])
    m["sockets"] = {"color": grime.name, "metallic": metallic.name, "roughness": rough.name}
    return m, {"color": (grime, 2), "metallic": (metallic, 0), "roughness": (rough, 0)}, bsdf, out


def bake_channel(obj, mat, sockets, bsdf, out, channel, img):
    """Route one channel to an Emission shader and bake it (EMIT) into img."""
    nt = mat.node_tree
    em = nt.nodes.get("kinema_emit") or nt.nodes.new("ShaderNodeEmission")
    em.name = "kinema_emit"
    node, idx = sockets[channel]
    for l in list(nt.links):
        if l.to_node == em:
            nt.links.remove(l)
    nt.links.new(node.outputs[idx], em.inputs["Color"])
    em.inputs["Strength"].default_value = 1.0
    nt.links.new(em.outputs[0], out.inputs[0])
    bake(obj, "EMIT", img, [mat], samples=1)
    nt.links.new(bsdf.outputs[0], out.inputs[0])


def treat(hull, size):
    sym, cx = is_symmetric(hull, size)
    REPORT["symmetric"] = sym
    log(f"size {size:.3f}, symmetric {sym}")
    REPORT["panels"] = panelise(hull, size, sym, cx)
    log(f"panels {REPORT['panels']}")
    g = greebles(hull, size, sym, cx)
    REPORT["greebles"] = g["parts"]
    log(f"greebles {g['parts']}")
    # Join greebles into the hull so they share the baked masks and the final texture set.
    bpy.ops.object.select_all(action="DESELECT")
    g["object"].select_set(True)
    hull.select_set(True)
    bpy.context.view_layer.objects.active = hull
    bpy.ops.object.join()
    REPORT["lights"] = lights(hull, size, cx)
    log(f"lights {REPORT['lights']}")
    # UVs for baking: a new layer, so the model's own textures still read through their own UVs
    # (the render-active layer) while the bake writes through this one (the active layer).
    me = hull.data
    original_uv = next((u for u in me.uv_layers if u.active_render), None)
    bake_uv = me.uv_layers.new(name="kinema_bake")
    me.uv_layers.active = bake_uv
    if original_uv is not None:
        original_uv.active_render = True
    bpy.ops.object.select_all(action="DESELECT")
    hull.select_set(True)
    bpy.context.view_layer.objects.active = hull
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.004)
    bpy.ops.object.mode_set(mode="OBJECT")
    px = A["tex"]
    setup_cycles(16)
    mats = [m for m in hull.data.materials if m is not None]
    base = new_image("base_color_src", px)
    bake(hull, "DIFFUSE", base, mats, pass_filter={"COLOR"})
    ao = new_image("ao", px, data=True)
    bake(hull, "AO", ao, mats, samples=32)
    # Curvature: pointiness through an emission shader on a temporary material.
    curv = new_image("curvature", px, data=True)
    tmp = bpy.data.materials.new("kinema-curv")
    tmp.use_nodes = True
    nt = tmp.node_tree
    geo = nt.nodes.new("ShaderNodeNewGeometry")
    em = nt.nodes.new("ShaderNodeEmission")
    nt.links.new(geo.outputs["Pointiness"], em.inputs["Color"])
    nt.links.new(em.outputs[0], nt.nodes["Material Output"].inputs[0])
    saved = [s.material for s in hull.material_slots]
    hull.data.materials.clear()
    hull.data.materials.append(tmp)
    bake(hull, "EMIT", curv, [tmp], samples=1)
    log("masks baked")
    wear, sockets, bsdf, out = wear_material(base, curv, ao, size)
    hull.data.materials.clear()
    hull.data.materials.append(wear)
    final = {}
    for ch in ("color", "metallic", "roughness"):
        img = new_image(f"hero_{ch}", px, data=ch != "color")
        bake_channel(hull, wear, sockets, bsdf, out, ch, img)
        final[ch] = img
    log("wear baked")
    # The export material: baked maps only, so every tier reads the same surface.
    em = bpy.data.materials.new("kinema-hero")
    em.use_nodes = True
    ent = em.node_tree
    pb = ent.nodes.get("Principled BSDF")
    for ch, sock in (("color", "Base Color"), ("metallic", "Metallic"), ("roughness", "Roughness")):
        t = ent.nodes.new("ShaderNodeTexImage")
        t.image = final[ch]
        ent.links.new(t.outputs["Color"], pb.inputs[sock])
    hull.data.materials.clear()
    hull.data.materials.append(em)
    # Only the bake layout remains, so the exported maps line up with TEXCOORD_0.
    for u in [u for u in me.uv_layers if u.name != "kinema_bake"]:
        me.uv_layers.remove(u)
    me.uv_layers["kinema_bake"].active_render = True
    for img in final.values():
        img.pack()
    REPORT["textures"] = {k: f"{px}x{px}" for k in final}
    REPORT["triangles"] = sum(len(p.vertices) - 2 for p in hull.data.polygons)


# ----------------------------------------------------------------------------- review renders

def studio_and_shots(size, center, out_dir, tag):
    sc = bpy.context.scene
    world = bpy.data.worlds.new("studio")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.012, 0.014, 0.02, 1)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 1.0
    sc.world = world
    if "key" not in bpy.data.objects:
        key = bpy.data.objects.new("key", bpy.data.lights.new("key", "SUN"))
        key.data.energy = 4.5
        key.data.angle = math.radians(1.2)
        key.rotation_euler = (math.radians(50), math.radians(10), math.radians(35))
        sc.collection.objects.link(key)
        fill = bpy.data.objects.new("fill", bpy.data.lights.new("fill", "AREA"))
        fill.data.energy = 60 * size ** 2
        fill.data.size = size
        fill.data.color = (0.6, 0.72, 1.0)
        fill.location = center + Vector((-1.6 * size, -0.6 * size, 0.4 * size))
        fill.rotation_euler = (Vector((0, 0, 0)) - fill.location).to_track_quat("-Z", "Y").to_euler()
        sc.collection.objects.link(fill)
        rim = bpy.data.objects.new("rim", bpy.data.lights.new("rim", "AREA"))
        rim.data.energy = 120 * size ** 2
        rim.data.size = size * 0.6
        rim.location = center + Vector((0.4 * size, 1.8 * size, 0.9 * size))
        rim.rotation_euler = (center - rim.location).to_track_quat("-Z", "Y").to_euler()
        sc.collection.objects.link(rim)
    sc.view_settings.view_transform = "AgX"
    sc.render.resolution_x, sc.render.resolution_y = 1920, 1080
    sc.render.resolution_percentage = A["res"]
    sc.cycles.samples = A["samples"]
    sc.cycles.use_denoising = True
    shots = {
        "wide": (Vector((1.1, -1.25, 0.6)) * size, center, 40),
        "mid": (Vector((1.05, 0.15, 0.18)) * size, center, 40),
        "close": (Vector((0.24, -0.22, 0.2)) * size, center + Vector((0, 0, 0.05 * size)), 35),
    }
    written = []
    for name, (offset, look, lens) in shots.items():
        cam = bpy.data.objects.get(f"cam_{name}") or bpy.data.objects.new(f"cam_{name}", bpy.data.cameras.new(f"cam_{name}"))
        if cam.name not in sc.collection.objects:
            sc.collection.objects.link(cam)
        cam.data.lens = lens
        cam.data.clip_start = size * 0.001
        cam.data.clip_end = size * 100
        cam.data.dof.use_dof = False  # deep focus: model shots are sharp front to back
        cam.location = center + offset
        cam.rotation_euler = (look - cam.location).to_track_quat("-Z", "Y").to_euler()
        sc.camera = cam
        sc.render.filepath = os.path.join(out_dir, f"{tag}-{name}.png")
        bpy.ops.render.render(write_still=True)
        written.append(sc.render.filepath)
    return written


def main():
    clear()
    renders = []
    if A["render"]:
        os.makedirs(A["render"], exist_ok=True)
    if A["render"] and A["before"]:
        hull = import_hull(A["in"])
        lo, hi = bounds(hull)
        size = (hi - lo).length
        setup_cycles(A["samples"])
        renders += studio_and_shots(size, (lo + hi) / 2, A["render"], "before")
        clear()
    hull = import_hull(A["in"])
    lo, hi = bounds(hull)
    size = max(hi - lo)
    REPORT["extent"] = size
    treat(hull, size)
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.export_scene.gltf(filepath=A["out"], export_format="GLB", use_selection=False, export_apply=True)
    log(f"exported {A['out']}")
    if A["render"]:
        diag = (hi - lo).length
        setup_cycles(A["samples"])
        renders += studio_and_shots(diag, (lo + hi) / 2, A["render"], "after")
    REPORT["renders"] = renders
    REPORT["seconds"] = round(time.time() - T0, 1)
    with open(os.path.splitext(A["out"])[0] + ".json", "w") as f:
        json.dump(REPORT, f, indent=1, default=str)
    log("done")


main()
