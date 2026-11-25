"""Scan candidate cues for the v7 attack window, by measurement (the session cannot listen).

The slot: a 36 s window that starts low and tense, climbs, and lands its biggest hit about 31 s in
(Earth's explosion), with music still under it for the 4 s of debris after. For every candidate and
every window start (0.25 s steps) it scores:

  - hit: the strongest attack (dB rise over the preceding 0.3 s) within +-1.5 s of 31 s, and how
    much it stands out against every other attack in the window;
  - climb: loudness over the last 8 s before the hit minus the first 8 s of the window;
  - start: how quiet the first 4 s are (a soft entry crossfades from the first cue);
  - key: the chroma profile of the first 6 s (Krumhansl), to see how it meets the first cue's F/C.

    python -I cue_scan.py <dir with candidate .wav and their .json pins> [window_s] [hit_at_s]
"""

import json
import os
import sys

import numpy as np
import soundfile as sf

NAMES = ['C', 'C#', 'D', 'Eb', 'E', 'F', 'F#', 'G', 'Ab', 'A', 'Bb', 'B']
MAJ = np.array([6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88])
MIN = np.array([6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17])


def key_of(x, sr):
    n = len(x)
    if n < sr:
        return '?'
    S = np.abs(np.fft.rfft(x * np.hanning(n)))
    f = np.fft.rfftfreq(n, 1 / sr)
    m = (f > 60) & (f < 2000)
    pc = np.round(12 * np.log2(f[m] / 261.63)).astype(int) % 12
    c = np.bincount(pc, weights=S[m], minlength=12)
    best = max(((np.corrcoef(np.roll(p, r), c)[0, 1], NAMES[r] + q) for r in range(12) for p, q in ((MAJ, ' maj'), (MIN, ' min'))))
    return f'{best[1]} ({best[0]:.2f})'


def main(d, win=36.0, hit_at=31.0):
    rows = []
    for fn in sorted(os.listdir(d)):
        if not fn.endswith('.wav'):
            continue
        x, sr = sf.read(os.path.join(d, fn), dtype='float32', always_2d=True)
        mono = x.mean(axis=1)
        h = int(0.05 * sr)
        env = np.array([20 * np.log10(np.sqrt(np.mean(mono[i:i + h] ** 2)) + 1e-9) for i in range(0, len(mono) - h, h)])
        fps = 20
        # attack strength per 50 ms step: rise over the previous 0.3 s
        att = np.zeros_like(env)
        for k in range(6, len(env)):
            att[k] = env[k] - np.median(env[k - 6:k - 1])
        pin = {}
        jp = os.path.join(d, fn[:-4] + '.json')
        if os.path.exists(jp):
            pin = json.load(open(jp, encoding='utf-8'))
        best = None
        n = len(env)
        W = int(win * fps)
        for s in range(0, max(1, n - W), 5):
            w = env[s:s + W]
            if len(w) < W:
                break
            a = att[s:s + W]
            lo, hi = int((hit_at - 1.5) * fps), int((hit_at + 1.5) * fps)
            k = lo + int(np.argmax(a[lo:hi]))
            hit = a[k]
            others = np.concatenate([a[:max(0, k - 20)], a[k + 20:]])
            stand = hit - (np.percentile(others, 98) if len(others) else 0)
            climb = np.mean(w[k - 8 * fps:k - fps]) - np.mean(w[:8 * fps])
            start = -np.mean(w[:4 * fps])
            loud_hit = np.max(w[k:k + fps])
            score = hit + 1.2 * stand + 0.6 * climb + 0.15 * start + 0.2 * (loud_hit + 20)
            if best is None or score > best[0]:
                best = (score, s / fps, k / fps, hit, stand, climb, -start, loud_hit)
        if best is None:
            rows.append((0, fn, pin, None))
            continue
        sc, s0, hk, hit, stand, climb, startdb, loud = best
        a0 = int(s0 * sr)
        rows.append((sc, fn, pin, dict(start=s0, hit_in_window=hk, hit_db=round(float(hit), 1), stands_out_db=round(float(stand), 1),
                                       climb_db=round(float(climb), 1), first4s_db=round(float(startdb), 1), hit_peak_db=round(float(loud), 1),
                                       key_start=key_of(mono[a0:a0 + 6 * sr], sr), key_hit=key_of(mono[a0 + int(hk * sr):a0 + int((hk + 2) * sr)], sr),
                                       dur=round(len(mono) / sr, 1))))
    rows.sort(key=lambda r: -r[0])
    for sc, fn, pin, m in rows:
        print(f"{sc:6.1f}  {pin.get('title', fn)[:42]:42s} {pin.get('spdx', '')}  {m}")


if __name__ == '__main__':
    main(sys.argv[1], *(float(a) for a in sys.argv[2:]))
