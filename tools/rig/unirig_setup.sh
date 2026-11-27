#!/usr/bin/env bash
# UniRig on the render server (UPGRADE-PLAN M1 route 4, first test; MIT code, model weights from its
# Hugging Face card). Isolated Python 3.11 environment in ~/unirig/.venv; the P100 (sm_60) cannot run
# FlashAttention, so it is left out and the attention back-end is switched to PyTorch's SDPA after.
# Run detached: nohup bash unirig_setup.sh > ~/unirig/setup.log 2>&1 &
set -euo pipefail
mkdir -p ~/unirig && cd ~/unirig
echo "== $(date) start"
[ -d UniRig ] || git clone --depth 1 https://github.com/VAST-AI-Research/UniRig.git
export PATH="$HOME/.local/bin:$PATH"
command -v uv >/dev/null || curl -LsSf https://astral.sh/uv/install.sh | sh
uv python install 3.11
[ -d .venv ] || uv venv --python 3.11 .venv
. .venv/bin/activate
echo "== torch (cu118 keeps sm_60)"
uv pip install torch==2.4.1 torchvision==0.19.1 --index-url https://download.pytorch.org/whl/cu118
grep -v -i '^flash_attn' UniRig/requirements.txt > req-noflash.txt
echo "== requirements without flash_attn"
uv pip install -r req-noflash.txt
uv pip install spconv-cu118
uv pip install torch_scatter torch_cluster -f https://data.pyg.org/whl/torch-2.4.0+cu118.html
uv pip install numpy==1.26.4 psutil pip  # pip: launch scripts call `pip install`
echo "== check"
python - <<'PY'
import torch
print("torch", torch.__version__, "cuda", torch.cuda.is_available(), "capability", torch.cuda.get_device_capability(0))
x = torch.randn(256, 256, device="cuda")
print("matmul ok", float((x @ x).sum()) == float((x @ x).sum()))
import spconv, torch_scatter, torch_cluster, bpy
print("spconv", spconv.__version__, "bpy", bpy.app.version_string)
PY
echo "== flash attention references to patch"
grep -rn -i "flash" UniRig/src UniRig/configs 2>/dev/null | head -30 || true
echo "== $(date) done"
