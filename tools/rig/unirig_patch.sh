#!/usr/bin/env bash
# Make UniRig run without FlashAttention (P100, sm_60): install a drop-in flash_attn package whose MHA
# keeps the parameter names (weights load unchanged) and uses PyTorch attention, and switch the configs
# from flash to PyTorch's own attention. Idempotent. Run after unirig_setup.sh.
set -euo pipefail
cd ~/unirig
. .venv/bin/activate
SITE=$(python -c "import site; print(site.getsitepackages()[0])")
mkdir -p "$SITE/flash_attn/modules"
cp ~/unirig/flash_attn_shim_mha.py "$SITE/flash_attn/modules/mha.py"
cp ~/unirig/flash_attn_shim_varlen.py "$SITE/flash_attn/varlen.py"
cat > "$SITE/flash_attn/__init__.py" <<'PY'
"""Kinema stand-in for FlashAttention on GPUs it does not support: modules.mha.MHA and
flash_attn_varlen_qkvpacked_func, both on PyTorch attention."""
__version__ = "0.0.0-kinema-shim"
from .varlen import flash_attn_varlen_qkvpacked_func  # PTv3 (skin model) calls this directly
PY
: > "$SITE/flash_attn/modules/__init__.py"
cd UniRig
# Skeleton model: transformers' FlashAttention-2 back-end -> PyTorch SDPA.
sed -i 's/_attn_implementation: flash_attention_2/_attn_implementation: sdpa/' configs/model/unirig_ar_350m_1024_81920_float32.yaml
# Skin model: PTv3's flash path asserts FlashAttention; use its plain attention path.
sed -i 's/^\(\s*\)flash: True/\1flash: False/' configs/model/unirig_skin.yaml
grep -n "_attn_implementation\|flash" configs/model/unirig_ar_350m_1024_81920_float32.yaml configs/model/unirig_skin.yaml
python -c "from flash_attn.modules.mha import MHA; import torch; m = MHA(embed_dim=64, num_heads=4, cross_attn=True); print('shim ok', m(torch.randn(2, 5, 64), x_kv=torch.randn(2, 7, 64)).shape)"
python -c "import torch, flash_attn; H, D = 4, 16; qkv = torch.randn(10, 3, H, D, device='cuda'); cu = torch.tensor([0, 4, 8, 10], device='cuda', dtype=torch.int32); o = flash_attn.flash_attn_varlen_qkvpacked_func(qkv, cu, max_seqlen=4); q, k, v = qkv[4:8].unbind(1); ref = torch.softmax((q.transpose(0, 1) @ k.permute(1, 2, 0)) / D ** 0.5, -1) @ v.transpose(0, 1); print('varlen ok', torch.allclose(o[4:8], ref.transpose(0, 1), atol=1e-4))"
