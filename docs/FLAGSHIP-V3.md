# Flagship v3: "Motion for agents" (story-first brief)

Status: brief for the remake. Written 2026-11-15 after the user's review of v2: "the motion graphics don't
really tell much throughout except the card thing", mixed black/blue-italic headlines look AI-made, the 3D
beat feels off, transitions must be smooth. Audio is deferred: v3 is picture first, silent until the audio
workstream. Read `PLAN-QUALITY-AND-STUDIO.md` section 0b for the reasoning.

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

## Open items before the build

- `kin story` merged and the seven beats entered with `kin story set`; animatic approved by the user.
- Whether the user wants a different story (the table is a proposal).
- Audio: deferred. When it returns, the cue sheet is generated from `kin events` (picture first).
