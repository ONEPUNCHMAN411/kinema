# Teardown batch 2: which rows are worth turning into skills (2026-11-26)

Source: the owner's DeepSeek catalogue, `Downloads/kinema-teardown/catalogue/rows.json` (60 rows;
33 already imported as `video-teardown-1.json`). This reviews the **27 new rows** from 14 more videos.
All 27 are marked unique and 26 "ready" by DeepSeek. Each row has 3 steps with timestamps and a
parameter list read from frames; spot checks (three-point ratio, warm key, halation, SFX stagger) are
grounded in named frame files. Rows are evidence, not skills yet: they have no anti-patterns,
asserts or examples, so each pick still needs writing up as a skill.

Verdicts: **TAKE** (write a skill), **MERGE** (fold into another skill), **HOLD** (needs more
evidence), **SKIP** (does not transfer to Kinema).

## Lighting (12 rows, Blender)

| Row | Verdict | Why / Kinema mapping |
| --- | --- | --- |
| three-point-power-ratio | TAKE | World at 0, key 20.7 W soft (3.91 m, 180°), kicker 0.70x key (1.43:1) at 14.3° spread. Ratios transfer to Cycles (bridge) and three.js area lights |
| spot-warm-ratio-4320k | MERGE into a "key light" skill with the row above | Beam shape first, then colour (6500 K → 4320 K), then power in multiplicative steps (10 → 329 W, +5 stops), exposure held at 0 |
| area-light-power-ramp | MERGE (same skill) | Power in stops, not linear nudges |
| world-strength-fill-staging | MERGE (same skill) | Fill from the world's strength against the key |
| strip-softbox-area-light-gobo | TAKE (with a tooling note) | Strip softboxes (rectangular area lights) and gobos; gobos need light cookies, which Kinema lacks |
| ies-spot-profile-emission | TAKE (with a tooling note) | Practical fixtures with IES profiles; Cycles has IES, the three.js tiers do not. Good for city and interiors |
| filmic-exposure-world-swap | MERGE into the key-light skill | Exposure discipline under a filmic view; Kinema uses ACES/AgX/filmic tone curves |
| eevee-raytrace-hard-sun, glass-thickness-light-bleed, hdri-world-sun-threshold, eevee-render-samples-64-to-600 | SKIP | EEVEE-only settings; Kinema renders with three.js and Cycles, not EEVEE |
| volume-bounds-not-density | HOLD | DeepSeek marked it needs-more-frames; the idea (tight volume bounds, not more density) is useful for fog |

## Sound (5 rows)

| Row | Verdict | Why / Kinema mapping |
| --- | --- | --- |
| impact-layer-stack-bitwig | TAKE | Jobs per layer (sub, body, transient, tail) for an impact; maps to cue sheets with roles and the sub layer (I12) |
| sfx-layer-offset-transient | MERGE into the impact skill, then HOLD the numbers | Stagger layer starts so transients do not pile up; the exact offsets were not readable at 480p. Measure them from the audio (onsets) before writing numbers |
| logic-layer-stack-post-fader-sends | MERGE into the impact skill | Layers into one post-fader reverb send; Kinema's mixer has a room send per cue |
| eq-carve-then-verb-logic | TAKE | Carve with EQ before the reverb so the tail does not muddy; maps to `peaking_eq`, `band_share` |
| phaseplant-lanes-side-harmonics | SKIP | Synthesis in a paid synth; the owner rated synthesised sound as AI-made, and Kinema uses recorded library sounds |

## Film emulation and grading (7 rows, Resolve + a free film-emulation tool)

| Row | Verdict | Why / Kinema mapping |
| --- | --- | --- |
| halation-scatter-balance-spectrum | TAKE | Keep halation radius and warm tint, pull scatter amount down (1.0 → 0.166) until highlights stop clipping on the waveform. Calibrates `finish.ts` halation (0.05-0.2) |
| grain-amount-vs-size-spectrum | MERGE into a "film finish" skill with the row above | Amount and size are separate decisions; `finish.ts` has both |
| print-sim-rolloff-knee | MERGE (same skill), tooling note | A print-style highlight knee; `finish.ts` has preset curves but no knee control |
| vignette-stops-not-slider, vignette-softness-shoulder, vignette-anamorphic-ratio-scope | MERGE into one "vignette in stops" skill, tooling note | Edge darkening in stops, softness and an anamorphic ratio; `finish.ts` vignette is a single amount with a fixed round falloff |
| fisheye-distortion-focal-length | MERGE into the warp tooling (already listed P1) | Needs the warp pass |

## Keyframe easing (3 rows)

| Row | Verdict | Why / Kinema mapping |
| --- | --- | --- |
| bezier-handles-asymmetric-ease | TAKE | Asymmetric handles (slow out, fast in); maps directly to Kinema tracks' bezier handles and `kc curves` |
| keyframe-velocity-influence-speed, speed-graph-reads-px-per-sec | MERGE with the row above and the imported `camera-speed-hump` | Influence % and speed in px/s as the numbers to set; overlaps the existing keyframes skill, so keep only what is new |

## Result

Of the 27 rows: write **9 skills** (merging 21 rows into them), **hold 1**, **skip 5**.

1. key-light-ratios (three-point, warm key, power in stops, world fill, filmic exposure)
2. strip-softbox-and-gobo
3. practical-fixtures-ies
4. impact-layer-jobs (layer stack, staggered starts once measured, shared send)
5. eq-before-reverb
6. film-finish-halation-grain (halation, grain, print knee)
7. vignette-in-stops
8. asymmetric-ease (with velocity influence and speed numbers)
9. (warp-dependent) lens-fisheye: written once the warp pass exists

## New tooling these need (add to `docs/SKILLS-VIDEO-TOOLING.md` priorities)

- **Light cookies (gobos)** for area and spot lights in three.js and the Blender bridge (P2).
- **IES profiles** in the raster tier (three.js has no IES for WebGL), or route those shots to Cycles (P2).
- **Finishing stage:** vignette in stops with softness and an anamorphic ratio; a tone-curve knee
  control; halation scatter radius separate from amount (P2).
- **Audio:** onset measurement per layer to set stagger offsets in milliseconds (P3; `kin audio hear`
  has onsets, so this is mostly a report).
- **Warp pass** (already P1) for the fisheye row.
