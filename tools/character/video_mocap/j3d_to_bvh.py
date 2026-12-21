"""MotionBERT H36M 3D joints -> humanoid BVH (Y up, 1 unit = 1 m), with a forward-kinematics self-check.

usage: j3d_to_bvh.py lift.npz out_dir [--height 1.75] [--in-place]
Writes out_dir/seg{i}.bvh per segment and out_dir/bvh_report.json (per-bone direction error after FK).
"""
import json, argparse, os, numpy as np
from scipy.signal import savgol_filter
from scipy.spatial.transform import Rotation as Rot

ap = argparse.ArgumentParser()
ap.add_argument("lift"); ap.add_argument("out_dir")
ap.add_argument("--height", type=float, default=1.75)
ap.add_argument("--in-place", action="store_true")
a = ap.parse_args()
os.makedirs(a.out_dir, exist_ok=True)
D = np.load(a.lift, allow_pickle=True)
meta = json.loads(str(D["meta"]))
fps = meta["fps"]

def nrm(v): return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-8)
def ortho(p, d): return nrm(p - (p * d).sum(-1, keepdims=True) * d)

def basis(d, p):  # columns [d, n, d x n] per frame
    d = nrm(d); n = ortho(p, d); return np.stack([d, n, np.cross(d, n)], -1)

def frame_y(y, xh):  # columns [X, Y, Z] with Y along y, X from hint
    Y = nrm(y); X = ortho(xh, Y); return np.stack([X, Y, np.cross(X, Y)], -1)

def limb(d_obs, pole_obs, d_rest, pole_rest):
    B = basis(d_obs, pole_obs); B0 = basis(np.broadcast_to(d_rest, d_obs.shape), np.broadcast_to(pole_rest, d_obs.shape))
    return B @ np.swapaxes(B0, -1, -2)

def hinge(a_, b_, c_, fallback, rest_sign=1.0):
    n = np.cross(b_ - a_, c_ - b_)
    s = np.linalg.norm(n, axis=-1, keepdims=True) / np.maximum(np.linalg.norm(b_ - a_, axis=-1, keepdims=True) * np.linalg.norm(c_ - b_, axis=-1, keepdims=True), 1e-8)
    w = np.clip(s / 0.25, 0, 1)
    nh = nrm(n) * rest_sign
    fb = nrm(fallback)
    p = w * nh + (1 - w) * fb
    return p

# skeleton: name, parent, h36m joint at the node, child joint the node's segment points to
JOINTS = ["Hips", "RightUpLeg", "RightLeg", "RightFoot", "LeftUpLeg", "LeftLeg", "LeftFoot",
          "Spine", "Chest", "Neck", "Head", "LeftArm", "LeftForeArm", "LeftHand", "RightArm", "RightForeArm", "RightHand"]
PARENT = {"Hips": None, "RightUpLeg": "Hips", "RightLeg": "RightUpLeg", "RightFoot": "RightLeg",
          "LeftUpLeg": "Hips", "LeftLeg": "LeftUpLeg", "LeftFoot": "LeftLeg", "Spine": "Hips", "Chest": "Spine",
          "Neck": "Chest", "Head": "Neck", "LeftArm": "Chest", "LeftForeArm": "LeftArm", "LeftHand": "LeftForeArm",
          "RightArm": "Chest", "RightForeArm": "RightArm", "RightHand": "RightForeArm"}
H36 = {"Hips": 0, "RightUpLeg": 1, "RightLeg": 2, "RightFoot": 3, "LeftUpLeg": 4, "LeftLeg": 5, "LeftFoot": 6,
       "Spine": 7, "Chest": 8, "Neck": 8, "Head": 10, "LeftArm": 11, "LeftForeArm": 12, "LeftHand": 13,
       "RightArm": 14, "RightForeArm": 15, "RightHand": 16}
CHILD = {"Hips": "Spine", "RightUpLeg": "RightLeg", "RightLeg": "RightFoot", "LeftUpLeg": "LeftLeg", "LeftLeg": "LeftFoot",
         "Spine": "Chest", "Neck": "Head", "LeftArm": "LeftForeArm", "LeftForeArm": "LeftHand",
         "RightArm": "RightForeArm", "RightForeArm": "RightHand"}
