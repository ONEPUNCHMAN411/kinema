"""Scan candidate music tracks for a 30 s cinematic build-to-hit edit.

For each WAV: a loudness curve (RMS dB per 0.25 s), an onset envelope (positive spectral flux), a
tempo estimate (autocorrelation of the onset envelope, 70-180 BPM), the strongest hit (the largest
rise in short-term level against the preceding 2 s), and the best 30 s window that ends just after a
hit and climbs into it. Prints a table and a sparkline per track; writes music_scan.json.

    python -I music_scan.py <dir-with-wavs> [out.json]
"""

import glob
import json
import os
import sys

import numpy as np
import soundfile as sf

HOP = 0.25
SPARK = " .:-=+*#%@"


def mono(path):
    x, sr = sf.read(path, dtype="float32", always_2d=True)
    return x.mean(axis=1), sr


def rms_db(x, sr, hop=HOP):
    n = int(sr * hop)
    frames = len(x) // n
    seg = x[: frames * n].reshape(frames, n)
    r = np.sqrt((seg ** 2).mean(axis=1) + 1e-12)
    return 20 * np.log10(r + 1e-9)


def onset_env(x, sr, hop_s=0.01):
    hop = int(sr * hop_s)
    win = 2048
    w = np.hanning(win).astype(np.float32)
    frames = max(0, (len(x) - win) // hop)
    prev = None
    env = np.zeros(frames, dtype=np.float32)
    for i in range(frames):
        s = np.abs(np.fft.rfft(x[i * hop : i * hop + win] * w))
        s = np.log1p(s * 10)
        if prev is not None:
            env[i] = np.maximum(s - prev, 0).sum()
        prev = s
    env -= env.mean()
    return env, hop_s


def tempo(env, hop_s):
    ac = np.correlate(env, env, mode="full")[len(env) - 1 :]
    best, best_bpm = -1e9, 0.0
    for bpm in np.arange(70, 181, 0.5):
        lag = 60.0 / bpm / hop_s
        i = int(round(lag))
        if i >= len(ac):
            continue
        score = ac[i] + 0.5 * (ac[int(round(lag * 2))] if int(round(lag * 2)) < len(ac) else 0)
        if score > best:
            best, best_bpm = score, bpm
    return best_bpm


def best_window(db, length=30.0):
    """Best 30 s window: ends ~1.5 s after a strong hit, climbs into it, has a quiet-ish head."""
    n = int(length / HOP)
    smooth = np.convolve(db, np.ones(4) / 4, mode="same")
    best = None
    for end in range(n, len(db)):
        start = end - n
        w = smooth[start:end]
        hit_i = start + int(n * 0.83)  # the hit lands ~25 s into the window
        pre = smooth[max(start, hit_i - 8) : hit_i].mean()
        post = smooth[hit_i : min(end, hit_i + 6)].max()
        jump = post - pre
        head = w[: int(n * 0.25)].mean()
        climb = np.polyfit(np.arange(int(n * 0.8)), w[: int(n * 0.8)], 1)[0] * (n * 0.8)
        score = jump * 1.2 + climb * 0.8 + (post - head) * 0.5
        if best is None or score > best[0]:
            best = (score, start * HOP, jump, climb, post - head)
    return best


def spark(db, width=60):
    if len(db) == 0:
        return ""
    idx = np.linspace(0, len(db) - 1, width).astype(int)
    v = db[idx]
    lo, hi = np.percentile(db, 5), db.max()
    q = np.clip((v - lo) / max(hi - lo, 1e-6), 0, 1)
    return "".join(SPARK[int(round(t * (len(SPARK) - 1)))] for t in q)


def main():
    folder = sys.argv[1]
    out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(folder, "music_scan.json")
    rows = []
    for wav in sorted(glob.glob(os.path.join(folder, "*.wav"))):
        meta_path = wav[:-4] + ".json"
        meta = json.load(open(meta_path, encoding="utf-8")) if os.path.exists(meta_path) else {}
        x, sr = mono(wav)
        db = rms_db(x, sr)
        env, hop_s = onset_env(x[: sr * 90], sr)
        bpm = tempo(env, hop_s)
        win = best_window(db)
        rows.append(
            {
                "file": os.path.basename(wav),
                "title": meta.get("title"),
                "creator": meta.get("creator"),
                "spdx": meta.get("spdx"),
                "duration_s": round(len(x) / sr, 1),
                "bpm": bpm,
                "range_db": round(float(np.percentile(db, 95) - np.percentile(db, 10)), 1),
                "window_start_s": round(win[1], 2) if win else None,
                "window_score": round(float(win[0]), 2) if win else None,
                "hit_jump_db": round(float(win[2]), 1) if win else None,
                "climb_db": round(float(win[3]), 1) if win else None,
                "spark": spark(db),
            }
        )
    rows.sort(key=lambda r: -(r["window_score"] or -99))
    for r in rows:
        print(f"{r['window_score']:7.2f}  {r['bpm']:5.1f}bpm  win@{r['window_start_s']:6.1f}s  jump {r['hit_jump_db']:5.1f}  climb {r['climb_db']:5.1f}  range {r['range_db']:4.1f}  {r['duration_s']:6.1f}s  {r['title']} / {r['creator']} [{r['spdx']}]")
        print(f"         |{r['spark']}|")
    json.dump(rows, open(out, "w", encoding="utf-8"), indent=1)


if __name__ == "__main__":
    main()
