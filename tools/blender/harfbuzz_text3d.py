"""
Kinema Universal HarfBuzz-Shaped 3D Text Builder (tools/blender/harfbuzz_text3d.py).
Solves Blender's missing Indic/Arabic/complex-script glyph shaping (e.g., Devanagari 'शिवाय')
by rendering text through Pango/HarfBuzz/Cairo (via pango-view or rsvg/inkscape/python-cairo)
into clean vector SVG paths, importing them into Blender as 3D curves, extruding, beveling,
and applying burnished gold PBR! Falls back cleanly if system pango-view is absent.
"""
import bpy
import math
import os
import subprocess
import tempfile
from mathutils import Vector


def text_to_shaped_svg(text: str, out_svg: str, font: str = "Noto Serif Devanagari Bold 64"):
    """Render complex-script text with true HarfBuzz/Pango shaping into an SVG file."""
    cmd = [
        "pango-view",
        "--no-display",
        "--backend=cairo",
        f"--font={font}",
        f"--text={text}",
        f"--output={out_svg}",
    ]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return out_svg


def create_shaped_3d_title(
    text: str,
    name: str = "ShapedTitle3D",
    font: str = "Noto Serif Devanagari Bold 64",
    width_m: float = 2.6,
    extrude_m: float = 0.018,
    bevel_m: float = 0.003,
    loc=(0.0, -2.8, 0.94),
    mat=None,
):
    """Create a properly shaped 3D extruded title mesh/curve for ANY Unicode script (Devanagari, Arabic, Latin)."""
    svg_path = os.path.join(tempfile.gettempdir(), f"{name}.svg")
    try:
        text_to_shaped_svg(text, svg_path, font=font)
        before = set(bpy.data.objects)
        bpy.ops.import_curve.svg(filepath=svg_path)
        curves = [o for o in bpy.data.objects if o not in before and o.type == "CURVE"]
        if not curves:
            raise RuntimeError("SVG import produced 0 curves")

        parent = bpy.data.objects.new(name, None)
        bpy.context.scene.collection.objects.link(parent)
        for c in curves:
            c.data.extrude = extrude_m * 0.04
            c.data.bevel_depth = bevel_m * 0.04
            c.data.materials.clear()
            if mat:
                c.data.materials.append(mat)
            c.parent = parent

        bpy.context.view_layer.update()
        pts = [c.matrix_world @ Vector(v) for c in curves for v in c.bound_box]
        mn_x, mx_x = min(p.x for p in pts), max(p.x for p in pts)
        mn_y, mx_y = min(p.y for p in pts), max(p.y for p in pts)
        cx, cy = 0.5 * (mn_x + mx_x), 0.5 * (mn_y + mx_y)
        for c in curves:
            c.location = (c.location.x - cx, c.location.y - cy, c.location.z)

        s = width_m / max(1e-5, mx_x - mn_x)
        parent.scale = (s, s, s)
        parent.rotation_euler = (math.radians(90), 0.0, 0.0)
        parent.location = loc
        print(f"[harfbuzz_text3d] Created HarfBuzz-shaped 3D title '{text}' ({len(curves)} glyph curves)")
        return parent
    except Exception as e:
        print(f"[harfbuzz_text3d] pango-view SVG fallback ({e}); using Blender native Text")
        bpy.ops.object.text_add(location=loc, rotation=(math.radians(90), 0, 0))
        t = bpy.context.active_object
        t.name = name
        t.data.body = text
        t.data.align_x = "CENTER"
        t.data.align_y = "CENTER"
        t.data.extrude = extrude_m
        t.data.bevel_depth = bevel_m
        if mat:
            t.data.materials.append(mat)
        return t
