"""Per-frame plausibility gate for lifted 3D clips; keeps only clean sub-ranges.

usage: qc_clips.py lift.npz out_lift.npz --segs 7 8 ... [--min-len 16] [--trim 2]
Rejects a frame when any of:
  BONE-STRETCH  a limb bone stays <0.6x or >1.6x its median length for more than --max-repair frames.
                Shorter runs are REPAIRED: the bone's direction is interpolated from the good frames on
                either side and the limb is rebuilt at median lengths (a bone pointing at the camera loses
                its depth in MotionBERT and its direction turns to noise).
  JUMP          a joint (root removed) moves >4x the clip's median per-frame motion and >0.25 leg lengths
                in one frame
  (No knee-axis test: classical turnout (aramandi) rotates the knee hinge far from the hips' axis.)
  COLLAPSE      head-to-lowest-ankle height <0.6x the clip's 90th percentile
  OUT-OF-FRAME  a hip, knee or ankle keypoint lies outside the picture (camera pushed in / legs cropped)
  SCALE-JUMP    the dancer's 2D body scale (median of torso, thigh and upper-arm lengths, so raised arms or
                a crouch do not count) leaves 0.65-1.5x the clip median: a close-up inside one shot. (Film cameras
                dolly constantly; gradual scale change is fine for the lift.)
  FAST-CAMERA   (with --video) mean frame-to-frame pixel change of the picture (160x84) > --cam-max:
                whip pans and camera rushes blur the dancer and the 2D pose goes wrong
  LOW-2D        mean score of the 12 limb keypoints <0.55x the clip median
Frames next to rejects (+-2) are dropped too; clip edges are trimmed (cuts often carry blended frames).
"""
import json, argparse, numpy as np
ap = argparse.ArgumentParser(); ap.add_argument("lift"); ap.add_argument("out")
ap.add_argument("--segs", type=int, nargs="+", required=True); ap.add_argument("--min-len", type=int, default=16)
ap.add_argument("--trim", type=int, default=2)
ap.add_argument("--max-repair", type=int, default=8)
ap.add_argument("--video"); ap.add_argument("--cam-max", type=float, default=20.0)
a = ap.parse_args()
D = np.load(a.lift, allow_pickle=True); meta = json.loads(str(D["meta"]))
BONES = [(1, 2), (2, 3), (4, 5), (5, 6), (11, 12), (12, 13), (14, 15), (15, 16)]
LIMB2D = [5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
def nrm(v): return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-8)
out, new_meta, report = {}, [], []
cam = None
if a.video:
    import cv2
    cap = cv2.VideoCapture(a.video); cam = {}; prev = None; fi = 0
    while True:
        ok, f = cap.read()
        if not ok: break
        g = cv2.resize(f, (160, 84)).astype(np.int16)
        cam[fi] = 0.0 if prev is None else float(np.abs(g - prev).mean()); prev = g; fi += 1
for s in a.segs:
    P = D[f"seg{s}_j3d"] * np.array([1, -1, -1]); k = D[f"seg{s}_kp2d"]; fr = D[f"seg{s}_frames"]
    T = len(P); bad = {}
    P = P.copy(); unrep = np.zeros(T, bool); repaired = 0
    for (i, j) in BONES:            # parents before children: thigh, shin, upper arm, forearm
        v = P[:, j] - P[:, i]; l = np.linalg.norm(v, axis=-1); m = np.median(l)
        badb = (l < 0.6 * m) | (l > 1.6 * m)
        d = nrm(v); good = ~badb
        if good.sum() >= 2:
            t_all = np.arange(T)
            for c in range(3): d[badb, c] = np.interp(t_all[badb], t_all[good], d[good, c])
            d = nrm(d)
        # runs longer than max_repair stay bad
        run = 0
        for t in range(T):
            run = run + 1 if badb[t] else 0
            if run > a.max_repair: unrep[t - run + 1: t + 1] = True
        repaired += int(badb.sum())
        newj = P[:, i] + d * m
        delta = newj - P[:, j]
        sub = {2: [3], 5: [6], 12: [13], 15: [16]}.get(j, [])
        P[:, j] = newj
        for c_ in sub: P[:, c_] += delta
    bad["BONE-STRETCH"] = unrep
    R = P - P[:, :1]
    leg = np.median(np.linalg.norm(P[:, 1] - P[:, 2], axis=-1) + np.linalg.norm(P[:, 2] - P[:, 3], axis=-1))
    sp = np.zeros(T); sp[1:] = np.linalg.norm(np.diff(R, axis=0), axis=-1).max(1) / leg
    bad["JUMP"] = (sp > 4 * np.median(sp[1:])) & (sp > 0.25)
    h = P[:, 10, 1] - np.minimum(P[:, 3, 1], P[:, 6, 1]); bad["COLLAPSE"] = h < 0.6 * np.percentile(h, 90)
    Wd, Hd = meta["size"]
    lb = k[:, 11:17, :2]
    bad["OUT-OF-FRAME"] = ((lb[..., 0] < 2) | (lb[..., 0] > Wd - 2) | (lb[..., 1] < 2) | (lb[..., 1] > Hd - 2)).any(1)
    def L2(i, j): return np.linalg.norm(k[:, i, :2] - k[:, j, :2], axis=-1)
    torso = np.linalg.norm((k[:, 5, :2] + k[:, 6, :2]) / 2 - (k[:, 11, :2] + k[:, 12, :2]) / 2, axis=-1)
    hgt = np.median(np.stack([torso, L2(11, 13), L2(12, 14), L2(5, 7), L2(6, 8), L2(5, 6) * 1.3]), axis=0)
    r_ = hgt / np.median(hgt); sj = (r_ < 0.65) | (r_ > 1.5)
    bad["SCALE-JUMP"] = sj
    if cam is not None: bad["FAST-CAMERA"] = np.array([cam.get(int(f_), 0.0) > a.cam_max for f_ in fr])
    sc = k[:, LIMB2D, 2].mean(1); bad["LOW-2D"] = sc < 0.55 * np.median(sc)
    any_bad = np.zeros(T, bool)
    for v in bad.values(): any_bad |= v
    grow = any_bad.copy()
    for d in (1, 2): grow[d:] |= any_bad[:-d]; grow[:-d] |= any_bad[d:]
    grow[:a.trim] = True; grow[T - a.trim:] = True
    runs, start = [], None
    for t in range(T + 1):
        ok = t < T and not grow[t]
        if ok and start is None: start = t
        if not ok and start is not None:
            if t - start >= a.min_len: runs.append((start, t))
            start = None
    report.append(dict(seg=s, frames=T, repaired_bone_frames=repaired, **{k_: int(v.sum()) for k_, v in bad.items()}, kept=[list(r) for r in runs]))
    print(report[-1])
    for (b, e) in runs:
        n = len(new_meta)
        out[f"seg{n}_j3d"] = (P * np.array([1, -1, -1]))[b:e].astype(np.float32); out[f"seg{n}_kp2d"] = k[b:e]; out[f"seg{n}_frames"] = fr[b:e]
        new_meta.append(dict(seg=n, source_seg=s, start=float(fr[b] / meta["fps"]), end=float((fr[e - 1] + 1) / meta["fps"]), frames=e - b))
out["meta"] = np.array(json.dumps(dict(meta, segments=new_meta, qc=report)))
np.savez(a.out, **out)
print("kept clips", len(new_meta), "frames", sum(m["frames"] for m in new_meta), "seconds", round(sum(m["frames"] for m in new_meta) / meta["fps"], 2))
