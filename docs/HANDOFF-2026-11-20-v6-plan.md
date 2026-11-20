# Handoff: v5 shipped, v6 (60 s) proposed and waiting on answers (2026-11-20)

**Start here.** v5 (30 s) is finished and the owner loves it. They asked for a v6: **60 seconds, the
same flow, "really nice", more 3D text.** Then they said "don't make it, discuss": **nothing for v6
has been built.** The plan below was proposed in chat and five questions are open. The next session
answers those questions with the owner, then builds.

## Where things are

| what | where |
|---|---|
| branch | `track/flagship-v5`, tip `f3d055f`, working tree clean. Not merged to `main`, not pushed |
| v5 film | `Downloads/kinema-launch-v5.mp4` (48 MB, 1080p60) and `Downloads/kinema-launch-v5-phone.mp4` (24 MB, 6 Mbps); also `target/film-v5/` |
| v5 source | `packages/compose/examples/flagship-v5/` (`film.tsx`, `timeline.ts`, `look.ts`, `score.py`, `space.ts`, `fonts.ts`, `build.sh`, `fetch_assets.sh`, `dronecheck.ts`, `music_scan.py`, `probe.tsx`) |
| v5 story so far | `docs/HANDOFF-2026-11-20-flagship-v5.md` (revisions 1–4) and `docs/PLAN-V5.md` |
| third-party assets (git-ignored) | `examples/flagship-v5/assets/`: `audio/` (music + 5 effects, each `.wav` with its `.json` licence pin), `space/` (NASA star map EXR, Moon TIF→JPG), `fonts/`, `hdri/`. `fetch_assets.sh` re-fetches fonts, HDRIs and space; the audio was pulled with `kin assets audio pull` (search JSONs + indices recorded in the v5 handoff) |
| v5 Kinema project | `target/film-v5/film` (one bake kept, about 4 GB; the frame cache is deleted after each render) |
| binary | `target/release/kin.exe` (release build current with the tip) |

Rebuild v5 in one command (about 18 min: 15 min bake at about 0.5 s/frame on the RTX 4060 laptop,
then render): `./packages/compose/examples/flagship-v5/build.sh`.

## What the owner said about v5, in order (honour all of it in v6)

1. Cut 1 (black studio): "sound was good but slightly loud"; camera and keyframes should be
   smoother; typing at the start too slow; some keyframes slightly closer together; "just black and
   white".
2. A navy/cyan colour pass: "the lighting from the colors is off, the world is weird" → asked for a
   **space world from a free site** (NASA Deep Star Maps + LRO Moon, public domain).
3. Asked for the lessons to go into the **pipeline and skills**, and whether skills were used.
   Honest answer: mostly no (brief saved after the bake; skill bodies unread). Fixed: commit `69ea0ea`.
4. Asked for "an actual camera like in Blender that flies through the scenes like a drone" →
   `droneRig` + the corridor/amphitheatre re-block, commit `f3d055f`. **"I love it!"**
5. Asked again whether the skills were used, and whether the flight was added as a skill. Answer:
   partly (7 skills' procedures/anti-patterns read; transitions, typography and agent-tells not read
   in full; 4 SKILL-SIGNOFF items left for the owner). The flight is in `camera-language` 1.2.0 as one
   procedure step plus an anti-pattern. **Offered and not yet answered:** a standalone
   `drone-flight` skill with the measured recipe.

The full list is in memory `feedback_kinema_v5_round1.md`.

## Pipeline state (all on the branch, all tested)

- `@kinema/compose/three`: `CineCanvas` (GPU-accumulated AA, 180° shutter, real lens DOF, bloom,
  ACES, grain; reports its camera pose to the motion manifest; `onSample` hook), `dampedTrack`,
  `droneRig` (path + monotone arrival timing + gimbal + bank + damping), `monotoneCubic`.
- Checks: `CAMERA-JERK` (calibrated on the v5 cameras; fixtures in
  `crates/kinema-checks/tests/fixtures/`), `LAYOUT-BLIND`, `SKILL-LATE`, `PALETTE` now needs ≥ 0.2 %
  of the frame saturated before it counts hue families; `kin audio master` defaults to -16 LUFS.
- Skills 1.1.0/1.2.0 carry the v5 calibrations: camera-language, motion-curves, kinetic-type,
  colour-system, 3d-asset-craft, shot-composition, sound-design, craft-contract.
- Last full verification: `cargo test --release --no-fail-fast` 880 passed, 0 failed; clippy clean;
  `bun test` 179 pass; `tsc` clean; v5 `kin check` 0 errors (warnings: LAYOUT-BLIND,
  4 × SKILL-SIGNOFF).

## The v6 proposal (as told to the owner, not built)

### Music: same cue, measured structure

