#!/usr/bin/env python
"""Measure motion energy and hold spans per shot on a finished mp4.

The number that matters is mean absolute frame-to-frame difference at full frame size, in 8-bit
levels: the same measure `docs/FLAGSHIP-V4-LOOK.md` quotes for the reference clip. It is read from
the encoded film, so it counts what survives compression, not what the bakes intended.

    target/venv/Scripts/python packages/compose/examples/flagship-v4/motion.py target/film-v4/flagship-v4.mp4
    target/venv/Scripts/python packages/compose/examples/flagship-v4/motion.py target/ref-google-vids/4SCjXcBeW1E.mp4 --bounds ""

``--bounds`` are the film frames where each shot ends; with no bounds the whole clip is one shot.
A still span is a run of consecutive frames whose difference is under ``--still`` levels; the span
is reported in seconds at the clip's own frame rate.
"""
import argparse
import glob
import json
import os

import cv2
import numpy as np

FILM_BOUNDS = [216, 456, 720, 936, 1152, 1392, 1632]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("path")
    ap.add_argument("--bounds", default=None, help="comma separated end frames; empty = whole clip")
    ap.add_argument("--still", type=float, default=0.5, help="levels below which a frame is held")
    ap.add_argument("--fps", type=float, default=60.0, help="frame rate for a bake directory")
    args = ap.parse_args()

    # A bake directory holds the shot's own frames as PNGs, so a shot can be measured before the
    # film is rendered: the same measure, one shot at a time, in seconds instead of ten minutes.
    frames = None
    if os.path.isdir(args.path):
        files = sorted(glob.glob(os.path.join(args.path, "frame-*.png")))
        if not files:
            raise SystemExit(f"no frame-*.png in {args.path}")
        frames = [cv2.imread(p, cv2.IMREAD_GRAYSCALE) for p in files]
        bounds = [len(frames)] if args.bounds is None else [int(x) for x in args.bounds.split(",") if x.strip()]
        fps = args.fps
    else:
        bounds = FILM_BOUNDS if args.bounds is None else [int(x) for x in args.bounds.split(",") if x.strip()]
        cap = cv2.VideoCapture(args.path)
        fps = cap.get(cv2.CAP_PROP_FPS) or 60.0
    diffs, prev, index = [], None, 0
    if frames is not None:
        for grey in frames:
            grey = grey.astype(np.int16)
            if prev is not None:
                diffs.append(float(np.abs(grey - prev).mean()))
            prev = grey
            index += 1
    else:
        while True:
            ok, img = cap.read()
            if not ok:
                break
            grey = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY).astype(np.int16)
            if prev is not None:
                diffs.append(float(np.abs(grey - prev).mean()))
            prev = grey
            index += 1

    shots = []
    start = 0
    for end in bounds:
        # diffs[i] is the change from frame i to i+1; a shot's own motion excludes the change that
        # crosses its outgoing cut, which belongs to the join and is measured by joins.py.
        window = diffs[start:max(start, end - 1)]
        if window:
            arr = np.array(window)
            shots.append({
                "frames": [start, end - 1],
                "mean": round(float(arr.mean()), 2),
                "median": round(float(np.median(arr)), 2),
                "p10": round(float(np.percentile(arr, 10)), 2),
                "min": round(float(arr.min()), 2),
                "max": round(float(arr.max()), 2),
                "changed_gt_12_pct": round(float((arr > 12).mean() * 100), 1),
            })
        start = end

    spans, run = [], 0
    for i, d in enumerate(diffs):
        if d < args.still:
            run += 1
        else:
            if run:
                spans.append((i - run, i - 1))
            run = 0
    if run:
        spans.append((len(diffs) - run, len(diffs) - 1))
    spans = [{"frames": [a, b], "seconds": round((b - a + 1) / fps, 2)} for a, b in spans]
    longest = max(spans, key=lambda s: s["seconds"]) if spans else None
    arr = np.array(diffs) if diffs else np.zeros(1)

    out = {
        "file": args.path,
        "frames": index,
        "fps": round(fps, 3),
        "seconds": round(index / fps, 2),
        "still_below_levels": args.still,
        "film": {
            "mean": round(float(arr.mean()), 2),
            "median": round(float(np.median(arr)), 2),
            "p10": round(float(np.percentile(arr, 10)), 2),
            "changed_gt_12_pct": round(float((arr > 12).mean() * 100), 1),
        },
        "shots": shots,
        "still_spans": spans,
        "longest_still": longest,
        "still_spans_over_1s": [s for s in spans if s["seconds"] > 1.0],
    }
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
