#!/usr/bin/env bash
# Measure the newest bake of one shot, without rendering the film.
#
#   packages/compose/examples/flagship-v4/measure-shot.sh 4
#
# `kin compose bake` writes its frames to .kinema/cache/compose/<comp>/<hash>/, so the most recently
# written directory for that comp is the bake just made. Camera, rows and objects are all inside the
# bake, so this is the shot's own motion — the film adds only the cut and the encode.
set -euo pipefail
n="$1"
dir="$(ls -1dt target/film-v4/film/.kinema/cache/compose/v4-shot${n}/*/ | head -1)"
PYTHONIOENCODING=utf-8 target/venv/Scripts/python \
  packages/compose/examples/flagship-v4/motion.py "${dir}" --fps 60 |
  target/venv/Scripts/python -c '
import json, sys
d = json.load(sys.stdin)
s = d["shots"][0]
print("shot %s: mean %.2f median %.2f p10 %.2f min %.2f | longest still %s | %d frames" % (
    sys.argv[1], s["mean"], s["median"], s["p10"], s["min"],
    d["longest_still"] and d["longest_still"]["seconds"], d["frames"]))
' "${n}"
