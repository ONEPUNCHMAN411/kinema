#!/usr/bin/env python
"""Measure the six joins of the v4 film and write the contact strip.

Each join is the last frame of one shot and the first frame of the next, read from the rendered
film (so what is measured is what a viewer sees, not what the bakes intended). The numbers are the
ones `docs/FLAGSHIP-V4-LOOK.md` records: ink bounding box, mean luminance, and edge sharpness.

    target/venv/Scripts/python packages/compose/examples/flagship-v4/joins.py target/film-v4/flagship-v4.mp4
"""
import json
import sys

import cv2
import numpy as np

# Film frames where each shot ends: SHOT_START + length of the shot that starts there.
BOUNDS = [216, 456, 720, 936, 1152, 1392]
NAMES = ["1 → 2 phrase becomes chip", "2 → 3 text swap in field", "3 → 4 row becomes pill",
         "4 → 5 container morph", "5 → 6 speed blur", "6 → 7 through black"]

# The carried object on each join, as (x0, y0, x1, y1). Measuring the whole frame is no longer the
# join test: since the leader strip runs across every frame, the frame's ink box is the strip's, not
# the object's. These are the rects the join is actually about; join 5 has None because both sides
# are deliberately blurred, and join 6 is a luminance test on black.
REGIONS = [
    (120, 400, 600, 600),    # the chip, at 160,452 → 492,556
    (140, 540, 1420, 760),   # the field, at 160,600 → 1400,720
    (300, 700, 1000, 1000),  # the hero pill, at 340,760 → 940,940
    (300, 700, 1000, 1000),  # the same hero pill in shot 5
    None,
    None,
]


def frame_at(cap, index):
    cap.set(cv2.CAP_PROP_POS_FRAMES, index)
    ok, img = cap.read()
    return img if ok else None


def stats(img):
    grey = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
    ink = grey < 200
    if ink.any():
        ys, xs = np.where(ink)
        box = [int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())]
    else:
        box = None
    return {
        "lum": round(float(grey.mean()), 1),
        "box": box,
        "sharp": round(float(cv2.Laplacian(grey, cv2.CV_64F).var()), 1),
        "ink_px": int(ink.sum()),
    }


def main(path):
    cap = cv2.VideoCapture(path)
    rows, strip = [], []
    for bound, name in zip(BOUNDS, NAMES):
        out, inn = frame_at(cap, bound - 1), frame_at(cap, bound)
        if out is None or inn is None:
            raise SystemExit(f"cannot read frames around {bound}")
        a, b = stats(out), stats(inn)
        dx = dy = None
        if a["box"] and b["box"]:
            dx, dy = b["box"][0] - a["box"][0], b["box"][1] - a["box"][1]
        region = REGIONS[len(rows)]
        held = None
        if region:
            x0, y0, x1, y1 = region
            ao, bo = stats(out[y0:y1, x0:x1]), stats(inn[y0:y1, x0:x1])
            held = {
                "out_lum": ao["lum"], "in_lum": bo["lum"], "dlum": round(bo["lum"] - ao["lum"], 1),
                "d_ink_px": bo["ink_px"] - ao["ink_px"],
                "dx": (bo["box"][0] - ao["box"][0]) if (ao["box"] and bo["box"]) else None,
                "dy": (bo["box"][1] - ao["box"][1]) if (ao["box"] and bo["box"]) else None,
            }
        rows.append({"frame": bound, "join": name, "out": a, "in": b, "dx": dx, "dy": dy, "carried": held})
        pair = np.vstack([out, np.full((6, out.shape[1], 3), 255, np.uint8), inn])
        strip.append(cv2.resize(pair, (760, int(pair.shape[0] * 760 / pair.shape[1]))))

    width = max(s.shape[1] for s in strip)
    strip = [cv2.copyMakeBorder(s, 0, 0, 0, width - s.shape[1], cv2.BORDER_CONSTANT, value=(255, 255, 255)) for s in strip]
    sheet = np.vstack([np.hstack([s, np.full((s.shape[0], 8, 3), 255, np.uint8)]) for s in strip])
    cv2.imwrite("target/film-v4/stills/joins.png", sheet)
    cv2.imwrite("target/film-v4/stills/joins-small.png", cv2.resize(sheet, (1200, int(sheet.shape[0] * 1200 / sheet.shape[1]))))
    print(json.dumps(rows, indent=1))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "target/film-v4/flagship-v4.mp4")
