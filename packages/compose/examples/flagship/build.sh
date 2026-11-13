#!/usr/bin/env bash
# Builds the flagship film from nothing with Kinema's own verbs. One command:
#
#   ./packages/compose/examples/flagship/build.sh            # the full 20 s film
#   FLAGSHIP_FRAMES=0-119 ./packages/compose/examples/flagship/build.sh   # a short test range
#
# Steps: scaffold a project in a temp dir, apply the native ops, the engine's camera verbs,
# bake the compose insert, apply its layer, check and fix, then render the MP4 and three stills.
# Outputs go to FLAGSHIP_OUT (default: <Downloads>/kinema-flagship). Nothing is committed.
#
# Needs: a release build (cargo build --release -p kinema-cli), Bun on PATH, a system
# Chrome or Edge, and `bun install` run once in packages/compose (no network is used here).

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../../.." && pwd)"
KIN="${KIN:-$REPO/target/release/kin}"
[ -x "$KIN" ] || [ -x "$KIN.exe" ] || { echo "build.sh: no kin binary at $KIN; run cargo build --release -p kinema-cli" >&2; exit 1; }
[ -d "$REPO/packages/compose/node_modules" ] || { echo "build.sh: run 'bun install' in packages/compose first" >&2; exit 1; }
command -v bun >/dev/null || { echo "build.sh: Bun is not on PATH" >&2; exit 1; }

OUT="${FLAGSHIP_OUT:-$HOME/Downloads/kinema-flagship}"
FRAMES="${FLAGSHIP_FRAMES:-all}"
WORK="$(mktemp -d)"
PROJ="$WORK/flagship"
mkdir -p "$OUT"

step() { echo "== $*" >&2; }
T0=$(date +%s)

step "scaffold $PROJ"
"$KIN" new "$PROJ" >/dev/null

cd "$PROJ"

step "native ops: comps, fps, act A shapes, act B planes"
bun "$HERE/make-ops.ts" core > core.ops.json
"$KIN" apply --ops core.ops.json >/dev/null

step "camera: dolly push through z, then tune focus and aperture"
"$KIN" camera push scene --from-z -2304 --to-z -1600 --at 0 --duration 7 --ease "bezier(.2,.9,.1,1)" -o push.ops.json >/dev/null
"$KIN" apply --ops push.ops.json >/dev/null
bun "$HERE/make-ops.ts" tune > tune.ops.json
"$KIN" apply --ops tune.ops.json >/dev/null

step "camera: exploded view at 9 s"
"$KIN" camera explode scene --spread 900 --at 9 --duration 1.5 -o explode.ops.json >/dev/null
"$KIN" apply --ops explode.ops.json >/dev/null

step "compose: bake act A insert and place it as a layer"
"$KIN" compose add "$HERE/insert.tsx" --comp flagship-insert --as insert --into main --layer insert --at 0 -o compose.ops.json >/dev/null
"$KIN" apply --ops compose.ops.json >/dev/null
"$KIN" compose bake --project . insert >/dev/null

step "check: report every finding, then apply the fix_ops to a fixpoint"
# check runs per comp: a bare `kin check` reads only `main`, and act B lives in `scene`.
for comp in main scene; do
  "$KIN" check --project . --comp "$comp" > "check-before-$comp.json" || true
  "$KIN" check --project . --comp "$comp" --fix > "check-fix-$comp.json" || true
  "$KIN" check --project . --comp "$comp" > "check-after-$comp.json" || true
done
cp check-*.json "$OUT/" 2>/dev/null || true

step "render: MP4 ($FRAMES) and three stills"
RENDER_START=$(date +%s)
"$KIN" render --project . --frames "$FRAMES" -o "$OUT/kinema-flagship.mp4" >/dev/null
RENDER_END=$(date +%s)
"$KIN" render --project . --frame 80 -o "$OUT/still-act-a-pill-and-bubble.png" >/dev/null
"$KIN" render --project . --frame 330 -o "$OUT/still-act-a-ring-and-play.png" >/dev/null
"$KIN" render --project . --frame 1080 -o "$OUT/still-act-b-exploded.png" >/dev/null

T1=$(date +%s)
step "done in $((T1 - T0)) s (render $((RENDER_END - RENDER_START)) s); outputs in $OUT"
ls -l "$OUT" >&2
