#!/usr/bin/env bash
# Contact sheets: 8 stills per UI Part (kc still), tiled 4x2 at 480x270. Runs the Parts in parallel.
#   tools/sheets.sh p01 p02 ...   (from packages/compose)
set -u
OUT=../../target/other-1pct/stills
mkdir -p "$OUT"
export KINEMA_GL=gpu
LIST=../../target/other-1pct/list.json
one() {
  local p=$1
  local n
  n=$(python -c "import json;print([c['durationInFrames'] for c in json.load(open('$LIST'))['compositions'] if c['id']=='ui-$p'][0])")
  local frames=()
  for f in 0.04 0.16 0.3 0.44 0.58 0.72 0.86 0.97; do frames+=("$(python -c "print(int($n*$f))")"); done
  for fr in "${frames[@]}"; do
    bun bin/kc.ts still examples/other-1pct/film.tsx --comp "ui-$p" --frame "$fr" --out "$OUT/$p-$fr.png" >/dev/null 2>"$OUT/$p-$fr.err" || echo "FAIL $p $fr: $(head -c 300 "$OUT/$p-$fr.err")"
  done
  python - "$OUT" "$p" "${frames[@]}" <<'PY'
import sys
from PIL import Image, ImageDraw
out, p, frames = sys.argv[1], sys.argv[2], sys.argv[3:]
sheet = Image.new('RGB', (1920, 540), (0, 0, 0))
for i, f in enumerate(frames):
    try:
        im = Image.open(f'{out}/{p}-{f}.png').convert('RGB').resize((480, 270))
    except Exception:
        continue
    ImageDraw.Draw(im).text((6, 4), f'{p} f{f}', fill=(255, 220, 120))
    sheet.paste(im, ((i % 4) * 480, (i // 4) * 270))
sheet.save(f'{out}/sheet-{p}.png')
PY
  echo "sheet $p done"
}
for p in "$@"; do one "$p" & done
wait
