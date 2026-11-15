#!/usr/bin/env bash
# Captures real kinema output for flagship v3 into ./data. Every number in the film comes from here.
#
# Deterministic and re-runnable: all projects are created in a fresh temp directory, every
# --project path is relative to it, the temp path is replaced by <work> in the saved JSON, and
# wall-clock keys (ms, time, runtime) are dropped by ops.ts scrub. The files change only when kin's
# real output changes. Nothing is written outside ./data.
#
# Usage: capture.sh     (KIN=<path to kin.exe> and BUN=<bun> override the tools)
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DATA="$HERE/data"
OPS_DIR="$HERE/ops"
OPS="$HERE/ops.ts"
KIN="${KIN:-C:/Users/user/Downloads/projects/kinema/target/release/kin.exe}"
BUN="${BUN:-bun}"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
export CAPTURE_WORK="$(cygpath -m "$WORK" 2>/dev/null || echo "$WORK")"
mkdir -p "$DATA"
cd "$WORK"

# Run kin and save its JSON to DATA. A non-zero exit is data here (a failing check), not a failure.
# The unscrubbed output is kept in WORK as raw-<name> for later steps (for example, an inverse op).
capture() {
  local name="$1"; shift
  "$KIN" "$@" > "$WORK/raw-$name" || true
  "$BUN" "$OPS" scrub "$WORK/raw-$name" "$DATA/$name"
}

# Run a setup step. Stop the capture if kin does not report ok.
run() {
  "$KIN" "$@" > "$WORK/setup.json" || true
  if ! grep -q '"ok":true' "$WORK/setup.json"; then
    echo "capture: setup step failed: $*" >&2
    cat "$WORK/setup.json" >&2
    exit 1
  fi
}

echo "capture: kin = $KIN" >&2

# ---- Beat 1: the hook. A film starts as one command, and its first frame is blank.
capture 01-kin-new.json new film
run apply --project film --ops "$OPS_DIR/fps60.json"
capture 01-render-frame0.json render --project film --frame 0 -o frame0.png

# ---- Beat 2: typed, reversible ops. One op file per code line; each commits one object.
run new beat2
run apply --project beat2 --ops "$OPS_DIR/fps60.json"
run apply --project beat2 --ops "$OPS_DIR/clean.json"
capture 02-apply-1-stage.json apply --project beat2 --ops "$OPS_DIR/beat2-1-stage.json"
capture 02-apply-2-square.json apply --project beat2 --ops "$OPS_DIR/beat2-2-square.json"
capture 02-apply-3-circle.json apply --project beat2 --ops "$OPS_DIR/beat2-3-circle.json"
capture 02-apply-4-ring.json apply --project beat2 --ops "$OPS_DIR/beat2-4-ring.json"
capture 02-apply-5-tile.json apply --project beat2 --ops "$OPS_DIR/beat2-5-tile.json"
# The undo: the inverse that kin returned for the ring op (from its raw apply output), applied as an op.
"$BUN" "$OPS" inverse "$WORK/raw-02-apply-4-ring.json" "$WORK/undo-ring.json"
"$BUN" "$OPS" scrub "$WORK/undo-ring.json" "$DATA/02-undo-ring-inverse-op.json"
capture 02-undo-apply.json apply --project beat2 --ops "$WORK/undo-ring.json"

# ---- Beat 3: the engine checks its own work. A broken join, then the fix ops.
run new join
run apply --project join --ops "$OPS_DIR/fps60.json"
run apply --project join --ops "$OPS_DIR/clean.json"
run apply --project join --ops "$OPS_DIR/beat3-shots.json"
run apply --project join --ops "$OPS_DIR/beat3-shutter0.json"
# The broken state. The push-left keeps only its outgoing shot (shot-b entrance dropped), and its
# recipe's shutter op is dropped too. The whip-left keeps its motion but not its 360 shutter op, so
# the comp stays at shutter 0 and the fast move strobes.
"$KIN" transitions apply push-left --project join --comp main --out shot-a --in shot-b --at 1.0 -o push-full.json > /dev/null
"$BUN" "$OPS" drop "$WORK/push-full.json" "$WORK/push-1.json" "layer:shot-b/"
"$BUN" "$OPS" drop "$WORK/push-1.json" "$WORK/push-exit.json" "comp:main/shutter"
run apply --project join --ops "$WORK/push-exit.json"
"$KIN" transitions apply whip-left --project join --comp main --out shot-b --in shot-c --at 3.0 -o whip-full.json > /dev/null
"$BUN" "$OPS" drop "$WORK/whip-full.json" "$WORK/whip-noshutter.json" "comp:main/shutter"
run apply --project join --ops "$WORK/whip-noshutter.json"
capture 03-check-before.json check --project join --comp main
# The fix. The shot-b entrance comes back (merged with the whip keys already on that layer), and the
# whip's 360 degree shutter is set from the same recipe.
"$KIN" transitions apply push-left --project join --comp main --out shot-a --in shot-b --at 1.0 -o push-fix-full.json > /dev/null
"$BUN" "$OPS" keep "$WORK/push-fix-full.json" "$WORK/fix-entrance.json" "layer:shot-b/"
"$BUN" "$OPS" keep "$WORK/whip-full.json" "$WORK/fix-shutter.json" "comp:main/shutter"
run apply --project join --ops "$WORK/fix-entrance.json"
run apply --project join --ops "$WORK/fix-shutter.json"
"$BUN" "$OPS" scrub "$WORK/fix-entrance.json" "$DATA/03-fix-1-push-entrance-op.json"
"$BUN" "$OPS" scrub "$WORK/fix-shutter.json" "$DATA/03-fix-2-whip-shutter-op.json"
capture 03-check-after.json check --project join --comp main

# ---- Beat 4: same input, same pixels. One frame rendered in the project and again in a copy of it.
capture 04-render-a.json render --project beat2 --frame 120 -o frame-a.png
cp -r beat2 beat2-copy
capture 04-render-b.json render --project beat2-copy --frame 120 -o frame-b.png
sha256sum frame-a.png frame-b.png > "$DATA/04-sha256sum.txt"
cp frame-a.png "$DATA/04-frame-a.png"
cp frame-b.png "$DATA/04-frame-b.png"

# ---- Beat 5: velocity-matched transitions. The recipe, then the apply result with its continuity block.
capture 05-transitions-show-push-left.json transitions show push-left
run new push
run apply --project push --ops "$OPS_DIR/fps60.json"
run apply --project push --ops "$OPS_DIR/clean.json"
run apply --project push --ops "$OPS_DIR/beat3-shots.json"
capture 05-transitions-apply-push-left.json transitions apply push-left --project push --comp main --out shot-a --in shot-b --at 1.0 -o push-apply.json

# ---- Beat 6: the rig. Per-frame camera speed from kinematics() on the beat 6 rig, plus validateRig.
"$BUN" "$HERE/rig-kinematics.ts" "$DATA/06-rig-kinematics.json"

echo "capture: wrote $(ls "$DATA" | wc -l) files to $DATA" >&2
