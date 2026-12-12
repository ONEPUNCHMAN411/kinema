"""Encode the rendered frames (vault-pNN then ui-pNN, Parts 1..10) to one 1080p30 H.264 file with the
mastered audio, plus a 6 Mbps phone version. PyAV only (no ffmpeg on PATH).

usage (from the kinema repo root): python -I packages/compose/examples/other-1pct/tools/assemble.py
"""
import os, sys
import av
import numpy as np
from PIL import Image

ROOT = os.path.join("target", "other-1pct")
FR = os.path.join(ROOT, "frames")
PARTS = [f"p{i:02d}" for i in range(1, 11)]
DL = os.path.expanduser(r"~\Downloads")


def frames():
    for p in PARTS:
        for comp in (f"vault-{p}", f"ui-{p}"):
            d = os.path.join(FR, comp)
            names = sorted(f for f in os.listdir(d) if f.startswith("frame-"))
            for n in names:
                yield np.asarray(Image.open(os.path.join(d, n)).convert("RGB"))


def encode(out, rate=None, size=(1920, 1080)):
    audio = av.open(os.path.join(ROOT, "audio", "master.wav"))
    o = av.open(out, "w")
    v = o.add_stream("libx264", rate=30)
    v.width, v.height, v.pix_fmt = size[0], size[1], "yuv420p"
    if rate is None:
        v.options = {"crf": "18", "preset": "fast"}
    else:
        # phone: 720p, quality-targeted with a 6 Mbps ceiling (this mostly static UI needs far less)
        v.options = {"crf": "23", "maxrate": str(int(rate)), "bufsize": str(int(rate) * 2), "preset": "fast"}
    a = o.add_stream("aac", rate=48000)
    a.bit_rate = 192000
    n = 0
    for img in frames():
        f = av.VideoFrame.from_ndarray(img, format="rgb24")
        if size != (1920, 1080):
            f = f.reformat(width=size[0], height=size[1])
        for pkt in v.encode(f):
            o.mux(pkt)
        n += 1
    for pkt in v.encode():
        o.mux(pkt)
    for fr in audio.decode(audio=0):
        fr.pts = None
        for pkt in a.encode(fr):
            o.mux(pkt)
    for pkt in a.encode():
        o.mux(pkt)
    o.close()
    print(out, n, "frames", round(n / 30, 2), "s")


if __name__ == "__main__":
    which = sys.argv[1] if len(sys.argv) > 1 else "full"
    if which == "full":
        encode(os.path.join(DL, "the-other-1pct.mp4"))
    else:
        encode(os.path.join(DL, "the-other-1pct-phone.mp4"), rate=6_000_000, size=(1280, 720))
