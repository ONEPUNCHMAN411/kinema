"""The Other 1%: premix. Narration sets the level; a recorded bed sits 6 LU under it and ducks while
speech runs; recorded clicks and keystrokes on UI actions; one whoosh per opener into its lock; one
swell into Part 10's gem. Effects are levelled by their loudest 0.5 s window, never their average.
Bed and effects are high-passed at 100 Hz; every clip is faded at head and tail.
Output: premix.wav (48 kHz stereo float) + mix-report.json. Mastering is `kin audio master`.

usage: python -I mix.py <timeline.json> <out dir>
"""
import json, os, sys
import numpy as np
import soundfile as sf
from scipy.signal import butter, lfilter, sosfilt

SR = 48000
HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
NARR = os.path.join(REPO, "target", "other-1pct", "audio", "narration")
V7A = os.path.join(HERE, "..", "flagship-v7", "assets", "audio")
CAND = os.path.join(REPO, "target", "other-1pct", "audio", "cand")
BED = os.path.join(CAND, "freesound-ef37b50e-a52d-4dee-b0f7-68e9f27730cc.wav")     # "Vestigium", Vrymaa, CC0
SWELL = os.path.join(CAND, "freesound-8fac9f7f-2567-4b57-be27-2a47faa2ea44.wav")   # "Movie Short Swell", jordivburgel, CC0


def load(p):
    x, sr = sf.read(p, dtype="float32", always_2d=True)
    if sr != SR:
        raise SystemExit(f"{p}: {sr} Hz (want {SR})")
    if x.shape[1] == 1:
        x = np.repeat(x, 2, axis=1)
    return x[:, :2]


def kweight(x):
    # BS.1770 K-weighting at 48 kHz (the two published biquads)
    b1, a1 = [1.53512485958697, -2.69169618940638, 1.19839281085285], [1.0, -1.69065929318241, 0.73248077421585]
    b2, a2 = [1.0, -2.0, 1.0], [1.0, -1.99004745483398, 0.99007225036621]
    return lfilter(b2, a2, lfilter(b1, a1, x, axis=0), axis=0)


def lufs(x, gate=True):
    y = kweight(x)
    blk, hop = int(0.4 * SR), int(0.1 * SR)
    if len(y) < blk:
        return -120.0
    ms = np.array([np.mean(np.sum(y[i:i + blk] ** 2, axis=1)) for i in range(0, len(y) - blk + 1, hop)])
    l = -0.691 + 10 * np.log10(ms + 1e-12)
    if not gate:
        return float(-0.691 + 10 * np.log10(ms.mean() + 1e-12))
    ms = ms[l > -70]
    if len(ms) == 0:
        return -120.0
    rel = -0.691 + 10 * np.log10(ms.mean()) - 10
    ms2 = ms[(-0.691 + 10 * np.log10(ms + 1e-12)) > rel]
    return float(-0.691 + 10 * np.log10(ms2.mean() + 1e-12))


def loudest_half_second(x):
    """Momentary-style loudness of the loudest 0.5 s window (sound-design step 10)."""
    y = kweight(x)
    w = int(0.5 * SR)
    if len(y) <= w:
        return -0.691 + 10 * np.log10(np.mean(np.sum(y ** 2, axis=1)) + 1e-12)
    e = np.cumsum(np.sum(y ** 2, axis=1))
    win = (e[w:] - e[:-w]) / w
    return float(-0.691 + 10 * np.log10(win.max() + 1e-12))


def hp(x, f=100):
    sos = butter(2, f, "highpass", fs=SR, output="sos")
    return sosfilt(sos, x, axis=0).astype(np.float32)


def fade(x, a=0.01, b=0.02):
    x = x.copy()
    na, nb = min(len(x), int(a * SR)), min(len(x), int(b * SR))
    if na:
        x[:na] *= np.linspace(0, 1, na)[:, None]
    if nb:
        x[-nb:] *= np.linspace(1, 0, nb)[:, None]
    return x


def place(buf, clip, t, gain_db=0.0):
    i = int(round(t * SR))
    if i >= len(buf):
        return
    j = min(len(buf), i + len(clip))
    buf[i:j] += clip[: j - i] * (10 ** (gain_db / 20))


