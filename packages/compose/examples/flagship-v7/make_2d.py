"""The v7 film's 2D pieces, as Kinema-native comps (ops for `kin apply`).

Two pieces play full-frame inside the 3D flight, joined by a plane lock: the drone flies at a panel
until it exactly fills the frame, the main comp cuts to the 2D comp on that frame (the panel showed the
2D comp's first frame, pixel for pixel), the comp plays, and the main comp cuts back to the 3D film on a
frame where the panel shows the comp's last frame. Both joins are on identical pixels with the camera
at rest, and the 2D side starts moving on its first frame.

  check  (3.2 s)  the camera curve is checked and smoothed; the checks tick in; "0 errors"
  make   (4.0 s)  ops land in a column while a little film assembles beside them; then an alert

Type: Inter (display, 400/600) and JetBrains Mono (data, 400/500), the 3D film's two families, now in
the engine's bundle. One accent: ember. Motion: the bell for moves, the glide for arrivals, char and
line staggers from kinetic-type; one settle in the whole film and it is not here.

    python -I make_2d.py <out_ops.json>
"""

import json
import sys

W, H = 1920, 1080
BG = "#0A0F18"
INK = "#EEEBE5"
MUTED = "#8E8A84"
DIM = "#55524D"
EMBER = "#FF8A3D"
BELL = "bezier(0.333,0,0.667,1)"
GLIDE = "bezier(0.22,0.61,0.36,1)"
EASE_IN = "bezier(0.6,0,0.833,0.6)"
HOLD = "hold"


def kf(*pairs, ease=BELL):
    return {"kf": [[t, v] for t, v in pairs], "ease": ease}


def text(id_, s, at, size, font="Inter", weight=400, color=INK, start=0.0, dur=None, align="center", anim=None, opacity=None, tracking=0.0):
    t = {"string": s, "size": size, "font": font, "weight": weight, "color": color, "align": align, "tracking": tracking}
    if anim is not None:
        t["anim"] = anim
    layer = {"id": id_, "kind": "text", "start": start, "duration": dur, "transform": {"position": list(at)}, "text": t}
    if opacity is not None:
        layer["opacity"] = opacity
    return layer


def rect(id_, at, size, color=None, start=0.0, dur=None, stroke=None, opacity=None, masks=None, radius=0.0):
    sh = {"kind": "rect", "size": list(size), "radius": radius}
    if color is not None:
        sh["color"] = color
    if stroke is not None:
        sh["stroke"] = stroke
    layer = {"id": id_, "kind": "shape", "start": start, "duration": dur, "transform": {"position": list(at)}, "shape": sh}
    if opacity is not None:
        layer["opacity"] = opacity
    if masks:
        layer["masks"] = masks
    return layer


def path(id_, at, size, points, stroke, start=0.0, dur=None, masks=None, opacity=None):
    layer = {"id": id_, "kind": "shape", "start": start, "duration": dur, "transform": {"position": list(at)},
             "shape": {"kind": "path", "size": list(size), "points": [list(p) for p in points], "stroke": stroke}}
    if masks:
        layer["masks"] = masks
    if opacity is not None:
        layer["opacity"] = opacity
    return layer


def solid(id_, color, dur, opacity=None):
    layer = {"id": id_, "kind": "solid", "start": 0.0, "duration": dur, "solid": {"color": color}}
    if opacity is not None:
        layer["opacity"] = opacity
    return layer


def fill_durations(layers, dur):
    for l in layers:
        if l["duration"] is None:
            l["duration"] = round(dur - l["start"], 4)
    return layers


def bell(x):
    """cubic-bezier(0.333, 0, 0.667, 1) at x (the corpus bell), for sampling the smooth curve."""
    lo, hi = 0.0, 1.0
    for _ in range(40):
        s = (lo + hi) / 2
        bx = 3 * (1 - s) ** 2 * s * 0.333 + 3 * (1 - s) * s * s * 0.667 + s ** 3
        lo, hi = (s, hi) if bx < x else (lo, s)
    s = (lo + hi) / 2
    return 3 * (1 - s) * s * s + s ** 3


