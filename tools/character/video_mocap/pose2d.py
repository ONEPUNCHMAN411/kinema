"""2D whole-body pose (RTMW, 133 kpts) for every frame of a video -> npz of all detected people."""
import sys, time, cv2, numpy as np
from rtmlib import Wholebody
video, out = sys.argv[1], sys.argv[2]
start = float(sys.argv[3]) if len(sys.argv) > 3 else 0.0
nmax = int(sys.argv[4]) if len(sys.argv) > 4 else 10**9
wb = Wholebody(mode="performance", backend="onnxruntime", device="cuda")
cap = cv2.VideoCapture(video)
fps = cap.get(cv2.CAP_PROP_FPS)
cap.set(cv2.CAP_PROP_POS_FRAMES, int(start * fps))
frames, kps, scs, idx = [], [], [], int(start * fps)
t0 = time.time()
while len(frames) < nmax:
    ok, img = cap.read()
    if not ok: break
    k, s = wb(img)
    frames.append(idx); kps.append(np.asarray(k, np.float32)); scs.append(np.asarray(s, np.float32))
    idx += 1
    if len(frames) % 100 == 0: print(len(frames), f"{(time.time()-t0)/len(frames):.3f}s/frame", flush=True)
obj = np.empty(len(kps), object); obj[:] = kps
obs = np.empty(len(scs), object); obs[:] = scs
np.savez(out, frames=np.array(frames), kps=obj, scores=obs, fps=fps, size=np.array([cap.get(3), cap.get(4)]))
print("done", len(frames), f"{(time.time()-t0)/max(1,len(frames)):.3f}s/frame")
