"""Kinema scan preparation for Blender (UPGRADE-PLAN L2.1, docs/PLAN-HERO-QUALITY.md).

Turns a dense scan (museum photogrammetry, a CC0 sculpture) into level-of-detail tiers with baked
maps, so the full scan is only drawn in close-up. Kinema's own code.

  blender -b --factory-startup --python scan_prep.py -- --in scan.glb --out <dir>
      [--mid 0.25] [--far 0.05] [--tex 2048] [--floaters 0.002] [--name scan]

1. Clean: merge duplicate vertices, drop floating pieces smaller than --floaters of the total
   area, fill small holes (boundary loops up to 32 edges), recalculate normals.
2. Tiers: hero (the cleaned full mesh), mid (--mid of the triangles) and far (--far), by collapse
   decimation; each lower tier gets its own UV layout.
3. Bake: detail from the full mesh into a tangent-space normal map for the mid and far tiers
   (selected to active, cage extrusion from the mesh size), plus the colour when the scan has one.
4. Masks for the materials (sandstone, bronze patina, worn gold): curvature (pointiness) and cavity
   (ambient occlusion) for every tier, written as PNGs beside the GLBs.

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
    a = {"mid": 0.25, "far": 0.05, "tex": 2048, "floaters": 0.002, "name": None, "in": None, "out": None}
    for i in range(0, len(argv) - 1, 2):
        a[argv[i].lstrip("-")] = argv[i + 1]
    if not a["in"] or not a["out"]:
        raise SystemExit("usage: -- --in scan.glb --out <dir>")
    for k in ("mid", "far", "floaters"):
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
    save(curv, os.path.join(A["out"], f"{tag}-curvature.png"))
    obj.data.materials.clear()
    for m in saved:
        obj.data.materials.append(m)
    return [f"{tag}-cavity.png", f"{tag}-curvature.png"]


def baked_material(name, color_img, normal_img):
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
    name = A["name"]
    for tier, ratio in (("mid", A["mid"]), ("far", A["far"])):
        low = hero.copy()
        low.data = hero.data.copy()
        low.name = f"{name}-{tier}"
        bpy.context.scene.collection.objects.link(low)
        dec = low.modifiers.new("decimate", "DECIMATE")
        dec.ratio = ratio
        bpy.context.view_layer.objects.active = low
        bpy.ops.object.select_all(action="DESELECT")
        low.select_set(True)
        bpy.ops.object.modifier_apply(modifier="decimate")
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
        low.data.materials.clear()
        low.data.materials.append(baked_material(f"{name}-{tier}", cimg, nimg))
        for img in (nimg, cimg):
            if img is not None:
                img.pack()
        masks = bake_masks(low, f"{name}-{tier}")
        export(low, os.path.join(A["out"], f"{name}-{tier}.glb"))
        REPORT["tiers"][tier] = {"triangles": tris(low), "ratio": ratio, "normal_map": A["tex"], "color_baked": coloured, "masks": masks}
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