"Arctic Orchestral Cue" (graham_makes, CC BY 3.0), 143.75 BPM, bar 1.6696 s, hit at track 28.13 s.
The key and loudness every two bars after the hit (Krumhansl profiles on the bar's chroma):

| track s | dB | key |
|---|---|---|
| 28.1 / 31.5 | -18.8 / -21.0 | G min |
| 34.8 | -20.6 | C maj |
| 38.2 | -20.9 | F maj |
| 41.5 / 44.8 | -19.5 / -18.9 | G min |
| 48.2 / 51.5 | -19.4 / -18.3 | C maj / F maj |
| 54.8 / 58.2 | -18.3 / -18.6 | G min |
| 61.5 / 64.9 | -18.6 / -15.1 | C maj / F maj |
| 68–91 | -19 to -15 | a development (E min, D min, G maj, G min, C min, C#) |
| 91.6 | -13.4 | the loudest pass |
| 94.9–108 | -16 to -15 | G maj / G min (resolution) |
| 111.6 | -14.6 | G maj: the last loud chord |
| 115.0 | -32.3 | E maj: the composer's quiet ending |

So after the hit the cue loops **G min → C → F every 8 bars (13.36 s)**, starting at 28.13, 41.49,
54.84. Proposed 60 s edit:

| film | plays |
|---|---|
| 0–24.8 | the v5 build into the hit (track 3.33–28.13) |
| 24.8–51.5 | two loop passes (track 28.13–54.84) |
| 51.5 | cut into track 111.61, the final G major chord: F → G is a natural cadence in the key |
| 51.5–about 61 | the composer's own ring-out into E major (trim the head by about 1 s to land on 60) |

That gives two big moments: the hit (24.8) and a finale (51.5). The alternative is to play
straight through 3.3–63.3 and ring the last chord out with the v5 convolution tail. Not yet heard by
anyone; the session can only measure.

### Picture: same flow, a second act

- **Act I (0–24.8), v5 tightened**: prompt, drone down the card corridor, hover on the check, climb,
  breath, hit. "A film is a document." and "Every frame, checked." become real extruded 3D type
  standing in the corridor.
- **Act II (24.8–51.5)**: the films Kinema makes, as giant sets on the Moon that the drone flies
  through: four worlds of about 6.7 s each, one per 4-bar phrase.
- **Finale (51.5–60)**: everything converges into a 3D extruded "kinema" on the final chord; tagline
  and credits (the CC BY music credit is required on the end slate) over the ring-out.

### 3D text: needs one new pipeline tool

three.js `TextGeometry` needs a typeface JSON. Plan: a converter (fontTools: instance Inter at a
weight, write glyph outlines as three.js typeface JSON) plus a compose helper for extruded, bevelled
text with good defaults. Text inside a canvas is invisible to the layout checks (`LAYOUT-BLIND`), so
3D titles are checked on contact sheets.

### Open questions for the owner (ask these first)

1. **Act II worlds**: proposed (a) a giant chrome sculpture on a plinth (product film), (b)
   monumental 3D words to weave between, e.g. frame / cut / light / motion (type film), (c) a canyon
   or dune flyover (landscape film), (d) the amphitheatre of screens into the finale.
2. **Getting between worlds**: one continuous Moon landscape with the sets along the route
   (recommended), or portals: dive into a screen and come out inside that film's world.
3. **3D text look**: polished metal with an ember edge light (recommended), smoked glass like the
   cards, or matte white lit by the sun.
4. **Amount of text**: the two Act I lines, one word per Act II world, then the wordmark and tagline:
   too little or too much?
5. **Music edit**: the two-loops-then-final-chord edit (recommended) or straight through with a tail.

Plus the standing offer: a standalone `drone-flight` skill.

## How to work (the rules this project learned the hard way)

- **Brief → read → bake.** `kin brief --for "<film>" --project <dir> --save`, then actually
  `kin skills show <id> --markdown` for every listed skill **before the first bake** (`SKILL-LATE`
  fails otherwise). Read transitions, typography and agent-tells this time too.
- **Look before you build**: stills via `bun bin/kc.ts still <entry> --comp <id> --frame N` with
  `KINEMA_GL=gpu` (about 2 s each), contact sheets, consecutive-frame strips through transitions.
- **Camera**: `droneRig` only; lay sets out as routes to fly past; audit with a `dronecheck.ts`-style
  speed/bank print. Keep bank of about 1–3°, hover at about 0.06 m/s to read, dive at about 2.3 m/s.
- **Light**: one fixed sun plus the Moon bounce; no lights that follow the camera; colour from the
  world (star map, Moon) plus the ember accent and the screens.
- **Sound**: recorded only (no synthesis); master -16 LUFS; one keystroke per typed character.
- **Owner preferences**: no Gemini; recorded free library music is fine; all 3D in Kinema's three.js;
  no haiku subagents for the film; commit footer is the project's Codebuff lines; never push.
- **Disk**: a 60 s bake is 3600 frames (about 30 min, about 8 GB). Delete `film/.kinema/cache/frames`
  after each render and superseded bake dirs, as `build.sh` runs did for v5.

## Owner's answers (2026-11-20, next session)
All six went with the recommendation:
1. Act II worlds: all four, in order: (a) chrome sculpture on a plinth, (b) monumental 3D words, (c) canyon/dune flyover, (d) amphitheatre of screens into the finale.
2. Between worlds: one continuous Moon flight, sets laid out along the route.
3. 3D text: polished metal with an ember edge light.
4. Text amount: the two Act I lines, one word per Act II world, then wordmark + tagline + CC BY credit.
5. Music: v5 build into the hit, two loop passes, cut at film 51.5 to track 111.61 (final G major), composer's ring-out.
6. Drone flight: yes, a standalone skill with the measured recipe.
Build is go.

**Built the same day:** see `docs/HANDOFF-2026-11-20-flagship-v6.md`.
