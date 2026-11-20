"""The v5 score: one edit of a recorded orchestral cue plus recorded effects, placed on the picture.

Music: "Arctic Orchestral Cue" by graham_makes (CC BY 3.0). Measured, not heard:
  - the build runs G minor (G, Bb, D) from -36 dB rising to about -28 dB;
  - a breath at 26.6-27.35 s (-41 to -46 dB), a swell, and the downbeat hit at 28.13 s (98 % G);
  - 143.75 BPM, so a bar is 1.6696 s; the film's hit is pinned at 24.8 s, the bars fall back from it.
  The track's own ending is in E major, so it is NOT used: splicing it onto a G hit would clash.
  Instead the hit's bar rings out through a reverb tail made from the hit itself (the recorded audio,
  convolved with a decaying stereo impulse), so the film ends in the key it hits in.

Effects (all recorded, CC0 unless noted), each levelled against the music measured around it:
  - keystrokes cut from "Mechanical keyboard typing (slow, individual keys)" (mccreery), one per
    character as the prompt types;
  - "Swosh swoosh whoosh air sound" (qubodup) as the cards fan out and as they turn into screens;
  - "Soft UI Button Click" (Jummit) on "0 errors";
  - "Deep Whoosh #1" (Kinoton) filling the breath and rising into the hit;
  - "Cinematic impact" (Wax_vibe) under the hit.

    python -I score.py <audio_dir> <out_premix.wav> <out_sheet.json>

The premix is mastered by `kin audio master --in` to -14 LUFS / -1 dBTP; this script only edits,
places and levels.
"""

import json
import os
import sys

import numpy as np
import soundfile as sf

SR = 48000
FILM_S = 30.0
HIT_FILM = 24.8
HIT_TRACK = 28.13
BAR = 4 * 60.0 / 143.75

# The film's clock (mirrors timeline.ts).
TYPE_START, TYPE_END = 0.7, 2.05
PROMPT_LEN = len("make a 30-second launch film for kinema")
UNFOLD = HIT_FILM - 13 * BAR
CHECK = HIT_FILM - 8 * BAR
RISE = HIT_FILM - 5 * BAR


def load(path):
    x, sr = sf.read(path, dtype="float32", always_2d=True)
    if sr != SR:
        raise SystemExit(f"{path}: expected {SR} Hz (kin pulls resample to 48 kHz), got {sr}")
    if x.shape[1] == 1:
        x = np.repeat(x, 2, axis=1)
    return x[:, :2]


def rms_db(x):
    return 20 * np.log10(np.sqrt(np.mean(x.astype(np.float64) ** 2)) + 1e-12)


def fade(n, kind="in"):
    t = np.linspace(0, 1, n, dtype=np.float32)
    w = np.sin(t * np.pi / 2) ** 2
    return w if kind == "in" else w[::-1]


def place(mix, clip, at_s, gain_db):
    i = int(round(at_s * SR))
    if i >= len(mix):
        return
    j = min(len(mix), i + len(clip))
    s = max(0, -i)
    mix[max(i, 0):j] += clip[s : j - i] * (10 ** (gain_db / 20))


def level_to(clip, target_db, active_only=True):
    """Gain (dB) that brings the clip's active RMS to target_db."""
    c = clip
    if active_only:
        env = np.abs(c).max(axis=1)
        c = c[env > env.max() * 0.05] if (env > env.max() * 0.05).any() else c
    return target_db - rms_db(c)


def keystrokes(path, count=14):
    x = load(path)
    m = np.abs(x).max(axis=1)
    hop = int(SR * 0.002)
    env = np.array([m[i : i + hop].max() for i in range(0, len(m) - hop, hop)])
    thr = env.max() * 0.25
    picks, last = [], -10**9
    for k in range(1, len(env)):
        if env[k] > thr and env[k - 1] <= thr and k - last > int(0.12 / 0.002):
            picks.append(k * hop)
            last = k
    clips = []
    for p in picks:
        a = max(0, p - int(0.004 * SR))
        b = min(len(x), a + int(0.055 * SR))
        c = x[a:b].copy()
        c[: int(0.002 * SR)] *= fade(int(0.002 * SR), "in")[:, None]
        c[-int(0.022 * SR):] *= fade(int(0.022 * SR), "out")[:, None]
        clips.append(c)
    clips.sort(key=lambda c: -np.abs(c).max())
    return clips[:count]


