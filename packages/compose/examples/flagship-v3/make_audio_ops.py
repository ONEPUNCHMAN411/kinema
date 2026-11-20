"""Turn the cue sheet into the film's audio layers.

    python make_audio_ops.py <sheet.json> <project-dir> > audio.ops.json

What the arrangement is, and why:

- **One bed, with a hole.** A continuous bed under the whole film flattened the comp's loudness range
  to 2.13 LU, under `AUDIO-FLAT`'s 6 LU gate. The bed is cut in two around the largest impact (the
  timpani at 13.2 s) and the second piece resumes further into the same file by exactly as far as it
  resumes along the timeline, so it is one performance with a hole, which `AUDIO-SAME` accepts as one
  sound. The bed sits at -18 dB, so the impacts are peaks rather than texture.
- **Each cue is as long as its sound.** The cue sheet leaves a trim end open when the engine does not
  need to bound a tail; reading that as "to the end of the film" placed a 0.44 s whoosh as a 24 s
  layer. Lengths come from `kin audio audit`.
- **The sourcing role travels with the cue** (`audio.cue`), so the mix gate can tell a 29 ms tick from
  an unnamed effect that has no room around it.
- **No role repeats a file.** Round-robin means distinct; a second identical whoosh in the same role is
  what `AUDIO-SAME` exists to catch, so the repeat is dropped here rather than reported later.

Needs the `kin` binary on PATH or in KINEMA_KIN.
"""

import json
import os
import subprocess
import sys

GAINS = {"impact": -3.0, "whoosh": -5.0, "riser": -7.0, "tick": -4.0, "bed": -18.0}
HOLE = (11.0, 15.5)
BED_END = 27.0
K = os.environ.get("KINEMA_KIN", "kin")


def audit_length(path: str) -> float:
    r = subprocess.run([K, "audio", "audit", "--file", path], capture_output=True, text=True)
    try:
        files = json.loads(r.stdout).get("files") or []
        return float(files[0]["audio"]["duration"]) if files else 0.0
    except Exception:
        return 0.0


def layer(lid, asset, at, dur, off, cue, gain, fade_in, fade_out, reason):
    return {"op": "insert-layer", "comp": "main", "layer": {
        "id": lid, "kind": "audio", "start": round(at, 3), "duration": round(dur, 3),
        "transform": {}, "opacity": 1.0, "blend": "normal", "source": asset,
        "audio": {"role": "bed" if cue == "bed" else "sfx", "cue": cue, "offset": round(off, 3),
                  "gain_db": gain, "fade_in": fade_in, "fade_out": fade_out}},
        "reason": reason}


def main(sheet_path: str, project: str) -> None:
    sheet = json.load(open(sheet_path, encoding="utf-8"))
    pool = os.path.join(project, "assets", "audio")
    assets = {}
    for role in os.listdir(pool):
        d = os.path.join(pool, role)
        if os.path.isdir(d):
            for name in os.listdir(d):
                if name.endswith(".wav"):
                    assets[name] = name[: -len(".wav")]
    ops, used, bed_done = [], {}, False
    for i, c in enumerate(sheet.get("cues", []), 1):
        role = c["role"]
        stem = os.path.basename(c["file"].replace("\\", "/"))
        if role == "bed":
            if bed_done or "bed-room.wav" not in assets:
                continue
            bed_done = True
            ops.append(layer("bed-a", "bed-room", 0.0, HOLE[0], 0.0, "bed", GAINS["bed"], 0.6, 0.2,
                             "one performance, cut around the largest impact"))
            ops.append(layer("bed-b", "bed-room", HOLE[1], BED_END - HOLE[1], HOLE[1], "bed",
                             GAINS["bed"], 0.2, 1.5,
                             "the same bed resumes past the hole; the title holds without it"))
            continue
        asset = assets.get(stem)
        if asset is None or asset in used.get(role, ()):
            continue
        used.setdefault(role, set()).add(asset)
        file_len = audit_length(os.path.join(pool, role, stem))
        trim = c.get("trim")
        off = float(trim[0]) if trim else 0.0
        end = float(trim[1]) if trim and trim[1] is not None else file_len
        at = float(c["at"])
        dur = min(min(end, file_len) - off, 28.0 - at)
        if dur <= 0.01:
            continue
        ops.append(layer("sfx-%s-%d" % (role, i), asset, at, dur, off, role,
                         GAINS.get(role, -6.0), 0.0 if role == "impact" else 0.03, 0.03,
                         "%s cue from the measured picture (kin events)" % role))
    json.dump(ops, sys.stdout, indent=1)
    sys.stdout.write("\n")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("usage: make_audio_ops.py <sheet.json> <project-dir>")
    main(sys.argv[1], sys.argv[2])
