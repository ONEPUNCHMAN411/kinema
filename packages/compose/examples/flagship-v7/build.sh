#!/usr/bin/env bash
# Kinema launch film v7: 90 s at 60 fps. One drone flight through the v6 corridor and Moon, two flat
# Kinema-native 2D pieces flown into and out of by plane lock, an alien attack on Earth, Earth breaking
# apart, and the title over native 2D type.
#
#   ./packages/compose/examples/flagship-v7/build.sh
#
# Steps: fetch the public-domain/CC0/OFL assets; edit, place and master the two cues and the effects;
# make the project; apply the 2D comps (make_2d.py) and render their first and last frames into the
# film's assets (the plane-lock panels show exactly those); record every third-party asset with its
# licence; audit the flight; bake the 3D film; assemble main (the film, the two 2D comps on the lock
# frames, the end slate, the score); kin check; render; credits.
#
# Third-party assets that are pulled rather than fetched (git-ignored, see the v7 handoff for how):
#   assets/audio/*.wav + .json  (v5's six, plus cue_b and ten Act III effects, via kin assets audio pull)
#   assets/models/glb/*.glb     (Quaternius Ultimate Spaceships, CC0, converted by tools/obj2glb.py)
# Outputs go to FLAGSHIP_OUT (default target/film-v7). Nothing is committed.

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../../.." && pwd)"
KIN="${KIN:-$REPO/target/release/kin}"
[ -x "$KIN" ] || [ -x "$KIN.exe" ] || { echo "build.sh: no kin binary at $KIN" >&2; exit 1; }
command -v bun >/dev/null || { echo "build.sh: Bun is not on PATH" >&2; exit 1; }

OUT="${FLAGSHIP_OUT:-$REPO/target/film-v7}"
PROJ="${FLAGSHIP_PROJ:-$OUT/film}"
export KINEMA_GL="${KINEMA_GL:-gpu}"
mkdir -p "$OUT"
step() { echo "== $*" >&2; }
T0=$(date +%s)
cd "$REPO"

step "assets: fonts, HDRIs, space and Earth maps (public domain / CC0 / OFL), the 3D typeface"
"$HERE/fetch_assets.sh" >/dev/null
AUDIO=(music typing whoosh tick deep_whoosh impact cue_b alert space_rumble mothership_pass flyby_fast charge energy_blast beam debris explosion_cine explosion_long)
for f in "${AUDIO[@]}"; do
  [ -f "$HERE/assets/audio/$f.wav" ] || { echo "build.sh: missing assets/audio/$f.wav (see the handoff)" >&2; exit 1; }
done
for m in Pancake Omen Bob; do
  [ -f "$HERE/assets/models/glb/$m.glb" ] || { echo "build.sh: missing assets/models/glb/$m.glb (see the handoff)" >&2; exit 1; }
done

step "score: two cues and the effects, mastered to -16 LUFS"
python -I "$HERE/score.py" "$HERE/assets/audio" "$OUT/premix.wav" "$OUT/score-sheet.json"
"$KIN" audio master --in "$OUT/premix.wav" -o "$OUT/master.wav" --lufs -16 > "$OUT/master.json"

step "project"
[ -f "$PROJ/doc.json" ] || "$KIN" new "$PROJ" >/dev/null
echo '[{"op":"set-prop","path":"fps","value":[60,1],"reason":"the film runs at 60 fps"}]' > "$PROJ/fps.ops.json"
"$KIN" apply --project "$PROJ" --ops "$PROJ/fps.ops.json" >/dev/null

step "2D: the native comps, and their first and last frames for the plane-lock panels"
python -I "$HERE/make_2d.py" "$PROJ/two.ops.json" >/dev/null
for c in check2d_body check2d make2d_body make2d; do
  echo "[{\"op\":\"delete-comp\",\"comp\":\"$c\",\"reason\":\"rebuilt from make_2d.py\"}]" > "$PROJ/del.ops.json"
  "$KIN" apply --project "$PROJ" --ops "$PROJ/del.ops.json" >/dev/null 2>&1 || true
