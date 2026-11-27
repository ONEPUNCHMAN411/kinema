#!/usr/bin/env bash
# Video teardown in one call, on the render server (this PC is short of disk); only the small
# outputs come back. The reading and the skill writing stay with the agent.
#
#   tools/teardown/teardown.sh fetch <name> <url> <local-dir> [dense-start-s dense-length-s]
#       download (1080p max) + English captions + info, a clean timestamped transcript, contact
#       sheets at 1 frame / 4 s (4x3 tiles, 48 s per sheet) and, when given, a dense pass at
#       1 frame / s (3x3 tiles, 9 s per sheet) over the demo window. Prints the time range of every
#       sheet, so tiles map to timestamps without guessing.
#   tools/teardown/teardown.sh crops <name> <local-dir> <t,w,h,x,y,label> [...]
#       native-resolution crops (seconds, then the crop box in 1920x1080 pixels) to read panels.
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../dev/remote.sh"
S() { ssh -i "$KINEMA_BLENDER_KEY" -o BatchMode=yes "$KINEMA_BLENDER_REMOTE" "$@"; }
mode=${1:?fetch or crops}
name=${2:?name}

if [ "$mode" = fetch ]; then
  url=${3:?url}; to=${4:?local dir}; ds=${5:-}; dl=${6:-}
  scp -q -i "$KINEMA_BLENDER_KEY" "$here/vtt_clean.py" "$KINEMA_BLENDER_REMOTE:teardown_vtt_clean.py" 2>/dev/null || { S 'mkdir -p ~/teardown'; scp -q -i "$KINEMA_BLENDER_KEY" "$here/vtt_clean.py" "$KINEMA_BLENDER_REMOTE:teardown_vtt_clean.py"; }
  S bash -s -- "$name" "$url" "$ds" "$dl" <<'REMOTE'
set -e
name=$1; url=$2; ds=$3; dl=$4
mkdir -p ~/teardown/$name ~/apps && cd ~/teardown/$name
[ -x ~/apps/yt-dlp ] || { curl -sL -o ~/apps/yt-dlp https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux && chmod +x ~/apps/yt-dlp; }
rt=""; command -v node >/dev/null && rt="--js-runtimes node:$(command -v node)"
if [ ! -f video.mp4 ]; then
  # (stdin closed: the script itself arrives on stdin, and a child that reads it eats the rest)
  ~/apps/yt-dlp $rt -q --no-progress </dev/null -f "bv*[height<=1080]+ba/b[height<=1080]" --merge-output-format mp4 -o video.mp4 \
    --write-auto-subs --sub-langs en --sub-format vtt --write-info-json "$url" 2>&1 | grep -v "JavaScript runtime\|EJS\|deprecated" || true
fi
[ -f video.en.vtt ] && python3 -I ~/teardown_vtt_clean.py video.en.vtt transcript.txt </dev/null >/dev/null || echo "(no English captions)" > transcript.txt
rm -rf sheets dense && mkdir -p sheets
ffmpeg -nostdin -v error -y -i video.mp4 -vf "fps=1/4,scale=480:-1,tile=4x3" sheets/s%02d.jpg
if [ -n "$ds" ]; then
  mkdir -p dense
  ffmpeg -nostdin -v error -y -ss "$ds" -t "$dl" -i video.mp4 -vf "fps=1,scale=640:-1,tile=3x3" dense/d%02d.jpg
fi
python3 -c "import json;d=json.load(open('video.info.json'));print('title:',d.get('title'),'| channel:',d.get('uploader'),'| seconds:',d.get('duration'),'| licence:',d.get('license'))" </dev/null 2>/dev/null || true
REMOTE
  mkdir -p "$to"
  S "cd ~/teardown/$name && tar cf - transcript.txt sheets \$(ls -d dense 2>/dev/null)" | tar xf - -C "$to" 2>/dev/null
  echo "transcript: $to/transcript.txt ($(wc -l < "$to/transcript.txt") lines)"
  i=0; for f in "$to"/sheets/*.jpg; do a=$((i*48)); printf '  %s  %d:%02d-%d:%02d (tile k = +4k s)\n' "$(basename "$f")" $((a/60)) $((a%60)) $(((a+44)/60)) $(((a+44)%60)); i=$((i+1)); done
  if [ -d "$to/dense" ]; then
    i=0; for f in "$to"/dense/*.jpg; do a=$((ds+i*9)); printf '  %s  %d:%02d-%d:%02d (tile k = +k s)\n' "$(basename "$f")" $((a/60)) $((a%60)) $(((a+8)/60)) $(((a+8)%60)); i=$((i+1)); done
  fi
elif [ "$mode" = crops ]; then
  to=${3:?local dir}; shift 3
  # ssh re-splits arguments on spaces, so the specs travel as one ';'-joined word.
  specs=$(IFS=';'; echo "$*")
  S bash -s -- "$name" "'$specs'" <<'REMOTE'
set -e
cd ~/teardown/$1 && rm -rf crops && mkdir -p crops
IFS=';' read -ra list <<< "$2"
for s in "${list[@]}"; do
  IFS=, read -r t w h x y label <<< "$s"
  ffmpeg -nostdin -v error -y -ss "$t" -i video.mp4 -frames:v 1 -vf "crop=$w:$h:$x:$y" "crops/$label.png"
done
REMOTE
  mkdir -p "$to"
  S "cd ~/teardown/$name && tar cf - crops" | tar xf - -C "$to" 2>/dev/null
  ls "$to/crops"
else
  echo "mode is fetch or crops"; exit 2
fi
