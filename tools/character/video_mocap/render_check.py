"""Side-by-side check video: source shot + 2D keypoints | BVH skeleton front view | BVH skeleton side view.

usage: render_check.py video.mp4 lift.npz bvh_dir out.mp4 [seg ...]   (no segs = all, back to back)
The skeleton is rebuilt from the BVH file by forward kinematics, so this checks the file itself.
"""
import sys, json, re, subprocess, numpy as np, cv2
from scipy.spatial.transform import Rotation as Rot
video, lift, bdir, out = sys.argv[1:5]
D = np.load(lift, allow_pickle=True); meta = json.loads(str(D["meta"]))
segs = [int(s) for s in sys.argv[5:]] or [m["seg"] for m in meta["segments"]]

from bvhio import parse_bvh, fk

BONES2D = [(5,7),(7,9),(6,8),(8,10),(5,6),(11,12),(5,11),(6,12),(11,13),(13,15),(12,14),(14,16),(15,17),(15,19),(16,20),(16,22),(0,5),(0,6)]
HANDS = [(0,1),(1,2),(2,3),(3,4),(0,5),(5,6),(6,7),(7,8),(0,9),(9,10),(10,11),(11,12),(0,13),(13,14),(14,15),(15,16),(0,17),(17,18),(18,19),(19,20)]
cap = cv2.VideoCapture(video); fps = cap.get(cv2.CAP_PROP_FPS)
PW, PH = 640, 540
ff = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgr24", "-s", f"{PW*3}x{PH}", "-r", str(fps), "-i", "-",
                       "-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p", out], stdin=subprocess.PIPE)

def panel(W, names, parent, axes, title, col):
    img = np.full((PH, PW, 3), 24, np.uint8)
    cv2.line(img, (0, PH - 60), (PW, PH - 60), (70, 70, 70), 1)
    sc = 230
    for j in range(len(names)):
        if parent[j] < 0: continue
        p, q = W[parent[j]], W[j]
        def px(v): return (int(PW / 2 + v[axes[0]] * sc * axes[2]), int(PH - 60 - v[1] * sc))
        side = (60, 160, 255) if "Left" in names[j] else (255, 150, 60) if "Right" in names[j] else (230, 230, 230)
        cv2.line(img, px(p), px(q), side, 3, cv2.LINE_AA)
    cv2.putText(img, title, (10, 26), cv2.FONT_HERSHEY_SIMPLEX, 0.7, col, 2)
    return img

for i in segs:
    names, parent, off, data = parse_bvh(f"{bdir}/seg{i}.bvh")
    frames = D[f"seg{i}_frames"]; kp = D[f"seg{i}_kp2d"]
    cap.set(cv2.CAP_PROP_POS_FRAMES, int(frames[0]))
    for t, fr in enumerate(frames):
        ok, img = cap.read()
        if not ok: break
        k = kp[t]
        for a_, b_ in BONES2D:
            cv2.line(img, tuple(int(v) for v in k[a_, :2]), tuple(int(v) for v in k[b_, :2]), (0, 255, 255), 3, cv2.LINE_AA)
        for base in (91, 112):
            for a_, b_ in HANDS:
                if k[base + a_, 2] > 0.3 and k[base + b_, 2] > 0.3:
                    cv2.line(img, tuple(int(v) for v in k[base + a_, :2]), tuple(int(v) for v in k[base + b_, :2]), (255, 0, 255), 2, cv2.LINE_AA)
        x0, y0, x1, y1 = k[:23, 0].min(), k[:23, 1].min(), k[:23, 0].max(), k[:23, 1].max()
        cx, cy, half = (x0 + x1) / 2, (y0 + y1) / 2, max(x1 - x0, (y1 - y0) * PW / PH) * 0.65
        hh = half * PH / PW
        M = np.float32([[PW / (2 * half), 0, -(cx - half) * PW / (2 * half)], [0, PH / (2 * hh), -(cy - hh) * PH / (2 * hh)]])
        src = cv2.warpAffine(img, M, (PW, PH))
        cv2.putText(src, f"seg {i}  {fr / fps:6.2f}s", (10, 26), cv2.FONT_HERSHEY_SIMPLEX, 0.7, (255, 255, 255), 2)
        W = fk(names, parent, off, data[t]); W = W - [W[0, 0], 0, W[0, 2]]
        front = panel(W, names, parent, (0, 1, 1), "BVH front", (200, 255, 200))
        side = panel(W, names, parent, (2, 1, -1), "BVH side", (200, 200, 255))
        ff.stdin.write(np.hstack([src, front, side]).tobytes())
ff.stdin.close(); ff.wait(); print("wrote", out)
