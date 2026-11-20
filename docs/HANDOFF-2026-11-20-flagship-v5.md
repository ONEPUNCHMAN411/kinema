# Handoff: Kinema launch film v5 (2026-11-20)

The user rejected v1–v4 outright ("the audio was bad, practically everything was bad… nothing felt
smooth, no seamless transition, no good 3D") and asked for the best possible launch video, built by
the main session with no haiku agents, planned with them first (`docs/PLAN-V5.md`). Decisions: 30 s,
for AI/agent builders, cinematic hybrid music, every shot rendered by Kinema (three.js), recorded
library audio only — Gemini was dropped entirely. The user then went to sleep and asked for the work
to be finished without stopping, so the phase gates in the plan were taken by this session; every
choice that would have gone to the user is recorded below with its evidence.

Branch `track/flagship-v5` (off `track/flagship-v4`, which is itself unmerged); committed there, not
merged to `main`, not pushed. Rebuild with `./packages/compose/examples/flagship-v5/build.sh` (needs
`target/release/kin`, Bun, Python with numpy/scipy/soundfile, and the six pinned audio files in
`examples/flagship-v5/assets/audio/`, which are git-ignored — re-pull them with
`kin assets audio pull` from the searches named below, or restore them from the session scratchpad).

## What it is

**One continuous take — no cuts, no transition presets.** Every change of idea is a camera move or an
object changing state in one world, so there is no join to spot.

| time | beat | what moves |
|---|---|---|
| 0–3.1 s | an agent types `make a 30-second launch film for kinema` into a glass bar in the dark | the camera pushes in; one keystroke sound per character |
| 3.1–10.4 s | the bar becomes the film's document: seven smoked-glass cards fan out, ember ops fly into them; "A film is a document." | cards settle on the corpus settle curve; the camera arcs back |
| 10.4–16.5 s | op 052 (`set-key camera.pos`) is pulled out of the deck; "Every frame, checked." — a kinked curve is scanned (`CAMERA-LINEAR · 3 kinks`) and smoothed into the bell (`kin check · 0 errors`) | the camera settles square to the card |
| 16.5–23.3 s | the cards turn into screens playing the films the document makes (a product turntable, kinetic type, a dune flyover); a curved wall of 32 screens rises row by row with the music | the camera rises and pulls back |
| 23.3–24.0 s | the music's breath: the light leans back | the camera winds up |
| 24.0–24.8 s | the swell: every screen and card converges | the camera lunges |
| 24.8 s | the hit: `kinema`, an ember ring, an ember rule | settle |
| 26.5 s → | "The video engine your agent can drive." / "This film was made by an agent, with Kinema." | drift to rest, fade |

The end card is literally true: this session (an agent) made the film with Kinema.

## How it is built

| piece | path |
|---|---|
| the film camera: GPU-accumulated AA, 180° motion blur, real lens DOF; bloom, ACES, vignette, grain | `packages/compose/examples/flagship-v5/cine.tsx` |
| the film: world, camera path, five movements, three mini films | `packages/compose/examples/flagship-v5/film.tsx` |
| the look: palette, corpus curves, time-knotted Catmull-Rom camera, type as textures | `packages/compose/examples/flagship-v5/look.ts` |
| the clock, fitted to the music's bars | `packages/compose/examples/flagship-v5/timeline.ts` |
| fonts (Inter, JetBrains Mono; OFL) | `packages/compose/examples/flagship-v5/fonts.ts` |
| the score: music edit, effect placement, levelling | `packages/compose/examples/flagship-v5/score.py` |
| music candidate scan (loudness, tempo, build-to-hit window) | `packages/compose/examples/flagship-v5/music_scan.py` |
| camera motion audit (speed and acceleration over the film) | `packages/compose/examples/flagship-v5/camcheck.ts` |
| renderer probe | `packages/compose/examples/flagship-v5/probe.tsx` |
| fetch fonts and HDRIs | `packages/compose/examples/flagship-v5/fetch_assets.sh` |
| one-command build | `packages/compose/examples/flagship-v5/build.sh` |

### Why a new renderer component

`<ThreeCanvas>` accumulates sub-frames by reading 8-bit pixels back to JavaScript and has no
anti-aliasing or post. `<CineCanvas>` keeps the same contract (a pure function of the frame) but
accumulates N jittered samples in half-float on the GPU — each sample is offset in time inside a 180°
shutter, moved across the lens disc aimed at the focus point, and sub-pixel jittered (Halton 2,3) —
then runs a dual-filter bloom pyramid, ACES fitted tone mapping, vignette, a whisper of chromatic
aberration and a frame-seeded grain. A 1080p frame at 20 samples renders in about 1–2 s on the
laptop's RTX 4060 (ANGLE D3D11).

### Smoothness, measured

The camera is a time-knotted (Barry–Goldman) Catmull-Rom through 14 keys, so velocity is continuous
through every key. `bun examples/flagship-v5/camcheck.ts` samples it at 240 Hz: speed rises and
falls on smooth curves (peak 2.18 m/s in the lunge into the hit), with no spikes; peak acceleration
3.35 m/s² at 24.03 s (the start of the lunge). Two deliberate low points: the check (0.19 m/s, the
camera nearly at rest on the card) and the breath (the camera eases back and turns around before the
lunge). Every element move is a corpus curve (bell, settle, ease-out); nothing is linear.

## The music: chosen by measurement

83 licence-clean candidates came back from 14 Openverse searches (`kin assets audio search`); 14 were
pulled and scanned by `music_scan.py` for a 30 s window that climbs into a hit.

**"Arctic Orchestral Cue" by graham_makes (CC BY 3.0, freesound)** won on shape:

- a slow build from -36 dB to about -28 dB, a **breath** at 26.6–27.35 s (-41 to -46 dB), a swell,
  and the downbeat **hit at 28.13 s** (+20 dB);
- 143.75 BPM; the film's hit is pinned at 24.8 s and every change of idea lands on a bar counted back
  from it (`timeline.ts`).

A pitch-class check ruled out the obvious edit: the build and the hit are **G minor** (the hit is 98 %
G) but the track's own ending is **E major**, so splicing the ending onto the hit would clash. The
film instead plays the hit's bar dry, then rings it out through a reverb tail made by convolving the
recorded hit with a decaying, darkening stereo impulse (5 s RT60) — the film ends in the key it hits in.
A mix ride (-7 dB at the top to unity by the breath) makes the cue's gentle build read.

Effects, all recorded (no synthesis), each levelled against the music measured around it:

| sound | source | licence | where |
|---|---|---|---|
| keystrokes | "Mechanical keyboard typing (slow, individual keys)" — mccreery | CC0 | 14 strokes cut from the take, one per character |
| air whoosh | "Swosh swoosh whoosh air sound" — qubodup | CC0 | the cards fan out; the cards become screens |
| click | "Soft UI Button Click" — Jummit | CC0 | `0 errors` |
| deep whoosh | "Deep Whoosh #1" — Kinoton | CC0 | fills the breath, peaks 0.12 s before the hit |
| impact | "Cinematic impact" — Wax_vibe | CC0 | under the hit, 5 dB below the music |

`kin audio pick` graded each role: the whoosh and click pass every check; no impact candidate passed
all checks (cinematic booms have slow attacks), and the highest-ranked was used.

Mastered by `kin audio master --in`: **-14.26 LUFS integrated, -1.23 dBTP true peak, 0 clipped
samples, LRA 10.9 LU** (`kin audio hear`). The loudness curve (0.25 s RMS): about -25 dB under the
typing, climbing to -18 by 20 s, -33 in the breath, -11 on the hit, then the ring-out to silence.

The audio cannot be judged by this session — it cannot hear. Everything above is measured; whether it
*sounds* right is the user's call.

## Results

**`target/film-v5/kinema-launch-v5.mp4`** — 30.0 s, 1920×1080, 60 fps, 1800 frames, H.264 + AAC
(Media Foundation, hardware), 48,029,245 bytes. A copy is at `Downloads/kinema-launch-v5.mp4`.

- One-command build (`build.sh`): **1091 s** end to end — bake ~15 min (≈0.5 s a frame at 20
  samples on the RTX 4060 laptop, `KINEMA_GL=gpu`), render 170 s.
- **`kin check --comp main`: ok, 0 errors, 4 warnings** — all four `SKILL-SIGNOFF` (rubric/manual
  items of the brief that nobody has signed; they are statements about the work and are left for the
  user). `kin brief --check`: digest matches, no drift.
- **`kin credits`: release_ok true, end_slate_required true** — the score is CC BY 3.0, so the end
  slate carries `Music: "Arctic Orchestral Cue" by graham_makes, CC BY 3.0`; every effect is CC0.
- Audio (mastered file, summed into the mp4 as authored, 0 samples over full scale): **-14.26 LUFS,
  -1.23 dBTP, LRA 10.9 LU**.
- Motion on the encoded film (`kin events --fps-sample 30`): **no cut-like spikes anywhere**; the
  largest frame change is the hit's flash at 24.9 s; the only still span over 0.4 s is the end card
  at rest (27.1–27.5 s). Mean energy per 2 s window: 0.005 · 0.008 · 0.005 · 0.004 · 0.005 · 0.009 ·
  0.010 · 0.007 · **0.022** (the rise) · 0.010 · 0.010 · 0.008 · **0.039** (the hit) · 0.005 · 0.005.
- Tests: `cargo test --release --no-fail-fast` 873 passed, 0 failed (no Rust changed in this pass);
  `bun test` 166 pass, 0 fail; `bunx tsc --noEmit` clean; `kc lint` on the v5 sources clean.

Caveat on the check: the film's type is drawn into textures inside the 3D scene, so the text
manifest is empty and the `LAYOUT-*` detectors have nothing to measure. Their silence is not
evidence; framing was checked by eye on contact sheets (every title inside the frame, the check card
square to the lens, the end slate inside the safe area).

### Review passes that changed the film

Each was a contact sheet or a consecutive-frame strip, read before the next render:

1. Prompt cropped by the frame → camera pulled back, prompt set at 80 px.
2. Blue rim-light pool on the floor → the rim became a directional light; floor darkened.
3. The 8.7 s frame was entirely out of focus → focus is the distance to the aim, so every aim key is
   now on a subject.
4. Approaching the check card the camera grazed the deck (the deck recedes along the cards' normals)
   → the checked op is **pulled out of the deck** toward the camera, inspected, and slid back in as
   it becomes a screen — a better story than flying through the deck.
5. White type washed out on bright frosted glass → smoked glass (4.5:1 for the ink).
6. The type screens rendered black (the canvas was cleared to transparent) → canvases take a fill.
7. A camera key removed for smoothness let the aim bow off the card → an exact midpoint key; the
   240 Hz audit confirms a single smooth push (0.85 → 0.19 → 0.66 m/s).
8. The check title lingered under the first screen; the end credits arrived too late to read → both
   retimed.

## Revision 2 (same day, after the user watched it)

The user's notes: sound good but slightly loud; camera and keyframes could be smoother; typing at
the start too slow; some keyframes should be closer together; "just black and white". A first colour
pass (navy cyclorama, cyan rim, split tone) was rejected — "the lighting from the colours is off and
the world is weird" — and the user asked for a space world from a free source. What changed:

- **Space world** (`space.ts`, all NASA, public domain): the sky is the **Deep Star Maps 2020**
  (svs.gsfc.nasa.gov/4851, 4k galactic EXR), drawn by a direction-sampling shader with the galactic
  core turned onto the camera's main look and the Milky Way rolled onto a diagonal; the horizon is
  the **Moon** (CGI Moon Kit LRO colour map, svs.gsfc.nasa.gov/4720) as a 520 m sphere below the
  action. The floor, fog and cyclorama are gone.
- **Motivated light**: one fixed sun (directional, raking from the upper left, 4096² shadows) and a
  hemisphere bounce (grey-warm from the Moon, deep blue from space), plus a faint cool rim. Lights no
  longer follow the camera, so every card takes the same light from the same side for the whole take.
- **Sharp stars under real depth of field**: `<CineCanvas>` gained an `onSample` hook; the film uses
  it to undo each lens sample's tilt for the sky only, so stars stay points (no rings of 20 dots) while
  the foreground keeps its defocus.
- **Smoother camera**: the key spline is now sampled at 240 Hz and Gaussian-smoothed (σ 0.55 s, 0.32 s
  around the hit), point-reflected at the ends — a damped rig. The speed profile is one smooth curve
  per move; no acceleration steps at keys.
- **Smoother, tighter elements**: overshoot easings replaced by a no-overshoot glide
  (`cubic-bezier(0.22, 0.61, 0.36, 1)`); card stagger 0.16 → 0.09 s, op sparks 0.19 → 0.11 s, wall rows
  1.05 → 0.62 s, wall columns 0.11 → 0.07 s.
- **Faster typing**: 39 characters in 1.35 s (~29 per second), keystrokes shortened to 55 ms and 2 dB
  lower.
- **Colour** now comes from the world (the Milky Way's warm core, the sun, the Moon) plus the screens'
  three colourways (indigo type, copper dunes, blue product) and the ember accent; a light split tone
  (0.5) and saturation 1.05 in the grade.
- **Quieter**: mastered at **-16 LUFS** instead of -14.

## Revision 3: the lessons, moved into the pipeline and the skills

The owner asked for what went wrong to be fixed in the pipeline and the skill files, and whether the
skills were used. **They mostly were not.** No skill body was read (`kin skills show`) before v5 was
designed; the brief was saved after the first bake only to clear `SKILL-BRIEF`; and three of the
owner's notes were already rules in unread skills (`colour-system`: pure black ground and white
text; `motion-curves`: overshoot only on hits; `kinetic-type`: a title's entrance inside 1.2 s).
What changed, so the next film cannot repeat it:

| lesson | pipeline change | skill change |
|---|---|---|
| a keyed camera spline "hits" each key | `<CineCanvas>` (now `@kinema/compose/three`) reports its pose each frame; the motion manifest gains a `camera` track; **`CAMERA-JERK`** (error) flags a jerk spike ≥ 5× its surrounding second and ≥ 2 units/s³ — calibrated on this film: the raw spline is caught at its keys, the accepted damped rig passes (`tests/camera_checks.rs`, fixtures from `camfixture.ts`) | `camera-language` 1.1.0: key for shape, damp for motion (`dampedTrack`); anti-pattern; assert `CAMERA-JERK` |
| the damped rig was ad hoc film code | `dampedTrack` in `@kinema/compose/three`, unit-tested (jerk at a key drops to the analytic 1/(σ√2π)) | — |
| lights that followed the camera looked "off" | — | `camera-language`: light belongs to the world; anti-pattern |
| overshoot on every landing; staggers too wide | — | `motion-curves` 1.1.0: groups land on the bell or flat start; 0.07-0.10 s stagger, group inside 0.8 s |
| typing too slow | — | `kinetic-type` 1.1.0: 25-30 characters a second |
| black void read as "black and white"; tinted light rigs read as "off"; studio floor read as "weird" | — | `colour-system` 1.1.0 and `3d-asset-craft` 1.1.0: colour and place from a real, licensed environment (NASA, Poly Haven) and its own light |
| -14 LUFS slightly loud | `kin audio master` defaults to **-16 LUFS** (`--lufs -14` still available) | `sound-design` 1.1.0 |
| layout checks silent on type drawn in 3D | **`LAYOUT-BLIND`** (warn): an empty text manifest is reported, not passed | `shot-composition` 1.1.0: check canvas type on a contact sheet, sign `rubric:layout` |
| brief written after the bake | **`SKILL-LATE`** (error): any compose bake older than the brief; the scaffolded agent rules and `AGENTS.md` say brief → read → bake | `craft-contract` 1.1.0: read before the first frame |

Verified: `cargo test --release --no-fail-fast` 879 passed, 0 failed; `cargo clippy --all-targets
-D warnings` clean; release build; `bun test` 172 pass; `tsc` clean. On the v5 project the new build
reports `LAYOUT-BLIND` (true: its type is in textures) and `SKILL-DRIFT` ×4 (the skills it was briefed
on changed); a camera-reporting render of frames 1380-1560 wrote 61 camera samples to its manifest.
The film itself was not re-baked: its next `build.sh` run re-briefs before baking and records the
camera, which clears the drift and puts CAMERA-JERK on the real track.

## Revision 4: a drone, flying through the scenes

The owner asked for "an actual camera like in Blender that flies through the scenes like a drone".
`droneRig` (`@kinema/compose/three`, `src/three/drone.ts`, 7 tests) is that camera:

- **Path**: the eye flies a centripetal Catmull-Rom curve through waypoints; the shape is spatial only.
- **Progress**: arc length is a monotone cubic (Fritsch-Carlson) of time through each waypoint's
  arrival time, so the drone never stops dead, reverses or overshoots — it only speeds up and slows.
- **Gimbal**: where it looks is keyed separately (points of interest at times).
- **Bank**: the airframe rolls into turns, relative to its direction of travel, 3.5°/(m/s²) up to 5°.
- **Damping**: the whole pose through `dampedTrack` (σ 0.45 s, 0.28 s around the hit).

The set was re-laid out so it can be flown: the document is now a **corridor** — seven cards side by
side down the right of a flight line, facing it — and the screens are an **amphitheatre** at its end
with the wordmark at its centre. The flight: glide in on the prompt (0.5 m/s), fly down the corridor
past the cards in a soft S (to 1.4 m/s, ~1° of bank), ease into a hover in front of the pulled-out
op for the check (0.06 m/s), climb out swinging left then right (±3° of bank) to reveal the
amphitheatre, hold for the breath, dive into the wordmark on the hit (2.3 m/s), settle.
`bun examples/flagship-v5/dronecheck.ts` prints the profile; the flight is the third CAMERA-JERK
calibration fixture and passes. `camera-language` 1.2.0 carries the rule: fly a drone through a set
laid out as a route, rather than keying eye and aim through a set that cannot be flown.

The first drone build failed `PALETTE` (two saturated families, hue 269 and hue 28). Desaturating the
screens changed nothing — the evidence was identical — because the cause was the star field: in the
drone's framing the Milky Way fills the sampled frames, and a few coloured star pixels (50 of 2.07
million in frame 900) were being counted as hue families. Two fixes: the sky shader sits a touch
under the photograph's saturation (×0.78), and `PALETTE` now needs saturated pixels to cover at least
0.2 % of the frame (`MIN_SATURATED_SHARE`) before it counts families — a few stars or a lens fringe
are a detail, not a palette (tested both ways). Final build: `kin check` 0 errors, 5 warnings
(LAYOUT-BLIND, 4 SKILL-SIGNOFF); 601 camera samples in the manifest and no CAMERA-JERK; -16.07 LUFS;
credits release_ok; no cut-like spikes or still spans on the encoded film. 880 Rust tests and 179
compose tests pass, clippy and tsc clean.

## Not done, and known limits

- **Nobody has watched it at speed with ears.** Stills, strips, a camera audit and audio measurements
  are not a viewing.
- **The music is free library music.** It was the best build-to-hit shape among the candidates the
  anonymous Openverse quota reached; a licensed trailer cue would very likely be better.
- **The ring-out is processing of the recorded hit**, not a recorded ending.
- **Three.js is real-time rendering.** Glass, metal and HDRI reflections are convincing in stills;
  there are no ray-traced reflections or GI.
- **The mini films on the screens are simple** (a turntable, kinetic type, a dune flyover).
