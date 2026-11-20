# Handoff: flagship v6 (60 s), built (2026-11-20)

**Start here.** v6 is the 60 s launch film the owner asked for after v5: the same flow, longer, with
real 3D type. The plan and the owner's six answers are in `docs/HANDOFF-2026-11-20-v6-plan.md`
(all six went with the recommendation). This file is what was built, what was measured, and what is
left for the owner to judge.

## Where things are

| what | where |
| --- | --- |
| branch | `track/flagship-v5` (v6 is committed on top of v5; not merged, not pushed) |
| v6 film | `Downloads/kinema-launch-v6.mp4` (95 MB, 1080p60, H.264 + AAC) and `Downloads/kinema-launch-v6-phone.mp4` (47 MB, 6 Mbps, made with PyAV/libx264); also `target/film-v6/` |
| v6 Kinema project | `target/film-v6/film` (one bake kept, 9.6 GB; the 16 GB frame cache is deleted by build.sh after the render) |
| v6 source | `packages/compose/examples/flagship-v6/` (film.tsx, sets.ts, moon.ts, timeline.ts, score.py, look.ts, fonts.ts, space.ts, build.sh, fetch_assets.sh, dronecheck.ts) |
| assets (git-ignored) | `examples/flagship-v6/assets/`: v5's audio, fonts, HDRIs and space maps (hard-linked), plus `type/inter-650.json` written by `fetch_assets.sh` |
| rebuild | `./packages/compose/examples/flagship-v6/build.sh` (35 min: bake 3600 frames at 0.49 s each on the RTX 4060 laptop, render 5 min) |

## The film

| film s | what happens | music |
| --- | --- | --- |
| 0-24.8 | Act I, v5's take: the prompt types (28.9 chars/s), the bar becomes the card corridor, "A film is a document." flips up as metal type, the hover on the check ("Every frame, checked." in metal on the card), the cards become screens, the climb, the hang over the drop for the breath | the build (track 3.33-28.13) |
| 24.8 | the hit: the drone tips over the ledge and dives (12 m/s peak, the act's one burst) | the downbeat |
| 24.8-31.4 | (a) past an 11 m chrome sculpture on a plinth, "light" on the plinth as its name plate | loop pass 1 |
| 31.4-38.1 | (b) "motion" (2.2 m letters, 20 m wide) read on the approach, then through the T|I gap (0.7 m clear each side) and over the canyon's lip | |
| 38.1-44.7 | (c) down the canyon, slow to read "cut" on its floor, up over it and out | loop pass 2 |
| 44.7-51.3 | (d) into the amphitheatre: 27 screens on pylons playing the three mini films, "frame" on its floor | |
| 51.3 | the final chord: screens and "frame" converge, "kinema" lands in metal (the film's one settle), ring flash; the pylons retract | splice into track 110.94 |
| 51.3-60 | tagline, "made by an agent" credit, the CC BY music credit, over the composer's ring-out | the composer's ending |

## Pipeline added (tested)

- `packages/compose/tools/typeface.py`: a font to three.js typeface JSON. Instances a variable
  font at a weight, removes overlaps (skia-pathops), writes GPOS pair kerning as `kern`.
- `@kinema/compose/three` `extrudedText` / `layoutText` / `glyphShapes` / `useTypeface` /
  `loadTypeface`: kerned, tracked, cap-height-sized, one mesh per glyph with a baseline pivot,
  faces and sides as two material groups, creased normals. 14 tests (`test/text3d.test.ts`,
  including the converter end to end on Inter).
- Canvases skip drawing during the audio pass (`isAudioPass`): the runtime seeks every frame to
  collect `<Audio>` placements before the first capture, and a 20-sample CineCanvas drew all 3600
  frames inside one page call and timed out (120 s). Found on the first v6 bake.
- `drone-flight` skill 1.0.0 (depth.json): route layout, waypoints with arrival times, gimbal,
  bank, damping, speed against distance, the ground's bottom-edge sweep (v sin^2 theta / h), words
  sized for the lens at their reading distance, the v5 and v6 flights measured. `camera-language`
  1.3.0 points to it.
- `kin brief` reads "drone", "flight", "flythrough", "fly" as camera words (the v6 brief said
  "drone flight" and was given no camera skill).
- CAMERA-JERK fixture `v6_camera_drone.json`; the test holds the v6 flight to it.

## Measured, not heard

- Score: -16.05 LUFS integrated, sample peak -1.5 dBFS; splice envelope in `score-sheet.json`.
- Flight (dronecheck): peak speed 11.75 m/s (the dive), gimbal turns at most 32 deg/s, bank at most
  4.0 degrees. The T|I gap pass sweeps past 300 deg/s for about 0.3 s: a deliberate thrill, kept.
- Delivered file, decoded back: 3600 frames, 60.01 s, audio peak -1.12 dBFS.

## Check and tests

- `kin check`: 0 errors, 5 warnings: LAYOUT-BLIND (the 3D type is inside the canvas; framing was
  checked on contact sheets of stills and of the decoded mp4) and 4 x SKILL-SIGNOFF (the owner's).
- The first full build failed `kin check` with 3 x SKILL-GAP: the brief was saved before the project
  had its audio layers and licensed assets, so it could not know it needed sound-design, beat-sync and
  asset-legal. beat-sync and asset-legal had not been read. Fixed in the pipeline (`kin brief` now
  requires skills from its own words), the brief re-saved, every listed skill read through `kin skills
  show --project`, and the film baked again after it. The picture did not change.
- cargo test --release: 882 passed, 0 failed; clippy clean; bun test 194 pass; tsc clean.

## Decisions to know

- The Moon is v5's sphere raised 10 m, plus a terrain patch under the route that matches it
  (same UV mapping, relief fading to zero at its edges, the sphere discarded inside the patch).
- Act II's sets are hidden until 16.75 s (the check card's screen fills the frame then), so Act I
  does not show them on the ground below the corridor.
- The narrow damping is used once, at the hit; at the final chord it exposed the braking.
- Chrome and metal reflect an environment captured from the world (star map, lit Moon, sun disc).

## Open for the owner

- Watch it. Nothing here was heard or seen in motion by a person.
- SKILL-SIGNOFF items in `kin check` are the owner's.