def onset(clip):
    """Sample index of the clip's main transient."""
    m = np.abs(clip).max(axis=1)
    return int(np.argmax(m > m.max() * 0.5))


def peak_index(clip, win=0.05):
    m = np.convolve(np.abs(clip).max(axis=1), np.ones(int(win * SR)) / int(win * SR), mode="same")
    return int(np.argmax(m))


def tail_ir(seconds=6.0, rt60=5.0, seed=7):
    rng = np.random.default_rng(seed)
    n = int(seconds * SR)
    t = np.arange(n) / SR
    decay = np.exp(-6.91 * t / rt60).astype(np.float32)
    ir = rng.standard_normal((n, 2)).astype(np.float32) * decay[:, None]
    # Darken with time: a one-pole low-pass whose cutoff falls as the tail decays (air absorption).
    out = np.zeros_like(ir)
    state = np.zeros(2, dtype=np.float32)
    for i in range(n):
        a = 0.35 + 0.6 * (i / n)  # higher a = darker
        state = a * state + (1 - a) * ir[i]
        out[i] = state
    out[: int(0.012 * SR)] *= fade(int(0.012 * SR), "in")[:, None]
    return out / np.sqrt((out ** 2).sum(axis=0, keepdims=True))


def convolve(x, ir):
    n = len(x) + len(ir) - 1
    size = 1 << (n - 1).bit_length()
    out = np.zeros((n, 2), dtype=np.float32)
    for ch in range(2):
        X = np.fft.rfft(x[:, ch], size)
        H = np.fft.rfft(ir[:, ch], size)
        out[:, ch] = np.fft.irfft(X * H, size)[:n]
    return out


