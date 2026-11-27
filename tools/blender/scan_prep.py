"""Kinema scan preparation for Blender (UPGRADE-PLAN L2.1, docs/PLAN-HERO-QUALITY.md).

Turns a dense scan (museum photogrammetry, a CC0 sculpture) into level-of-detail tiers with baked
maps, so the full scan is only drawn in close-up. Kinema's own code.

  blender -b --factory-startup --python scan_prep.py -- --in scan.glb --out <dir>
      [--mid 0.25] [--far 0.05] [--far-iou 0.98] [--tex 2048] [--floaters 0.002] [--name scan]

1. Clean: merge duplicate vertices, drop floating pieces smaller than --floaters of the total
   area, fill small holes (boundary loops up to 32 edges), recalculate normals.
2. Tiers: hero (the cleaned full mesh), mid (--mid of the triangles) and far (--far), by collapse
   decimation; each lower tier gets its own UV layout. Every lower tier is scored against the hero by
   silhouette: black-on-white orthographic masks from six sides, intersection over union, worst
   side reported. With --far-iou the far ratio is raised (x1.6 per try, up to the mid ratio) until
   the worst side reaches it, so a far tier never facets the outline more than asked.
3. Bake: detail from the full mesh into a tangent-space normal map for the mid and far tiers
   (selected to active, cage extrusion from the mesh size), plus the colour when the scan has one,
   and its roughness and metallic (textured or constant) into one glTF metallic-roughness map
   (G roughness, B metallic). A plain constant is copied, not baked.
4. Masks for the materials (sandstone, bronze patina, worn gold): curvature (pointiness, stretched
   so the 2nd-98th percentiles span 0-1; the raw range is in the report) and cavity (ambient
   occlusion) for every tier, written as PNGs beside the GLBs. Compose's `applySculpture` reads them.

Writes <name>-hero.glb, <name>-mid.glb, <name>-far.glb, the mask PNGs and <name>-prep.json.
"""
import bmesh
import bpy
import json
import math
import os
import sys
import time

T0 = time.time()


def log(msg):
    print(f"[scan_prep {time.time() - T0:6.1f}s] {msg}", flush=True)


def args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    a = {"mid": 0.25, "far": 0.05, "far-iou": 0.0, "tex": 2048, "floaters": 0.002, "name": None, "in": None, "out": None}
    for i in range(0, len(argv) - 1, 2):
        a[argv[i].lstrip("-")] = argv[i + 1]
    if not a["in"] or not a["out"]:
        raise SystemExit("usage: -- --in scan.glb --out <dir>")
    for k in ("mid", "far", "far-iou", "floaters"):
        a[k] = float(a[k])
    a["tex"] = int(a["tex"])
    a["name"] = a["name"] or os.path.splitext(os.path.basename(a["in"]))[0]
    return a


A = args()
os.makedirs(A["out"], exist_ok=True)
REPORT = {"tool": "kinema scan_prep.py", "blender": bpy.app.version_string, "settings": dict(A), "tiers": {}}


def setup_cycles():
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    sc.cycles.device = "GPU"
    sc.render.bake.margin = 8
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


