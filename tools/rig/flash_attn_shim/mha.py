"""A stand-in for flash_attn.modules.mha.MHA on GPUs FlashAttention does not support (the P100).
Same constructor arguments and parameter names (Wqkv, or Wq and Wkv for cross attention, and
out_proj), so pretrained weights load unchanged; the attention itself is PyTorch's
scaled_dot_product_attention. Kinema's own code (UniRig setup, tools/rig)."""
import torch
import torch.nn as nn
import torch.nn.functional as F


class MHA(nn.Module):
    def __init__(self, embed_dim, num_heads, num_heads_kv=None, cross_attn=False, qkv_proj_bias=True,
                 out_proj_bias=True, dropout=0.0, softmax_scale=None, causal=False, layer_idx=None,
                 dwconv=False, rotary_emb_dim=0, use_flash_attn=False, device=None, dtype=None, **_ignored):
        super().__init__()
        kw = {"device": device, "dtype": dtype}
        self.embed_dim = embed_dim
        self.num_heads = num_heads
        self.num_heads_kv = num_heads_kv or num_heads
        self.head_dim = embed_dim // num_heads
        self.cross_attn = cross_attn
        self.causal = causal
        self.softmax_scale = softmax_scale
        self.dropout = dropout
        kv_dim = 2 * self.head_dim * self.num_heads_kv
        if cross_attn:
            self.Wq = nn.Linear(embed_dim, embed_dim, bias=qkv_proj_bias, **kw)
            self.Wkv = nn.Linear(embed_dim, kv_dim, bias=qkv_proj_bias, **kw)
        else:
            self.Wqkv = nn.Linear(embed_dim, embed_dim + kv_dim, bias=qkv_proj_bias, **kw)
        self.out_proj = nn.Linear(embed_dim, embed_dim, bias=out_proj_bias, **kw)

    def forward(self, x, x_kv=None, key_padding_mask=None, **_ignored):
        b, n, _ = x.shape
        h, hk, d = self.num_heads, self.num_heads_kv, self.head_dim
        if self.cross_attn:
            q = self.Wq(x).view(b, n, h, d)
            src = x if x_kv is None else x_kv
            kv = self.Wkv(src).view(b, src.shape[1], 2, hk, d)
        else:
            qkv = self.Wqkv(x)
            q = qkv[..., : h * d].view(b, n, h, d)
            kv = qkv[..., h * d:].view(b, n, 2, hk, d)
        k, v = kv[:, :, 0], kv[:, :, 1]
        if hk != h:
            k = k.repeat_interleave(h // hk, dim=2)
            v = v.repeat_interleave(h // hk, dim=2)
        mask = None
        if key_padding_mask is not None:
            mask = key_padding_mask[:, None, None, :].to(torch.bool)
        out = F.scaled_dot_product_attention(q.transpose(1, 2), k.transpose(1, 2), v.transpose(1, 2), attn_mask=mask,
                                             dropout_p=self.dropout if self.training else 0.0, is_causal=self.causal and mask is None,
                                             scale=self.softmax_scale)
        return self.out_proj(out.transpose(1, 2).reshape(b, n, h * d))
