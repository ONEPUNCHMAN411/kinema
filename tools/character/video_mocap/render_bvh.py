"""Render a BVH as front + side skeleton views, and report joint speed at clip joins vs inside clips."""
import sys, json, subprocess, numpy as np, cv2
sys.argv, args = sys.argv[:1], sys.argv[1:]
sys.path.insert(0, __file__.rsplit("/", 1)[0])
bvh, out = args[0], args[1]
from bvhio import parse_bvh, fk
names, parent, off, data = parse_bvh(bvh)
W = np.array([fk(names, parent, off, r) for r in data])
fps = 1.0 / float(open(bvh).read().split("Frame Time:")[1].split()[0])
v = np.linalg.norm(np.diff(W - W[:, :1], axis=0), axis=-1).max(1) * fps   # fastest limb speed per frame, m/s (root removed)
meta = json.load(open(bvh.replace(".bvh", ".json")))
joins = [r[0] for r in meta["ranges"][1:]]
prev_end = [r[1] for r in meta["ranges"][:-1]]
jm = [float(v[max(0, e - 2): j + 2].max()) for e, j in zip(prev_end, joins)]
print("limb speed m/s: median", round(float(np.median(v)), 2), "p95", round(float(np.percentile(v, 95)), 2), "max", round(float(v.max()), 2))
print("max speed in each join window:", [round(x, 2) for x in jm])
PW, PH = 640, 600
ff = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgr24", "-s", f"{PW*2}x{PH}", "-r", str(fps), "-i", "-",
                       "-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p", out], stdin=subprocess.PIPE)
for t in range(len(W)):
    w = W[t] - [W[t, 0, 0], 0, W[t, 0, 2]]
    clip = sum(1 for j in joins if t >= j)
    pan = []
    for axes, title in (((0, 1, 1), "front"), ((2, 1, -1), "side")):
        img = np.full((PH, PW, 3), 24, np.uint8); cv2.line(img, (0, PH - 50), (PW, PH - 50), (70, 70, 70), 1)
        for j in range(len(names)):
            if parent[j] < 0: continue
            px = lambda q: (int(PW / 2 + q[axes[0]] * 260 * axes[2]), int(PH - 50 - q[1] * 260))
            col = (60, 160, 255) if "Left" in names[j] else (255, 150, 60) if "Right" in names[j] else (230, 230, 230)
            cv2.line(img, px(w[parent[j]]), px(w[j]), col, 3, cv2.LINE_AA)
        cv2.putText(img, f"{title}  t={t / fps:5.2f}s  clip {clip}", (10, 28), cv2.FONT_HERSHEY_SIMPLEX, 0.7, (220, 220, 220), 2)
        pan.append(img)
    ff.stdin.write(np.hstack(pan).tobytes())
ff.stdin.close(); ff.wait(); print("wrote", out)