def import_scan(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    ext = os.path.splitext(path)[1].lower()
    if ext in (".glb", ".gltf"):
        bpy.ops.import_scene.gltf(filepath=path)
    elif ext == ".obj":
        bpy.ops.wm.obj_import(filepath=path)
    elif ext == ".ply":
        bpy.ops.wm.ply_import(filepath=path)
    elif ext == ".stl":
        bpy.ops.wm.stl_import(filepath=path)
    else:
        raise SystemExit(f"scan_prep reads glb, gltf, obj, ply or stl, not {ext}")
    meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    if not meshes:
        raise SystemExit("no mesh in the scan")
    bpy.ops.object.select_all(action="DESELECT")
    for o in meshes:
        o.select_set(True)
    bpy.context.view_layer.objects.active = meshes[0]
    if len(meshes) > 1:
        bpy.ops.object.join()
    obj = bpy.context.view_layer.objects.active
    bpy.ops.object.parent_clear(type="CLEAR_KEEP_TRANSFORM")
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    for o in list(bpy.context.scene.objects):
        if o.type == "EMPTY":
            bpy.data.objects.remove(o)
    obj.name = "scan"
    return obj


def tris(obj):
    return sum(len(p.vertices) - 2 for p in obj.data.polygons)


def clean(obj):
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    size = max(obj.dimensions)
    before = len(bm.faces)
    bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=size * 1e-5)
    # Floaters: connected pieces whose area is a tiny share of the whole.
    total = sum(f.calc_area() for f in bm.faces) or 1.0
    seen = set()
    drop = []
    for f in bm.faces:
        if f in seen:
            continue
        piece, stack = [], [f]
        seen.add(f)
        while stack:
            g = stack.pop()
            piece.append(g)
            for e in g.edges:
                for h in e.link_faces:
                    if h not in seen:
                        seen.add(h)
                        stack.append(h)
        if sum(x.calc_area() for x in piece) / total < A["floaters"]:
            drop.extend(piece)
    if drop:
        bmesh.ops.delete(bm, geom=drop, context="FACES")
    # Small holes: fill boundary loops of up to 32 edges.
    boundary = [e for e in bm.edges if e.is_boundary]
    filled = 0
    if boundary:
        res = bmesh.ops.holes_fill(bm, edges=boundary, sides=32)
        filled = len(res.get("faces", []))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.update()
    return {"faces_before": before, "floater_faces_removed": len(drop), "holes_filled": filled}


def unwrap(obj):
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    if not obj.data.uv_layers:
        obj.data.uv_layers.new(name="UVMap")
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=0.003)
    bpy.ops.object.mode_set(mode="OBJECT")


def image(name, data):
    img = bpy.data.images.new(name, A["tex"], A["tex"], alpha=False)
    if data:
        img.colorspace_settings.name = "Non-Color"
    return img


def bake_target(obj, img):
    if not obj.data.materials:
        obj.data.materials.append(bpy.data.materials.new(f"{obj.name}-mat"))
    for m in obj.data.materials:
        m.use_nodes = True
        nt = m.node_tree
        n = nt.nodes.get("kinema_target") or nt.nodes.new("ShaderNodeTexImage")
        n.name = "kinema_target"
        n.image = img
        nt.nodes.active = n


def save(img, path):
    img.filepath_raw = path
    img.file_format = "PNG"
    img.save()


def bake_normals_from(hero, low, img):
    bpy.ops.object.select_all(action="DESELECT")
    hero.select_set(True)
    low.select_set(True)
    bpy.context.view_layer.objects.active = low
    bake_target(low, img)
    sc = bpy.context.scene
    sc.cycles.samples = 1
    bpy.ops.object.bake(type="NORMAL", use_selected_to_active=True, cage_extrusion=max(low.dimensions) * 0.01, max_ray_distance=max(low.dimensions) * 0.03)


def bake_color_from(hero, low, img):
    bpy.ops.object.select_all(action="DESELECT")
    hero.select_set(True)
    low.select_set(True)
    bpy.context.view_layer.objects.active = low
    bake_target(low, img)
    bpy.context.scene.cycles.samples = 1
    bpy.ops.object.bake(type="DIFFUSE", pass_filter={"COLOR"}, use_selected_to_active=True, cage_extrusion=max(low.dimensions) * 0.01, max_ray_distance=max(low.dimensions) * 0.03)