END = {"RightFoot": (0, -0.05, 0.13), "LeftFoot": (0, -0.05, 0.13), "Head": (0, 0.12, 0),
       "LeftHand": (0.09, 0, 0), "RightHand": (-0.09, 0, 0)}

def L(P, i, j): return np.median(np.linalg.norm(P[:, i] - P[:, j], axis=-1))

def process(j3d):
    P = j3d * np.array([1, -1, -1], np.float32)            # image axes -> Y up, Z toward camera
    if len(P) >= 9: P = savgol_filter(P, 9, 2, axis=0)
    elif len(P) >= 5: P = savgol_filter(P, 5, 2, axis=0)
    thigh = (L(P, 1, 2) + L(P, 4, 5)) / 2; shin = (L(P, 2, 3) + L(P, 5, 6)) / 2
    height = L(P, 0, 7) + L(P, 7, 8) + L(P, 8, 10) + thigh + shin + 0.06
    s = a.height / height; P = P * s
    thigh *= s; shin *= s
    hw = (L(P, 0, 1) + L(P, 0, 4)) / 2; sw = (L(P, 8, 11) + L(P, 8, 14)) / 2
    ua = (L(P, 11, 12) + L(P, 14, 15)) / 2; fa = (L(P, 12, 13) + L(P, 15, 16)) / 2
    OFF = {"Hips": (0, 0, 0), "RightUpLeg": (-hw, 0, 0), "RightLeg": (0, -thigh, 0), "RightFoot": (0, -shin, 0),
           "LeftUpLeg": (hw, 0, 0), "LeftLeg": (0, -thigh, 0), "LeftFoot": (0, -shin, 0),
           "Spine": (0, L(P, 0, 7), 0), "Chest": (0, L(P, 7, 8), 0), "Neck": (0, 0, 0), "Head": (0, L(P, 8, 10), 0),
           "LeftArm": (sw, 0, 0), "LeftForeArm": (ua, 0, 0), "LeftHand": (fa, 0, 0),
           "RightArm": (-sw, 0, 0), "RightForeArm": (-ua, 0, 0), "RightHand": (-fa, 0, 0)}
    G = {}
    lat_hip = P[:, 4] - P[:, 1]; lat_sh = P[:, 11] - P[:, 14]
    G["Hips"] = frame_y(P[:, 7] - P[:, 0], lat_hip)
    G["Spine"] = frame_y(P[:, 8] - P[:, 7], nrm(lat_hip) + nrm(lat_sh))
    G["Chest"] = frame_y(P[:, 8] - P[:, 7], lat_sh)
    G["Neck"] = frame_y(P[:, 10] - P[:, 8], np.cross(P[:, 10] - P[:, 8], P[:, 9] - P[:, 8]))
    G["Head"] = G["Neck"]
    hx = G["Hips"][..., 0]; cy = G["Chest"][..., 1]
    for side, (hp, kn, an) in {"Right": (1, 2, 3), "Left": (4, 5, 6)}.items():
        pole = hinge(P[:, hp], P[:, kn], P[:, an], hx)
        G[side + "UpLeg"] = limb(P[:, kn] - P[:, hp], pole, np.array([0, -1, 0.]), np.array([1, 0, 0.]))
        G[side + "Leg"] = limb(P[:, an] - P[:, kn], pole, np.array([0, -1, 0.]), np.array([1, 0, 0.]))
        G[side + "Foot"] = G[side + "Leg"]
    for side, (sh, el, wr), sgn in (("Left", (11, 12, 13), 1.0), ("Right", (14, 15, 16), -1.0)):
        rest_pole = np.array([0, -sgn, 0.])
        pole = hinge(P[:, sh], P[:, el], P[:, wr], -sgn * cy)
        d0 = np.array([sgn, 0, 0.])
        G[side + "Arm"] = limb(P[:, el] - P[:, sh], pole, d0, rest_pole)
        G[side + "ForeArm"] = limb(P[:, wr] - P[:, el], pole, d0, rest_pole)
        G[side + "Hand"] = G[side + "ForeArm"]
    LOC = {}
    for j in JOINTS:
        p = PARENT[j]
        LOC[j] = G[j] if p is None else np.swapaxes(G[p], -1, -2) @ G[j]
    root = P[:, 0].copy()
    if a.in_place: root[:, [0, 2]] = root[:1, [0, 2]]
    # FK to place feet on the floor and to measure direction error
    def fk(rootpos):
        W, Rg = {}, {}
        for j in JOINTS:
            p = PARENT[j]
            if p is None: Rg[j] = LOC[j]; W[j] = rootpos
            else:
                Rg[j] = Rg[p] @ LOC[j]; W[j] = W[p] + (Rg[p] @ np.array(OFF[j]))
        return W
    W = fk(root)
    ank = np.minimum(W["LeftFoot"][:, 1], W["RightFoot"][:, 1])
    root[:, 1] -= np.percentile(ank, 5) - 0.08
    root[:, [0, 2]] -= root[:1, [0, 2]]
    W = fk(root)
    err = {}
    for j, c in CHILD.items():
        if j == "Hips": continue
        d_fk = nrm(W[c] - W[j] if j != "Neck" else W["Head"] - W["Neck"])
        d_ob = nrm(P[:, H36[c]] - P[:, H36[j]])
        err[j] = float(np.degrees(np.arccos(np.clip((d_fk * d_ob).sum(-1), -1, 1))).mean())
    return root, LOC, OFF, err

