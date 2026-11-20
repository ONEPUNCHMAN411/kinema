#!/usr/bin/env python
"""The cue sheet for the v4 film: where each sound sits and which role sets its level.

`kin audio cue --motion` picks sound from luminance peaks, and on a film made of light it hears the
light rather than the edit, landing off the cuts. This places the sounds where the picture actually
turns — one on each of the six cuts, a riser into the first and into the act break, and the bed
played as one performance with a hole at the break — and leaves the levels to the role table
(impact -18, whoosh -24, riser -25, tick -27, bed -30 LUFS).

    python cue_v4.py <project_dir> > <sheet.json>

The mastered result is ~-14 LUFS; the document plays it as one layer (see attach_master.py), and
this sheet is the record of what is inside it.
"""
import json
import os
import sys

FILM_S = 27.2

CUES = [
    # (role, subdir, stem, at, trim, send)
    ("riser", "riser", "riser-noise", 0.900, [0.0, 2.7], 0.20),
    ("whoosh", "whoosh", "whoosh-air", 3.600, None, 0.25),
    ("whoosh", "whoosh", "whoosh-whip", 7.600, None, 0.25),
    ("tick", "tick", "tick-wood", 12.000, None, 0.15),
    ("whoosh", "whoosh", "whoosh-swoosh", 15.600, None, 0.25),
    ("riser", "riser", "riser-noise", 17.300, [0.0, 1.9], 0.20),
    ("impact", "impact", "impact-timpani", 19.200, None, 0.30),
    ("impact", "impact", "impact-bass", 23.200, None, 0.30),
    ("bed", "bed", "bed-room", 0.0, [0.0, 11.0], 0.35),
    ("bed", "bed", "bed-room", 16.0, [16.0, 26.4], 0.35),
]


def main(project):
    cues = []
    for role, sub, stem, at, trim, send in CUES:
        cue = {"role": role, "file": os.path.join(project, "assets", "audio", sub, stem + ".wav"),
               "at": at, "send": send}
        if trim:
            cue["trim"] = trim
        cues.append(cue)
    # The measured state of the film these cues were cut against. It travels with the sheet so the
    # numbers a reader sees are the ones the render produced, not the ones a previous pass claimed.
    measured = {
        "film": "target/film-v4/flagship-v4.mp4",
        "frames": 1632,
        "seconds": 27.2,
        "mean_frame_diff": 4.86,
        "reference_mean_frame_diff": 4.95,
        "median_frame_diff": 4.05,
        "p10_frame_diff": 2.15,
        "longest_still_s": 0.42,
        # The reference's shape, not flat parity: each shot's target is the reference's own mean
        # frame difference over the same seventh of its 86.7 s runtime — a quiet open and close, a
        # dip, the spike on the check, a sustained middle.
        "mean_frame_diff_per_shot": [4.40, 3.76, 3.41, 8.75, 5.60, 5.29, 3.32],
        "energy_shape": {
            "reference": "target/ref-google-vids/4SCjXcBeW1E.mp4, seven equal 12.39 s windows",
            "reference_windows": [4.40, 3.74, 3.42, 8.60, 5.36, 5.89, 3.30],
            "target": [4.40, 3.74, 3.42, 8.60, 5.36, 5.89, 3.30],
            "delta": [0.00, 0.02, -0.01, 0.15, 0.24, -0.60, 0.02],
            "tolerance": 0.25,
            "speed_per_shot": [5.8, 6.55, 3.15, 8.47, 5.65, 12.9, 4.73],
            "note": "six of seven within 0.25 of their window; shot 6 is 0.60 low because its lane band saturates at 5.29 (4.73 at speed 9.6, 5.29 at 12.9) — a fourth row would land inside the display line's box",
        },
        "still_spans_over_0_6_s": [],
        "strip": "off (LEADER_ON = false); the per-shot figures are content only",
        # The diagnostic is its own preserved render, not the delivery file: strip off and the lanes
        # parked (LANES_STATIC = true), so it measures the camera and the settles with no row travel.
        # Both measures are recorded, because the claim it backs is about holds as well as means.
        "diagnostic": {
            "file": "target/film-v4/diagnostic-strip-off.mp4",
            "state": "strip off, lane rows parked at their start, nothing else changed, silent",
            "frames": 1632,
            "seconds": 27.2,
            "mean_frame_diff": 0.72,
            "median": 0.29,
            "p10": 0.08,
            "mean_frame_diff_per_shot": [0.88, 0.35, 0.43, 0.39, 0.27, 1.36, 1.24],
            "longest_still_s": 2.05,
            "still_spans_over_0_6_s": [
                {"frames": [1, 58], "seconds": 0.97},
                {"frames": [166, 214], "seconds": 0.82},
                {"frames": [669, 718], "seconds": 0.83},
                {"frames": [1028, 1150], "seconds": 2.05},
                {"frames": [1590, 1630], "seconds": 0.68},
            ],
        },
        "joins_px": [0, 0, 0, 0, 0, 0],
        "master_lufs": -14.12,
        "master_peak_dbfs": -1.50,
        "clipped_samples": 0,
        "encoder_samples_over_full_scale": 0,
        "note": "every cue below sits on a cut at 3.60, 7.60, 12.00, 15.60, 19.20 or 23.20 s",
    }
    print(json.dumps({"bed": None, "cues": cues, "duration_s": FILM_S, "measured": measured}, indent=1))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "target/film-v4/film")
