# Plan: Kinema launch film v5 (2026-11-20)

Status: built the same night — see `docs/HANDOFF-2026-11-20-flagship-v5.md`. The user went to sleep
after the planning questions and asked for the work to run to the end, so the phase gates below were
taken by the session and its choices are recorded, with evidence, in the handoff.

Agreed with the user on 2026-11-20. Supersedes the flagship v1–v4 approach, which the user rejected
outright: bad audio, nothing smooth, no seamless transitions, no good 3D.

## Decisions (the user's)

| question | answer |
|---|---|
| audience | AI / agent builders: "the video engine your agent can drive" |
| footage | **no Gemini at all** (revised 2026-11-20). Every shot rendered by Kinema: 3D in Kinema's own three.js pipeline on the laptop GPU, with CC0 / CC-BY assets (Poly Haven HDRIs, models, textures) |
| music source | free **recorded** library music (CC0 / CC-BY via Jamendo, Openverse, Free Music Archive), filtered by kin's licence policy; never synthesised |
| length | ~30 s (16:9 master) |
| music | cinematic hybrid build: strings + percussion + synth swells rising to one big hit |
| who works | the main session only, no haiku subagents |
| sign-off | the user approves at the end of every phase; one report per phase |

## Why v1–v4 failed (do not repeat)

1. Agents optimised proxies (frame-difference scores, gate counts, 0 px bounding boxes) instead of
   watching. v4's "energy" was rows of type drifting to hit a number.
2. No music. Audio was a handful of library one-shots placed on cuts.
3. 3D was procedural slabs or a stock city flown through, not designed shots.
4. Nobody with taste looked until the end.

## Principles for v5

- **Look before motion.** Style frames approved before any shot is built; every shot matches the frame.
- **Cut to music.** Track first; its beat grid and sections drive every cut, move and transition.
- **Every transition is designed per pair** (match cut, shared camera move, carried object, light
  continuity) and reviewed as a clip, not a still.
- **3D designed like a shot, not a flythrough.** Each 3D shot has a lighting plan (key, rim, HDRI),
  real PBR materials, a lens, depth of field and motion blur, and is approved as a still before it moves.
  v3's 3D failed on bland assets and an unsmooth camera; v5 fixes both before animating.
- **Kinema renders everything**, including anything with exact text (UI, type, the wordmark), the
  edit, grade and mix.
- **Sound in layers.** Recorded library music bed, recorded (never synthesised) effects, mastered to
  -14 LUFS.
- **Checks are a floor, not the goal.** `kin check` must pass, but the user's eye is the acceptance test.

## Story draft (30 s, to be locked in phase 1)

| time | beat | source |
|---|---|---|
| 0–4 s | Dark. One sentence types: an agent asking for a launch film. Low strings. | Kinema |
| 4–10 s | The sentence unfolds into the film's document in 3D space; ops flow through it as light. Percussion enters. | Kinema 3D |
| 10–18 s | The craft: a camera curve smooths, a cut snaps to its match, type locks to the grid; intercut with shots being assembled on the beat. | Kinema 3D + 2D |
| 18–25 s | The rise: a montage of films Kinema makes (product shot, type film, 3D scene), graded as one, accelerating with the build. | Kinema 3D |
| 25–30 s | The hit: KINEMA wordmark, "The video engine your agent can drive." End card: made by an agent, with Kinema. | Kinema |

## Phases

| phase | output | gate |
|---|---|---|
| 0. Setup | `kin` rebuilt, tests run; music library search confirmed working | report |
| 1. Direction | 3–4 style frames rendered in Kinema, 3 recorded music options (cinematic hybrid), one-page script | user picks |
| 2. Animatic | timed cut to the chosen track with placeholder frames | user locks pacing |
| 3. Shots | every shot generated or built; stills + short clips | user approves shots |
| 4. Finish | transitions, grade, sound mix, full render, notes, fix pass, delivery (+ optional 15 s cutdown) | user accepts |

## Known risks

- Free CC music varies in quality, and a cinematic hybrid build at exactly ~30 s is rare; expect to
  edit a longer track down to its build and hit (cut on bar lines, not mid-phrase).
- Anonymous Openverse search is limited (20/min, 200/day); enough for ~20 candidates with alternatives.
- three.js is a real-time renderer: photoreal quality depends on HDRI lighting, PBR assets, post
  (bloom only where motivated, DOF, motion blur, grain) and restraint. This is the risk area v3 failed.
- Laptop GPU crashes under sustained Blender/Cycles load; three.js bakes on the GPU worked for v3/v4.
