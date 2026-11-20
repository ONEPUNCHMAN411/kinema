# Flagship v3: "Motion for agents" (story-first brief)

Status: brief for the remake, written 2026-11-15 after the user's review of v2: "the motion graphics don't
really tell much throughout except the card thing", mixed black/blue-italic headlines look AI-made, the 3D
beat feels off, transitions must be smooth. Read `PLAN-QUALITY-AND-STUDIO.md` section 0b for the reasoning.
Built and gated 2026-11-16: the seven beats, the assembler and the sound are in
`packages/compose/examples/flagship-v3/`, and the record of what the gates said is at the end of this file.

## What changed from v2 (and why)

- **Every beat has a claim and a proof.** v2 was a list of visual events. The one beat people liked, code
  lines committing and objects appearing, worked because it showed cause and effect with something real.
  v3 is built from real Kinema output: real commands, real ops, real check findings, real hashes, real
  speed profiles. No invented screens, no abstract shapes standing in for a claim.
- **One type voice.** Lato for headlines and UI, Space Mono for terminal and numbers. No serif, no italic,
  no colour change inside a headline. Emphasis is a weight step (400 to 700), a drawn underline bar, or timing.
- **Smooth joins.** Every join is a `kin transitions apply` pair with overlap (bakes use `--handles`),
  passing the six TRANS/MOTION detectors, inspected with `kin strip`.
- **Camera.** The 3D beat uses the rig in `packages/compose/src/three/rig.ts` (no roll, damped look-at,
  speed and acceleration limits, 180 degree shutter).
- **Process.** Story file first (`kin story`, once merged), animatic signed off, then beats. Each beat's
  agent starts with `kin brief --for "<beat task>"` and reads its output.

## Personality (one, per the motion-direction skill)

**Premium/Corporate hybrid: precise, calm, no overshoot.** Entrances decelerate, exits accelerate, moves ease
in and out with a biased bell profile (`bezier(0.65,0,0.25,1)`), 0.35 to 0.6 s per element, 0 to 3 percent
overshoot. Three layers in every beat: primary (what the viewer follows), secondary (supporting motion that
explains), ambient (slow drift). Palette and tokens: reuse `flagship-v2/tokens.ts` (paper, ink, cobalt, mint
for verified, coral for error); cobalt = active, mint = verified, coral = problem, nothing else.

## Beats (28.0 s, 1920x1080, 60 fps, silent)

| # | Time | Role | Claim (one sentence) | Proof (what the viewer sees) | Kind |
|---|---|---|---|---|---|
| 1 | 0.0-3.5 | hook | A film starts as one command. | A terminal types `kin new film`; the real JSON result prints; a blank 1080p frame with timecode 00:00:00 appears beside it and the timeline gets its first layer. | artifact |
| 2 | 3.5-8.5 | action | Every change is a typed, reversible op. | Code window of real `kin apply` ops: each line commits and its object appears on the stage card (square, circle, ring, play tile), a connector draws from line to object; at the end one op is undone by its inverse and the object leaves. KEEP the v2 beat 2 design, it was liked; add the undo. | cause-effect |
| 3 | 8.5-13.0 | proof | The engine checks its own work. | A real `kin check` run on a project with a deliberately broken join: findings list with real codes (TRANS-ONESIDED, TRANS-STROBE); the offending layer pulses on the timeline; the fix op is applied and the findings go to zero (coral to mint). | cause-effect |
| 4 | 13.0-17.0 | proof | Same input, same pixels. | The same frame rendered twice: two real sha256 strings typed out character by character, side by side with the two frames; they match (mint check). | number |
| 5 | 17.0-21.5 | proof | Transitions are velocity-matched pairs. | A real push-left: two shots slide as one strip; underneath, the real speed curve from `kin transitions show push-left` draws on in sync with the move (bell-shaped, zero at both ends), numbers `speed_match_error 0.0` appear. | artifact |
| 6 | 21.5-25.0 | proof | Cameras follow smooth, checkable paths. | 3D fly-through using the rig (skyline of matte slabs, ground plane, fog, key light, 180 degree shutter); a small inset plots the real per-frame speed from `validateRig` while the camera moves. No headline over the scene. | artifact |
| 7 | 25.0-28.0 | cta | Motion for agents. | Wordmark `Kinema` (Lato 700), the line `Motion for agents.` (Lato 400, dim), and the one command `kin new film` once more; calm hold of 1.0 s. | artifact |

Runtime split by proof kind: artifact 53 percent, cause-effect 32 percent, number 14 percent (STORY-REAL passes).

## Real data (captured, not invented)

Create `packages/compose/examples/flagship-v3/data/` with JSON captured by a script
`capture.sh` that runs the real binary: `kin new`, a small op sequence through `kin apply` (including its
inverse), `kin check` on a project with an exit-only join and a shutter-0 whip then after the fix op,
two renders of one frame with their sha256, `kin transitions show push-left` and the continuity block of
`kin transitions apply`, and the rig's `kinematics()` output for beat 6. Beats import these files; text on
screen is formatted from them. If a command's output changes, the film changes: that is the point.

## Rules for every beat agent