done
"$KIN" apply --project "$PROJ" --ops "$PROJ/two.ops.json" > "$OUT/two.json"
mkdir -p "$HERE/assets/2d"
"$KIN" render --project "$PROJ" --comp check2d --frame 0 -o "$HERE/assets/2d/check_in.png" >/dev/null
"$KIN" render --project "$PROJ" --comp check2d --frame 191 -o "$HERE/assets/2d/check_out.png" >/dev/null
"$KIN" render --project "$PROJ" --comp make2d --frame 0 -o "$HERE/assets/2d/make_in.png" >/dev/null
"$KIN" render --project "$PROJ" --comp make2d --frame 239 -o "$HERE/assets/2d/make_out.png" >/dev/null

step "assets: record each with its licence"
python -I - "$HERE/assets" "${AUDIO[@]}" > "$OUT/assets.sh" <<'PY'
import json, os, shlex, sys
d, names = sys.argv[1], sys.argv[2:]
def line(*a):
    print(" ".join(shlex.quote(x) for x in a))
for name in names:
    pin = json.load(open(os.path.join(d, "audio", name + ".json"), encoding="utf-8"))
    line("asset", "add", os.path.join(d, "audio", name + ".wav"), "--kind", "audio", "--id", "v7-" + name.replace("_", "-"),
         "--spdx", pin["spdx"], "--author", pin.get("creator") or "unknown", "--source-url", pin.get("landing_url") or pin.get("source") or "")
for m in ("Pancake", "Omen", "Bob"):
    line("asset", "add", os.path.join(d, "models", "glb", m + ".glb"), "--kind", "model", "--id", "v7-ship-" + m.lower(),
         "--spdx", "CC0-1.0", "--author", "Quaternius", "--source-url", "https://opengameart.org/content/lowpoly-spaceships-pack")
for f, url in (("earth/day_5400.jpg", "https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation/"),
               ("earth/clouds_2048.jpg", "https://science.nasa.gov/earth/earth-observatory/the-blue-marble-true-color-global-imagery-at-1km-resolution/"),
               ("earth/night_lights_5760.png", "https://svs.gsfc.nasa.gov/30876"),
               ("space/moon_color_4k.jpg", "https://svs.gsfc.nasa.gov/4720"),
               ("space/starmap_2020_4k_gal.exr", "https://svs.gsfc.nasa.gov/4851")):
    line("asset", "add", os.path.join(d, f), "--kind", "image", "--id", "v7-nasa-" + os.path.basename(f).split(".")[0].replace("_", "-"),
         "--spdx", "public-domain", "--author", "NASA", "--source-url", url)
PY
while read -r line; do
  eval "\"$KIN\" $line --project \"$PROJ\"" >/dev/null 2>&1 || true
done < "$OUT/assets.sh"
# The mastered score carries both cues' licences (CC BY 3.0 and CC BY 4.0) and one CC BY effect.
"$KIN" asset add "$OUT/master.wav" --project "$PROJ" --kind audio --id v7-score --spdx CC-BY-4.0 \
  --author "graham_makes (CC BY 3.0); Leonard.B.Blaesing (CC BY 4.0); MeijstroAudio (CC BY 4.0); edit and mix by Kinema" \
  --source-url "https://freesound.org/people/Leonard.B.Blaesing/" > "$OUT/score-asset.json" || true

step "brief: saved before the first bake, its skills read (kin skills show --project)"
[ -f "$PROJ/.kinema/brief.json" ] || { echo "build.sh: save the brief and read its skills before the first bake (craft-contract step 10)" >&2; exit 1; }

step "flight audit: speed, sweep against the nearest set piece, bank (drone-flight)"
( cd "$REPO/packages/compose" && bun examples/flagship-v7/dronecheck.ts ) | tail -1 >&2

step "bake: the 3D film, one compose asset, 5400 frames"
( cd "$PROJ" && "$KIN" compose add "../../../packages/compose/examples/flagship-v7/film.tsx" \
    --comp v7 --as v7-film -o add.ops.json >/dev/null )
"$KIN" apply --project "$PROJ" --ops "$PROJ/add.ops.json" >/dev/null || true
"$KIN" compose bake --project "$PROJ" v7-film > "$OUT/bake.json"

