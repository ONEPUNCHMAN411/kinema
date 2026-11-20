"""The v6 score: one edit of a recorded orchestral cue plus recorded effects, placed on the picture.

Music: "Arctic Orchestral Cue" by graham_makes (CC BY 3.0). Measured, not heard:
  - the build runs G minor from -36 dB rising to about -28 dB, breathes at track 26.6-27.35 s and hits
    on the downbeat at 28.13 s (film 24.8): v5's edit, kept;
  - after the hit the cue loops G minor -> C -> F every 8 bars; its strong downbeats measure at track
    28.18, 41.445 and 54.675 s (the orchestra runs a touch faster than the nominal 143.75 BPM);
  - its last loud chord is G major, attacking at track 110.94 s after a quiet bar, and the composer's
    own ending decays from it into E major, silent by about 120.3 s.

The edit: film 0-51.30 is track 3.33-54.63 (the build, the hit, two loop passes). At film 51.30, where
the third pass would start again on G minor, the cut goes attack-to-attack into track 110.94: the loop's
F major resolving to G major is a cadence in the key, and from there the composer's ring-out plays
untouched to the end of the film (track 119.6 is -63 dB at film 60.0). The two attacks have the same
shape (about -20 dB to -8.5 dB in 40 ms), so a 40 ms equal-power crossfade ending 30 ms before their steepest point
hides the join.

Effects (all recorded, CC0 unless noted), each levelled against the music measured around it; one
whoosh family (qubodup's air, Kinoton's deep whoosh), varied by length and pitch:
  - keystrokes cut from "Mechanical keyboard typing" (mccreery), one per character;
  - air whooshes as the cards fan out, as they turn into screens, on the dive, through the gap in the
    word (over the canyon's lip), and up out of the canyon;
  - "Soft UI Button Click" (Jummit) on "0 errors";
  - "Deep Whoosh #1" (Kinoton) into the hit and into the final chord;
  - "Cinematic impact" (Wax_vibe) under the hit and under the final chord.

    python -I score.py <audio_dir> <out_premix.wav> <out_sheet.json>

The premix is mastered by `kin audio master --in` to -16 LUFS / -1 dBTP; this script edits, places
and levels.
"""

import json
import os
import sys

import numpy as np
import soundfile as sf

SR = 48000
FILM_S = 60.0
HIT_FILM = 24.8
HIT_TRACK = 28.13
OFF = HIT_TRACK - HIT_FILM  # 3.33: film -> track for everything before the splice
BAR = 4 * 60.0 / 143.75

# Measured attacks (same detector for both sides; see the docstring).
OUT_ATTACK_TRACK = 54.675
IN_ATTACK_TRACK = 110.94
FIN_FILM = OUT_ATTACK_TRACK - OFF - 0.045  # 51.30: the detector reads the attack's steepest point

# The film's clock (mirrors timeline.ts).
TYPE_START, TYPE_END = 0.7, 2.05
PROMPT_LEN = len("make a 60-second launch film for kinema")
UNFOLD = HIT_FILM - 13 * BAR
CHECK = HIT_FILM - 8 * BAR
RISE = HIT_FILM - 5 * BAR
LOOP = 13.27
P2 = HIT_FILM + LOOP / 2
P3 = HIT_FILM + LOOP
P4 = HIT_FILM + 1.5 * LOOP

# Act II passes (film seconds), from the flight (film.tsx FLIGHT; dronecheck prints them).
DIVE = HIT_FILM + 0.55
GAP = P2 + 3.35  # through the gap in the word, and over the canyon's lip
CANYON_OUT = P4 - 0.6  # up over "cut" and out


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


def xfade(n, kind="in"):
    """Equal-power crossfade curve: sin in, cos out, so uncorrelated material keeps its power."""
    t = np.linspace(0, 1, n, dtype=np.float32)
    return np.sin(t * np.pi / 2) if kind == "in" else np.cos(t * np.pi / 2)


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


def repitch(clip, ratio):
    """Resample by `ratio` (>1 higher and shorter), linear interpolation: a tape-speed change."""
    n = int(len(clip) / ratio)
    src = np.arange(n) * ratio
    out = np.empty((n, 2), dtype=np.float32)
    for ch in range(2):
        out[:, ch] = np.interp(src, np.arange(len(clip)), clip[:, ch])
    return out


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
    m = np.abs(clip).max(axis=1)
    return int(np.argmax(m > m.max() * 0.5))


def peak_index(clip, win=0.05):
    m = np.convolve(np.abs(clip).max(axis=1), np.ones(int(win * SR)) / int(win * SR), mode="same")
    return int(np.argmax(m))


