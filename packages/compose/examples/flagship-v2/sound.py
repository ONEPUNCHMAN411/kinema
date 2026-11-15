#!/usr/bin/env python3
"""Flagship v2 sound: synthesises every cue with `kin audio synth`, scales each to its place in the
gain hierarchy, writes a sparse bed and a silent dialogue slot, and mixes them with `kin audio mix`
to -14 LUFS (youtube target). Usage: sound.py <kin> <outdir>. Writes <outdir>/master.wav.

The cue table follows docs/FLAGSHIP-V2.md. Times are seconds on the main comp's timeline. Beat starts:
B1 0.0, B2 3.2, B3 7.0, B4 10.5, B5 15.0, B6 19.0, B7 22.0. A whoosh starts ~15 ms before each whip.
"""
import json, math, subprocess, sys, wave
from pathlib import Path

import numpy as np

KIN, OUT = sys.argv[1], Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
SR, DUR = 48000, 24.5


def run(*a):
    r = subprocess.run([KIN, *a], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"kin {' '.join(a)} failed: {r.stdout[:400]}{r.stderr[:400]}")
    return r.stdout


def read(p):
    with wave.open(str(p)) as w:  # synth writes 24-bit PCM
        raw, ch, sw = w.readframes(w.getnframes()), w.getnchannels(), w.getsampwidth()
    assert sw == 3, f"expected 24-bit, got {sw * 8}"
    b = np.frombuffer(raw, np.uint8).reshape(-1, 3)
    v = (b[:, 0].astype(np.int32) | (b[:, 1].astype(np.int32) << 8) | (b[:, 2].astype(np.int32) << 16))
    v = np.where(v >= 1 << 23, v - (1 << 24), v)
    return (v / float(1 << 23)).reshape(-1, ch)[:, 0]


def write(p, x):
    x = np.clip(x, -1, 1)
    v = np.round(x * (2**23 - 1)).astype(np.int32) & 0xFFFFFF
    b = np.stack([v & 255, (v >> 8) & 255, (v >> 16) & 255], 1).astype(np.uint8)
    with wave.open(str(p), "wb") as w:
        w.setnchannels(1), w.setsampwidth(3), w.setframerate(SR)
        w.writeframes(b.tobytes())


def db(d):
    return 10 ** (d / 20)


# name -> (synth kind, extra args, gain dB). One family: a few short sounds varied by gain and length.
SRC = {
    "tick": ("tick", [], -9),
    "tick_final": ("tick", [], -5),
    "whoosh": ("whoosh", [], -8),
    "impact": ("impact", [], -3),
    "hit": ("impact", ["--duration", "0.35"], -6),
    "riser_b4": ("riser", ["--duration", "3.3"], -12),
    "riser_b7": ("riser", ["--duration", "0.9"], -12),
}
for name, (kind, extra, gain) in SRC.items():
    p = OUT / f"{name}.wav"
    run("audio", "synth", kind, "-o", str(p), *extra)
    write(p, read(p) * db(gain))

# Cue sheet: (source, start seconds).
WHIPS = [3.185, 6.985, 10.485, 14.985, 18.985, 21.985]  # 15 ms before each beat boundary
CUES = [("whoosh", t) for t in WHIPS]
CUES += [("tick", 0.15), ("impact", 2.10)]                                 # B1 dot lands, headline settles
CUES += [("tick", 3.9 + 0.5 * i) for i in range(6)]                        # B2 one tick per committed line
CUES += [("tick", 7.45 + 0.133 * i) for i in range(5)]                     # B3 one tick per card
CUES += [("riser_b4", 10.5), ("impact", 13.8)]                             # B4 riser into the settle
CUES += [("tick", 15.5 + 0.5 * i) for i in range(6)]                       # B5 frame row
CUES += [("hit", 19.0 + 0.55 * i) for i in range(5)]                       # B6 five hits on the beat
CUES += [("riser_b7", 21.8), ("impact", 22.7), ("tick_final", 23.45)]      # B7 collapse, flood, wordmark

# Bed: a sparse A-minor pad (A1 sub, then A2 E3 A3 C4 E4) with slow swells. K-weighting discounts bass,
# so the body sits above 100 Hz; it carries the integrated loudness while the cues ride on top.
t = np.arange(int(SR * DUR)) / SR
swell = 0.7 + 0.3 * np.sin(2 * math.pi * t / 6.1)
bed = sum(a * np.sin(2 * math.pi * f * t + p) for f, a, p in
          [(55.0, 0.6, 0), (110.0, 1.0, 1.1), (164.81, 0.7, 2.3), (220.0, 0.6, 0.7),
           (261.63, 0.35, 1.9), (329.63, 0.3, 0.4)]) * swell
bed *= np.minimum(1, np.minimum(t / 1.0, (DUR - t) / 1.5))
bed = bed / np.max(np.abs(bed)) * db(-9)
write(OUT / "bed.wav", bed)
write(OUT / "dialogue.wav", np.zeros(int(SR * DUR)))

args = ["audio", "mix", "--dialogue", str(OUT / "dialogue.wav"), "--bed", str(OUT / "bed.wav")]
for name, at in CUES:
    args += ["--sfx", f"{OUT / (name + '.wav')}@{at}"]
args += ["--target", "youtube", "-o", str(OUT / "premix.wav")]
rep = run(*args)
(OUT / "mix-report.json").write_text(rep)

# `kin audio mix` has no dialogue to level against, so it leaves the sum quiet (see FLAGSHIP-V2-GAPS G25).
# Level it here: gain to -14 LUFS integrated, with a soft ceiling so the true peak stays under -1 dBTP.
CEIL = db(-2.0)


def lufs(p):
    return json.loads(run("audio", "info", str(p)))["audio"]["lufs_integrated"]


def limit(x):  # transparent below the knee, tanh-shaped above it, never beyond CEIL
    knee = CEIL * 0.7
    ax = np.abs(x)
    over = np.maximum(ax - knee, 0) / (CEIL - knee)
    return np.sign(x) * np.where(ax <= knee, ax, knee + (CEIL - knee) * np.tanh(over))


pre = read(OUT / "premix.wav")
g = db(-14 - lufs(OUT / "premix.wav"))
for _ in range(8):
    write(OUT / "master.wav", limit(pre * g))
    cur = lufs(OUT / "master.wav")
    if abs(cur + 14) < 0.15:
        break
    g *= db(-14 - cur)
print(json.dumps({"master_lufs": cur, "gain_db": 20 * math.log10(g)}))
