#!/usr/bin/env bash
# Flagship v4: builds the 27.2 s film from its seven shots with Kinema's own verbs.
#
#   ./packages/compose/examples/flagship-v4/build.sh
#
# Steps: bake every shot that exists (12 handles each side); assemble the timeline with a
# placeholder for any missing shot; render the picture; measure it with `kin events` and cut the
# library sound to it with `kin audio cue`; master and attach the cues as layers; `kin check`;
# render the film with its mix; write the credits.
#
# There is no `kin transitions apply` step, and that is the point: the joins are inside the shots —
# each shot ends on the object the next one opens on — so the timeline is seven hard cuts.
#
# Outputs go to FLAGSHIP_OUT (default target/film-v4). Nothing is committed and nothing is fetched.

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../../.." && pwd)"
KIN="${KIN:-$REPO/target/release/kin}"
[ -x "$KIN" ] || [ -x "$KIN.exe" ] || { echo "build.sh: no kin binary at $KIN" >&2; exit 1; }
command -v bun >/dev/null || { echo "build.sh: Bun is not on PATH" >&2; exit 1; }

OUT="${FLAGSHIP_OUT:-$REPO/target/film-v4}"
PROJ="${FLAGSHIP_PROJ:-$OUT/film}"
mkdir -p "$OUT"
[ -f "$PROJ/doc.json" ] || { "$KIN" new "$PROJ" >/dev/null; }

step() { echo "== $*" >&2; }
T0=$(date +%s)
cd "$REPO"

step "bake: every shot that exists, 12 handles"
BAKED=()
HANDLES="$(bun "$HERE/assemble.ts" --handles)"
while read -r n _start _duration; do
  entry_name="shot$n.tsx"
  if [ ! -f "$HERE/$entry_name" ]; then
    echo "skip B$n: no $entry_name" >&2
    continue
  fi
  # The entry is recorded relative to the project, so `compose add` runs from the project dir.
  ( cd "$PROJ" && "$KIN" compose add "../../../packages/compose/examples/flagship-v4/$entry_name" \
      --comp "v4-shot$n" --as "v4-shot$n" -o "add$n.ops.json" >/dev/null )
  "$KIN" apply --project "$PROJ" --ops "$PROJ/add$n.ops.json" >/dev/null
  if "$KIN" compose bake --project "$PROJ" "v4-shot$n" --handles "$HANDLES" > "$PROJ/bake$n.json" 2>&1; then
    BAKED+=("$n")
    echo "baked B$n" >&2
  else
    echo "skip B$n: bake failed, see $PROJ/bake$n.json" >&2
  fi
done < <(bun "$HERE/assemble.ts" --beats)
BAKED_CSV="$(IFS=,; echo "${BAKED[*]:-}")"

step "assemble: 27.2 s main comp, hard cuts; baked: ${BAKED_CSV:-none}"
FLAGSHIP_BAKED="$BAKED_CSV" bun "$HERE/assemble.ts" > "$PROJ/assemble.ops.json"
"$KIN" apply --project "$PROJ" --ops "$PROJ/assemble.ops.json" >/dev/null

step "picture: render the film without sound"
"$KIN" render --project "$PROJ" --frames all --audio none -o "$OUT/picture.mp4" > "$OUT/picture-render.json"

step "events: measure the rendered picture"
"$KIN" events --video "$OUT/picture.mp4" --fps-sample 15 --out "$OUT/motion.json" > "$OUT/motion-summary.json"

step "sound: cue the cuts, master, attach the mix"
# Not `kin audio cue --motion`: on a film made of light it hears the light and lands off the cuts.
# cue_v4.py places the sounds by hand and `kin audio master` sets their levels by role and masters
# to -14 LUFS with a -1.5 dBTP limit; the film plays that one file, and the sheet beside it says
# what is in it. Unmastered layer sound sits at -28 LUFS with its hits on the peak.
if [ -d "$PROJ/assets/audio/impact" ]; then
  python "$HERE/cue_v4.py" "$PROJ" > "$OUT/sheet-v4.json"
  "$KIN" audio master --sheet "$OUT/sheet-v4.json" -o "$OUT/master.wav" > "$OUT/master-v4.json"
  ( cd "$REPO" && "$KIN" asset add "$OUT/master.wav" --project "$PROJ" --kind audio --id mix-master --spdx CC0-1.0 >/dev/null )
  python "$HERE/attach_master.py" "$PROJ" mix-master > "$PROJ/mix.ops.json"
  "$KIN" apply --project "$PROJ" --ops "$PROJ/mix.ops.json" >/dev/null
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
print("counts:", d.get("counts"), file=sys.stderr)
PY

step "render: the film with its mix"
"$KIN" render --project "$PROJ" --frames all --audio mix -o "$OUT/flagship-v4.mp4" > "$OUT/film-render.json"

step "credits"
"$KIN" credits --project "$PROJ" --emit "$OUT/credits" > "$OUT/credits.json"

T1=$(date +%s)
step "joins"
"${PYTHON:-python}" "$HERE/joins.py" "$OUT/flagship-v4.mp4" > "$OUT/joins.json" || echo "joins: skipped (needs cv2); see joins.py" >&2

step "done in $((T1 - T0)) s; outputs in $OUT"
ls -l "$OUT" >&2
