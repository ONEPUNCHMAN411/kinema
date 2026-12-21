"""Minimal BVH reader + forward kinematics (Kinema mocap tools)."""
import numpy as np
from scipy.spatial.transform import Rotation as Rot

def parse_bvh(path):
    head, mot = open(path).read().split("MOTION")
    names, parent, off, stack, pending = [], [], [], [], None
    for line in head.splitlines():
        t = line.split()
        if not t: continue
        if t[0] in ("ROOT", "JOINT"):
            names.append(t[1]); parent.append(stack[-1] if stack else -1); off.append([0, 0, 0]); pending = len(names) - 1
        elif t[0] == "End": pending = "end"
        elif t[0] == "{": stack.append(pending)
        elif t[0] == "}": stack.pop()
        elif t[0] == "OFFSET" and stack[-1] != "end": off[stack[-1]] = [float(x) for x in t[1:4]]
    data = np.array([[float(x) for x in l.split()] for l in mot.strip().splitlines()[2:]])
    return names, parent, np.array(off), data

def fk(names, parent, off, row):
    R, W = [None] * len(names), np.zeros((len(names), 3))
    c = 6
    for j in range(len(names)):
        r = Rot.from_euler("ZXY", row[c:c + 3] if j else row[3:6], degrees=True).as_matrix()
        if j: c += 3
        if parent[j] < 0: R[j] = r; W[j] = row[:3]
        else: R[j] = R[parent[j]] @ r; W[j] = W[parent[j]] + R[parent[j]] @ off[j]
    return W

