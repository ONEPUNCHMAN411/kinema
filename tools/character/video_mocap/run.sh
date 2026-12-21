#!/usr/bin/env bash
# Video -> clean humanoid BVH, one command.
#   run.sh <video.mp4 | youtube url> <work_dir> [segment ids to keep...]
# Without segment ids it stops after the first check render so you can pick the dance shots
# (work_dir/check_all.mp4 + bvh/bvh_report.json); run again with the ids to finish.
set -euo pipefail
H=${KINEMA_MOCAP_HOME:-$HOME/models/kinema-workspace/mocap}; PY=$H/.venv/bin/python; T=$(cd "$(dirname "$0")" && pwd)
SRC=$1; W=$2; shift 2; mkdir -p "$W"; cd "$W"
if [[ $SRC == http* ]]; then [ -f ref.mp4 ] || $H/.venv/bin/yt-dlp -f "bv*[height<=1080][ext=mp4]+ba[ext=m4a]/bv*[height<=1080]+ba/b" --merge-output-format mp4 -o ref.mp4 "$SRC"; V=ref.mp4; else V=$SRC; fi
[ -f cuts.txt ] || ffmpeg -nostdin -v info -i "$V" -an -vf "select='gt(scene,0.25)',showinfo" -f null - 2>&1 | grep -o "pts_time:[0-9.]*" | cut -d: -f2 > cuts.txt
[ -f pose2d.npz ] || $PY "$T/pose2d.py" "$V" pose2d.npz
[ -f lift.npz ] || $PY "$T/lift3d.py" pose2d.npz cuts.txt lift.npz
if [ $# -eq 0 ]; then
  $PY "$T/j3d_to_bvh.py" lift.npz bvh && $PY "$T/render_check.py" "$V" lift.npz bvh check_all.mp4
  echo "Pick the dance segments in check_all.mp4 / bvh/bvh_report.json, then: run.sh $SRC $W <ids...>"; exit 0
fi
$PY "$T/qc_clips.py" lift.npz lift_qc.npz --video "$V" --segs "$@"
rm -rf bvh_qc && $PY "$T/j3d_to_bvh.py" lift_qc.npz bvh_qc > /dev/null
N=$(python3 -c "import json;print(len(json.load(open('bvh_qc/bvh_report.json'))))")
$PY "$T/stitch_bvh.py" dance.bvh $(for i in $(seq 0 $((N-1))); do printf "bvh_qc/seg%s.bvh " $i; done)
$PY "$T/render_bvh.py" dance.bvh dance_skeleton.mp4
$PY "$T/render_check.py" "$V" lift_qc.npz bvh_qc dance_check.mp4
echo "done: $W/dance.bvh (+ dance.json clip ranges, dance_check.mp4, dance_skeleton.mp4)"