def bake_masks(obj, tag):
    """Curvature (pointiness) and cavity (AO) for one tier, as PNGs."""
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    ao = image(f"{tag}-cavity", True)
    bake_target(obj, ao)
    bpy.context.scene.cycles.samples = 32
    bpy.ops.object.bake(type="AO")
    save(ao, os.path.join(A["out"], f"{tag}-cavity.png"))
    saved = list(obj.data.materials)
    tmp = bpy.data.materials.new("curv")
    tmp.use_nodes = True
    nt = tmp.node_tree
    geo = nt.nodes.new("ShaderNodeNewGeometry")
    em = nt.nodes.new("ShaderNodeEmission")
    nt.links.new(geo.outputs["Pointiness"], em.inputs["Color"])
    nt.links.new(em.outputs[0], nt.nodes["Material Output"].inputs[0])
    obj.data.materials.clear()
    obj.data.materials.append(tmp)
    curv = image(f"{tag}-curvature", True)
    bake_target(obj, curv)
    bpy.context.scene.cycles.samples = 1
    bpy.ops.object.bake(type="EMIT")
    # Pointiness sits in a narrow band around 0.5 that differs per scan (the bust: 0.47-0.55), so
    # stretch the covered texels' 2nd-98th percentiles to 0-1; materials then share thresholds.
    import numpy as np
    px = np.empty(len(curv.pixels), dtype=np.float32)
    curv.pixels.foreach_get(px)
    v = px[0::4]
    covered = v > 0.02
    lo, hi = (np.percentile(v[covered], [2, 98]) if covered.any() else (0.0, 1.0))
    span = max(float(hi - lo), 1e-4)
    norm = np.where(covered, np.clip((v - lo) / span, 0.0, 1.0), 0.0)
    for c in range(3):
        px[c::4] = norm
    curv.pixels.foreach_set(px)
    curv.update()
    REPORT.setdefault("curvature_range", {})[tag] = [round(float(lo), 4), round(float(hi), 4)]
    save(curv, os.path.join(A["out"], f"{tag}-curvature.png"))
    obj.data.materials.clear()
    for m in saved:
        obj.data.materials.append(m)
    return [f"{tag}-cavity.png", f"{tag}-curvature.png"]


SIL_RES = 256
SIL_SIDES = {"+x": (1, 0, 0), "-x": (-1, 0, 0), "+y": (0, 1, 0), "-y": (0, -1, 0), "+z": (0, 0, 1), "-z": (0, 0, -1)}


def silhouettes(obj, frame_obj):
    """Black-on-white orthographic masks of `obj` from six sides, framed on `frame_obj`'s bounds
    (so two tiers are compared pixel for pixel). Returns {side: numpy bool array}."""
    import mathutils
    import numpy as np
    sc = bpy.context.scene
    engine = sc.render.engine
    hidden = {o.name: o.hide_render for o in sc.objects}
    for o in sc.objects:
        o.hide_render = o is not obj
    pts = [frame_obj.matrix_world @ mathutils.Vector(c) for c in frame_obj.bound_box]
    lo = mathutils.Vector([min(p[i] for p in pts) for i in range(3)])
    hi = mathutils.Vector([max(p[i] for p in pts) for i in range(3)])
    c = (lo + hi) / 2
    size = max(hi - lo) or 1.0
    cam = bpy.data.objects.new("sil-cam", bpy.data.cameras.new("sil-cam"))
    sc.collection.objects.link(cam)
    cam.data.type = "ORTHO"
    cam.data.ortho_scale = size * 1.1
    cam.data.clip_start, cam.data.clip_end = size * 0.01, size * 10
    sc.camera = cam
    sc.render.engine = "BLENDER_WORKBENCH"
    sh = sc.display.shading
    sh.light, sh.color_type, sh.single_color, sh.background_type = "FLAT", "SINGLE", (0.0, 0.0, 0.0), "WORLD"
    w = bpy.data.worlds.get("sil-white") or bpy.data.worlds.new("sil-white")
    w.color = (1.0, 1.0, 1.0)
    world = sc.world
    sc.world = w
    view = (sc.view_settings.view_transform, sc.view_settings.look)
    sc.view_settings.view_transform, sc.view_settings.look = "Standard", "None"
    res = (sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage)
    sc.render.resolution_x = sc.render.resolution_y = SIL_RES
    sc.render.resolution_percentage = 100
    path = os.path.join(A["out"], ".silhouette.png")
    out = {}
    try:
        for side, d in SIL_SIDES.items():
            dv = mathutils.Vector(d)
            cam.location = c + dv * size * 3
            up = "Y" if abs(d[2]) < 0.5 else "X"
            cam.rotation_euler = dv.to_track_quat("Z", up).to_euler()
            sc.render.filepath = path
            bpy.ops.render.render(write_still=True)
            img = bpy.data.images.load(path, check_existing=False)
            px = np.empty(SIL_RES * SIL_RES * 4, dtype=np.float32)
            img.pixels.foreach_get(px)
            bpy.data.images.remove(img)
            out[side] = px[0::4] < 0.5
    finally:
        if os.path.exists(path):
            os.remove(path)
        bpy.data.objects.remove(cam)
        sc.world = world
        sc.view_settings.view_transform, sc.view_settings.look = view
        sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = res
        sc.render.engine = engine
        for o in sc.objects:
            if o.name in hidden:
                o.hide_render = hidden[o.name]
    return out


