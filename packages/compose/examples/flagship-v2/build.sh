#!/usr/bin/env bash
# Flagship v2: builds the 24.5 s film from its beats with Kinema's own verbs. One command:
#
#   ./packages/compose/examples/flagship-v2/build.sh                     # all beats that exist
#   FLAGSHIP_FRAMES=0-383 ./packages/compose/examples/flagship-v2/build.sh   # a range (inclusive)
#
# Steps: scaffold a project in a temp dir; for each beatN.tsx that exists, `kin compose add` it and
# `kin compose bake` it (a bake whose digests match is a no-op); assemble the timeline with
# assemble.ts (placeholders for beats not baked yet); whip each beat out over the next one with
# `kin transitions apply whip-left` at each beat boundary; `kin check` and apply its fixes; render the range to an MP4.
# Outputs go to FLAGSHIP_OUT (default: <Downloads>/kinema-flagship-v2; the MP4 to FLAGSHIP_MP4). Nothing is committed.
#
# Needs: a release build (cargo build --release -p kinema-cli), Bun on PATH, a system Chrome or
# Edge, and `bun install --frozen-lockfile` run once in packages/compose. No network is used.

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../../.." && pwd)"
KIN="${KIN:-$REPO/target/release/kin}"
[ -x "$KIN" ] || [ -x "$KIN.exe" ] || { echo "build.sh: no kin binary at $KIN; run cargo build --release -p kinema-cli" >&2; exit 1; }
[ -d "$REPO/packages/compose/node_modules" ] || { echo "build.sh: run 'bun install --frozen-lockfile' in packages/compose first" >&2; exit 1; }
command -v bun >/dev/null || { echo "build.sh: Bun is not on PATH" >&2; exit 1; }

OUT="${FLAGSHIP_OUT:-$HOME/Downloads/kinema-flagship-v2}"
FRAMES="${FLAGSHIP_FRAMES:-all}"
MP4="${FLAGSHIP_MP4:-$OUT/flagship-v2.mp4}"
WORK="$(mktemp -d)"
PROJ="$WORK/flagship-v2"
mkdir -p "$OUT"

step() { echo "== $*" >&2; }
T0=$(date +%s)

step "scaffold $PROJ"
"$KIN" new "$PROJ" >/dev/null
cd "$PROJ"

step "compose: add and bake each beat that exists"
BAKED=()
while read -r n _start _end _bg; do
  entry="$HERE/beat$n.tsx"
  if [ ! -f "$entry" ]; then
    echo "skip B$n: $entry does not exist yet (placeholder in the timeline)" >&2
    continue
  fi
  "$KIN" compose add "$entry" --comp "v2-beat$n" --as "v2-beat$n" -o "add$n.ops.json" >/dev/null
  "$KIN" apply --ops "add$n.ops.json" >/dev/null
  if "$KIN" compose bake --project . "v2-beat$n" > "bake$n.json" 2>&1; then
    BAKED+=("$n")
  else
    echo "skip B$n: bake failed, see $PROJ/bake$n.json (placeholder in the timeline)" >&2
  fi
done < <(bun "$HERE/assemble.ts" --beats)
BAKED_CSV="$(IFS=,; echo "${BAKED[*]:-}")"

step "assemble: 24.5 s main comp; baked: ${BAKED_CSV:-none}"
FLAGSHIP_BAKED="$BAKED_CSV" bun "$HERE/assemble.ts" > assemble.ops.json
"$KIN" apply --ops assemble.ops.json >/dev/null

step "transitions: each boundary is a whip pair (kin transitions apply whip-left, 0.3 s): beat n exits as beat n+1 enters"
mapfile -t BEAT_ROWS < <(bun "$HERE/assemble.ts" --beats)
for ((i = 0; i < ${#BEAT_ROWS[@]} - 1; i++)); do
  read -r n _start end _bg <<< "${BEAT_ROWS[$i]}"
  read -r next _nstart _nend _nbg <<< "${BEAT_ROWS[$((i + 1))]}"
  # Baked beats are video layers, the others solid slots.
  out_layer="slot-b$n"
  in_layer="slot-b$next"
  for b in "${BAKED[@]:-}"; do
    [ "$b" = "$n" ] && out_layer="beat$n"
    [ "$b" = "$next" ] && in_layer="beat$next"
  done
  "$KIN" transitions apply whip-left --comp main --out "$out_layer" --in "$in_layer" --at "$end" --duration 0.3 -o "whip$n.ops.json" >/dev/null
  "$KIN" apply --ops "whip$n.ops.json" >/dev/null
done

step "sound: synthesise the cue sheet, mix to -14 LUFS, add it as one bed layer"
python "$HERE/sound.py" "$KIN" "$WORK/audio" > "$WORK/sound.json"
mkdir -p assets && cp "$WORK/audio/master.wav" assets/master.wav
DIGEST="$(sha256sum assets/master.wav | cut -d' ' -f1)"
cat > audio.ops.json <<OPS
[
 {"op":"set-asset","asset":{"id":"master","kind":"audio","path":"assets/master.wav","digest":"$DIGEST"},"reason":"the synthesised soundtrack"},
 {"op":"insert-layer","comp":"main","layer":{"id":"soundtrack","kind":"audio","start":0.0,"duration":24.5,"source":"master","audio":{"role":"bed","gain_db":0,"fade_in":0,"fade_out":0.05,"offset":0}},"reason":"one pre-mixed track at -14 LUFS"}
]
OPS
"$KIN" apply --ops audio.ops.json >/dev/null
cp "$WORK/audio/master.wav" "$OUT/flagship-v2-master.wav"

step "check: report every finding, then apply the fixes"
"$KIN" check --project . --comp main > check-before.json || true
"$KIN" check --project . --comp main --fix > check-fix.json || true
"$KIN" check --project . --comp main > check-after.json || true
grep -o '"errors":[0-9]*' check-after.json | head -1 >&2 || true
cp check-*.json "$OUT/" 2>/dev/null || true

step "render: MP4 ($FRAMES)"
RENDER_START=$(date +%s)
"$KIN" render --project . --frames "$FRAMES" --audio raw -o "$MP4" >/dev/null
RENDER_END=$(date +%s)

T1=$(date +%s)
step "done in $((T1 - T0)) s (render $((RENDER_END - RENDER_START)) s); outputs in $OUT"
ls -l "$OUT" >&2
