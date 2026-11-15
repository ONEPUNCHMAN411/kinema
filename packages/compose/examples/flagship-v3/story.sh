#!/usr/bin/env bash
# Enters the seven flagship v3 beats into a scratch project with `kin story set`, then checks the
# story, writes its JSON and makes the animatic. Re-runnable: every run starts from a fresh temp dir.
#
# Beat times are in SECONDS (kin story takes seconds, not frames). At 60 fps the table in
# docs/FLAGSHIP-V3.md is 0.0, 3.5, 8.5, 13.0, 17.0, 21.5, 25.0 s, total 28.0 s = 1680 frames.
#
# Writes into ./data: story.json, story-check.json, animatic.json, animatic.png.
# The animatic renders the scratch project's main comp, which has no content yet, so every beat is a
# grey placeholder. That is the honest state until the beats are built.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DATA="$HERE/data"
OPS="$HERE/ops.ts"
KIN="${KIN:-C:/Users/user/Downloads/projects/kinema/target/release/kin.exe}"
BUN="${BUN:-bun}"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
export CAPTURE_WORK="$(cygpath -m "$WORK" 2>/dev/null || echo "$WORK")"
mkdir -p "$DATA"
cd "$WORK"

# Run kin; stop unless it reports ok.
must() {
  "$KIN" "$@" > "$WORK/last.json" || true
  if ! grep -q '"ok":true' "$WORK/last.json"; then
    echo "story: step failed: $*" >&2
    cat "$WORK/last.json" >&2
    exit 1
  fi
}

# Enter one beat, then apply the op it produced.
# Arguments: id role claim proof-kind proof ref start duration
beat() {
  local id="$1" role="$2" claim="$3" kind="$4" proof="$5" ref="$6" start="$7" duration="$8"
  must story set "$id" --role "$role" --claim "$claim" --proof-kind "$kind" --proof "$proof" \
    --ref "$ref" --start "$start" --duration "$duration" --project story -o "$WORK/op-$id.json"
  must apply --project story --ops "$WORK/op-$id.json"
}

must new story
must apply --project story --ops "$HERE/ops/fps60.json"
must apply --project story --ops "$HERE/ops/story-clean.json"
must apply --project story --ops "$HERE/ops/story-comp.json"

beat b1-hook hook "A film starts as one command." artifact \
  "A terminal types kin new film; the real JSON result prints; a blank 1080p frame with timecode 00:00:00 appears." \
  "data/01-kin-new.json" 0.0 3.5

beat b2-action action "Every change is a typed, reversible op." cause-effect \
  "Code window of real kin apply ops: each line commits and its object appears on the stage card; one op is undone by its inverse." \
  "data/02-apply-5-tile.json" 3.5 5.0

beat b3-check proof "The engine checks its own work." cause-effect \
  "A real kin check on a project with a broken join: TRANS-ONESIDED and TRANS-STROBE, then the fix op and the findings go down." \
  "data/03-check-before.json" 8.5 4.5

beat b4-hash proof "Same input, same pixels." number \
  "The same frame rendered twice: two real sha256 strings, which match." \
  "data/04-sha256sum.txt" 13.0 4.0

beat b5-transition proof "Transitions are velocity-matched pairs." artifact \
  "A real push-left: two shots slide as one strip; the real speed curve draws on, and speed_match_error 0.0 appears." \
  "data/05-transitions-apply-push-left.json" 17.0 4.5

beat b6-camera proof "Cameras follow smooth, checkable paths." artifact \
  "A 3D fly-through on the camera rig; an inset plots the real per-frame camera speed from validateRig." \
  "data/06-rig-kinematics.json" 21.5 3.5

beat b7-cta cta "Motion for agents." artifact \
  "Wordmark Kinema, the line Motion for agents., and the command kin new film once more; a calm 1.0 s hold." \
  "data/01-kin-new.json" 25.0 3.0

"$KIN" story show --project story > "$WORK/show.json" || true
"$BUN" "$OPS" scrub "$WORK/show.json" "$DATA/story.json"
"$KIN" story check --project story > "$WORK/check.json" || true
"$BUN" "$OPS" scrub "$WORK/check.json" "$DATA/story-check.json"

"$KIN" animatic --project story --comp main -o animatic.png > "$WORK/animatic.json" || true
"$BUN" "$OPS" scrub "$WORK/animatic.json" "$DATA/animatic.json"
cp animatic.png "$DATA/animatic.png"

echo "story: wrote story.json, story-check.json, animatic.json, animatic.png to $DATA" >&2
