#!/usr/bin/env python3
"""Flagship v2 sound, take 2. Usage: sound.py <kin> <outdir>. Writes <outdir>/master.wav (stereo, 48 kHz,
24-bit, -14 LUFS integrated, true peak under -1 dBTP) plus <outdir>/sound-report.json.

Every sound is synthesised from scratch: the four `kin audio synth` kinds (tick, impact, whoosh, riser)
are pitch-shifted, panned and placed on a cue sheet, over a soft chord pad that follows the beats.

What changed from take 1 (the first cut sounded odd):
  * Cue times come from the picture, not the beat sheet. The whips peak 0.28 s AFTER each beat boundary
    (measured from rendered frames), so the whooshes now span the move instead of ending before it.
    B6 hits, the B7 flood/triangle/wordmark and the B2 line commits are read from the beats' timing
    constants and the measured frame-difference peaks.
  * One identical tick repeated looked like a machine; ticks are now pitched on an A-minor pentatonic
    scale (B2 climbs the scale as the lines commit; B5 rises and falls with the speed ramp).
  * The bed was a constant sine drone in A. It is now a quiet chord pad that changes at each beat
    (Am F C Dm G Am C), with its voices spread left and right (mono-safe), and it ducks under impacts.
  * Mono became stereo: whooshes pan right to left with the whip, B2 ticks pan left to right with the
    code-to-card flow, B3 cards sit right.
  * The tanh soft clipper (which distorted every impact once the mix was raised to -14 LUFS) is a
    5 ms look-ahead limiter now.
"""
import json, math, subprocess, sys, wave
from pathlib import Path

import numpy as np

KIN, OUT = sys.argv[1], Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
SR, DUR = 48000, 24.5
N = int(SR * DUR)


def run(*a):
    r = subprocess.run([KIN, *a], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"kin {' '.join(a)} failed: {r.stdout[:400]}{r.stderr[:400]}")
    return r.stdout


def read_mono(p):
    with wave.open(str(p)) as w:
        raw, ch, sw = w.readframes(w.getnframes()), w.getnchannels(), w.getsampwidth()
    assert sw == 3, f"expected 24-bit, got {sw * 8}"
    b = np.frombuffer(raw, np.uint8).reshape(-1, 3)
    v = b[:, 0].astype(np.int32) | (b[:, 1].astype(np.int32) << 8) | (b[:, 2].astype(np.int32) << 16)
    v = np.where(v >= 1 << 23, v - (1 << 24), v)
    return (v / float(1 << 23)).reshape(-1, ch)[:, 0]


def write_wav(p, x):  # x: (channels, frames) float
    x = np.clip(x, -1, 1)
    v = (np.round(x * (2**23 - 1)).astype(np.int32) & 0xFFFFFF).T.reshape(-1)
    b = np.stack([v & 255, (v >> 8) & 255, (v >> 16) & 255], 1).astype(np.uint8)
    with wave.open(str(p), "wb") as w:
        w.setnchannels(x.shape[0]), w.setsampwidth(3), w.setframerate(SR)
        w.writeframes(b.tobytes())


def db(d):
    return 10 ** (d / 20)


def smooth(x):  # smoothstep on [0, 1]
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


# ---- Sources -----------------------------------------------------------------------------------
SRC = {}


def synth(name, kind, *extra):
    p = OUT / f"src_{name}.wav"
    run("audio", "synth", kind, "-o", str(p), *extra)
    SRC[name] = read_mono(p)


synth("tick", "tick")
synth("impact", "impact")
synth("whoosh", "whoosh", "--duration", "0.5")
synth("whoosh_short", "whoosh", "--duration", "0.3")
synth("riser_b4", "riser", "--duration", "3.0")
synth("riser_b7", "riser", "--duration", "1.0")


def pitched(x, ratio):
    """Resample so the sound plays `ratio` times faster (higher). A 2 ms fade-out hides the cut."""
    if ratio == 1:
        return x.copy()
    y = np.interp(np.arange(0, len(x) - 1, ratio), np.arange(len(x)), x)
    k = min(len(y), int(0.002 * SR))
    y[len(y) - k:] *= np.linspace(1, 0, k)
    return y


mix_sfx = np.zeros((2, N))
duck = np.zeros(N)  # 0..1: how much the bed should dip at each sample
REPORT = []