def main(audio_dir, out_wav, out_sheet):
    p = lambda name: os.path.join(audio_dir, name)
    n = int(FILM_S * SR)
    mix = np.zeros((n, 2), dtype=np.float32)
    sheet = {"film_s": FILM_S, "hit_film_s": HIT_FILM, "bar_s": round(BAR, 4), "cues": []}

    # Music: track [HIT_TRACK - HIT_FILM, ...] so its hit lands on the film's.
    track = load(p("music.wav"))
    off = HIT_TRACK - HIT_FILM
    dry_end_film = HIT_FILM + BAR  # one bar of the hit plays dry
    a = int(off * SR)
    b = int((off + dry_end_film + 0.6) * SR)
    music = track[a:b].copy()
    music[: int(0.9 * SR)] *= fade(int(0.9 * SR), "in")[:, None]
    # The cue's own build is gentle (about 7 dB over 25 s and flat in places); a mix ride from -7 dB
    # at the top to unity by the breath makes the climb read without adding anything to it.
    ride_end = int((HIT_FILM - 2.2) * SR)
    ride = np.ones(len(music), dtype=np.float32)
    ride[:ride_end] = 10 ** (np.linspace(-7.0, 0.0, ride_end, dtype=np.float32) / 20)
    music *= ride[:, None]
    # Dry fades over 0.6 s from one bar after the hit.
    f0 = int(dry_end_film * SR)
    music[f0 : f0 + int(0.6 * SR)] *= fade(int(0.6 * SR), "out")[:, None]
    music[f0 + int(0.6 * SR) :] = 0
    place(mix, music, 0.0, 0.0)
    sheet["cues"].append({"role": "music", "file": "music.wav", "at": 0.0, "trim": [round(off, 3), round(off + dry_end_film + 0.6, 3)], "note": "fade in 0.9 s; ride -7 dB to unity by 22.6 s; dry out over 0.6 s one bar after the hit"})

    # The ring-out: the hit's bar convolved with a decaying impulse, entering as the dry leaves.
    hit_a = int(HIT_TRACK * SR)
    hit_bar = track[hit_a : hit_a + int(BAR * SR)].copy()
    hit_bar[-int(0.2 * SR):] *= fade(int(0.2 * SR), "out")[:, None]
    tail = convolve(hit_bar, tail_ir())
    env = np.ones(len(tail), dtype=np.float32)
    rise0 = int((dry_end_film - 0.35 - HIT_FILM) * SR)
    rise_n = int(0.9 * SR)
    env[:rise0] = 0
    env[rise0 : rise0 + rise_n] = fade(rise_n, "in")
    tail *= env[:, None]
    # Match the tail's level to the dry music it replaces.
    ref = rms_db(track[int((HIT_TRACK + BAR - 0.5) * SR) : int((HIT_TRACK + BAR) * SR)])
    seg = tail[rise0 + rise_n : rise0 + rise_n + int(0.5 * SR)]
    tail_gain = ref - rms_db(seg) - 1.5
    place(mix, tail, HIT_FILM, tail_gain)
    sheet["cues"].append({"role": "music-tail", "at": HIT_FILM, "gain_db": round(tail_gain, 2), "note": "hit bar convolved with a 5 s RT60 darkening stereo impulse; enters over 0.9 s as the dry leaves"})

    def local_music_db(t0, t1):
        return rms_db(mix[int(t0 * SR) : int(t1 * SR)])

    # Keystrokes, one per character.
    keys = keystrokes(p("typing.wav"))
    k_ref = local_music_db(0.6, 2.2)
    for k in range(1, PROMPT_LEN + 1):
        at = TYPE_START + k * (TYPE_END - TYPE_START) / PROMPT_LEN
        clip = keys[(k * 5) % len(keys)]
        g = level_to(clip, k_ref - 5.0) + ((k * 7) % 5 - 2) * 0.8
        place(mix, clip, at - onset(clip) / SR, g)
    sheet["cues"].append({"role": "tick", "file": "typing.wav", "at": TYPE_START, "count": PROMPT_LEN, "note": f"{len(keys)} keystrokes cut from the recording, one per character, {round(k_ref - 5.0, 1)} dB RMS (music -5)"})

    # Air whooshes: the cards fan out; the cards turn into screens.
    air = load(p("whoosh.wav"))
    for at, label in ((UNFOLD + 0.05, "cards fan out"), (RISE - 0.05, "cards become screens")):
        ref = local_music_db(at - 0.5, at + 0.5)
        g = level_to(air, ref - 2.0)
        place(mix, air, at - peak_index(air) / SR + 0.25, g)
        sheet["cues"].append({"role": "whoosh", "file": "whoosh.wav", "at": round(at, 3), "gain_db": round(g, 2), "note": label})

    # The check's answer.
    tick = load(p("tick.wav"))
    at = CHECK + 2.45
    g = level_to(tick, local_music_db(at - 0.5, at + 0.5) - 4.0)
    place(mix, tick, at - onset(tick) / SR, g)
    sheet["cues"].append({"role": "tick", "file": "tick.wav", "at": round(at, 3), "gain_db": round(g, 2), "note": "0 errors"})

    # The deep whoosh fills the breath and peaks just before the hit.
    deep = load(p("deep_whoosh.wav"))
    pk = peak_index(deep, 0.1) / SR
    at = HIT_FILM - 0.12 - pk
    g = level_to(deep, local_music_db(HIT_FILM - 1.6, HIT_FILM - 0.1) + 1.0)
    place(mix, deep, at, g)
    sheet["cues"].append({"role": "riser", "file": "deep_whoosh.wav", "at": round(at, 3), "gain_db": round(g, 2), "note": "peak 0.12 s before the hit"})

    # The impact under the hit.
    imp = load(p("impact.wav"))
    at = HIT_FILM - onset(imp) / SR
    g = level_to(imp[: int(1.5 * SR)], local_music_db(HIT_FILM, HIT_FILM + 0.8) - 5.0)
    place(mix, imp, at, g)
    sheet["cues"].append({"role": "impact", "file": "impact.wav", "at": HIT_FILM, "gain_db": round(g, 2), "note": "transient on the hit, 5 dB under the music"})

    # The end: a 1.2 s fade into silence.
    e = int((FILM_S - 1.2) * SR)
    mix[e:] *= fade(n - e, "out")[:, None]
    peak = np.abs(mix).max()
    if peak > 0.98:
        mix *= 0.98 / peak
    sf.write(out_wav, mix, SR, subtype="PCM_24")
    sheet["premix_peak_dbfs"] = round(float(20 * np.log10(np.abs(mix).max() + 1e-12)), 2)
    sheet["premix_rms_db"] = round(float(rms_db(mix)), 2)
    json.dump(sheet, open(out_sheet, "w", encoding="utf-8"), indent=1)
    print(json.dumps({k: v for k, v in sheet.items() if k != "cues"}))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3])