def check_piece():
    dur = 3.2
    GW, GH = 1200, 420
    gx, gy = 960, 470  # graph box centre
    kinks = [0, 0.18, 0.42, 0.5, 0.78, 1]
    vals = [0, 0.32, 0.36, 0.7, 0.74, 1]
    kinked = [(x * GW, GH - v * GH) for x, v in zip(kinks, vals)]
    smooth = [(i / 48 * GW, GH - bell(i / 48) * GH) for i in range(49)]
    # The scan: from the graph's left edge to its right, 0.35 -> 1.5 s, on the bell.
    s0, s1 = -GW / 2 - 20, GW / 2 + 20
    m_k = [{"id": "ahead", "shape": {"type": "rect", "size": [GW + 200, GH + 200]}, "mode": "add",
            "position": kf((0.35, [s0 + (GW + 200) / 2, 0]), (1.5, [s1 + (GW + 200) / 2, 0]))}]
    m_s = [{"id": "behind", "shape": {"type": "rect", "size": [GW + 200, GH + 200]}, "mode": "add",
            "position": kf((0.35, [s0 - (GW + 200) / 2, 0]), (1.5, [s1 - (GW + 200) / 2, 0]))}]
    stroke = lambda: {"width": 7, "color": EMBER, "cap": "round"}
    layers = [
        solid("bg", BG, dur),
        text("head", "op 052 · set-key", (960, 118), 30, font="JetBrains Mono", weight=500, color=MUTED),
        rect("x-axis", (gx, gy + GH / 2), (GW, 3), color=DIM),
        rect("y-axis", (gx - GW / 2, gy), (3, GH), color=DIM),
        path("kinked", (gx, gy), (GW, GH), kinked, stroke(), masks=m_k),
        path("smooth", (gx, gy), (GW, GH), smooth, stroke(), masks=m_s),
        rect("scan", (gx, gy), (5, GH + 70), color=INK,
             opacity=kf((0.0, 0.0), (0.3, 0.0), (0.4, 1.0), (1.45, 1.0), (1.6, 0.0))),
        # moves with the scan: its own position track on the same ease and times
    ]
    layers[-1]["transform"]["position"] = kf((0.35, [gx + s0, gy]), (1.5, [gx + s1, gy]))
    layers += [
        text("kinks", "CAMERA-LINEAR · 3 kinks", (960, 770), 32, font="JetBrains Mono", weight=500, color=EMBER,
             opacity=kf((0.0, 1.0), (1.45, 1.0), (1.65, 0.0))),
        text("checks", "CAMERA-JERK ok   EASE-FLAT ok   PALETTE ok   READ ok   SHUTTER ok", (960, 770), 30,
             font="JetBrains Mono", weight=400, color=MUTED, start=1.6,
             anim={"type": "rise", "unit": "word", "stagger": 0.07, "duration": 0.4, "distance": 18, "ease": GLIDE}),
        text("errors", "kin check · 0 errors", (960, 885), 76, weight=600, color=INK, start=2.05,
             anim={"type": "rise", "unit": "char", "stagger": 0.022, "duration": 0.42, "distance": 26, "ease": GLIDE}),
        rect("rule", (960, 948), (560, 6), color=EMBER, start=2.45,
             masks=[{"id": "draw", "shape": {"type": "rect", "size": [600, 40]}, "mode": "add",
                     "position": kf((0.0, [-600, 0]), (0.45, [0, 0]), ease=GLIDE)}]),
    ]
    fill_durations(layers, dur)
    body = {"op": "create-comp", "comp": "check2d_body", "size": [W, H], "duration": dur,
            "reason": "the check, flat: the kinked camera curve is scanned smooth, the checks tick in, 0 errors lands", "layers": layers}
    # The whole piece drifts 3 % closer over its length, starting and ending at rest (the joins are still).
    outer = {"op": "create-comp", "comp": "check2d", "size": [W, H], "duration": dur,
             "reason": "plane-locked 2D piece 1: the drone has flown into the check card",
             "layers": [{"id": "body", "kind": "comp", "source": "check2d_body", "start": 0.0, "duration": dur,
                         "transform": {"position": [960, 540], "scale": kf((0.0, [1.0, 1.0]), (dur, [1.03, 1.03]))}}]}
    return [body, outer], dur


