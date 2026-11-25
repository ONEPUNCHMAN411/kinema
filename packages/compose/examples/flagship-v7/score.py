"""The v7 score: two recorded orchestral cues and recorded effects, placed on the picture.

Cue A: "Arctic Orchestral Cue" by graham_makes (CC BY 3.0). Film 0-44.71 is v6's edit (track 3.33 on:
the build, the hit at film 24.8, one and a half loop passes). Its own final G major (track 110.94, the
attack after a quiet bar) returns on the title cut, attack to attack, and the composer's ring-out plays
to the end (silent by track ~120.3).

Cue B: "Epic Orchestral Battle/Film Score" by Leonard.B.Blaesing (CC BY 4.0). Measured, not heard: a
long quiet build in C minor around -34 dB, a near-silent breath at track 58-61, the battle entering at
track 62.145 and its strongest attack after that at 65.985 (+19.5 dB over the 0.3 s before it). It
enters at film 44.71 on track 35.695 (film = track + 9.015), so cue A's C major (the loop's middle at
that point) turns to C minor: the parallel minor, the alert. Its quiet build is ridden up 8 dB so the
change of cue is a turn, not a drop; the ride comes off through the breath so the battle enters at
the cue's own level. It is cut, with a 40 ms fade, 30 ms before cue A's chord on the title.

Effects (recorded; CC0 unless noted), each levelled against the music around it:
  v6's: keystrokes (mccreery), air whooshes (qubodup), the check's click (Jummit), the deep whoosh
  (Kinoton) and the cinematic impact (Wax_vibe) under the hit;
  Act III: an alert (Rickplayer), the orbital rumble bed (phantastonia), "Large Spaceship Flyby 001"
  (MeijstroAudio, CC BY 4.0) as the mothership passes over, "Spaceship Flyby Fast" (ecfike) for the
  fighters, "Laser Charging" (plasterbrain) into the beam, "Energy Blast" (Kinoton) and "Large energy
  beam 2" (LPHypeR) for the beam, the volcano debris rumble (craigsmith) as Earth cracks, "Huge
  Cinematic Explosion" (musicace17) and "Huge Explosion with Long Decay" (craigsmith) for Earth, the
  air whoosh pitched down for the debris rushing the lens, and the impact under the title.

    python -I score.py <audio_dir> <out_premix.wav> <out_sheet.json>
"""

import json
import os
import sys

import numpy as np
import soundfile as sf

SR = 48000
FILM_S = 90.0
OFF_A = 28.13 - 24.8  # 3.33
B_OFF = 9.015  # film = cue B track + 9.015
BAR = 4 * 60.0 / 143.75
HIT = 24.8
LOOP = 13.27

# The film's clock (mirrors timeline.ts).
TYPE_START, TYPE_END = 0.7, 2.05
PROMPT_LEN = len("make a 90-second launch film for kinema")
UNFOLD = HIT - 13 * BAR
RISE = HIT - 5 * BAR
P2 = HIT + LOOP / 2
P3 = HIT + LOOP
P4 = HIT + 1.5 * LOOP  # 44.71: cue B enters
LOCK1_IN = 12.95
LOCK2_IN = 51.4
LIFTOFF = 55.4
MOTHERSHIP = 59.0
FIGHTERS = 64.6
CHARGE = 58.0 + B_OFF
BEAM = 62.145 + B_OFF
EXPLODE = 65.985 + B_OFF
FIN = 71.425 + B_OFF
CUT = np.ceil(FIN * 60) / 60  # the first whole frame at or after FIN

A_FINAL_ATTACK = 110.94


def load(path):
    x, sr = sf.read(path, dtype="float32", always_2d=True)
    if sr != SR:
        raise SystemExit(f"{path}: expected {SR} Hz, got {sr}")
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
    c = clip
    if active_only:
        env = np.abs(c).max(axis=1)
        c = c[env > env.max() * 0.05] if (env > env.max() * 0.05).any() else c
    return target_db - rms_db(c)


