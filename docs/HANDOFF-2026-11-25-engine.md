# Handoff: v8 engine work, 2026-11-24/25 (overnight)

Branch `track/flagship-v8` (not pushed). The v8 film itself is not built here: the owner builds it in
a separate session from this engine. The plan is `docs/PLAN-V8.md`; the references are measured in
`docs/REFERENCE-V8.md`.

## What landed (in commit order)

| commit | what | verified |
| --- | --- | --- |
| 98308a8 | v7 as watched, on `track/flagship-v7` | — |
| 2e918a9, 81e2eed | **`kin preview`**: live playback with the score, draft/preview/full quality, a render bar (green = frames rendered for the current source), render in-out, hot reload, **boxed notes** (N) written through `kin requests`; a frame-cost profiler; an opt-in warm-up (`?warm=1`, unverified) | v7 plays at 54-61 fps draft; a note round-trips with box and crop |
| f154ac7 | reference analysis of the owner's two videos | contact sheets read |
| a8124c4 (E0) | brief selection from a word table: v7's brief now selects 24 skills, not 10; the skill list is never truncated; `brief-stale` when a skill moved; `kin skills report` | golden test on the v7 text |
| 7f00553 (E1) | 3D type knows its descenders: `inkBottom/inkTop`, anchor `'ink-bottom'`; bakes probe each letter's visible ink; **TYPE-INK-HIDDEN** | catches v7's buried g (71-80% vs 99-100%) |
| 8f90d92, a00945b (E8) | `kin assets search/pull/doctor` for Poly Haven, Sketchfab (token read from `~/.kinema/sketchfab-token.txt`, never printed), NASA; `public-domain` accepted | live searches: Poly Haven 3/3, NASA 3/3, Sketchfab 6/6 accepted after fixing label parsing |
| d83a202 (E4) | **HARD-CUT** and `declareCuts([{ t, reason }])` | fires exactly once on v7: 80.45 s, 6083 m |
| 35e4df9 (E2) | **audio**: music cues that crossfade, effects levelled against the score by their loudest 400 ms, role fades, pan, de-harsh, transient softening, ducking; AUDIO-JOIN, SFX-LOUD, SFX-HARSH, SFX-CHOP, SFX-PILEUP; `hear` pulse (unreliable on orchestral, says so); sound-design 2.0.0 | v7's ending sounds: 6 SFX-LOUD (11.5-19.5 LU) before, none after |
| 8547835 (E7) | **procedural neon city** (`buildCity`) + `examples/city-lab` | stills reviewed, three kept for the owner |
| c885bcd (E6) | native VFX: volume fireball, embers, shockwave, blast light + `examples/vfx-lab` | first pass: layers and interactive light work; fireball not film-grade yet |

Tests after the last full run: 903 Rust + 197 compose, all passing; clippy clean on the touched crates.

## For the owner to look at

`Downloads/kinema-review/`:
- `city-0s-topdown.png`, `city-4.5s-canyon.png`, `city-7.8s-skyline.png`: the city look test
- `blast-1.2s.png`, `blast-2.5s.png`: the native explosion, first pass
- `v7-ending-new-mix.wav`: v7's own ending sounds (cue A into cue B, the mothership, the beam, the
  debris, the Earth break, the title impact) through the new mix

The preview runs in the Terminal tab "kinema preview" (bun, so kin.exe stays rebuildable):
http://127.0.0.1:7340/ . It plays v7; v7's old bake no longer counts as rendered because the
renderer changed.

## Held for the owner's approval (not done)

- One supervised Sketchfab download, to prove `kin assets pull` end to end.
- Blender on the server: installing or downloading it, the Mantaflow and Cycles-on-P100 benchmark,
  and the VDB cache disk budget (125 GB free).
- New npm dependencies: three-gpu-pathtracer (Tier 2 path tracing), pmndrs/postprocessing.
- Large asset downloads: JangaFX CC0 VDBs, NASA 21600 px Earth.

## Not done yet (next engine work, in this order)

1. E6 look-development: domain-warped billows for `fireball`, a peak exposure that does not clip,
   VFX-LAYERS and VFX-NOLIGHT checks; then the Blender bridge (needs approval).
2. E3 curve craft: `kin curve graph` (speed graphs from the motion manifest), MOVE-RUSHED and
   MOVE-DRAGGING measured against the references, the EASE-FLAT fix that shapes per move.
3. E5 feature showcases (timeline3d, curveGraph3d, passStack, frustum, waveTerrain, checkScan) and
   the stricter STORY-PROOF.
4. ER render tiers (path tracing), after the dependency approval.
5. Preview leftovers: proxies, guides, overlays, PREVIEW-DRIFT, bake reuse of preview frames, note
   accept/reopen, `kin preview still/sheet`, verifying the warm-up.
6. Reference analyser: fragmented MP4 and DASH m4a decode, letterbox crop, reference audio.

## Things learned

- The bake digest covers compose's own source, so any renderer change invalidates every cached frame.
- Agents only read and research now (owner, 2026-11-25); all building happens in the main session.
- Long test runs go to the background with a note; foreground runs are capped at about 3 minutes.
- Procedural windows must be filtered (fwidth) or they sparkle; city blocks sit between street axes.
- Effects levelled to fixed targets are too loud over quiet music: level them against the score.

## Approved and done on 2026-11-25 (morning)

