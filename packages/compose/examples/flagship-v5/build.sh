#!/usr/bin/env bash
# Kinema launch film v5: one continuous take, 30 s at 60 fps, built with Kinema's own verbs.
#
#   ./packages/compose/examples/flagship-v5/build.sh
#
# Steps: fetch the CC0/OFL assets; edit, place and master the score; bake the film (one compose
# asset, 1800 frames, GPU); record every third-party asset with its licence; assemble `main` as one
# video layer plus the mastered score; `kin check`; render the mp4 with its mix; write the credits.
#
# The recorded audio (assets/audio/*.wav with their .json pins) comes from `kin assets audio pull`;
# see docs/HANDOFF-2026-11-20-flagship-v5.md for the searches and indices that produced them.
# Outputs go to FLAGSHIP_OUT (default target/film-v5). Nothing is committed.

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../../.." && pwd)"
KIN="${KIN:-$REPO/target/release/kin}"
[ -x "$KIN" ] || [ -x "$KIN.exe" ] || { echo "build.sh: no kin binary at $KIN" >&2; exit 1; }
command -v bun >/dev/null || { echo "build.sh: Bun is not on PATH" >&2; exit 1; }

OUT="${FLAGSHIP_OUT:-$REPO/target/film-v5}"
PROJ="${FLAGSHIP_PROJ:-$OUT/film}"
export KINEMA_GL="${KINEMA_GL:-gpu}"
mkdir -p "$OUT"
step() { echo "== $*" >&2; }
T0=$(date +%s)
cd "$REPO"

step "assets: fonts and HDRIs (CC0 / OFL)"
"$HERE/fetch_assets.sh" >/dev/null
for f in music typing whoosh tick deep_whoosh impact; do
  [ -f "$HERE/assets/audio/$f.wav" ] || { echo "build.sh: missing assets/audio/$f.wav (see the handoff)" >&2; exit 1; }
done

step "score: edit, place, master to -16 LUFS"
python -I "$HERE/score.py" "$HERE/assets/audio" "$OUT/premix.wav" "$OUT/score-sheet.json"
# -16 LUFS: the user heard -14 as slightly loud (2026-11-20).
"$KIN" audio master --in "$OUT/premix.wav" -o "$OUT/master.wav" --lufs -16 > "$OUT/master.json"

step "project"
[ -f "$PROJ/doc.json" ] || "$KIN" new "$PROJ" >/dev/null

step "assets: record each with its licence"
python -I - "$HERE/assets/audio" > "$OUT/assets.sh" <<'PY'
import json, os, shlex, sys
d = sys.argv[1]
for name in ["music", "typing", "whoosh", "tick", "deep_whoosh", "impact"]:
    pin = json.load(open(os.path.join(d, name + ".json"), encoding="utf-8"))
    print(" ".join(shlex.quote(x) for x in [
        "asset", "add", os.path.join(d, name + ".wav"), "--kind", "audio", "--id", "v5-" + name.replace("_", "-"),
        "--spdx", pin["spdx"], "--author", pin.get("creator") or "unknown",
        "--source-url", pin.get("landing_url") or pin.get("source") or ""]))
PY
while read -r line; do
  eval "\"$KIN\" $line --project \"$PROJ\"" >/dev/null 2>&1 || true
done < "$OUT/assets.sh"
# The mastered score carries the music's licence (CC BY 3.0): credit the composer, link the source.
"$KIN" asset add "$OUT/master.wav" --project "$PROJ" --kind audio --id v5-score --spdx CC-BY-3.0 \
  --author "graham_makes; edit and mix by Kinema" \
  --source-url "https://freesound.org/people/graham_makes/sounds/449722" > "$OUT/score-asset.json"

step "brief: the craft skills this film needs, recorded before the check grades them"
"$KIN" brief --for "a 30 second cinematic launch film for Kinema: one continuous 3D take, glass and light, kinetic type, a recorded orchestral score cut to its hit, recorded sound effects" \
  --project "$PROJ" --save > "$OUT/brief.json"

step "bake: the film, one compose asset, 1800 frames"
( cd "$PROJ" && "$KIN" compose add "../../../packages/compose/examples/flagship-v5/film.tsx" \
    --comp v5 --as v5-film -o add.ops.json >/dev/null )
"$KIN" apply --project "$PROJ" --ops "$PROJ/add.ops.json" >/dev/null || true
"$KIN" compose bake --project "$PROJ" v5-film > "$OUT/bake.json"

step "assemble: main = the film + the score"
cat > "$PROJ/assemble.ops.json" <<'JSON'
[
  {"op": "set-prop", "path": "fps", "value": [60, 1], "reason": "the film runs at 60 fps"},
  {"op": "delete-comp", "comp": "main", "reason": "the starter comp is replaced by the film"},
  {"op": "create-comp", "comp": "main", "size": [1920, 1080], "duration": 30.0,
   "reason": "flagship v5: one continuous take; the joins are camera moves inside the film",
   "layers": [
     {"id": "film", "kind": "video", "start": 0.0, "duration": 30.0, "transform": {}, "opacity": 1.0,
      "blend": "normal", "source": "v5-film", "media": {"offset": 0.0}},
     {"id": "score", "kind": "audio", "start": 0.0, "duration": 30.0, "transform": {}, "opacity": 1.0,
      "blend": "normal", "source": "v5-score",
      "audio": {"role": "bed", "cue": "bed", "offset": 0.0, "gain_db": 0.0}}
   ]}
]
JSON
"$KIN" apply --project "$PROJ" --ops "$PROJ/assemble.ops.json" > "$OUT/assemble.json"

step "check"
"$KIN" check --project "$PROJ" --comp main > "$OUT/check.json" 2>&1 || true
python -I - "$OUT/check.json" <<'PY' || true
import json, sys
d = json.load(open(sys.argv[1], encoding="utf-8"))
print("check ok:", d.get("ok"), "errors:", d.get("errors"), "warnings:", d.get("warnings"), file=sys.stderr)
print("counts:", d.get("counts"), file=sys.stderr)
PY

step "render: the film with its score"
"$KIN" render --project "$PROJ" --frames all --audio mix -o "$OUT/kinema-launch-v5.mp4" > "$OUT/render.json"

step "credits"
"$KIN" credits --project "$PROJ" --emit "$OUT/credits" > "$OUT/credits.json" || true

T1=$(date +%s)
step "done in $((T1 - T0)) s; outputs in $OUT"
ls -l "$OUT" >&2