step "assemble: main = the film, the 2D pieces on the lock frames, the end slate, the score"
python -I - "$HERE" > "$PROJ/assemble.ops.json" <<'PY'
import json, re, sys
tl = open(sys.argv[1] + "/timeline.ts", encoding="utf-8").read()
num = lambda k: float(re.search(rf"\b{k}: ([0-9.]+)", tl).group(1))
lock1, lock2 = num("lock1In"), num("lock2In")
B_OFF = float(re.search(r"B_OFFSET = ([0-9.]+)", tl).group(1))
import math
cut = math.ceil((71.425 + B_OFF) * 60) / 60
tag, cred = cut + 1.5, cut + 2.4
GLIDE = "bezier(0.22,0.61,0.36,1)"
def text(id_, s, y, size, font, weight, color, start, anim, line_height=1.25):
    return {"id": id_, "kind": "text", "start": round(start, 4), "duration": round(90.0 - start, 4), "transform": {"position": [960, y]},
            "opacity": 1.0, "blend": "normal",
            "text": {"string": s, "size": size, "font": font, "weight": weight, "color": color, "align": "center", "line_height": line_height, "anim": anim}}
layers = [
    {"id": "film", "kind": "video", "start": 0.0, "duration": 90.0, "transform": {}, "opacity": 1.0, "blend": "normal", "source": "v7-film", "media": {"offset": 0.0}},
    {"id": "check2d", "kind": "comp", "start": lock1, "duration": 3.2, "transform": {"position": [960, 540]}, "opacity": 1.0, "blend": "normal", "source": "check2d"},
    {"id": "make2d", "kind": "comp", "start": lock2, "duration": 4.0, "transform": {"position": [960, 540]}, "opacity": 1.0, "blend": "normal", "source": "make2d"},
    text("tagline", "The video engine your agent can drive.", 718, 44, "Inter", 400, "#CFCBC4", tag,
         {"type": "rise", "unit": "word", "stagger": 0.07, "duration": 0.45, "distance": 18, "ease": GLIDE}),
    text("credit", "This film was made by an agent, with Kinema.", 812, 24, "JetBrains Mono", 400, "#B7BCC6", cred,
         {"type": "reveal", "unit": "word", "stagger": 0.05, "duration": 0.35, "ease": GLIDE}),
    text("credits", 'Music: "Arctic Orchestral Cue" by graham_makes (CC BY 3.0)\n'
                    '"Epic Orchestral Battle/Film Score" by Leonard.B.Blaesing (CC BY 4.0)\n'
                    'Sound: "Large Spaceship Flyby 001" by MeijstroAudio (CC BY 4.0) · Ships: Quaternius (CC0) · Earth and Moon: NASA',
         892, 19, "JetBrains Mono", 400, "#8F95A1", cred + 0.35,
         {"type": "reveal", "unit": "line", "stagger": 0.1, "duration": 0.4, "ease": GLIDE}, 1.45),
    {"id": "score", "kind": "audio", "start": 0.0, "duration": 90.0, "transform": {}, "opacity": 1.0, "blend": "normal", "source": "v7-score",
     "audio": {"role": "bed", "cue": "bed", "offset": 0.0, "gain_db": 0.0}},
]
ops = [
    {"op": "delete-comp", "comp": "main", "reason": "the starter comp is replaced by the film"},
    {"op": "create-comp", "comp": "main", "size": [1920, 1080], "duration": 90.0,
     "reason": "flagship v7: one drone flight; the 2D pieces cut in on frames where the 3D panel shows their exact first and last frames",
     "layers": layers},
]
print(json.dumps(ops, indent=1))  # ASCII-escaped: Windows python writes stdout as cp1252
PY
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
"$KIN" render --project "$PROJ" --frames all --audio mix -o "$OUT/kinema-launch-v7.mp4" > "$OUT/render.json"

step "credits"
"$KIN" credits --project "$PROJ" --emit "$OUT/credits" > "$OUT/credits.json" || true

step "disk: drop the frame cache (rebuilt from the bake on demand)"
rm -rf "$PROJ/.kinema/cache/frames"

T1=$(date +%s)
step "done in $((T1 - T0)) s; outputs in $OUT"
ls -l "$OUT" >&2