def silhouette_iou(ref, masks):
    """Per side intersection over union against the reference masks, and the worst side."""
    per = {}
    for side, a in ref.items():
        b = masks[side]
        union = int((a | b).sum())
        per[side] = round(float((a & b).sum()) / union, 4) if union else 1.0
    worst = min(per, key=per.get)
    return {"worst": per[worst], "worst_side": worst, "sides": per}


def decimated(hero, name, ratio):
    low = hero.copy()
    low.data = hero.data.copy()
    low.name = name
    bpy.context.scene.collection.objects.link(low)
    dec = low.modifiers.new("decimate", "DECIMATE")
    dec.ratio = ratio
    bpy.context.view_layer.objects.active = low
    bpy.ops.object.select_all(action="DESELECT")
    low.select_set(True)
    bpy.ops.object.modifier_apply(modifier="decimate")
    return low


def principled_nodes(obj):
    out = []
    for m in obj.data.materials:
        if m and m.use_nodes:
            out += [n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED"]
    return out


def channel_source(obj, socket):
    """("texture", None) when any material drives `socket` from a node, else ("constant", mean value)."""
    nodes = principled_nodes(obj)
    if not nodes:
        return ("constant", 0.5 if socket == "Roughness" else 0.0)
    if any(n.inputs[socket].is_linked for n in nodes):
        return ("texture", None)
    return ("constant", sum(float(n.inputs[socket].default_value) for n in nodes) / len(nodes))


def emission_copy(m, socket):
    """A copy of material `m` that emits what its Principled `socket` receives (a grey value)."""
    c = m.copy()
    nt = c.node_tree
    pb = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs["Strength"].default_value = 1.0
    if pb is not None and pb.inputs[socket].is_linked:
        nt.links.new(pb.inputs[socket].links[0].from_socket, em.inputs["Color"])
    else:
        v = float(pb.inputs[socket].default_value) if pb is not None else 0.5
        em.inputs["Color"].default_value = (v, v, v, 1.0)
    out = next((n for n in nt.nodes if n.type == "OUTPUT_MATERIAL" and n.is_active_output), None) or nt.nodes.new("ShaderNodeOutputMaterial")
    nt.links.new(em.outputs["Emission"], out.inputs["Surface"])
    return c


def bake_channel_from(hero, low, socket, img):
    """Bake the hero's `socket` (Roughness or Metallic) onto the low tier through an emission swap."""
    saved = list(hero.data.materials)
    copies = [emission_copy(m, socket) if (m and m.use_nodes) else m for m in saved]
    for i, c in enumerate(copies):
        hero.data.materials[i] = c
    try:
        bpy.ops.object.select_all(action="DESELECT")
        hero.select_set(True)
        low.select_set(True)
        bpy.context.view_layer.objects.active = low
        bake_target(low, img)
        bpy.context.scene.cycles.samples = 1
        bpy.ops.object.bake(type="EMIT", use_selected_to_active=True, cage_extrusion=max(low.dimensions) * 0.01, max_ray_distance=max(low.dimensions) * 0.03)
    finally:
        for i, m in enumerate(saved):
            hero.data.materials[i] = m
        for c in copies:
            if c is not None and c not in saved:
                bpy.data.materials.remove(c)


def orm_image(name, rough, metal):
    """One glTF metallic-roughness texture: R occlusion (1), G roughness, B metallic. `rough` and
    `metal` are a baked image or a constant."""
    import numpy as np
    size = A["tex"]
    n = size * size

    def plane(src):
        if isinstance(src, (int, float)):
            return np.full(n, float(src), dtype=np.float32)
        px = np.empty(n * 4, dtype=np.float32)
        src.pixels.foreach_get(px)
        return px[0::4].copy()

    g, b = plane(rough), plane(metal)
    out = np.ones(n * 4, dtype=np.float32)
    out[1::4] = g
    out[2::4] = b
    img = image(name, True)
    img.pixels.foreach_set(out)
    img.update()
    return img, float(g.mean()), float(b.mean())


def baked_material(name, color_img, normal_img, orm_img=None):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    pb = nt.nodes.get("Principled BSDF")
    if color_img is not None:
        t = nt.nodes.new("ShaderNodeTexImage")
        t.image = color_img
        nt.links.new(t.outputs["Color"], pb.inputs["Base Color"])
    t = nt.nodes.new("ShaderNodeTexImage")
    t.image = normal_img
    nm = nt.nodes.new("ShaderNodeNormalMap")
    nt.links.new(t.outputs["Color"], nm.inputs["Color"])
    nt.links.new(nm.outputs["Normal"], pb.inputs["Normal"])
    if orm_img is not None:
        # The glTF exporter recognises this pattern and writes one metallicRoughness texture.
        t = nt.nodes.new("ShaderNodeTexImage")
        t.image = orm_img
        sep = nt.nodes.new("ShaderNodeSeparateColor")
        nt.links.new(t.outputs["Color"], sep.inputs["Color"])
        nt.links.new(sep.outputs["Green"], pb.inputs["Roughness"])
        nt.links.new(sep.outputs["Blue"], pb.inputs["Metallic"])
    else:
        pb.inputs["Roughness"].default_value = 0.7
    return m


def export(obj, path):
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", use_selection=True, export_apply=True)


def has_color(obj):
    for m in obj.data.materials:
        if m and m.use_nodes and any(n.type == "TEX_IMAGE" and n.image is not None and n.name != "kinema_target" for n in m.node_tree.nodes):
            return True
    return obj.data.color_attributes.get("Col") is not None or len(obj.data.color_attributes) > 0


def main():
    hero = import_scan(A["in"])
    setup_cycles()  # after the import: reading factory settings resets the render engine
    REPORT["clean"] = clean(hero)
    REPORT["tiers"]["hero"] = {"triangles": tris(hero)}
    log(f"cleaned: {REPORT['clean']}, {tris(hero)} triangles")
    coloured = has_color(hero)
    rough_src = channel_source(hero, "Roughness")
    metal_src = channel_source(hero, "Metallic")
    REPORT["roughness_source"] = rough_src[0] if rough_src[1] is None else f"constant {rough_src[1]:.3f}"
    REPORT["metallic_source"] = metal_src[0] if metal_src[1] is None else f"constant {metal_src[1]:.3f}"
    name = A["name"]
    hero_sil = silhouettes(hero, hero)
    for tier, ratio in (("mid", A["mid"]), ("far", A["far"])):
        low = decimated(hero, f"{name}-{tier}", ratio)
        sil = silhouette_iou(hero_sil, silhouettes(low, hero))
        attempts = [{"ratio": round(ratio, 4), "triangles": tris(low), "iou": sil["worst"]}]
        if tier == "far" and A["far-iou"] > 0:
            # Raise the ratio until the worst side's outline holds, never past the mid tier's.
            while sil["worst"] < A["far-iou"] and ratio < A["mid"]:
                bpy.data.objects.remove(low)
                ratio = min(A["mid"], ratio * 1.6)
                low = decimated(hero, f"{name}-{tier}", ratio)
                sil = silhouette_iou(hero_sil, silhouettes(low, hero))
                attempts.append({"ratio": round(ratio, 4), "triangles": tris(low), "iou": sil["worst"]})
            log(f"far: silhouette {sil['worst']} at ratio {ratio:.4f} after {len(attempts)} tries")
        # A lower tier gets its own layout; the hero keeps the scan's own UVs and textures.
        for u in list(low.data.uv_layers):
            low.data.uv_layers.remove(u)
        unwrap(low)
        nimg = image(f"{name}-{tier}-normal", True)
        bake_normals_from(hero, low, nimg)
        cimg = None
        if coloured:
            cimg = image(f"{name}-{tier}-color", False)
            bake_color_from(hero, low, cimg)
        rimg = mimg = None
        if rough_src[1] is None:
            rimg = image(f"{name}-{tier}-rough", True)
            bake_channel_from(hero, low, "Roughness", rimg)
        if metal_src[1] is None:
            mimg = image(f"{name}-{tier}-metal", True)
            bake_channel_from(hero, low, "Metallic", mimg)
        orm, rough_mean, metal_mean = orm_image(f"{name}-{tier}-orm", rimg if rimg is not None else rough_src[1], mimg if mimg is not None else metal_src[1])
        for img in (rimg, mimg):
            if img is not None:
                bpy.data.images.remove(img)
        low.data.materials.clear()
        low.data.materials.append(baked_material(f"{name}-{tier}", cimg, nimg, orm))
        for img in (nimg, cimg, orm):
            if img is not None:
                img.pack()
        masks = bake_masks(low, f"{name}-{tier}")
        export(low, os.path.join(A["out"], f"{name}-{tier}.glb"))
        REPORT["tiers"][tier] = {"triangles": tris(low), "ratio": ratio, "normal_map": A["tex"], "color_baked": coloured, "masks": masks,
                                 "roughness_map_mean": round(rough_mean, 4), "metallic_map_mean": round(metal_mean, 4),  # whole map, empty texels included
                                 "silhouette_iou": sil, "attempts": attempts}
        log(f"{tier}: {tris(low)} triangles")
        bpy.data.objects.remove(low)
    if not hero.data.uv_layers:
        unwrap(hero)
    REPORT["tiers"]["hero"]["masks"] = bake_masks(hero, f"{name}-hero")
    export(hero, os.path.join(A["out"], f"{name}-hero.glb"))
    # The tiers are derivatives of the scan: carry its licence record so the library and
    # `kin credits` see the same licence and credit (marked as derived).
    src_dir = os.path.dirname(os.path.abspath(A["in"]))
    for cand in (A["in"] + ".source.json", os.path.splitext(A["in"])[0] + ".source.json", os.path.join(src_dir, "source.json")):
        if os.path.exists(cand):
            with open(cand) as f:
                rec = json.load(f)
            rec["derived_from"] = os.path.basename(A["in"])
            rec["derived_by"] = "kin asset scan-prep (tiers, baked normal, colour and mask maps)"
            with open(os.path.join(A["out"], "source.json"), "w") as f:
                json.dump(rec, f, indent=1)
            REPORT["licence_record"] = "source.json (copied from the scan)"
            break
    REPORT["seconds"] = round(time.time() - T0, 1)
    with open(os.path.join(A["out"], f"{name}-prep.json"), "w") as f:
        json.dump(REPORT, f, indent=1)
    log("done")


main()
