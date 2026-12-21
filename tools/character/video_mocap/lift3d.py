"""Track the main dancer in RTMW 2D output, keep clean full-body runs, lift each to 3D with MotionBERT.

usage: lift3d.py pose2d.npz cuts.txt out.npz [--min-len 24]
Output npz: one entry per segment: seg{i}_j3d (T,17,3, H36M order, image axes x right / y down / z away,
normalised units), seg{i}_kp2d (T,133,3 px+score), seg{i}_frames, plus meta json.
"""
import sys, json, argparse, numpy as np, torch
import os
MB = os.path.join(os.environ.get("KINEMA_MOCAP_HOME", "/home/user/models/kinema-workspace/mocap"), "MotionBERT")
sys.path.insert(0, MB)
from functools import partial
from lib.model.DSTformer import DSTformer
from lib.utils.utils_data import crop_scale, flip_data

ap = argparse.ArgumentParser()
ap.add_argument("pose2d"); ap.add_argument("cuts"); ap.add_argument("out")
ap.add_argument("--min-len", type=int, default=24)
ap.add_argument("--min-height", type=float, default=0.22, help="person bbox height / frame height")
ap.add_argument("--conf", type=float, default=0.35)
a = ap.parse_args()

d = np.load(a.pose2d, allow_pickle=True)
frames, KP, SC, fps = d["frames"], d["kps"], d["scores"], float(d["fps"])
W, H = d["size"]
cut_frames = set(int(round(float(t) * fps)) for t in open(a.cuts).read().split())
BODY_REQ = [5, 6, 11, 12, 13, 14, 15, 16]          # shoulders, hips, knees, ankles

def bbox(k, s):
    m = s[:17] > 0.3
    if m.sum() < 5: return None
    p = k[:17][m]
    return np.array([p[:, 0].min(), p[:, 1].min(), p[:, 0].max(), p[:, 1].max()])

def iou(b1, b2):
    x1, y1 = np.maximum(b1[:2], b2[:2]); x2, y2 = np.minimum(b1[2:], b2[2:])
    inter = max(0, x2 - x1) * max(0, y2 - y1)
    u = (b1[2]-b1[0])*(b1[3]-b1[1]) + (b2[2]-b2[0])*(b2[3]-b2[1]) - inter
    return inter / u if u > 0 else 0

# greedy IoU tracking
tracks, active = [], []          # track = list of (frame_idx_in_arrays, person_idx, bbox)
for fi in range(len(frames)):
    k, s = KP[fi], SC[fi]
    dets = []
    for pi in range(len(k)):
        b = bbox(k[pi], s[pi])
        if b is not None: dets.append((pi, b))
    new_active, used = [], set()
    cut = int(frames[fi]) in cut_frames
    for t in ([] if cut else active):
        best, bj = 0.3, None
        for j, (pi, b) in enumerate(dets):
            if j in used: continue
            v = iou(t[-1][2], b)
            if v > best: best, bj = v, j
        if bj is not None and t[-1][0] == fi - 1:
            used.add(bj); t.append((fi, dets[bj][0], dets[bj][1])); new_active.append(t)
    for j, (pi, b) in enumerate(dets):
        if j not in used:
            t = [(fi, pi, b)]; tracks.append(t); new_active.append(t)
    active = new_active

def good(fi, pi):
    s = SC[fi][pi]; b = bbox(KP[fi][pi], s)
    return (s[BODY_REQ] > a.conf).all() and b is not None and (b[3] - b[1]) / H > a.min_height

segs = []
for t in tracks:
    # split a track into runs of good frames (allow gaps <= 3 frames, interpolated later)
    run, gap = [], 0
    for (fi, pi, b) in t + [(None, None, None)]:
        ok = fi is not None and good(fi, pi)
        if ok:
            run.append((fi, pi)); gap = 0
        else:
            gap += 1
            if fi is not None and run and gap <= 3:
                run.append((fi, pi)); continue
            while run and not good(*run[-1]): run.pop()
            if len(run) >= a.min_len: segs.append(run)
            run, gap = [], 0

# one dancer per moment: when segments overlap in time keep the taller person
def seg_height(r): return np.median([bbox(KP[fi][pi], SC[fi][pi])[3] - bbox(KP[fi][pi], SC[fi][pi])[1] for fi, pi in r])
segs.sort(key=lambda r: -seg_height(r))
taken, keep = np.zeros(len(frames), bool), []
for r in segs:
    idx = [fi for fi, _ in r]
    if taken[idx].mean() > 0.2: continue
    taken[idx] = True; keep.append(r)
