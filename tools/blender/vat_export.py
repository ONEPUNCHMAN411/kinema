"""Kinema vertex-animation export for Blender (UPGRADE-PLAN P7). Kinema's own code.

Bakes a simulated or animated mesh (cloth, soft body, fracture with constant topology, liquids
remeshed to a fixed count) into a frame file that compose plays back (packages/compose/src/three/
vat.ts), so heavy simulations run in the raster tier, the path tier and the live preview.

  blender -b scene.blend --python vat_export.py -- --object <name> --out <dir> [--start 1] [--end 120] [--step 1]
  blender -b --factory-startup --python vat_export.py -- --demo cloth --out <dir>   (built-in test)

Writes <dir>/<name>.vat.json and <dir>/<name>.vat.bin. The bin holds, little-endian and in order:
  indices   Uint32  [triangles * 3]
  uv        Float32 [vertices * 2]      (per vertex; seams are averaged)
  positions Float32 [frames * vertices * 3]   (world space, Blender Z-up converted to three.js Y-up)
  normals   Int8    [frames * vertices * 3]   (unit normals * 127)
The JSON records counts, byte offsets, fps, frame range and bounds. The vertex count must not
change between frames; the exporter stops with an error if it does.
"""
import bpy
import json
import math
import os
import struct
import sys
import time

T0 = time.time()


def args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    a = {"object": None, "out": None, "start": None, "end": None, "demo": None, "name": None, "step": "1"}
    for i in range(0, len(argv) - 1, 2):
        a[argv[i].lstrip("-")] = argv[i + 1]
    if not a["out"] or not (a["object"] or a["demo"]):
        raise SystemExit("usage: -- --object <name> --out <dir> [--start n --end n], or -- --demo cloth --out <dir>")
    return a


A = args()


def log(msg):
    print(f"[vat_export {time.time() - T0:6.1f}s] {msg}", flush=True)


def demo_cloth():
    """A 64x64 cloth dropped over a sphere, 72 frames: the P7 acceptance test."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.frame_start, sc.frame_end = 1, 72
    sc.render.fps = 24
    bpy.ops.mesh.primitive_uv_sphere_add(radius=0.8, location=(0, 0, 0))
    ball = bpy.context.active_object
    ball.modifiers.new("collision", "COLLISION")
    bpy.ops.mesh.primitive_grid_add(x_subdivisions=64, y_subdivisions=64, size=3, location=(0, 0, 1.4))
    cloth = bpy.context.active_object
    cloth.name = "cloth"
    m = cloth.modifiers.new("cloth", "CLOTH")
    m.settings.quality = 6
    m.collision_settings.distance_min = 0.01
    bpy.ops.object.shade_smooth()
    return cloth


def main():
    obj = demo_cloth() if A["demo"] else bpy.data.objects[A["object"]]
    sc = bpy.context.scene
    start = int(A["start"] or sc.frame_start)
    end = int(A["end"] or sc.frame_end)
    name = A["name"] or obj.name
    os.makedirs(A["out"], exist_ok=True)
    dg = bpy.context.evaluated_depsgraph_get()
    frames_pos, frames_nrm = [], []
    tris, uvs, nverts = None, None, None
    step = max(1, int(A["step"]))  # bake every Nth frame; playback fps is divided to match
    for f in range(start, end + 1):
        # Simulations advance one frame at a time: step every frame, record every `step`-th.
        sc.frame_set(f)
        if (f - start) % step:
            continue
        ev = obj.evaluated_get(dg)
        me = ev.to_mesh()
        me.calc_loop_triangles()
        mw = ev.matrix_world
        nm = mw.to_3x3().inverted().transposed()
        if nverts is None:
            nverts = len(me.vertices)
            tris = [v for t in me.loop_triangles for v in t.vertices]
            acc = [[0.0, 0.0, 0] for _ in range(nverts)]
            if me.uv_layers.active:
                data = me.uv_layers.active.data
                for loop in me.loops:
                    uv = data[loop.index].uv
                    a = acc[loop.vertex_index]
                    a[0] += uv.x
                    a[1] += uv.y
                    a[2] += 1
            uvs = [(a[0] / a[2], a[1] / a[2]) if a[2] else (0.0, 0.0) for a in acc]
        elif len(me.vertices) != nverts:
            raise SystemExit(f"vertex count changed at frame {f} ({len(me.vertices)} vs {nverts}): VAT needs constant topology")
        pos, nrm = [], []
        for v in me.vertices:
            p = mw @ v.co
            n = (nm @ v.normal).normalized()
            # Blender Z-up to three.js Y-up: (x, y, z) -> (x, z, -y).
            pos += [p.x, p.z, -p.y]
            nrm += [n.x, n.z, -n.y]
        frames_pos.append(pos)
        frames_nrm.append(nrm)
        ev.to_mesh_clear()
    nframes = len(frames_pos)
    flat = [c for fr in frames_pos for c in fr]
    lo = [min(flat[i::3]) for i in range(3)]
    hi = [max(flat[i::3]) for i in range(3)]
    path = os.path.join(A["out"], f"{name}.vat.bin")
    with open(path, "wb") as fh:
        off = {}
        off["indices"] = fh.tell()
        fh.write(struct.pack(f"<{len(tris)}I", *tris))
        off["uv"] = fh.tell()
        fh.write(struct.pack(f"<{nverts * 2}f", *[c for uv in uvs for c in uv]))
        off["positions"] = fh.tell()
        fh.write(struct.pack(f"<{len(flat)}f", *flat))
        off["normals"] = fh.tell()
        fh.write(struct.pack(f"<{nframes * nverts * 3}b", *[max(-127, min(127, int(round(c * 127)))) for fr in frames_nrm for c in fr]))
    meta = {
        "schema": "kinema.vat/1",
        "name": name,
        "vertices": nverts,
        "triangles": len(tris) // 3,
        "frames": nframes,
        "frame_start": start,
        "fps": sc.render.fps / sc.render.fps_base / step,
        "step": step,
        "bounds": {"min": lo, "max": hi},
        "offsets": off,
        "bin": os.path.basename(path),
        "axes": "three.js (Y up)",
        "source": bpy.data.filepath or ("demo:" + A["demo"] if A["demo"] else ""),
    }
    with open(os.path.join(A["out"], f"{name}.vat.json"), "w") as fh:
        json.dump(meta, fh, indent=1)
    log(f"{name}: {nverts} vertices, {len(tris) // 3} triangles, {nframes} frames, {os.path.getsize(path) / 1e6:.1f} MB")
    log("done")


main()
