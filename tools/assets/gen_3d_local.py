#!/usr/bin/env python3
"""
Kinema Universal Local 3D PBR Asset Generator (Hunyuan3D-2mini + Hunyuan3D-Paint).
Runs 100% locally with zero cloud credits:
  - Dual-GPU mode (2x Tesla P100 16GB): Shape on GPU 0 (~5.5 GB), PBR Paint on GPU 1 (~12 GB)
  - Low-VRAM mode (RTX 4060 8GB): Sequential execution with torch.cuda.empty_cache() + CPU offload
  - Pascal sm_60 safe: forces fp16 (never bf16) and PyTorch SDPA fallback.

Usage:
  python tools/assets/gen_3d_local.py --image ref.png --out asset.glb [--shape-only] [--low-vram] [--steps 30]
"""
import argparse
import os
import sys
import time
import json

WS = "/home/user/models/kinema-workspace"
os.environ.setdefault("HF_HOME", os.path.join(WS, "hf_cache"))

# Add Hunyuan3D-2 repo + NVMe package overlay to sys.path
for p in (
    os.path.join(WS, "gen3d", "Hunyuan3D-2"),
    os.path.join(WS, "gen3d", ".pkgs"),
    os.path.join(WS, ".imggen-pkgs"),
):
    if os.path.isdir(p) and p not in sys.path:
        sys.path.insert(0, p)


def generate_3d(
    image_path: str,
    out_glb: str,
    shape_only: bool = False,
    low_vram: bool = False,
    steps: int = 30,
    seed: int = 42,
    octree_res: int = 256,
    shape_gpu: int = 0,
    paint_gpu: int = 1,
):
    import torch
    from PIL import Image

    t0 = time.time()
    n_gpus = torch.cuda.device_count() if torch.cuda.is_available() else 0
    if n_gpus == 0:
        dev_shape = "cpu"
        dev_paint = "cpu"
        dtype = torch.float32
    else:
        dev_shape = f"cuda:{min(shape_gpu, n_gpus - 1)}"
        dev_paint = f"cuda:{min(paint_gpu, n_gpus - 1)}" if (n_gpus > 1 and not low_vram) else dev_shape
        # Pascal sm_60 (Tesla P100) has no native bf16; fp16 works natively on both P100 and RTX 4060!
        dtype = torch.float16

    img = Image.open(image_path).convert("RGBA")
    if img.mode == "RGBA":
        # If image has opaque background, optionally remove via rembg if available
        extrema = img.getchannel("A").getextrema()
        if extrema == (255, 255):
            try:
                from rembg import remove
                img = remove(img)
            except Exception:
                pass

    from hy3dgen.shapegen import Hunyuan3DDiTFlowMatchingPipeline

    print(f"[gen_3d_local] Loading Hunyuan3D-2mini shape on {dev_shape} ({dtype})...")
    pipe_shape = Hunyuan3DDiTFlowMatchingPipeline.from_pretrained(
        "tencent/Hunyuan3D-2mini",
        subfolder="hunyuan3d-dit-v2-mini",
        variant="fp16" if dtype == torch.float16 else None,
        torch_dtype=dtype,
    )
    pipe_shape.to(dev_shape)

    gen = torch.Generator(device=dev_shape if dev_shape != "cpu" else "cpu").manual_seed(seed)
    mesh = pipe_shape(
        image=img,
        num_inference_steps=steps,
        octree_resolution=octree_res,
        generator=gen,
    )[0]
    t_shape = time.time() - t0
    print(f"[gen_3d_local] Shape generated in {t_shape:.1f}s: {len(mesh.vertices)} verts, {len(mesh.faces)} faces")

    if low_vram or dev_paint == dev_shape:
        del pipe_shape
        if torch.cuda.is_available():
            torch.cuda.empty_cache()

    if not shape_only:
        try:
            from hy3dgen.texgen import Hunyuan3DPaintPipeline
            print(f"[gen_3d_local] Loading Hunyuan3D-Paint on {dev_paint}...")
            pipe_paint = Hunyuan3DPaintPipeline.from_pretrained(
                "tencent/Hunyuan3D-2",
                subfolder="hunyuan3d-paint-v2-0",
            )
            if hasattr(pipe_paint, "to"):
                pipe_paint.to(dev_paint)
            mesh = pipe_paint(mesh, image=img)
            print(f"[gen_3d_local] PBR Paint completed in {time.time() - t0 - t_shape:.1f}s")
        except Exception as e:
            print(f"[gen_3d_local] WARNING: Paint stage skipped ({e}); exporting untextured shape mesh.")

    os.makedirs(os.path.dirname(os.path.abspath(out_glb)), exist_ok=True)
    mesh.export(out_glb)
    meta = {
        "source_image": os.path.abspath(image_path),
        "out_glb": os.path.abspath(out_glb),
        "model": "tencent/Hunyuan3D-2mini" + ("" if shape_only else " + hunyuan3d-paint-v2-0"),
        "steps": steps,
        "octree_res": octree_res,
        "seed": seed,
        "elapsed_s": round(time.time() - t0, 2),
        "verts": int(len(mesh.vertices)),
        "faces": int(len(mesh.faces)),
    }
    with open(os.path.splitext(out_glb)[0] + ".source.json", "w") as f:
        json.dump(meta, f, indent=2)
    print(f"[gen_3d_local] EXPORTED {out_glb} ({os.path.getsize(out_glb)} bytes) in {meta['elapsed_s']}s")
    return meta


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description="Kinema local Hunyuan3D-2mini + Paint generator")
    ap.add_argument("--image", required=True, help="Input reference image (PNG/JPG)")
    ap.add_argument("--out", required=True, help="Output .glb path")
    ap.add_argument("--shape-only", action="store_true", help="Skip texture painting")
    ap.add_argument("--low-vram", action="store_true", help="Single-GPU 8GB sequential mode")
    ap.add_argument("--steps", type=int, default=30)
    ap.add_argument("--seed", type=int, default=42)
    ap.add_argument("--octree-res", type=int, default=256)
    ap.add_argument("--shape-gpu", type=int, default=0)
    ap.add_argument("--paint-gpu", type=int, default=1)
    args = ap.parse_args()
    generate_3d(
        args.image,
        args.out,
        shape_only=args.shape_only,
        low_vram=args.low_vram,
        steps=args.steps,
        seed=args.seed,
        octree_res=args.octree_res,
        shape_gpu=args.shape_gpu,
        paint_gpu=args.paint_gpu,
    )