def main():
    tl = json.load(open(sys.argv[1], encoding="utf-8"))
    out = sys.argv[2]
    parts = tl["parts"]
    starts, t = {}, 0.0
    for p in parts:
        starts[p["id"]] = t
        t += p["open"] + p["uiFrames"] / tl["fps"]
    total = t
    n = int(round(total * SR)) + SR
    voice = np.zeros((n, 2), np.float32)
    fx = np.zeros((n, 2), np.float32)
    report = {"total_s": round(total, 3), "changes": []}

    # narration: the pieces, verbatim, in order
    for p in parts:
        src = load(os.path.join(NARR, p["id"] + ".wav"))
        for a, b, u in p["pieces"]:
            seg = fade(src[int(a * SR): int(b * SR)], 0.01, 0.02)
            place(voice, seg, starts[p["id"]] + p["open"] + u)
    v_l = lufs(voice)
    report["voice_lufs_premix"] = round(v_l, 2)

    # effects, each levelled by its loudest 0.5 s against the voice
    tick = hp(load(os.path.join(V7A, "tick.wav")))
    keys = hp(load(os.path.join(V7A, "typing.wav")))
    whoosh = hp(load(os.path.join(V7A, "whoosh.wav")))
    swell = hp(load(SWELL))
    def level(clip, rel):
        return v_l + rel - loudest_half_second(clip)
    g_tick, g_keys, g_whoosh, g_swell = level(tick, -15), level(keys, -17), level(whoosh, -9), level(swell, -7)
    report["changes"] += [{"clip": "tick (Jummit, CC0)", "gain_db": round(g_tick, 1), "rule": "loudest 0.5 s = voice - 15 LU"},
                          {"clip": "typing (mccreery, CC0)", "gain_db": round(g_keys, 1), "rule": "loudest 0.5 s = voice - 17 LU"},
                          {"clip": "whoosh (qubodup, CC0)", "gain_db": round(g_whoosh, 1), "rule": "loudest 0.5 s = voice - 9 LU"},
                          {"clip": "swell (jordivburgel, CC0)", "gain_db": round(g_swell, 1), "rule": "loudest 0.5 s = voice - 7 LU"}]
    rng = np.random.default_rng(7)
    for p in parts:
        base = starts[p["id"]] + p["open"]
        for c in p["cues"]:
            if c["kind"] == "click":
                place(fx, tick, base + c["t"], g_tick + rng.uniform(-1.5, 0.5))
            elif c["kind"] == "keys":
                d = max(0.15, c.get("d", 0.5))
                off = rng.uniform(0, max(0.01, len(keys) / SR - d - 0.1))
                seg = fade(keys[int(off * SR): int((off + d) * SR)], 0.01, 0.06)
                place(fx, seg, base + c["t"], g_keys)
        if p["lockAt"] is not None:
            # the whoosh spans the push and ends on the lock
            place(fx, fade(whoosh, 0.02, 0.08), starts[p["id"]] + p["lockAt"] - len(whoosh) / SR, g_whoosh)
        else:
            place(fx, fade(swell, 0.05, 0.5), starts[p["id"]] + 0.4, g_swell)

    # the bed: Vestigium 0-50 s looped with 4 s equal-power crossfades, high-passed
    bed_src = hp(load(BED))[: int(50 * SR)]
    xf = int(4 * SR)
    loop = np.zeros((n, 2), np.float32)
    pos, first = 0, True
    up, dn = np.sin(np.linspace(0, np.pi / 2, xf))[:, None], np.cos(np.linspace(0, np.pi / 2, xf))[:, None]
    while pos < n:
        seg = bed_src.copy()
        if not first:
            seg[:xf] *= up
        seg[-xf:] *= dn
        j = min(n, pos + len(seg))
        loop[pos:j] += seg[: j - pos]
        pos += len(seg) - xf
        first = False
    # duck while speech runs: envelope of the voice, attack 120 ms, release 400 ms, 6 dB deep
    env = np.abs(voice[:, 0])
    hop = SR // 100
    frames = env[: len(env) // hop * hop].reshape(-1, hop).max(axis=1)
    on = (frames > 10 ** (-40 / 20)).astype(float)
    sm = np.zeros_like(on)
    a_up, a_dn = 1 - np.exp(-1 / 12), 1 - np.exp(-1 / 40)
    for i in range(1, len(on)):
        k = a_up if on[i] > sm[i - 1] else a_dn
        sm[i] = sm[i - 1] + k * (on[i] - sm[i - 1])
    duck_db = -6.0 * np.repeat(sm, hop)
    duck = np.ones(n)
    duck[: len(duck_db)] = 10 ** (duck_db / 20)
    bed_l = lufs(loop[: int(120 * SR)])
    g_bed = (v_l - 6.0) - bed_l
    bed = loop * (10 ** (g_bed / 20)) * duck[:, None]
    # fade the bed in over the first opener and out over the close
    fi, fo = int(3 * SR), int(6 * SR)
    bed[:fi] *= np.linspace(0, 1, fi)[:, None]
    end = int(total * SR)
    bed[end - fo:end] *= np.linspace(1, 0, fo)[:, None]
    bed[end:] = 0
    report["changes"].append({"clip": "bed: Vestigium (Vrymaa, CC0)", "gain_db": round(g_bed, 1), "rule": "6 LU under the voice, ducked 6 dB while speech runs (attack 120 ms, release 400 ms), high-pass 100 Hz"})

    mix = voice + fx + bed.astype(np.float32)
    mix = mix[: end + int(0.2 * SR)]
    # measured, not guessed: the bed while speech runs vs the voice
    speech = np.repeat(on, hop)[: len(mix)] > 0.5
    report["bed_under_voice_lu_while_speech"] = round(lufs(bed[: len(mix)][speech]) - lufs(voice[: len(mix)][speech]), 2)
    report["bed_under_voice_lu_unducked"] = round(lufs(loop[: int(120 * SR)] * 10 ** (g_bed / 20)) - v_l, 2)
    report["premix_lufs"] = round(lufs(mix), 2)
    report["premix_peak_dbfs"] = round(20 * np.log10(np.abs(mix).max() + 1e-12), 2)
    report["part_starts_s"] = {k: round(v, 3) for k, v in starts.items()}
    os.makedirs(out, exist_ok=True)
    sf.write(os.path.join(out, "premix.wav"), mix, SR, subtype="FLOAT")
    json.dump(report, open(os.path.join(out, "mix-report.json"), "w"), indent=1, default=float)
    print(json.dumps(report, indent=1, default=float))


if __name__ == "__main__":
    main()
