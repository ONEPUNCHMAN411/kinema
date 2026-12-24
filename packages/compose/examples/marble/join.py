"""Joins the scenes by cut.json. python join.py <folder with a folder of frames for each scene> <mix.wav> <out.mp4> [height]
Melts are mixed as light, not as numbers on a screen. Where only every second frame was rendered, the one before stands in."""
import json, os, subprocess, sys
import cv2, numpy as np
HERE = os.path.dirname(os.path.abspath(__file__)); SRC, WAV, OUT = sys.argv[1:4]; cut = json.load(open(os.path.join(HERE, 'cut.json'))); have = {}; missing = set()
def frames(s):
    if s not in have: d = os.path.join(SRC, s); have[s] = sorted(int(f[6:12]) for f in os.listdir(d) if f.startswith('frame-') and f.endswith('.png')) if os.path.isdir(d) else []
    return have[s]
def picture(s, i):
    l = [k for k in frames(s) if k <= i]
    if not l: missing.add(s); return None
    if i - l[-1] > 3: missing.add(s)
    return cv2.imread(os.path.join(SRC, s, 'frame-%06d.png' % l[-1]))
some = next(picture(s, 10**6) for s, *_ in cut['scenes'] if frames(s)); H = int(sys.argv[4]) if len(sys.argv) > 4 else some.shape[0]; W = int(round(some.shape[1] * H / some.shape[0] / 2)) * 2
def fit(p): return np.zeros((H, W, 3), np.uint8) if p is None else p if p.shape[:2] == (H, W) else cv2.resize(p, (W, H), interpolation=cv2.INTER_LANCZOS4 if p.shape[0] < H else cv2.INTER_AREA)
light = lambda p: (p.astype(np.float32) / 255) ** 2.2
back = lambda x: (np.clip(x, 0, 1) ** (1 / 2.2) * 255 + 0.5).astype(np.uint8)
args = ['ffmpeg', '-nostdin', '-v', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'bgr24', '-s', f'{W}x{H}', '-r', str(cut['fps']), '-i', '-'] + (['-i', WAV] if os.path.exists(WAV) else []) + ['-c:v', 'libx264', '-crf', '15', '-preset', 'medium', '-pix_fmt', 'yuv420p', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-colorspace', 'bt709', '-c:a', 'aac', '-b:a', '256k', '-movflags', '+faststart', OUT]
p = subprocess.Popen(args, stdin=subprocess.PIPE); L = cut['scenes']; total = 0
for k, (s, first, n, melt) in enumerate(L):
    tail = L[k + 1][3] if k + 1 < len(L) else 0; before = L[k - 1] if k else None
    for i in range(n - tail):
        a = fit(picture(s, first + i))
        if i < melt: q = before; u = (i + 1) / (melt + 1); u = u * u * (3 - 2 * u); a = back(light(fit(picture(q[0], q[1] + q[2] - melt + i))) * (1 - u) + light(a) * u)
        fade = cut.get('fades', {}).get(s)
        if fade: g = min(1, (i + 1) / fade[0] if fade[0] else 1, (n - i - 1) / fade[1] if fade[1] else 1); a = back(light(a) * max(0, g)) if g < 1 else a
        p.stdin.write(a.tobytes()); total += 1
p.stdin.close(); p.wait(); print(json.dumps({'out': OUT, 'frames': total, 'seconds': round(total / cut['fps'], 2), 'missing': sorted(missing)}))
