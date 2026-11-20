#!/usr/bin/env bash
# Flagship v3: builds the 28.0 s film from its seven beats with Kinema's own verbs.
#
#   ./packages/compose/examples/flagship-v3/build.sh
#
# Steps: bake every beat that exists (with 18 handles each side); assemble the timeline from
# assemble.ts with a placeholder for any missing beat; overlap each beat with the next, one
# `kin transitions apply` per join and six different joins; render the picture; measure the
# picture with `kin events` and cut the library sound to it with `kin audio cue`; master and
# attach the cues as layers; `kin check`; render the film with its mix; write the credits.
#
# Outputs go to FLAGSHIP_OUT (default target/film-v3). Nothing is committed and nothing is fetched:
# the audio comes from the project's pinned assets.

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../../.." && pwd)"
KIN="${KIN:-$REPO/target/release/kin}"
[ -x "$KIN" ] || [ -x "$KIN.exe" ] || { echo "build.sh: no kin binary at $KIN" >&2; exit 1; }
command -v bun >/dev/null || { echo "build.sh: Bun is not on PATH" >&2; exit 1; }

OUT="${FLAGSHIP_OUT:-$REPO/target/film-v3}"
PROJ="${FLAGSHIP_PROJ:-$OUT/film}"
mkdir -p "$OUT"
[ -f "$PROJ/doc.json" ] || { "$KIN" new "$PROJ" >/dev/null; }

step() { echo "== $*" >&2; }
T0=$(date +%s)
# Everything runs from the repository root: the asset paths `kin assets audio pull --project` records are
# relative to it. A render started inside the project cannot resolve them.
cd "$REPO"

step "bake: every beat that exists, 18 handles"
BAKED=()
HANDLES="$(bun "$HERE/assemble.ts" --handles)"
while read -r n _start _end _bg; do
  entry="$HERE/beat$n.tsx"
  if [ ! -f "$entry" ]; then
    echo "skip B$n: no $entry" >&2
    continue
  fi
  "$KIN" compose add "$entry" --comp "v3-beat$n" --as "v3-beat$n" -o "$PROJ/add$n.ops.json" >/dev/null
  "$KIN" apply --project "$PROJ" --ops "$PROJ/add$n.ops.json" >/dev/null
  if "$KIN" compose bake --project "$PROJ" "v3-beat$n" --handles "$HANDLES" > "$PROJ/bake$n.json" 2>&1; then
    BAKED+=("$n")
    echo "baked B$n" >&2
  else
    echo "skip B$n: bake failed, see $PROJ/bake$n.json" >&2
  fi
done < <(bun "$HERE/assemble.ts" --beats)
BAKED_CSV="$(IFS=,; echo "${BAKED[*]:-}")"

step "assemble: 28.0 s main comp; baked: ${BAKED_CSV:-none}"
FLAGSHIP_BAKED="$BAKED_CSV" bun "$HERE/assemble.ts" > "$PROJ/assemble.ops.json"
"$KIN" apply --project "$PROJ" --ops "$PROJ/assemble.ops.json" >/dev/null

step "joins: six different transitions, both shots live over each window"
while read -r from to id seconds window_start; do
  out_layer="slot-b$from"
  in_layer="slot-b$to"
  for b in "${BAKED[@]:-}"; do
    [ "$b" = "$from" ] && out_layer="beat$from"
    [ "$b" = "$to" ] && in_layer="beat$to"
  done
  if "$KIN" transitions apply "$id" --project "$PROJ" --comp main --out "$out_layer" --in "$in_layer" --at "$window_start" --duration "$seconds" -o "$PROJ/join$from.ops.json" > "$PROJ/join$from.json" 2>&1; then
    "$KIN" apply --project "$PROJ" --ops "$PROJ/join$from.ops.json" >/dev/null
    echo "join $from->$to $id" >&2
  else
    echo "join $from->$to $id refused: see $PROJ/join$from.json" >&2
  fi
done < <(bun "$HERE/assemble.ts" --joins)

step "picture: render the film without sound"
"$KIN" render --project "$PROJ" --frames all --audio none -o "$OUT/picture.mp4" > "$OUT/picture-render.json"

step "events: measure the rendered picture"
"$KIN" events --video "$OUT/picture.mp4" --fps-sample 15 --out "$OUT/motion.json" > "$OUT/motion-summary.json"

step "sound: cue the library to the picture, master, attach"
if [ -d "$PROJ/assets/audio/impact" ]; then
  "$KIN" audio cue --motion "$OUT/motion.json" --pool "$PROJ/assets/audio" --duration 28 --bed "$PROJ/assets/audio/bed/bed-room.wav" -o "$OUT/sheet.json" > "$OUT/cue.json" || echo "cue refused; see $OUT/cue.json" >&2
  if [ -f "$OUT/sheet.json" ]; then
    "$KIN" audio master --sheet "$OUT/sheet.json" -o "$OUT/master.wav" > "$OUT/master.json"
    KINEMA_KIN="$KIN" python "$HERE/make_audio_ops.py" "$OUT/sheet.json" "$PROJ" > "$PROJ/audio.ops.json"
    "$KIN" apply --project "$PROJ" --ops "$PROJ/audio.ops.json" >/dev/null
  fi
else
  echo "no assets/audio: the film stays silent" >&2
fi

step "check"
CHECK="$("$KIN" check --project "$PROJ" --comp main 2>&1 || true)"
printf '%s\n' "$CHECK" > "$OUT/check.json"
python - "$OUT/check.json" <<'PY' || true
import json, sys
d = json.load(open(sys.argv[1], encoding="utf-8"))
print("check ok:", d.get("ok"), "errors:", d.get("errors"), "warnings:", d.get("warnings"), file=sys.stderr)
PY

step "render: the film with its mix"
"$KIN" render --project "$PROJ" --frames all --audio mix -o "$OUT/flagship-v3.mp4" > "$OUT/film-render.json"

step "credits"
"$KIN" credits --project "$PROJ" --emit "$OUT/credits" > "$OUT/credits.json"

T1=$(date +%s)
step "done in $((T1 - T0)) s; outputs in $OUT"
ls -l "$OUT" >&2
