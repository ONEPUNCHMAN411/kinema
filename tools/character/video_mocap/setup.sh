#!/usr/bin/env bash
# One-time setup of the video-mocap environment (P100 / Pascal safe). Everything lives in $KINEMA_MOCAP_HOME.
# Licences: rtmlib + RTMW models Apache-2.0, ONNX Runtime MIT, MotionBERT Apache-2.0, PyTorch BSD, yt-dlp Unlicense.
set -euo pipefail
H=${KINEMA_MOCAP_HOME:-$HOME/models/kinema-workspace/mocap}
mkdir -p "$H" && cd "$H"
[ -x .venv/bin/python ] || python3 -m venv .venv
.venv/bin/pip install -U pip yt-dlp rtmlib opencv-python-headless scipy huggingface_hub easydict pyyaml tqdm
# rtmlib pulls the CPU onnxruntime; the GPU build needs CUDA 13, which has no Pascal kernels, so CPU it is
# (RTMW-x runs ~0.28 s/frame on the X99 CPU). On a newer GPU: pip uninstall onnxruntime; pip install "onnxruntime-gpu[cuda,cudnn]"
.venv/bin/pip install torch==2.4.1 --index-url https://download.pytorch.org/whl/cu118   # last stack with sm_60 kernels we verified
.venv/bin/python - <<'PY'
from huggingface_hub import snapshot_download
snapshot_download("walterzhu/MotionBERT", local_dir="MotionBERT", allow_patterns=["LICENSE", "lib/*", "lib/**", "configs/pose3d/*",
    "checkpoint/pose3d/FT_MB_lite_MB_ft_h36m_global_lite/*", "params/*"])
PY
echo "video mocap ready in $H"