def put(name, t, gain_db, pan=0.0, ratio=1.0, pan_to=None, duck_amount=0.0):
    """Place a source at t seconds. pan in -1..1 (equal power); pan_to sweeps it across the sound."""
    x = pitched(SRC[name], ratio) * db(gain_db)
    i = int(round(t * SR))
    n = min(len(x), N - i)
    if n <= 0:
        return
    x = x[:n]
    p = np.linspace(pan, pan if pan_to is None else pan_to, n)
    ang = (p + 1) * math.pi / 4
    mix_sfx[0, i:i + n] += x * np.cos(ang)
    mix_sfx[1, i:i + n] += x * np.sin(ang)
    if duck_amount:
        env = np.exp(-np.arange(int(0.6 * SR)) / (0.18 * SR))
        m = min(len(env), N - i)
        duck[i:i + m] = np.maximum(duck[i:i + m], duck_amount * env[:m])
    REPORT.append({"cue": name, "t": round(t, 3), "gain_db": gain_db, "ratio": round(ratio, 3), "pan": pan})


# A-minor pentatonic ratios from A: A C D E G, then A an octave up.
PENT = [1.0, 1.1892, 1.3348, 1.4983, 1.7818, 2.0, 2.3784, 2.6697]

# ---- Cue sheet (seconds on the main comp's timeline) --------------------------------------------
# Beat starts: B1 0.0, B2 3.2, B3 7.0, B4 10.5, B5 15.0, B6 19.0, B7 22.0.

# B1: dot lands (0.15, frame 9), "written." settles under its underline.
put("tick", 0.15, -10, ratio=PENT[3])
put("impact", 1.95, -9, ratio=0.9, duck_amount=0.25)

# Whips. The move peaks 0.28 s after each boundary (measured) and the whoosh envelope peaks 0.27 s into
# the sample, so each whoosh starts 10 ms after the boundary and lasts 0.5 s. They pan right to left like the picture moves.
for t in (3.2, 7.0, 10.5, 15.0):
    put("whoosh", t + 0.01, -13, pan=0.6, pan_to=-0.6)
put("whoosh_short", 18.905, -15, pan=0.5, pan_to=-0.5)

# B2: each line commits (frames 41, 78, 117, 145, 184, 221 of the beat): climb the scale left to right.
for k, f in enumerate((41, 78, 117, 145, 184, 221)):
    put("tick", 3.2 + f / 60, -11, pan=-0.5 + 0.2 * k, ratio=PENT[k + 1])

# B3: five cards spring in from the lower right (frame 20 + 8k of the beat, landing ~3 frames later).
for k in range(5):
    put("tick", 7.0 + (20 + 8 * k + 3) / 60, -12, pan=0.45, ratio=PENT[2 + k] * 0.5 + 0.5)

# B4: a riser builds through the dolly and the field settles at 13.75 (headline reveals).
put("riser_b4", 10.75, -17, pan=0.0)
put("impact", 13.75, -7, ratio=0.78, duck_amount=0.4)

# B5: ticks on the frame row follow the speed ramp: slow, fast at the middle (17.0 s), slow again.
t = 15.45
while t < 18.55:
    ph = math.sin(math.pi * (t - 15.0) / 4.0)
    put("tick", t, -13 + 2 * ph, pan=0.0, ratio=PENT[0] * (1 + 0.9 * ph) + 0.4)
    t += 0.55 - 0.42 * ph

# B6: five hits on the beat (19.0, 19.55, 20.1, 20.65, 21.2); the last is lower and heavier.
for k, ht in enumerate((19.03, 19.55, 20.1, 20.65, 21.2)):
    last = k == 4
    put("impact", ht, -5 if last else -8, ratio=0.8 if last else 1.0, duck_amount=0.5)
    put("tick", ht, -12, ratio=PENT[5 - k] if k < 4 else PENT[0], pan=-0.2 + 0.1 * k)

# B7: riser into the flood (frames 12-36 of the beat), impact when it covers the frame, then the
# triangle, the paper flip, the wordmark and the tagline.
put("riser_b7", 21.55, -17)
put("impact", 22.55, -6, ratio=0.72, duck_amount=0.5)
put("tick", 22.73, -11, ratio=PENT[3])
put("whoosh_short", 22.88, -17, pan=-0.3, pan_to=0.3)
put("tick", 23.03, -10, ratio=PENT[5])
put("tick", 23.15, -12, ratio=PENT[7])

