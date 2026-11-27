#!/usr/bin/env bash
# UniRig first test (M1 route 4): its own example character, then Kinema's CC0 mannequin with the rig
# removed (so its predicted skeleton and weights can be compared with the real ones). Server only.
# Run detached: nohup bash unirig_test.sh > ~/unirig/test.log 2>&1 &
set -uo pipefail
cd ~/unirig/UniRig
. ../.venv/bin/activate
export HF_HOME=~/unirig/hf
OUT=~/unirig/out
mkdir -p "$OUT"
B=~/blender_work/blender-5.2.3-linux-x64/blender
cat > "$OUT/strip_rig.py" <<'PY'
import bpy, sys
src, dst = sys.argv[sys.argv.index("--") + 1:][:2]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=src)
for o in list(bpy.data.objects):
    if o.type == "ARMATURE":
        bpy.data.objects.remove(o, do_unlink=True)
for o in bpy.data.objects:
    for m in list(o.modifiers):
        o.modifiers.remove(m)
    o.vertex_groups.clear()
bpy.ops.export_scene.gltf(filepath=dst, export_format="GLB")
print("stripped", src, "->", dst)
PY
"$B" -b --factory-startup --python "$OUT/strip_rig.py" -- ~/kinema-assets/figures/mannequin/mannequin.glb "$OUT/mannequin_mesh.glb" 2>&1 | grep -E "stripped|Error"
run() {
  local name=$1 input=$2
  for stage in skeleton skin merge; do
    local t0=$(date +%s)
    case $stage in
      skeleton) bash launch/inference/generate_skeleton.sh --input "$input" --output "$OUT/${name}_skeleton.fbx" ;;
      skin) bash launch/inference/generate_skin.sh --input "$OUT/${name}_skeleton.fbx" --output "$OUT/${name}_skin.fbx" ;;
      merge) bash launch/inference/merge.sh --source "$OUT/${name}_skin.fbx" --target "$input" --output "$OUT/${name}_rigged.glb" ;;
    esac
    echo "== $name $stage exit $? in $(( $(date +%s) - t0 )) s"
  done
}
echo "== $(date) start"
# (UniRig's bundled examples are Git LFS pointers in a plain clone; the mannequin is the test.)
run mannequin "$OUT/mannequin_mesh.glb"
nvidia-smi --query-gpu=memory.used --format=csv,noheader
ls -la "$OUT"
echo "== $(date) done"
