# Handoff: flagship v7 (90 s), built (2026-11-20)

**Start here.** v7 is the 1:30 cut the owner asked for after v6: the same drone flight, plus normal
2D motion graphics joined by seamless camera moves, plus a 3D world built from free assets: an alien
mothership attacks Earth, Earth explodes, the debris comes at the camera, and the film cuts to the 3D
title. Owner's answers: 2-3 Kinema-native 2D pieces; alien ship attacks Earth; Earth explodes into a
million pieces toward the camera, cutting to the 3D title; a second recorded cue; free 3D assets, not
hand-modelled ("unless super simple"); plan first, then "make it" (the four open plan questions went
with the recommendation: cue picked by measurement, the most detailed free ship, cue A's final chord on
the title, the 2D pieces at the check card, the amphitheatre screen and the end slate).

## Where things are

| what | where |
| --- | --- |
| branch | `track/flagship-v7` (from v6's tip 650e6a9; not merged, not pushed) |
| v7 film | `Downloads/kinema-launch-v7.mp4` (1080p60) and `Downloads/kinema-launch-v7-phone.mp4`; also `target/film-v7/` |
| v7 source | `packages/compose/examples/flagship-v7/` (film.tsx, attack.ts, lockpanel.ts, stills.ts, moon.ts, sets.ts, timeline.ts, make_2d.py, score.py, cue_scan.py, build.sh, fetch_assets.sh, dronecheck.ts, probe_ships.tsx, tools/obj2glb.py) |
| assets (git-ignored) | `examples/flagship-v7/assets/`: v6's (hard-linked), `earth/` (fetched), `audio/` (pulled), `models/` (downloaded + converted), `2d/` (rendered by build.sh) |
| rebuild | `./packages/compose/examples/flagship-v7/build.sh` |

## The film

| film s | what | 2D/3D | music |
| --- | --- | --- | --- |
| 0-12.95 | v6's Act I: the prompt (now "90-second"), the cards, "A film is a document." | 3D | cue A build |
| 12.95-16.15 | **2D piece 1 "check"**: the drone flies into the check card; the kinked curve is scanned smooth, the checks tick in, "kin check · 0 errors" | plane lock | |
| 16.15-24.8 | the cards become screens, the climb, the breath | 3D | |
| 24.8-44.7 | the hit, the dive, the four Moon worlds (v6) | 3D | cue A loops |
| 44.7-51.4 | into the amphitheatre (now 7 m closer to the canyon) | 3D | cue B enters (C major to C minor) |
| 51.4-55.4 | **2D piece 2 "make"**: Kinema making a film (ops land, a stage assembles), then "Signal: unknown object approaching" | plane lock | |
| 55.4-67 | every screen shows the alert; liftoff; Earthrise over the lunar horizon; the mothership slides over the camera; fighters stream past | 3D | cue B quiet build |
| 67-71.16 | the mothership charges (cue B's breath) | 3D | |
| 71.16 | the beam strikes Earth as the battle enters; cracks spread | 3D | cue B track 62.145 |
| 75.0 | Earth breaks: flash, shockwave, 180 chunks, 2600 fragments | 3D | track 65.985 |
| 75-80.45 | the debris rushes the lens; a piece of Africa's coast fills the frame | 3D | |
| 80.45 | cut, on cue B's beat, to the 3D "kinema" with cue A's final G major | 3D | cue A's ending |
| 81.95-90 | tagline and credits as native 2D type over the title | 2D over 3D | ring-out |

## How the 2D joins are seamless (plane lock)

The camera flies square at a panel until it exactly fills the frame and rests there; the panel shows
the 2D comp's first frame through `lockpanel.ts`, a shader that applies the inverse of CineCanvas's
exposure + ACES fit, while `post()` turns the grade's optional parts off on the lock. The main comp
places the 2D comp on exactly those frames. Measured: lock 1 frame vs `check_in.png` 0.08 mean
absolute difference (of 255), lock 2 in 0.02, lock 2 out 0.2.

## Assets (all recorded with `kin asset add` in build.sh)

- Earth: NASA Blue Marble NG topography+bathymetry Aug 2004, Blue Marble cloud composite (2048 only),
  Black Marble 2016 (cropped from its caption band, warm lights extracted): public domain.
- Ships: Quaternius "Ultimate Spaceships" (OpenGameArt, CC0): Pancake (mothership, 180 m), Omen and
  Bob (fighters), chosen on a lineup still in the film's light for one bronze livery (ember palette);
  OBJ+MTL converted to GLB by Blender headless (`tools/obj2glb.py`). The cartoon "Ultimate Space Kit"
  and two stylised explosion sprite packs were rejected as style drift.
- Music: cue B "Epic Orchestral Battle/Film Score" by Leonard.B.Blaesing (CC BY 4.0), chosen by
  `cue_scan.py` from 9 pulled candidates for a quiet build, a breath and a hit 31 s in.
- Effects: alert, rumble, mothership pass (MeijstroAudio, CC BY 4.0), fighter flybys, laser charge,
  energy blast, beam, debris rumble, two explosions (CC0 unless noted).
- Built by hand (simple): atmosphere rim, cracks, beam, flash, shockwave, the Voronoi split of Earth.

## Pipeline added

- Fonts: Inter 400/600 and JetBrains Mono 400/500 are bundled in the native engine (static instances),
  so 2D and 3D type share two families. Typography skill text updated (seven families, fourteen faces).
- Licences: `public-domain` (NASA and similar) in the licence table.
- CAMERA-JERK knows a cut: a camera teleport (>50 m and >25x the median step) splits the track.
- Skills: transitions 1.1.0 (plane lock), sound-design 1.2.0 (level by the loudest 0.5 s),
  drone-flight 1.1.0 (no keys 1 ms apart; a cut gets its own camera; the v7 launch profile).

## Open for the owner

- Watch it. Nothing has been seen in motion or heard by a person.
- Cue B was chosen by measurement only; previews of the other candidates are in `target/film-v7/audio-cand`.
- The flash at 75.0 is a brief pale disc; the Earth explosion is stylised (Voronoi chunks), not simulated.