# ---- Bed: a chord pad that follows the beats ----------------------------------------------------
CHORDS = {  # beat: notes in Hz
    1: (110.0, 130.81, 164.81, 220.0),     # Am
    2: (87.31, 110.0, 130.81, 164.81),     # Fmaj7 (no third doubling)
    3: (130.81, 164.81, 196.0, 261.63),    # C
    4: (146.83, 174.61, 220.0, 293.66),    # Dm
    5: (98.0, 123.47, 146.83, 196.0),      # G
    6: (110.0, 130.81, 164.81, 220.0),     # Am again for the hits
    7: (130.81, 196.0, 261.63, 329.63),    # C, open, resolves
}
BEAT_SPAN = {1: (0, 3.2), 2: (3.2, 7.0), 3: (7.0, 10.5), 4: (10.5, 15.0), 5: (15.0, 19.0), 6: (19.0, 22.0), 7: (22.0, 24.5)}
t = np.arange(N) / SR
bed = np.zeros((2, N))
XF = 0.7  # crossfade seconds at each boundary
for b, (s, e) in BEAT_SPAN.items():
    env = smooth((t - (s - XF / 2)) / XF) * (1 - smooth((t - (e - XF / 2)) / XF))
    if b == 1:
        env = np.minimum(1, t / 1.2) * (1 - smooth((t - (e - XF / 2)) / XF))
    if b == 7:
        env = smooth((t - (s - XF / 2)) / XF) * np.minimum(1, (DUR - t) / 1.4)
    for j, f in enumerate(CHORDS[b]):
        amp = 1.0 if j else 0.8
        # Width without phase games: voices alternate left and right of centre (equal power), so a
        # mono fold-down sums them in phase and loses nothing.
        ang = ((-0.35 if j % 2 == 0 else 0.35) + 1) * math.pi / 4
        ph = 0.9 * j
        tone = np.sin(2 * math.pi * f * t + ph) + 0.28 * np.sin(2 * math.pi * 2 * f * t + 2 * ph) + 0.08 * np.sin(2 * math.pi * 3 * f * t)
        bed[0] += amp * env * tone * math.cos(ang)
        bed[1] += amp * env * tone * math.sin(ang)
bed *= db(-14) / np.max(np.abs(bed))
bed *= (1 - duck * 0.45)  # dip up to ~5 dB under impacts and hits

mixed = bed + mix_sfx

# ---- Master: -14 LUFS with a look-ahead limiter -------------------------------------------------
CEIL = db(-2.0)
W = int(0.005 * SR)


def limiter(x):
    peak = np.max(np.abs(x), axis=0)
    req = np.minimum(1.0, CEIL / np.maximum(peak, 1e-9))
    pad = np.pad(req, (W, W), constant_values=1.0)
    g = np.lib.stride_tricks.sliding_window_view(pad, 2 * W + 1).min(axis=1)  # look-ahead minimum
    c = np.cumsum(np.pad(g, (W, W), mode="edge"))
    g = (c[2 * W:] - c[:-2 * W]) / (2 * W)  # smooth: never above the minimum over the same window
    return x * g[None, :N] if len(g) >= N else x * np.pad(g, (0, N - len(g)), constant_values=1.0)[None, :], float(g.min())


def lufs(p):
    return json.loads(run("audio", "info", str(p)))["audio"]["lufs_integrated"]


write_wav(OUT / "pre.wav", mixed)
g = db(-14 - lufs(OUT / "pre.wav"))
for _ in range(8):
    out, gmin = limiter(mixed * g)
    write_wav(OUT / "master.wav", out)
    cur = lufs(OUT / "master.wav")
    if abs(cur + 14) < 0.15:
        break
    g *= db(-14 - cur)

rep = {"master_lufs": cur, "gain_db": round(20 * math.log10(g), 2), "max_limiter_reduction_db": round(20 * math.log10(gmin), 2), "cues": REPORT}
(OUT / "sound-report.json").write_text(json.dumps(rep, indent=1))
print(json.dumps({k: v for k, v in rep.items() if k != "cues"}))