def level_peak(clip, target_db):
    """Gain (dB) that puts the clip's loudest 0.5 s at target_db: what the ear hears as the event.
    Averaging over a quiet lead-in instead (one explosion has 6 s of near-silence before its boom)
    over-drives the event by tens of dB."""
    m = clip.astype(np.float64)
    w = int(0.5 * SR)
    best = max((np.sqrt(np.mean(m[i : i + w] ** 2)) for i in range(0, max(1, len(m) - w), w // 4)), default=1e-9)
    return target_db - 20 * np.log10(best + 1e-12)


def repitch(clip, ratio):
    n = int(len(clip) / ratio)
    src = np.arange(n) * ratio
    out = np.empty((n, 2), dtype=np.float32)
    for ch in range(2):
        out[:, ch] = np.interp(src, np.arange(len(clip)), clip[:, ch])
    return out


def trim(clip, seconds, fade_s=0.3):
    c = clip[: int(seconds * SR)].copy()
    k = int(fade_s * SR)
    if len(c) > k:
        c[-k:] *= fade(k, "out")[:, None]
    return c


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
    sheet = {"film_s": FILM_S, "cut_s": round(float(CUT), 4), "cues": []}

    # Cue A to 44.71, out over 1.2 s.
    A = load(p("music.wav"))
    a_end = P4 + 0.6
    a = A[int(OFF_A * SR) : int((OFF_A + a_end) * SR)].copy()
    a[: int(0.9 * SR)] *= fade(int(0.9 * SR), "in")[:, None]
    ride_end = int((HIT - 2.2) * SR)
    ride = np.ones(len(a), dtype=np.float32)
    ride[:ride_end] = 10 ** (np.linspace(-7.0, 0.0, ride_end, dtype=np.float32) / 20)
    a *= ride[:, None]
    k = int(1.2 * SR)
    a[-k:] *= xfade(k, "out")[:, None]
    place(mix, a, 0.0, 0.0)
    sheet["cues"].append({"role": "music", "file": "music.wav", "at": 0.0, "trim": [round(OFF_A, 3), round(OFF_A + a_end, 3)], "note": "cue A: the build, the hit, a loop and a half; out over 1.2 s across 44.71"})

    # Cue B from 44.71 - 0.6 to the cut, ridden up through its quiet build.
    B = load(p("cue_b.wav"))
    b_start = P4 - 0.6
    b_end = CUT - 0.03
    b = B[int((b_start - B_OFF) * SR) : int((b_end - B_OFF) * SR)].copy()
    tt = np.arange(len(b)) / SR + b_start
    g_db = np.interp(tt, [b_start, CHARGE - 1.0, CHARGE + 1.5, BEAM - 0.3], [8.0, 8.0, 3.0, 0.0])
    b *= (10 ** (g_db / 20)).astype(np.float32)[:, None]
    b[:k] *= xfade(k, "in")[:, None]
    x40 = int(0.04 * SR)
    b[-x40:] *= xfade(x40, "out")[:, None]
    place(mix, b, b_start, 0.0)
    sheet["cues"].append({"role": "music", "file": "cue_b.wav", "at": round(b_start, 3), "trim": [round(b_start - B_OFF, 3), round(b_end - B_OFF, 3)],
                          "note": "cue B: in over 1.2 s across 44.71 (C major to C minor); ride +8 dB on the quiet build, off by the beam; out over 40 ms before the title"})

    # Cue A's final chord on the title, attack to attack, and the composer's ring-out.
    pre = 0.030
    b0 = A_FINAL_ATTACK - (0.04 + pre)
    fin = A[int(b0 * SR) :].copy()
    fin[:x40] *= xfade(x40, "in")[:, None]
    fin_at = CUT - (0.04 + pre)
    place(mix, fin, fin_at, -1.0)
    sheet["cues"].append({"role": "music", "file": "music.wav", "at": round(fin_at, 3), "trim": [round(b0, 3), round(len(A) / SR, 3)], "note": "cue A's last G major on the title cut, then its ring-out"})

    def local_db(t0, t1):
        return rms_db(mix[int(t0 * SR) : int(t1 * SR)])

    # Act I and II effects (v6's).
    keys = keystrokes(p("typing.wav"))
    k_ref = local_db(0.6, 2.2)
    for i in range(1, PROMPT_LEN + 1):
        at = TYPE_START + i * (TYPE_END - TYPE_START) / PROMPT_LEN
        clip = keys[(i * 5) % len(keys)]
        place(mix, clip, at - onset(clip) / SR, level_to(clip, k_ref - 5.0) + ((i * 7) % 5 - 2) * 0.8)
    sheet["cues"].append({"role": "tick", "file": "typing.wav", "at": TYPE_START, "count": PROMPT_LEN})
    air = load(p("whoosh.wav"))
    passes = [
        (UNFOLD + 0.05, 1.0, -2.0, "cards fan out"),
        (LOCK1_IN - 0.35, 1.12, -4.0, "into the check card"),
        (RISE - 0.05, 0.94, -2.0, "cards become screens"),
        (HIT + 0.55, 0.82, -1.0, "the dive"),
        (P2 + 3.35, 1.06, -2.0, "through the gap in the word"),
        (P3 + 5.6, 0.9, -3.0, "up out of the canyon"),
        (LOCK2_IN - 0.35, 1.08, -3.0, "into the centre screen"),
        (LIFTOFF + 1.2, 0.86, -2.0, "up over the wall"),
        (CUT - 1.6, 0.7, 0.0, "the debris rushes the lens"),
    ]
    for at, ratio, rel, label in passes:
        clip = repitch(air, ratio)
        g = level_to(clip, local_db(at - 0.5, at + 0.5) + rel)
        place(mix, clip, at - peak_index(clip) / SR + 0.25, g)
        sheet["cues"].append({"role": "whoosh", "file": "whoosh.wav", "at": round(at, 3), "pitch": ratio, "gain_db": round(g, 2), "note": label})
    tick = load(p("tick.wav"))
    at = LOCK1_IN + 2.05
    place(mix, tick, at - onset(tick) / SR, level_to(tick, local_db(at - 0.5, at + 0.5) - 4.0))
    sheet["cues"].append({"role": "tick", "file": "tick.wav", "at": round(at, 3), "note": "0 errors (2D piece 1)"})
    deep = load(p("deep_whoosh.wav"))
    imp = load(p("impact.wav"))
    pk = peak_index(deep, 0.1) / SR
    place(mix, deep, HIT - 0.12 - pk, level_to(deep, local_db(HIT - 1.6, HIT - 0.1) + 1.0))
    place(mix, imp, HIT - onset(imp) / SR, level_to(imp[: int(1.5 * SR)], local_db(HIT, HIT + 0.8) - 5.0))
    sheet["cues"].append({"role": "impact", "file": "impact.wav", "at": HIT, "note": "the hit, with the deep whoosh into it"})

    # Act III.
    alert = load(p("alert.wav"))
    at = LOCK2_IN + 2.85
    place(mix, alert, at, level_peak(alert, local_db(at - 1, at + 1) - 3.0))
    sheet["cues"].append({"role": "tick", "file": "alert.wav", "at": round(at, 3), "note": "the alert breaks in (2D piece 2)"})
    rumble = trim(load(p("space_rumble.wav")), EXPLODE - LIFTOFF + 1.0, 1.0)
    rumble[: int(2.0 * SR)] *= fade(int(2.0 * SR), "in")[:, None]
    place(mix, rumble, LIFTOFF, level_peak(rumble, local_db(LIFTOFF + 2, LIFTOFF + 10) - 4.0))
    sheet["cues"].append({"role": "bed", "file": "space_rumble.wav", "at": LIFTOFF, "note": "orbital rumble under the approach, 8 dB under the music"})
    mpass = load(p("mothership_pass.wav"))
    pk = peak_index(mpass, 0.3) / SR
    at = MOTHERSHIP + 3.3 - pk  # loudest as it passes overhead
    mp = trim(mpass[max(0, int(-at * SR)) :], 14.0, 1.5)
    place(mix, mp, max(at, 0), level_peak(mp, local_db(MOTHERSHIP + 2, MOTHERSHIP + 5) + 2.0))
    sheet["cues"].append({"role": "whoosh", "file": "mothership_pass.wav", "at": round(at, 3), "note": "the mothership over the camera (CC BY 4.0, MeijstroAudio)"})
    fly = load(p("flyby_fast.wav"))
    for i, (dt, ratio) in enumerate(((0.5, 1.0), (1.15, 0.92), (1.8, 1.08))):
        clip = repitch(fly, ratio)
        at = FIGHTERS + dt
        place(mix, clip, at - peak_index(clip) / SR + 0.3, level_peak(clip, local_db(at - 0.5, at + 0.5) + 1.0 - i))
    sheet["cues"].append({"role": "whoosh", "file": "flyby_fast.wav", "at": FIGHTERS, "count": 3, "note": "fighters past the camera"})
    charge = load(p("charge.wav"))
    clen = BEAM - CHARGE
    ratio = len(charge) / SR / clen  # stretch by speed so the charge ends on the beam
    ch = repitch(charge, max(0.5, min(2.0, ratio)))
    place(mix, ch, BEAM - len(ch) / SR, level_peak(ch, local_db(CHARGE - 3, CHARGE) + 2.0))
    sheet["cues"].append({"role": "riser", "file": "charge.wav", "at": round(BEAM - len(ch) / SR, 3), "note": "the charge, ending on the beam (the cue's breath is near silent here)"})
    blast = load(p("energy_blast.wav"))
    place(mix, blast, BEAM - onset(blast) / SR, level_peak(blast, local_db(BEAM, BEAM + 0.8) + 1.0))
    beam = trim(load(p("beam.wav"))[int(0.2 * SR) :], EXPLODE - BEAM + 0.3, 0.3)
    place(mix, beam, BEAM + 0.05, level_peak(beam, local_db(BEAM + 0.5, EXPLODE) - 8.0))
    sheet["cues"].append({"role": "impact", "file": "energy_blast.wav + beam.wav", "at": round(BEAM, 3), "note": "the beam strikes as the battle enters"})
    debris = trim(load(p("debris.wav")), EXPLODE - BEAM + 1.0, 0.8)
    place(mix, debris, BEAM + 0.6, level_peak(debris, local_db(BEAM + 1, EXPLODE) - 5.0))
    boom = load(p("explosion_cine.wav"))
    boom = boom[int(5.0 * SR) :]  # the recording's boom is at 6 s, after a quiet lead-in
    place(mix, boom, EXPLODE - onset(boom) / SR, level_peak(boom, local_db(EXPLODE, EXPLODE + 1.5) + 7.0))
    tail = trim(load(p("explosion_long.wav")), CUT - EXPLODE + 0.2, 0.5)
    place(mix, tail, EXPLODE + 0.05 - onset(tail) / SR, level_peak(tail, local_db(EXPLODE + 1, CUT - 0.5) + 1.0))
    sheet["cues"].append({"role": "impact", "file": "explosion_cine.wav + explosion_long.wav", "at": round(EXPLODE, 3), "note": "Earth breaks"})
    place(mix, imp, CUT - onset(imp) / SR, level_peak(imp, local_db(CUT, CUT + 0.8) - 2.0))
    sheet["cues"].append({"role": "impact", "file": "impact.wav", "at": round(float(CUT), 3), "note": "under the title cut"})

    # The end: a 1.0 s fade into silence.
    e = int((FILM_S - 1.0) * SR)
    mix[e:] *= fade(n - e, "out")[:, None]
    peak = np.abs(mix).max()
    if peak > 0.98:
        mix *= 0.98 / peak
    sf.write(out_wav, mix, SR, subtype="PCM_24")
    sheet["premix_peak_dbfs"] = round(float(20 * np.log10(np.abs(mix).max() + 1e-12)), 2)
    sheet["premix_rms_db"] = round(float(rms_db(mix)), 2)
    sheet["rms_db_per_2s"] = [round(float(rms_db(mix[int(t * SR) : int((t + 2) * SR)])), 1) for t in range(0, 90, 2)]
    json.dump(sheet, open(out_sheet, "w", encoding="utf-8"), indent=1)
    print(json.dumps({k: v for k, v in sheet.items() if k != "cues"}))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3])
