"""Kinema stand-in for flash_attn.flash_attn_varlen_qkvpacked_func (P100, sm_60, has no FlashAttention).

qkv is (total, 3, H, D) with sequences packed back to back; cu_seqlens holds their start offsets
plus the total. Sequences of equal length are batched through PyTorch's scaled_dot_product_attention,
so the common case (point patches of one size) is a single call. Output is (total, H, D)."""
import torch
import torch.nn.functional as F


def flash_attn_varlen_qkvpacked_func(qkv, cu_seqlens, max_seqlen=None, dropout_p=0.0, softmax_scale=None,
                                     causal=False, **_):
    dtype = qkv.dtype
    if qkv.device.type == "cuda" and torch.cuda.get_device_capability(qkv.device)[0] < 7:
        qkv = qkv.float()  # Pascal has slow half matmuls; fp32 is faster and safer there.
    out = torch.empty(qkv.shape[0], qkv.shape[2], qkv.shape[3], dtype=qkv.dtype, device=qkv.device)
    cu = cu_seqlens.long()
    starts, lens = cu[:-1], cu[1:] - cu[:-1]
    for L in torch.unique(lens).tolist():
        if L == 0:
            continue
        sel = starts[lens == L]
        idx = (sel[:, None] + torch.arange(L, device=qkv.device)[None, :]).reshape(-1)
        x = qkv[idx].reshape(sel.numel(), L, 3, qkv.shape[2], qkv.shape[3])
        q, k, v = (t.transpose(1, 2) for t in x.unbind(dim=2))  # (B, H, L, D)
        o = F.scaled_dot_product_attention(q, k, v, dropout_p=dropout_p, is_causal=causal, scale=softmax_scale)
        out[idx] = o.transpose(1, 2).reshape(-1, qkv.shape[2], qkv.shape[3])
    return out.to(dtype)