keep.sort(key=lambda r: r[0][0])

def to_h36m(k):  # k: (T,133,3) px + score
    T = len(k); y = np.zeros((T, 17, 3), np.float32)
    nose, lsh, rsh, lhip, rhip = k[:, 0], k[:, 5], k[:, 6], k[:, 11], k[:, 12]
    neck = (lsh + rsh) / 2; hip = (lhip + rhip) / 2
    ears = (k[:, 3] + k[:, 4]) / 2
    head = ears.copy(); head[:, :2] = ears[:, :2] + (ears[:, :2] - neck[:, :2]) * 0.55
    head[:, 2] = np.minimum(ears[:, 2], neck[:, 2])
    neck[:, 2] = np.minimum(lsh[:, 2], rsh[:, 2]); hip[:, 2] = np.minimum(lhip[:, 2], rhip[:, 2])
    y[:, 0] = hip; y[:, 1] = rhip; y[:, 2] = k[:, 14]; y[:, 3] = k[:, 16]
    y[:, 4] = lhip; y[:, 5] = k[:, 13]; y[:, 6] = k[:, 15]
    y[:, 7] = (neck + hip) / 2; y[:, 8] = neck; y[:, 9] = nose; y[:, 10] = head
    y[:, 11] = lsh; y[:, 12] = k[:, 7]; y[:, 13] = k[:, 9]
    y[:, 14] = rsh; y[:, 15] = k[:, 8]; y[:, 16] = k[:, 10]
    return y

def interp_low(k, thr=0.3):
    k = k.copy(); T = len(k)
    for j in range(k.shape[1]):
        ok = k[:, j, 2] > thr
        if ok.sum() >= 2 and not ok.all():
            for c in (0, 1):
                k[~ok, j, c] = np.interp(np.where(~ok)[0], np.where(ok)[0], k[ok, j, c])
    return k

model = DSTformer(dim_in=3, dim_out=3, dim_feat=256, dim_rep=512, depth=5, num_heads=8, mlp_ratio=4,
                  norm_layer=partial(torch.nn.LayerNorm, eps=1e-6), maxlen=243, num_joints=17)
ck = torch.load(MB + "/checkpoint/pose3d/FT_MB_lite_MB_ft_h36m_global_lite/best_epoch.bin", map_location="cpu")
model.load_state_dict({k.replace("module.", ""): v for k, v in ck["model_pos"].items()}, strict=True)
model = model.cuda().eval()

def lift(x):  # x: (T,17,3) normalised
    T = len(x); out = np.zeros((T, 17, 3), np.float32); cnt = np.zeros((T, 1, 1), np.float32)
    starts = list(range(0, max(1, T - 243 + 1), 121)) or [0]
    if starts[-1] + 243 < T: starts.append(T - 243)
    with torch.no_grad():
        for s0 in starts:
            seg = torch.from_numpy(x[s0:s0 + 243][None]).float().cuda()
            p = (model(seg) + flip_data(model(flip_data(seg)))) / 2
            out[s0:s0 + 243] += p[0].cpu().numpy(); cnt[s0:s0 + 243] += 1
    return out / cnt

res, meta = {}, []
for i, r in enumerate(keep):
    k = np.stack([np.concatenate([KP[fi][pi], SC[fi][pi][:, None]], 1) for fi, pi in r]).astype(np.float32)
    k = interp_low(k)
    h = to_h36m(k)
    j3d = lift(crop_scale(h, [1, 1]).astype(np.float32))
    fr = np.array([int(frames[fi]) for fi, _ in r])
    res[f"seg{i}_j3d"] = j3d; res[f"seg{i}_kp2d"] = k; res[f"seg{i}_frames"] = fr
    conf = float(np.mean([SC[fi][pi][:17].mean() for fi, pi in r]))
    meta.append(dict(seg=i, start=float(fr[0] / fps), end=float((fr[-1] + 1) / fps), frames=len(fr),
                     body_conf=round(conf, 3), height_frac=round(float(seg_height(r) / H), 3)))
    print(meta[-1], flush=True)
res["meta"] = np.array(json.dumps(dict(fps=fps, size=[float(W), float(H)], segments=meta)))
np.savez(a.out, **res)
print("segments", len(meta), "total seconds", round(sum(m["end"] - m["start"] for m in meta), 2))