def make_piece():
    dur = 4.0
    lx, rx = 470, 1330  # left column centre, stage centre
    ops_lines = [
        '{ "op": "create-comp", "comp": "main" }',
        '{ "op": "insert-layer", "kind": "solid" }',
        '{ "op": "insert-layer", "kind": "shape" }',
        '{ "op": "insert-layer", "kind": "text" }',
        '{ "op": "set-prop", "path": "text.anim" }',
        '{ "op": "set-key", "ease": "bell" }',
    ]
    layers = [
        solid("bg", BG, dur),
        text("prompt", "› kin apply --ops film.json", (960, 118), 30, font="JetBrains Mono", weight=500, color=MUTED),
    ]
    land = [0.25 + 0.22 * i for i in range(len(ops_lines))]
    for i, (line, t0) in enumerate(zip(ops_lines, land)):
        layers.append(text(f"op{i}", line, (lx, 330 + i * 62), 24, font="JetBrains Mono", weight=400, color=INK if i % 2 == 0 else MUTED,
                           start=t0, anim={"type": "reveal", "unit": "char", "stagger": 0.006, "duration": 0.12, "ease": GLIDE}))
    sw, sh = 720, 405
    layers += [
        # The stage draws its own frame, then fills as each op lands.
        rect("stage-line", (rx, 470), (sw, sh), stroke={"width": 3, "color": DIM, "trim_start": 0.0,
             "trim_end": kf((0.0, 0.0), (0.2, 0.0), (0.8, 1.0), ease=GLIDE)}),
        rect("stage", (rx, 470), (sw - 6, sh - 6), color="#121A28", start=land[1],
             opacity=kf((0.0, 0.0), (0.25, 1.0), ease=GLIDE)),
        {"id": "disc", "kind": "shape", "start": land[2], "duration": None,
         "transform": {"position": [rx - 170, 450], "scale": kf((0.0, [0.0, 0.0]), (0.45, [1.0, 1.0]), ease=GLIDE)},
         "shape": {"kind": "ellipse", "size": [150, 150], "color": EMBER}},
        text("word", "frame", (rx + 90, 455), 110, weight=600, color=INK, start=land[3],
             anim={"type": "rise", "unit": "char", "stagger": 0.03, "duration": 0.42, "distance": 30, "ease": GLIDE}),
        rect("track", (rx, 625), (sw - 80, 6), color=DIM, start=land[4]),
        rect("play", (rx, 625), (sw - 80, 6), color=EMBER, start=land[5],
             masks=[{"id": "fill", "shape": {"type": "rect", "size": [sw - 60, 30]}, "mode": "add",
                     "position": kf((0.0, [-(sw - 60), 0]), (0.9, [0, 0]))}]),
    ]
    # The alert breaks in: the room dims, a rule and a line of type, a dot that blinks.
    a0 = 2.65
    layers += [
        solid("dim", "#000000", dur, opacity=kf((0.0, 0.0), (a0, 0.0), (a0 + 0.3, 0.8), ease=BELL)),
        rect("alert-top", (960, 470), (900, 4), color=EMBER, start=a0 + 0.1,
             masks=[{"id": "wipe", "shape": {"type": "rect", "size": [940, 30]}, "mode": "add",
                     "position": kf((0.0, [-940, 0]), (0.4, [0, 0]), ease=GLIDE)}]),
        text("alert", "Signal: unknown object approaching", (960, 540), 54, weight=600, color=INK, start=a0 + 0.2,
             anim={"type": "rise", "unit": "word", "stagger": 0.07, "duration": 0.4, "distance": 22, "ease": GLIDE}),
        rect("alert-bottom", (960, 612), (900, 4), color=EMBER, start=a0 + 0.1,
             masks=[{"id": "wipe", "shape": {"type": "rect", "size": [940, 30]}, "mode": "add",
                     "position": kf((0.0, [940, 0]), (0.4, [0, 0]), ease=GLIDE)}]),
        {"id": "blink", "kind": "shape", "start": a0 + 0.2, "duration": None, "transform": {"position": [960, 410]},
         "opacity": {"kf": [[0.0, 1.0], [0.35, 0.0], [0.6, 1.0], [0.95, 0.0], [1.15, 1.0]], "ease": HOLD},
         "shape": {"kind": "ellipse", "size": [22, 22], "color": EMBER}},
    ]
    fill_durations(layers, dur)
    body = {"op": "create-comp", "comp": "make2d_body", "size": [W, H], "duration": dur,
            "reason": "Kinema making a film, flat: ops land, the stage assembles, then the alert", "layers": layers}
    outer = {"op": "create-comp", "comp": "make2d", "size": [W, H], "duration": dur,
             "reason": "plane-locked 2D piece 2: the drone has flown into the amphitheatre's centre screen",
             "layers": [{"id": "body", "kind": "comp", "source": "make2d_body", "start": 0.0, "duration": dur,
                         "transform": {"position": [960, 540], "scale": kf((0.0, [1.0, 1.0]), (dur, [1.03, 1.03]))}}]}
    return [body, outer], dur


def main(out):
    ops = []
    durations = {}
    for name, fn in (("check2d", check_piece), ("make2d", make_piece)):
        o, d = fn()
        ops += o
        durations[name] = d
    json.dump(ops, open(out, "w", encoding="utf-8"), indent=1, ensure_ascii=False)
    print(json.dumps({"ops": len(ops), "durations": durations}))


if __name__ == "__main__":
    main(sys.argv[1])
