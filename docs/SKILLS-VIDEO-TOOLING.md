# Video-teardown skills: what Kinema needs to act on them (2026-11-26)

The owner's DeepSeek teardown of six tutorial videos produced 33 skills, now bundled as
`crates/kinema-taste/assets/skills/video-teardown-1.json` (tag `teardown`; selected only by their own
words in `selection.json`, so common words do not crowd a brief). All 33 pass `kin skills vet`.
The evidence (frame-by-frame logs with timestamps; transcripts failed with HTTP 429, so these are
frame-only) is in `Downloads/kinema-teardown/evidence/`. Spot checks matched the frames (for example
the speed-graph peak of about 330 at 11:02, output width 500 at 03:32, the export panel at 17:24).

A skill is only useful if an agent can do what it says. This file lists, per group, what Kinema
already has and what it must gain. Priorities: **P1** blocks several skills; **P2** blocks one or
two; **P3** a check that would turn a rubric into a measurement.

## 1. Transitions (11 skills, video 01)

| Skill | Kinema has | Needs |
| --- | --- | --- |
| mirror-tile-corridor, tile-zoom-punch | transitions, moves, shutter, motion blur | **P1 tile effect**: repeat a layer or canvas around itself with mirrored edges, output width/height (100-500%), animated phase on X/Y; usable on 2D layers and as a compose post pass |
| light-leak-join | finishing stage (glow, halation, grade) | **P2 light-leak generator**: seeded procedural leaks (warm gradients drifting over 6-12 frames), screen/add blend over a cut |
| match-cut-centre-lock | HARD-CUT, look-match (tone only) | **P2 subject alignment**: find the subject's centre and scale in the last frame of A and first frame of B (salient region or a picked point), then solve position/scale so they lock; **P3 MATCH-CUT-ALIGN** check of the centre offset across the cut |
| one-frame-effect-hit | HARD-CUT | **P3 ONE-FRAME** helper and check: an effect (invert, flash, glitch) that lasts exactly one frame on the cut |
| inverted-ring-portal | mattes and masks ops, MATTE-COVER | **P2 shape-matte generator**: animated ring/ellipse matte with invert and feather, centred on a tracked point |
| glass-shatter-burst | booleans (three-bvh-csg), particles | **P1 shatter**: Voronoi-fracture a plane carrying the outgoing frame into extruded shards, one radial force from an origin, spin, motion blur |
| fisheye-suck-warp | finishing stage (no warps yet) | **P1 warp pass**: barrel/pinch and one-axis stretch distortion, animated (also needed for N3 lens behaviour and the beam's heat haze) |
| rotation-half-turn-cut, shake-out-to-black, wide-lens-card-push | camera rig, recorded shake, 2.5D camera, shutter | **P3** a decay envelope option on `applyShake` (shake that dies to zero) |

## 2. Camera (6 skills, video 02)

| Skill | Kinema has | Needs |
| --- | --- | --- |
| camera-speed-hump | tracks, bezier handles, `kc curves`, preview graph panel | **P2 named feel presets (O9)**: "easy ease" = bezier handles at 33.3% influence with zero speed at the keys, plus snappy, heavy, floaty; one call per key pair |
| drawn-flight-path-guide, path-follow-fixed-offset, scene-parented-null-chain | motionPath, followPath/parentTo constraints, motion trails, removeGuides | Covered |
| wide-lens-dof-stage | physical camera, CineCanvas depth of field | Covered |
| cinemascope-camera-hold | SAFE-AREA (16:9 title-safe) | **P2 letterbox and aspect guides**: 2.39:1 matte option in the finishing stage, safe areas computed inside the letterbox, and a check that nothing important sits in the bars |

## 3. Road and car (2 skills, video 03)

| Skill | Kinema has | Needs |
| --- | --- | --- |
| array-built-road | city builder (streets), instancing | **P2 array along a path**: instance a segment along a curve with seamless UVs and lane continuity (compose), or the Blender array + curve route |
| displaced-road-surface | Blender bridge (render only) | **P1 Blender geometry ops** (section 4) or a compose noise-displaced ground plane with matching settings |

## 4. Hard-surface modelling (10 skills, video 04 and 05)

crease-and-bevel-weight, pin-modifiers-before-mirror, bridge-edge-loops-elbow, shrinkwrap-normal-blend,
edge-bevel-ring-profile, origin-to-geometry-placement, loop-extrude-rim, grid-fill-window,
face-orientation-before-bevel, mirror-clip-seam.

Kinema has `kin asset hero-ship` (a fixed recipe) but **no way for an agent to model**. Needed:

- **P1 `kin model` (Blender modelling bridge on the server)**: granular operations as JSON, each one a
  tool call the agent makes and sees the result of (no mega-recipe): select (loops, rings, by
  normal, by material), bevel (width, segments, profile, limit by weight/angle), crease and bevel
  weights, mirror (axis, clipping, merge, bisect), modifier order (pin), bridge edge loops, grid
  fill, extrude/inset, shrinkwrap + data-transfer normals, set origin, recalculate normals,
  weighted normals, apply. Each op returns a small JSON summary and, on request, a turntable still.
- **P3 mesh checks** in `kin asset check`: FACE-ORIENTATION (flipped normals), NON-MANIFOLD edges,
  MIRROR-SEAM gaps at the symmetry plane, N-GON count on curved surfaces, bevel width consistency.

## 5. Character and motion capture (4 skills, video 06)

mocap-retarget-to-rig, root-motion-off-export, action-strip-track, weight-heatmap-check.

Kinema has keyframe tracks, layers and clips for curves (O6) but no skeletons. Needed (plan J/L3):

- **P1 `kin rig` (Blender route)**: import FBX/BVH, map bones to a target rig by name, retarget,
  extract or zero root motion, bake, export GLB with named clips.
- **P1 skinned playback in compose**: glTF skins with three's animation mixer, clip sequencing and
  blending on the timeline (the action-strip idea), deterministic sampling per frame.
- **P3 checks**: FOOT-SLIDE (planted feet moving), ROOT-DOUBLE (root motion applied twice),
  WEIGHT-DEAD (vertices with no influence) from the weight heat map.

## 6. The teardown pipeline itself

DeepSeek's process worked: download, frame sheets at 1 per 6 s then 1 per 2 s in demo windows,
native-resolution panel crops, captions/whisper, an evidence log, then skills. Bring it into
Kinema so the next teardowns are routine and run **on the server** (this PC is short of disk: the
teardown folder is 2.7 GB, with 1.8 GB of video and a 508 MB ffmpeg copy):

- **P2 `kin ref teardown <url|file>`**: on the server, fetch the video, make contact sheets and panel
  crops, transcribe (whisper.cpp), and write an evidence-log skeleton; then the agent fills the
  skill JSON and `kin skills vet` checks it. Reuse `tools/sheet.py`, `crop.py`, `transcribe.py`
  ideas from `Downloads/kinema-teardown/tools/` (owner's agent's scripts; read before reusing).
- **P2** extend `kin skills vet` with a warning when a procedure names an editing product or a UI
  menu path instead of the effect and its numbers.

## Suggested order

1. Warp pass + tile effect (unblock 4 transition skills, and N3 lens behaviour, and heat haze).
2. `kin model` Blender modelling bridge (unblocks 10 skills and hero-asset work).
3. Feel presets (O9) + letterbox guides (small, used often).
4. Shatter, shape mattes, light leaks.
5. `kin rig` + skinned playback (with plan step 14, figures).
6. `kin ref teardown` on the server.

## 7. From teardown batch 2 (see docs/TEARDOWN-2-REVIEW.md)

- **P2 light cookies (gobos)** for area and spot lights (three.js tiers and the Blender bridge).
- **P2 IES profiles** in the raster tier, or route those shots to Cycles.
- **P2 finishing-stage controls:** vignette in stops with softness and anamorphic ratio; a tone-curve
  knee; halation scatter radius separate from amount.
- **P3 audio onset report per layer**, to set stagger offsets in milliseconds.

## 8. From teardown 3: "How to 3D Model Anything" (docs/teardowns/om3d-model-anything.md)

Six skills in `video-teardown-3.json` (form tiers, context first, reference blockout, radial array and boolean
cutters, low-poly chamfer detail, glossy shading check). What `kin model` needs for an agent to follow them:

- **Done 2026-11-26: silhouette render.** `kin model --render dir --silhouette side,front,top,shot`: flat
  black on white, orthographic per view (and from the shot camera), each with its pixel box, aspect, frame
  coverage and whether it touches the edge.
- **Done 2026-11-26: render from the shot camera.** `kin model --render dir --camera camera.json`: a bridge
  camera (`location`, `look_at`, `focal_mm`) or a motion-manifest key or track (`eye`, `look`, `fov`; the
  key closest to the model is used), with optional `place` (at, scale, yaw) and `resolution`.
- **P2 glossy check material**: a `--look glossy` render option (saturated red, low roughness) next to grey clay.
- **P2 array (fixed count, object or radial offset) and boolean (difference, exact) steps**.
- **P2 reference planes**: images on planes in the model scene for side and front.
- **P2 separate objects per step**, so a blockout can stay many simple parts until it is approved.
- **P3 edge and vertex slide**, and a tier tag (primary, secondary, tertiary) on each step in the report.