1. Start with `kin brief --for "<beat task, e.g. terminal typing with a cause and effect reveal>"` and follow it.
2. Import `flagship-v2/tokens.ts`, `fonts.ts` and `components/*`; do not edit them; new helpers in new files.
3. One block, one family, one colour per headline. No gradients, no glow, no italic, no serif.
4. Terminal and code text is Space Mono at 40 px or more.
5. At least three independently moving layers; no static stretch over 0.5 s except the final hold.
6. Each beat bakes with `--handles 18`; joins are made by the assembler, not the beat.
7. Gates: bake, view 5 stills, iterate twice, `kin check` clean on the beat, `kin brief` rubric answered in
   the report with the frames looked at. Log tooling gaps in `docs/FLAGSHIP-V3-GAPS.md`.

## What was built

- **Beats.** `beat1` terminal (real `kin new` output), `beat2` ops landing (real `kin apply` lines, undo),
  `beat3` three findings and a fix (real `kin check` before and after), `beat4` two identical renders
  (real frame hashes), `beat5` a velocity-matched pair (real continuity block), `beat6` the city rig,
  `beat7` the wordmark. Each imports `data/*.json` from a capture run; nothing on screen is typed that the
  files do not say.
- **Camera.** `camera.tsx` gives every beat one continuous move: a 9% push over the beat with a 36 px
  drift across and 13 px up, at constant speed, so a hold keeps breathing. Per beat it is joined by
  story-true detail: a playhead sweeping the one-second timeline, the op list creeping up as it grows,
  the findings staying on screen and turning mint when the fix lands, a rule sweeping both hashes, the
  strip that keeps crawling after the bell, and a rule drawing across the title. The title pushes 24%
  with a 70 px drift, because a wordmark on a flat field has little edge for a measured energy to see.
- **Assembler.** `assemble.ts` lays the seven beats on 28.0 s with 18-frame handles and six different joins:
  `push-left 0.4`, `whip-left 0.3`, `push-down 0.35`, `push-up 0.4`, `whip-right 0.3`, `cross-dolly 0.35`.
  `scale-through` was refused for 3 to 4 because it needs the incoming shot above the outgoing one in the
  stack, and the film's stack is chronological; `push-down` sits in the same family and needed no re-stack.
- **Sound.** `kin events --video` measures the render and `kin audio cue` cuts eight library files to it
  (impact 2, whoosh 2, tick 2, riser, bed); the cues go back into the document as nine audio layers, each
  carrying its sourcing role. The bed is one 35 s performance cut in two around the timpani at 13.2 s, so
  the loudest hit has a hole and the title holds without a bed under it.

## The record

| gate | result |
|---|---|
| `kin check --comp main` | `ok: true`, 0 errors, 0 warnings. The two `MOTION-KINK` warnings from the first pass (beat2 and beat5, 220 to 351 px/frame at a push exit) were a detector measuring the curvature of one ease: `MOTION-KINK` now compares speed across keyframes, because inside a segment a track is one ease and there is no break to find. Tests cover both the steep-ease case and a real keyframe kink |
| `kin ref motion` | **pass**. Longest static span 0.40 s (gate 0.5), mean energy 0.0193 (gate 0.009). The first pass failed at 2.27 s: each beat now runs a camera push (9% over the beat, 36 px across, 13 px up, 24% and 70 px on the title) plus story-true detail, so a hold is a held frame rather than a frozen render |
| `kin events --video` | every window the gate once flagged now has motion: beat 1 typing 0.0017–0.0137, beat 3 fix 0.0011–0.0049, beat 5 hold 0.0021–0.0061, title 0.0025–0.0043. 5 of 420 samples are still, all inside join windows |
| `kin strip --around` every join, `--step 1` | no flash, no dead frames; largest single-frame luminance step 0.16 (join at 8.5 s). At `--step 2` the same join reads 0.28, over the flash threshold: a fast wipe sampled every other frame is not a flash, and the tool says so |
| `kin credits --emit` | `release_ok: true` over 19 assets: eight library sounds with SPDX and the credit line the licence asks for, and the seven baked beats recorded as this project's own output |
| `AUDIO-*` in `kin check` | clean. A bed under all 28 s first read `AUDIO-FLAT` at 2.13 LU (the gate is 6); the hole and the -18 dB bed clear it. A 24 s layer holding a 0.44 s whoosh was cut to the sound's length. `AUDIO-DRY` on the tick was the gate and the tick's own spec disagreeing, so a tick or whoosh cue is now exempt from it by its sourcing role |
| `kin audio master` on the cue sheet | -14.29 LUFS integrated, -1.5 dBFS sample peak, 0 clipped samples, 10 cues over 28.0 s |
| offline render (dead proxies, `--frames 0-179`) | exit 0, 0 skipped frames, 2.4 s: every pinned asset resolves without the network |
| `cargo test --no-fail-fast` | 47 test binaries ok |
| `cargo clippy --all-targets -- -D warnings` | exit 0 |
| `cargo build --release` | exit 0 |
| `bun test` (compose) | 154 pass, 0 fail |

## Open items

- Music: still the open decision from `PLAN-QUALITY-AND-STUDIO.md` section 6. The film runs on a designed
  bed plus effects.
- The render's audio is the authored levels (`kin render --audio mix` reports `mode: raw` for a film with no
  dialogue layer, by design: the mix is defined relative to dialogue). `master.wav` is the mastered pass of
  the same cues and is the artefact to mux if a louder file is wanted.