- Sketchfab pull proven: `sketchfab-f4bfa996...` "Spaceship EAV 2 Crab" (CC BY 4.0, 75k tris) in
  `target/asset-pull-test`; no token in any output.
- npm: three-gpu-pathtracer 0.0.23, three-mesh-bvh 0.9.1, xatlas-web 0.1.0, postprocessing 6.39.6;
  `examples/pt-lab` path traces at about 0.37 s per sample at 1080p on the 4060.
- Blender 5.2.3 on the server (already installed): both P100s visible to CUDA and OptiX;
  Mantaflow res 128 = 0.36 s per frame, res 256 = 4.0 s per frame; 1080p Cycles 128 spp + OIDN
  about 13 s per frame on 2x P100. Script `tools/blender/vfx_bench.py`.
- Assets: NASA Blue Marble August 2004, 21600x10800, in `assets/library/earth/` (git-ignored, with
  `.source.json`); JangaFX "Aerial Explosion" (CC0, 120 VDB frames, 13 GB) on the server at
  `~/blender_work/assets/vdb/AerialExplosion/AerialExplosionVDB/`, with `AerialExplosion.source.json`.
  The owner downloaded the zip by hand because MediaFire puts a bot check in front of it.


## Handing off to another agent (2026-11-25, owner's usage nearly out)

The owner is handing engine upgrades to a different agent while the main agent's usage resets.
**Start from `docs/UPGRADE-PLAN.md`**: hard rules, current state, and Workstreams A-J (finish and
verify, finishing compositor, assets, motion systems, VFX, cloth, path tracer, curves and
showcases, sound, figures, world building K). The v8 film is NOT to be made by that agent. Supporting plans:
PLAN-MOTION-SYSTEMS.md, PLAN-ASSET-QUALITY.md, PLAN-PRO-TOOLS.md, PLAN-V8.md.
Last state: 539f173 (render tiers, PathCanvas, path-traced city, remote Blender bridge, asset
lineup). Unverified: the Blender far-clip fix (task A2), preview warm-up (A3).

## Upgrades, Claude, 2026-11-25 evening (owner: "get to the upgrades, only stop when you need me, no video production")

Built in master-order (docs/UPGRADE-PLAN.md), all on track/flagship-v8, nothing pushed:

| Item | Commit | Evidence |
| --- | --- | --- |
| A1 oversized textures (`useTexture`, 16384 cap, colour vs data maps) | 52a084a | `Downloads/kinema-review/a1-earth21600-closeup.png` from the 21600 px map |
| A4 PREVIEW-DRIFT (`tools/preview-drift.ts`) | f599165 | lineup frames 0/7/12: difference 0 |
| R1-R3 extensions (`src/ext`, `kin ext ...`), Q1/Q4 learning (`kin learn ...`) | 1ef59c7 | kinema.twist sample verified (tests, licence scan, skill vet, determinism) |
| A3 preview warm-up on by default | 0078dea | v7 warms in 7 s; frames 0-600 worst 11.6 ms (budget 16.7) |
| B core: shared `finish.ts` (both tiers), TimeRemap, beat helpers, `--aovs` passes, finishing skill | 90007e4 | `b-finish-before`, `b-finish-after2`, `b-aovs/aov-sheet.png` |
| B3 light wrap | 17bd16d | `b-lightwrap-before-after.png` |
| S1 physical camera | d716616 | unit tests |

A2 (Blender far clip): **verified visible** (`a2-blender-explosion/frame-0045.png`) but the look is wrong (white speckle) and one
1080p/128 spp frame took 2133 s on 2x P100. Added spec speed controls (`volume_step_rate`, `volume_max_steps`,
`volume_bounces`, `denoise`, `resolution_percent`); low-res tests at blackbody 0.02/0.2/1.0 were running.

Held for the owner (needs approval): rustybuzz or harfbuzzjs for A5 Devanagari shaping (new dependency); Camera Shakify
CC0 shake data download (P3).
Not done yet in step 4: S9 froxel fog, S11 shadows; P10 print-stock curves beyond the filmic curve.

### Continued (same evening)

| Item | Commit | Evidence (Downloads/kinema-review) |
| --- | --- | --- |
| L5 review tools in the preview: S scopes (waveform, vectorscope, histogram, false colour), G grab reference, C compare wipe | 0c0ae5c | `l5-scopes/sheet.png` |
| `kc turntable <model>` (studio + night) | 8022b5b | `l5-turntable-striker/sheet.png` |
| C2 procedural wear (crease-distance edges, curvature, BVH AO, grime, panel tone); fix: audio pass now uses render props | e93e43a | `c2-wear-ships.png` |
| City: C5 set dressing, S16 interior-mapped windows, S17 wet streets | 4f26295 | `c5-city-dressed/sheet.png` |
| C4 greebles | dd80f91 | `c4-greebles-wear.png` |
| C3 decals, L1.5 nav lights | 66ca7c8 | `l1-hero-treatment.png` (lineup `--props '{"hero":true}'`) |

A2 explosion look: the white speckle is saturated emission. Neither blackbody strength (0.02-200) nor removing the
sun changes it, so the temperature-to-Kelvin mapping or the flames grid's range is wrong. Grids are
density/flames/temperature. Needs the grid value ranges (E5 work). Quick tests: `resolution_percent: 25`,
`volume_step_rate: 4`, 16 spp: about 38 s per frame.