def main(audio_dir, out_wav, out_sheet):
    p = lambda name: os.path.join(audio_dir, name)
    n = int(FILM_S * SR)
    mix = np.zeros((n, 2), dtype=np.float32)
    sheet = {"film_s": FILM_S, "hit_film_s": HIT_FILM, "fin_film_s": round(FIN_FILM, 3), "bar_s": round(BAR, 4), "cues": []}

    track = load(p("music.wav"))

    # A: film 0 -> FIN_FILM is the track from OFF, with v5's opening fade and mix ride.
    xf = int(0.040 * SR)
    pre = int(0.030 * SR)  # both attacks begin about 35 ms before their steepest point
    cut = int(FIN_FILM * SR)  # sample in film where the attacks meet
    a_end = cut - pre  # A is fully out here
    a = track[int(OFF * SR) : int(OFF * SR) + a_end].copy()
    a[: int(0.9 * SR)] *= fade(int(0.9 * SR), "in")[:, None]
    ride_end = int((HIT_FILM - 2.2) * SR)
    ride = np.ones(len(a), dtype=np.float32)
    ride[:ride_end] = 10 ** (np.linspace(-7.0, 0.0, ride_end, dtype=np.float32) / 20)
    a *= ride[:, None]
    a[-xf:] *= xfade(xf, "out")[:, None]
    place(mix, a, 0.0, 0.0)
    sheet["cues"].append({"role": "music", "file": "music.wav", "at": 0.0, "trim": [round(OFF, 3), round(OFF + a_end / SR, 3)],
                          "note": "fade in 0.9 s; ride -7 dB to unity by 22.6 s; the build, the hit and two loop passes; 40 ms out before the splice"})

    # B: the composer's ending, its attack on FIN_FILM.
    in_attack = int(IN_ATTACK_TRACK * SR)
    b0 = in_attack - (xf + pre)  # B starts fading in 45 ms before its attack
    b = track[b0:].copy()
    b[:xf] *= xfade(xf, "in")[:, None]
    b_at = (cut - (xf + pre)) / SR
    # Match the pre-attack levels so neither side dips or bumps through the crossfade.
    out_pre = rms_db(track[int((OUT_ATTACK_TRACK - 0.25) * SR) : int((OUT_ATTACK_TRACK - 0.02) * SR)])
    in_pre = rms_db(track[int((IN_ATTACK_TRACK - 0.25) * SR) : int((IN_ATTACK_TRACK - 0.02) * SR)])
    b_gain = float(np.clip(out_pre - in_pre, -3.0, 3.0))
    place(mix, b, b_at, b_gain)
    sheet["cues"].append({"role": "music", "file": "music.wav", "at": round(b_at, 3), "trim": [round(b0 / SR, 3), round(len(track) / SR, 3)],
                          "gain_db": round(b_gain, 2), "note": f"the final G major and the composer's ring-out; attack {IN_ATTACK_TRACK} on film {round(FIN_FILM, 3)}; pre-attack levels matched ({round(out_pre,1)} / {round(in_pre,1)} dB)"})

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
    sheet["cues"].append({"role": "tick", "file": "typing.wav", "at": TYPE_START, "count": PROMPT_LEN, "note": f"{len(keys)} keystrokes, one per character, {round(k_ref - 5.0, 1)} dB RMS (music -5)"})

    # Air: one family, varied by pitch (a tape-speed change also changes the length).
    air = load(p("whoosh.wav"))
    passes = [
        (UNFOLD + 0.05, 1.0, -2.0, "cards fan out"),
        (RISE - 0.05, 0.94, -2.0, "cards become screens"),
        (DIVE, 0.82, -1.0, "the drone tips over the ledge and dives"),
        (GAP, 1.06, -2.0, "through the gap in the word and over the canyon's lip"),
        (CANYON_OUT, 0.9, -3.0, "up over the word and out of the canyon"),
    ]
    for at, ratio, rel, label in passes:
        clip = repitch(air, ratio)
        ref = local_music_db(at - 0.5, at + 0.5)
        g = level_to(clip, ref + rel)
        place(mix, clip, at - peak_index(clip) / SR + 0.25, g)
        sheet["cues"].append({"role": "whoosh", "file": "whoosh.wav", "at": round(at, 3), "pitch": ratio, "gain_db": round(g, 2), "note": label})

    # The check's answer.
    tick = load(p("tick.wav"))
    at = CHECK + 2.45
    g = level_to(tick, local_music_db(at - 0.5, at + 0.5) - 4.0)
    place(mix, tick, at - onset(tick) / SR, g)
    sheet["cues"].append({"role": "tick", "file": "tick.wav", "at": round(at, 3), "gain_db": round(g, 2), "note": "0 errors"})

    # The deep whoosh rises into both big moments; the impact lands on both.
    deep = load(p("deep_whoosh.wav"))
    imp = load(p("impact.wav"))
    for moment, ratio, label in ((HIT_FILM, 1.0, "the hit"), (FIN_FILM, 0.92, "the final chord")):
        d = repitch(deep, ratio)
        pk = peak_index(d, 0.1) / SR
        at = moment - 0.12 - pk
        g = level_to(d, local_music_db(moment - 1.6, moment - 0.1) + 1.0)
        place(mix, d, at, g)
        sheet["cues"].append({"role": "riser", "file": "deep_whoosh.wav", "at": round(at, 3), "pitch": ratio, "gain_db": round(g, 2), "note": f"peak 0.12 s before {label}"})
        at = moment - onset(imp) / SR
        g = level_to(imp[: int(1.5 * SR)], local_music_db(moment, moment + 0.8) - 5.0)
        place(mix, imp, at, g)
        sheet["cues"].append({"role": "impact", "file": "impact.wav", "at": round(moment, 3), "gain_db": round(g, 2), "note": f"transient on {label}, 5 dB under the music"})

    # The end: a 1.0 s fade into silence under the ring-out's last whisper.
    e = int((FILM_S - 1.0) * SR)
    mix[e:] *= fade(n - e, "out")[:, None]
    peak = np.abs(mix).max()
    if peak > 0.98:
        mix *= 0.98 / peak
    sf.write(out_wav, mix, SR, subtype="PCM_24")
    sheet["premix_peak_dbfs"] = round(float(20 * np.log10(np.abs(mix).max() + 1e-12)), 2)
    sheet["premix_rms_db"] = round(float(rms_db(mix)), 2)
    # The splice, measured: RMS in 10 ms windows across it, for the record.
    s0 = int((FIN_FILM - 0.1) * SR)
    sheet["splice_env_db"] = [round(float(rms_db(mix[s0 + k * 480 : s0 + (k + 1) * 480])), 1) for k in range(20)]
    json.dump(sheet, open(out_sheet, "w", encoding="utf-8"), indent=1)
    print(json.dumps({k: v for k, v in sheet.items() if k != "cues"}))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3])
