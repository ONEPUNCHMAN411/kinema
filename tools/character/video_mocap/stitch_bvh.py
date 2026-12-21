"""Join BVH clips (same hierarchy, from j3d_to_bvh.py) into one continuous take.

usage: stitch_bvh.py out.bvh clip1.bvh clip2.bvh ... [--blend 6]
- one skeleton: median OFFSETs over the clips (rotations are local, so they carry over unchanged)
- joins (default, insert): every captured frame is kept; between clips an eased transition (smoothstep
  slerp per joint) is inserted, long enough that no limb moves faster than --vmax m/s at its peak
- joins (overlap): the last/first `blend` frames overlap and crossfade
- root: each clip continues from where the previous one ended (x, z); height rescaled to the common legs
Also writes out.json with each clip's frame range in the joined take.
"""
import sys, json, argparse, numpy as np
from scipy.spatial.transform import Rotation as Rot, Slerp

ap = argparse.ArgumentParser(); ap.add_argument("out"); ap.add_argument("clips", nargs="+"); ap.add_argument("--blend", type=int, default=6)
ap.add_argument("--mode", choices=["insert", "overlap"], default="insert", help="insert: keep every frame, add an eased transition sized by limb travel; overlap: crossfade the last/first --blend frames")
ap.add_argument("--vmax", type=float, default=3.0, help="insert mode: peak limb speed (m/s) a transition may reach")
a = ap.parse_args()

def read(path):
    head, mot = open(path).read().split("MOTION")
    lines = mot.strip().splitlines()
    ft = float(lines[1].split()[-1])
    data = np.array([[float(x) for x in l.split()] for l in lines[2:]])
    return head, ft, data

clips = [read(p) for p in a.clips]
heads = [c[0] for c in clips]
# median offsets: replace OFFSET numbers line by line
off_lines = [[l for l in h.splitlines() if l.strip().startswith("OFFSET")] for h in heads]
assert len(set(len(o) for o in off_lines)) == 1, "clips must share one hierarchy"
med = np.median(np.array([[[float(x) for x in l.split()[1:4]] for l in o] for o in off_lines]), axis=0)
def leg_len(o): o = np.array([[float(x) for x in l.split()[1:4]] for l in o]); return np.linalg.norm(o[2]) + np.linalg.norm(o[3])
common_leg = np.linalg.norm(med[2]) + np.linalg.norm(med[3])
out_head, k = [], 0
for l in heads[0].splitlines():
    if l.strip().startswith("OFFSET"):
        ind = l[:len(l) - len(l.lstrip())]; v = med[k]; k += 1
        out_head.append(f"{ind}OFFSET {v[0]:.5f} {v[1]:.5f} {v[2]:.5f}")
    else: out_head.append(l)
nj = (clips[0][2].shape[1] - 3) // 3

def quats(d): return [Rot.from_euler("ZXY", d[:, 3 + 3 * j: 6 + 3 * j], degrees=True) for j in range(nj)]

result, ranges, B = None, [], a.blend
for ci, (h, ft, d) in enumerate(clips):
    d = d.copy()
    d[:, 1] *= common_leg / leg_len(off_lines[ci])
    if result is None:
        d[:, [0, 2]] -= d[0, [0, 2]]
        result = d; ranges.append([0, len(d)]); continue
    if a.mode == "insert":
        import sys as _s; _s.path.insert(0, __file__.rsplit("/", 1)[0])
        from bvhio import fk
        names = [l.split()[1] for l in out_head if l.strip().split()[:1] in (["ROOT"], ["JOINT"])]
        par, stack, pend = [], [], None
        for l in out_head:
            t = l.split()
            if not t: continue
            if t[0] in ("ROOT", "JOINT"): par.append(stack[-1] if stack else -1); pend = len(par) - 1
            elif t[0] == "End": pend = "end"
            elif t[0] == "{": stack.append(pend)
            elif t[0] == "}": stack.pop()
        offs = np.array([[float(x) for x in l.split()[1:4]] for l in out_head if l.strip().startswith("OFFSET")])
        joint_off = []; k2 = 0; stack = []; pend = None
        for l in out_head:
            t = l.split()
            if not t: continue
            if t[0] in ("ROOT", "JOINT"): pend = "j"
            elif t[0] == "End": pend = "end"
            elif t[0] == "{": stack.append(pend)
            elif t[0] == "}": stack.pop()
            elif t[0] == "OFFSET":
                if stack[-1] == "j": joint_off.append(offs[k2])
                k2 += 1
        joint_off = np.array(joint_off)
        A0, C0 = result[-1].copy(), d[0].copy()
        d[:, [0, 2]] += A0[[0, 2]] - C0[[0, 2]]; C0 = d[0]
        wa = fk(names, par, joint_off, A0); wc = fk(names, par, joint_off, C0)
        travel = np.linalg.norm((wa - wa[0]) - (wc - wc[0]), axis=-1).max()
        fps_ = 1.0 / clips[0][1]
        n = int(np.clip(np.ceil(1.5 * travel / (a.vmax / fps_)), 4, 36))   # smoothstep peak speed = 1.5x mean
        qa, qc = quats(A0[None]), quats(C0[None])
        tr = np.zeros((n, result.shape[1]))
        for t in range(n):
            u = (t + 1) / (n + 1); w = u * u * (3 - 2 * u)
            tr[t, :3] = A0[:3] * (1 - w) + C0[:3] * w
            for j in range(nj):
                sl = Slerp([0, 1], Rot.concatenate([qa[j][0], qc[j][0]]))
                tr[t, 3 + 3 * j: 6 + 3 * j] = sl(w).as_euler("ZXY", degrees=True)
        start = len(result) + n
        result = np.vstack([result, tr, d])
        ranges.append([start, len(result)]); continue
    b = min(B, len(result) // 2, len(d) // 2)
    # continue the path: clip starts where the overlap region of the previous clip starts
    d[:, [0, 2]] += result[len(result) - b, [0, 2]] - d[0, [0, 2]]
    A_, C_ = result[-b:], d[:b]
    blend = np.zeros_like(A_)
    w = (np.arange(b) + 0.5) / b
    blend[:, :3] = A_[:, :3] * (1 - w[:, None]) + C_[:, :3] * w[:, None]
    qa, qc = quats(A_), quats(C_)
    for j in range(nj):
        rows = []
        for t in range(b):
            s = Slerp([0, 1], Rot.concatenate([qa[j][t], qc[j][t]]))
            rows.append(s(w[t]).as_euler("ZXY", degrees=True))
        blend[:, 3 + 3 * j: 6 + 3 * j] = np.array(rows)
    start = len(result) - b
    result = np.vstack([result[:-b], blend, d[b:]])
    ranges.append([start, len(result)])
# keep euler channels continuous for downstream tools
for j in range(nj + 1):
    c = slice(3 + 3 * j, 6 + 3 * j) if j < nj else slice(3, 6)
    result[:, c] = np.degrees(np.unwrap(np.radians(result[:, c]), axis=0))
ft = clips[0][1]
with open(a.out, "w") as f:
    f.write("\n".join(out_head).rstrip() + "\nMOTION\n")
    f.write(f"Frames: {len(result)}\nFrame Time: {ft:.7f}\n")
    for r in result: f.write(" ".join(f"{v:.5f}" for v in r) + "\n")
json.dump(dict(clips=a.clips, ranges=ranges, frames=len(result), seconds=len(result) * ft), open(a.out.replace(".bvh", ".json"), "w"), indent=1)
print("frames", len(result), "seconds", round(len(result) * ft, 2), "ranges", ranges)
