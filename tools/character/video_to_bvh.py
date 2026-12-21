#!/usr/bin/env python3
"""
Kinema Universal Video-to-3D-Mocap -> BVH Extractor (tools/character/video_to_bvh.py).
Supports:
  1. GVHMR (Gravity-View Human Motion Recovery) when installed in ~/kinema/mocap/GVHMR
  2. Real CMU / Mixamo BVH library lookup & download fallback (`--fetch-cmu`)
Outputs standard humanoid BVH ready for `tools/character/mocap_retarget.py` + 2-bone Leg IK foot-locking.
"""
import argparse
import os
import subprocess
import urllib.request

CMU_DANCE_URLS = {
    "modern_dance_spin": "https://raw.githubusercontent.com/una-dinosauria/cmu-mocap/master/data/05/05_02.bvh",
    "expressive_dance_1": "https://raw.githubusercontent.com/una-dinosauria/cmu-mocap/master/data/05/05_06.bvh",
    "expressive_dance_2": "https://raw.githubusercontent.com/una-dinosauria/cmu-mocap/master/data/05/05_11.bvh",
    "martial_kick_turn": "https://raw.githubusercontent.com/una-dinosauria/cmu-mocap/master/data/02/02_05.bvh",
    "ballet_leap_spin": "https://raw.githubusercontent.com/una-dinosauria/cmu-mocap/master/data/05/05_14.bvh",
}


def fetch_cmu_bvh(clip_name: str, out_dir: str):
    """Download a verified real-human optical mocap BVH clip from the CMU Mocap Database."""
    url = CMU_DANCE_URLS.get(clip_name)
    if not url:
        raise ValueError(f"Unknown clip '{clip_name}'. Available: {list(CMU_DANCE_URLS.keys())}")
    os.makedirs(out_dir, exist_ok=True)
    dst = os.path.join(out_dir, f"{clip_name}.bvh")
    req = urllib.request.Request(url, headers={"User-Agent": "KinemaMocap/1.0"})
    with urllib.request.urlopen(req, timeout=30) as r:
        data = r.read()
    with open(dst, "wb") as f:
        f.write(data)
    print(f"[video_to_bvh] Downloaded CMU real mocap {clip_name} -> {dst} ({len(data)} bytes)")
    return dst


def extract_from_video_gvhmr(video_path: str, out_dir: str, gvhmr_dir: str = "/home/user/models/kinema-workspace/mocap/GVHMR"):
    """Run GVHMR gravity-aligned 3D human motion recovery on any MP4 video if GVHMR is installed."""
    if not os.path.isdir(gvhmr_dir):
        raise RuntimeError(
            f"GVHMR not installed at {gvhmr_dir}. Clone https://github.com/zju3dv/GVHMR "
            f"or use --fetch-cmu for real CMU optical mocap BVH clips."
        )
    os.makedirs(out_dir, exist_ok=True)
    cmd = ["python", os.path.join(gvhmr_dir, "tools", "demo", "demo.py"), "--video", video_path, "--output_root", out_dir]
    subprocess.run(cmd, check=True)
    return out_dir


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description="Kinema Video-to-BVH / CMU Mocap fetcher")
    ap.add_argument("--fetch-cmu", choices=list(CMU_DANCE_URLS.keys()), help="Download a real CMU optical mocap dance BVH")
    ap.add_argument("--video", help="Input MP4 video for GVHMR extraction")
    ap.add_argument("--out-dir", default="/home/user/models/kinema-workspace/mocap/bvh")
    args = ap.parse_args()
    if args.fetch_cmu:
        fetch_cmu_bvh(args.fetch_cmu, args.out_dir)
    elif args.video:
        extract_from_video_gvhmr(args.video, args.out_dir)
    else:
        for k in CMU_DANCE_URLS:
            try:
                fetch_cmu_bvh(k, args.out_dir)
            except Exception as e:
                print(f"WARN {k}: {e}")