def write_bvh(path, root, LOC, OFF):
    kids = {j: [k for k in JOINTS if PARENT[k] == j] for j in JOINTS}
    lines = ["HIERARCHY"]
    def emit(j, depth):
        ind = "  " * depth
        lines.append(f"{ind}{'ROOT' if PARENT[j] is None else 'JOINT'} {j}")
        lines.append(f"{ind}{{"); o = OFF[j]
        lines.append(f"{ind}  OFFSET {o[0]:.5f} {o[1]:.5f} {o[2]:.5f}")
        ch = "Xposition Yposition Zposition Zrotation Xrotation Yrotation" if PARENT[j] is None else "Zrotation Xrotation Yrotation"
        lines.append(f"{ind}  CHANNELS {6 if PARENT[j] is None else 3} {ch}")
        for k in kids[j]: emit(k, depth + 1)
        if j in END:
            e = END[j]; lines.append(f"{ind}  End Site"); lines.append(f"{ind}  {{")
            lines.append(f"{ind}    OFFSET {e[0]:.5f} {e[1]:.5f} {e[2]:.5f}"); lines.append(f"{ind}  }}")
        lines.append(f"{ind}}}")
    emit("Hips", 0)
    T = len(root)
    eul = {j: np.degrees(np.unwrap(np.radians(Rot.from_matrix(LOC[j]).as_euler("ZXY", degrees=True)), axis=0)) for j in JOINTS}
    lines += ["MOTION", f"Frames: {T}", f"Frame Time: {1.0 / fps:.7f}"]
    order = []
    def walk(j):
        order.append(j); [walk(k) for k in kids[j]]
    walk("Hips")
    for t in range(T):
        vals = list(root[t])
        for j in order: vals += list(eul[j][t])
        lines.append(" ".join(f"{v:.5f}" for v in vals))
    open(path, "w").write("\n".join(lines) + "\n")

report = []
for m in meta["segments"]:
    i = m["seg"]
    root, LOC, OFF, err = process(D[f"seg{i}_j3d"])
    write_bvh(os.path.join(a.out_dir, f"seg{i}.bvh"), root, LOC, OFF)
    worst = max(err, key=err.get)
    report.append(dict(m, mean_dir_err_deg=round(float(np.mean(list(err.values()))), 2), worst_bone=worst, worst_err_deg=round(err[worst], 2)))
    print(report[-1])
json.dump(report, open(os.path.join(a.out_dir, "bvh_report.json"), "w"), indent=1)
