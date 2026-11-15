# Kinema

Headless motion engine for AI agents. CLI `kin`, crates `kinema-*`.

There is no human UI and won't be one. Every surface is a tool call, a schema, or a
checkable result.

## Design

Code-first engines render a *projection of code*; After Effects renders a *document*.
Agents write code well but can't inspect it, and patch documents well. So Kinema keeps
one typed document, offers code frontends, and evaluates it in one deterministic pass.

- Calls are stateless: everything reconstructs from the document plus the op journal.
- Writes are CAS-versioned (`--expect-version`) so several agents can work on one project.
- Output is compact JSON, with `--fields` for projection.
- Errors are `{code, message, hint, fix_op, doc}` and `fix_op` is directly applicable.
- Every op carries a `reason`, so a critic agent can audit another agent's work.

## What it takes from where

| Source | Taken |
| --- | --- |
| RAEA (FSL, docs only) | browserless GPU frames, NV12 → hardware encode, dependency-tracked incremental bake, timeline as queryable data |
| HyperFrames (Apache-2.0) | declarative timing, seek-don't-play determinism, nested comps, typed ops + undo, the skill contract |
| Remotion | composition registry, input props, frame-pure render, chunked resumable render, parallel encode |
| After Effects | precomps, bezier easing, expressions, mattes, adjustment layers, time remap, motion blur, shape ops, text animators, Essential Properties |
| Blender | ID datablocks with linking, depsgraph, node graphs as data, modifier stack, AOV/EXR/OCIO |

The craft layer — type, colour, motion, audio and the detector suite — is what makes
output look professional rather than generated. It is also shipped as data: `kinema-taste`
carries eight MIT skill packs (27 skills) and a numeric corpus, so an agent can read the
rules, the anti-patterns and the exact values without a network round trip. The `depth`
pack is the researched second layer: agent tells, taste calibration, colour pipeline,
camera language, 3D asset craft and rights clearance. The evidence, and the boundary
between each new skill and the first layer, is in
[`docs/RESEARCH-TASTE.md`](docs/RESEARCH-TASTE.md).

```
kin skills list                                    # the 27, with tags and asserts
kin brief --for "smooth whip transition"            # the context pack an agent reads first
kin skills show motion-principles --markdown       # the full skill, renderable
kin skills vet my-pack.json                        # the gate before anything installs
kin skills add my-pack.json --project demo         # install into demo/.kinema/skills
kin corpus motion                                  # durations, easings, staggers
kin moves list --family push                       # the recipes, their ranges and rigs
kin moves show vertigo                             # one recipe, with its honest notes
kin net wait --host api.pexels.com --per-hour 160  # one shared request slot
```

Skills are typed JSON rather than prose: a trigger, a procedure, exact tables,
anti-patterns, an example and `assert` gates that name real detectors (or
`rubric:`/`manual:` where no detector exists). `skills add` refuses a pack that fails vet,
and a project pack overrides a bundled skill with the same id.

Asset collection is governed rather than hoped for. `kinema-net` keeps a token bucket per
host under `.kinema/net`, file-locked so every agent process shares one queue; `kin net wait`
reserves a slot and sleeps until it is due, `kin net cooldown` blocks the host for all of them
after a 429, and `kin net retry` honours `Retry-After` before falling back to capped
exponential backoff with full jitter. The `asset-collection` skill carries the working
budgets (80% of each provider's documented rate), the query ladder and the provenance
record.

The approved plan is kept verbatim in [`docs/PLAN-ORIGINAL.md`](docs/PLAN-ORIGINAL.md);
[`docs/PLAN.md`](docs/PLAN.md) expands it and records what is built against it.

## Status: P0 to P2 built, most of P4, part of P5

Built:

- `kinema-time` — rational frame rate, 90 kHz tick timeline, timecode.
- `kinema-expr` — the expression language: no loops, no assignment, no I/O, bounded
  source, depth and steps, with `t`, `frame`, easing, springs, deterministic noise and
  `link()` into any other property.
- `kinema-doc` — the document, properties (`value | kf | expr | link | graph`), typed ops
  with inverses — `set-prop` creates a leaf whose parent exists, and `unset-prop` is its
  inverse — and an append-only journal.
- `kinema-deps` — canonical JSON and content hashes for documents, layers and frames.
- `kinema-text` — real faces, bundled: measurement, kerning, line layout, alignment and
  antialiased glyph rasterisation, with licence and attribution carried as data.
- `kinema-type` — the modular scale, optical tracking and leading, and pairings that come
  with a reason and a role assignment.
- `kinema-palette` — one accent plus a tinted neutral ramp, built in OKLCH, gamut-mapped,
  with a measured proof for every pair that carries meaning.
- `kinema-raster` — CPU RGBA canvas, blend modes, real type, motion blur by subframe
  integration, PNG out.
- `kinema-checks` — the first craft detectors with `fix_op` remedies.
- `kinema-audio` — WAV decode, loudness (BS.1770-4), analysis, fingerprints, synth and mix.
- `kinema-templates` — template manifests, extraction with literal promotion, instantiation, transition handles.
- `kinema-taste` — the craft layer as data: 27 skills in eight bundled packs, and kin brief to put the right ones in front of an agent, a numeric corpus, vet and install.
- `kinema-moves` — the native 2D motion vocabulary: 13 named recipes from push-in to whip-left, each with a family, a duration range, an ease, stages, a hold and a parallax rig.
- `kinema-net` — a file-backed request governor shared by every agent process: token-bucket reservations, host cooldown, Retry-After-aware jittered backoff.
- `kinema-encode` — MP4 out: H.264 and AAC through Media Foundation, AV1 through rav1e.
- `kinema-media` — images, audio files and frame-accurate video in.
- `kinema-gpu` — a wgpu compositor that matches the CPU tier.
- `kinema-cli` — `kin` itself, including asset records with looked-up licences and
  `undo` driven by the journal's stored inverses.

The document supports `solid`, `text` and `shape` layers; properties support constants,
keyframes, links and expressions. `graph` returns a typed `not-implemented` with a hint
that names the phase. Text is set in real bundled faces, each OFL-1.1 with its licence
text beside it in `assets/fonts`: **Lato** (400, 700, real italic), **Space Mono** (400,
700), **PT Serif** (400, 700, real italic), **Abril Fatface** (display) and **Bebas Neue**
(condensed display). `kin fonts` lists them with attribution, and `TYPE-FAKE` reports a family,
weight or italic the bundle does not actually ship — there is no synthetic oblique and no
invented 500.

A 1920×1080 frame with the starter's motion blur costs 81 ms in release (8 subframes),
and a 60-frame sequence renders at 71 ms per frame including its PNG and manifest. Three
things bought that: an opaque full-canvas solid is a memcpy rather than two million
composited pixels, glyph coverage is cached per face, character and size, and each of the
five bundled faces is parsed only when a document actually sets it. Pixels are unchanged:
the golden hash did not move.

Re-rendering a sequence only redraws frames whose identity changed: a frame is hashed
from the layers actually on screen at that instant, so editing an off-screen layer keeps
its frames. `kin verify --render` re-renders a manifest and compares pixels, which is the
reproducibility claim stated as a command.

`kin audio info <file.wav>` is the engine's ear: WAV (PCM 8/16/24/32 bit, float 32/64 bit) in,
numbers out — duration, sample peak, RMS, ITU-R BS.1770-4 integrated LUFS (K-weighted, gated),
clipping runs, DC offset and leading/trailing silence. The limits are stated in the output
itself: `sample_peak_dbfs` is the largest sample, not a true peak; `rms_dbfs` is unweighted and
is not LUFS; loudness range and true peak live in `kin audio hear`. The LUFS figure reads
-23.0 for the EBU Tech 3341 reference tone and is only checked against that, not against a
broadcast meter. mp3/flac/ogg are refused with a hint to convert first.

`kin audio hear` returns the bounded bundle an agent reads in place of listening: true peak,
per-second momentary LUFS, loudness range, octave-band energy, noise floor, mains hum, stereo
width and mono compatibility, and onsets. VAD, diarisation, word timings, tempo, key, sections
and reverb are listed under `not_measured` rather than faked. `kin audio fingerprint` reduces a
sound to attack, build, tail, centroid, spectral slope, tonal-versus-noise, glide, RT60, width,
loudness and loopability, and with `--role riser|impact|transition|bed` says whether it fits
the slot, per requirement, in numbers and words. `kin audio compare a b --slot riser`
loudness-matches, aligns onsets, names a winner and why, flags the traps it can actually detect,
and `--sheet <prefix>` writes spectrograms with their pixel-to-Hz legend. `kin audio synth`
makes a riser, tick, impact or whoosh from scratch, deterministic from `--seed`, so there is
nothing to attribute. `kin audio mix` brings dialogue to the target loudness, sits beds 6 LU
under with ducking, high-passes at 100 Hz, limits to -1 dBTP and logs every change.

Honest limits of that audio work. The true-peak meters here are windowed-sinc estimators, not
the BS.1770 Annex 2 filter, and two of them disagreed by 0.11 dB on real material, so the mixer
works 0.3 dB under its ceiling. LRA, onset and hum detection were checked on synthetic signals
and one 30-minute speech recording, not against a reference meter. Hum is not claimed on sounds
under two seconds. The mixer is tested mostly in mono, refuses mismatched sample rates instead
of resampling, and every figure in its report is its own measurement.

`kin palette from <image.png>` (or `--colors '#a,#b'`) extracts colour in OKLab with a
deterministic k-means, picks one accent, builds the neutral ramp, gamut-maps by reducing chroma
rather than clamping channels, keeps luma legal for video, and proves every text pair. It
reads PNG only; video is not decoded. The muted role used to be built from the accent at full
chroma, which produced a second saturated colour; it now comes from the neutral ramp.

`kin template save|check|apply` is the reusable-datablock layer: `save` extracts a layer and
promotes literal text, size and colour to params, `apply` instantiates it as ops with overrides,
prefixed layer ids and an instance link, and applying the ops records the instance in the document,
where validation notices if one of its layers is later deleted. Gaps, stated plainly: a constant position is
promoted to a `point` param, so an override can place each instance, but a keyframed one is
copied as it is; re-rendering only the frames a library
fix touches is possible through the frame cache but nothing yet walks the instances to find them;
slots, presets, examples and asserts are validated but not yet acted on; and a saved template's
licence is `unknown`.

`kin moves list|show|apply` is the native motion vocabulary: 13 recipes in eight families —
`push-in` and `slow-push`; `pull-back` and `aerial-pullback`; `crash-in`, `vertigo` and `rack-in`;
`arc-left` and `orbit`; `rise`; `bullet-time`; `impact-punch`; `whip-left` — each carrying a
family, a duration range, an easing, normalised stages, a hold, a shutter and a parallax rig.
`kin moves show <id>` prints one in full, notes included. `kin moves apply` reads each named layer
at `--at`, applies the recipe's deltas with a per-plane parallax factor and an `--intensity`
multiplier, and emits ordinary `set-prop` keyframe ops that `kin apply --ops` writes; a property
the layer never had is created on the spot, and the inverse that comes back is the matching
`unset-prop`, so `kin undo --steps <n>` walks the whole move back out and the document returns
exactly as it was. Every op carries a
reason naming the recipe, the layer and its parallax, so the journal says what moved and why. The
duration is checked against the recipe's own range and refused with the bounds rather than
clamped, and
`--expect-version` stops ops computed against one document from landing on another. Limits stated
plainly: a recipe moves, scales and rolls a layer — there is no shape morph, no camera, no depth
and no 3D — it writes whole tracks, so a move replaces the keyframes on the properties it
touches, `bullet-time` only reads on frozen or near-frozen source, and the parallax factor is an
approximation of a real camera rather than a simulation of one.

`kin render --frames all -o out.mp4` writes a video. Frames come from the CPU tier by default, or
the GPU tier with `--tier gpu`; the comp's
audio layers — including sound inside nested comps, placed where the comp layer sits and
cut where it ends — are trimmed, faded, placed and mixed (`--audio mix` sets levels against the
dialogue layer and a `--target` of youtube, podcast or broadcast; `raw` sums as authored;
`none` drops them), and both go to the encoder: H.264 and AAC through Windows Media Foundation,
using the hardware encoder when the system exposes one (the report says whether it did, and
that is checked by the encoder's name, not assumed), or `--backend av1` for rav1e AV1 with an
MP4 muxer written here, video only, which also runs where Media Foundation does not. Measured
on this machine: 150 frames of 1080p took 11 s, all of it CPU rasterisation (about 70 ms a
frame); the hardware encoder alone ran at roughly 260 frames a second. The AV1 backend is slow,
about 1.4 frames a second at 720p on one thread, because the assembly kernels need a tool this
host does not have. Output was checked by decoding it in Chromium: size and duration match,
the background decodes within one level and a saturated blue within a few, and the audio track
decodes at the right length and level. Alpha is composited over black and the video is BT.709
limited range.

Frames are cached by content hash under `.kinema/cache/frames`. The hash names everything a
frame depends on, including nested comps and the media files behind image and video layers by
digest. A fully warm render of the same 150 frames took 2.6 s instead of 11 s, a cold run paid
about 5% for writing the cache, and recolouring one layer re-rendered only the 144 frames that
show it. `--no-cache` skips it. `--cache-max-mb <n>` gives the cache a budget and the oldest\nframes are dropped past it, so a long render cannot fill the disk; without the flag nothing\nis ever dropped, as before.

Layers can now be `image`, `video` or `audio`, and any layer can carry masks and a rotation.
Pictures are PNG, JPEG (EXIF orientation applied) or BMP, placed `contain`, `cover`, `fill` or
`none`; an asset that recorded a digest must still match it at render time. Video layers read
frames by time through Media Foundation. Masks are rect, ellipse or bezier paths combined as
add, subtract, intersect or difference with feather, expansion and invert, cut with signed
distance fields so edges are exactly anti-aliased. A mask's position, opacity, feather and
expansion are properties, resolved on every subframe, so a cut can travel across a shot,
fade in, or bloom open; a path's points are literal and do not morph yet. Rotation, which the CPU tier had quietly
ignored, turns a layer about its centre after its masks, by resampling the drawn layer, so a
turned layer is a little softer than an upright one. A path's points are the one part of a
mask that cannot animate yet.

`kin asset add` reads the file it records instead of being told: width and height for a
still, duration, sample rate and channels for sound, and duration, frame size and audio
presence for video through Media Foundation. A format this build cannot read leaves those
fields absent and the report says why, rather than recording zeroes as if they were facts.

`kinema-gpu` is a wgpu compositor for blend modes, mattes, motion-blur accumulation, blur and
grade, and `kin render --tier gpu` uses it: layer pixels are still drawn on the CPU, then
composited, matted, blurred, graded and motion-blurred on the GPU and read back. Both tiers
return the same layer list, the same skipped layers and the same errors, and on a demo with a
luma matte, a glow, a blur, an adjustment layer and four motion-blur subframes the two frames
are identical to the last bit (0 of 2073600 channels differ). The tiers are not guaranteed
identical in general, so a frame's cache key carries its tier and GPU frames never answer a
CPU render. Where it helps: eight full-HD layers composite in 15 ms on the GPU against 265 ms
on the CPU. Where it does not, yet: each layer is uploaded and each frame read back, so on
small frames the CPU wins — 31 frames at 768×432 took 1254 ms on the GPU and 613 ms on the
CPU, and a single 960×540 frame 65 ms against 40 ms. A cached rerun of those 31 frames took
287 ms. Without a usable adapter the command fails with `gpu-unavailable` and says so rather
than silently rendering something else.

Not built yet: capture, MCP, node graphs, EXR and colour
management, and the template library and judge layers. The workspace needs Rust 1.88 or newer because its dependencies do.

A document can state its design system once, in `look`: one accent, dark or light, the
type scale and a pairing. `kin look` resolves it into tokens with proofs, a ladder and a
pairing reason, lists any drift, and hands back a `set-look` op ready for `kin apply`. From
then on `TYPE-SCALE` measures against the document's own scale and `LOOK-DRIFT` reports a
chromatic colour more than 25° off the accent hue, with the accent as the remedy.

Text carries a staggered entrance of its own: `text.anim` is `reveal` or `rise`, per
character, word or line, with its own stagger, duration and easing, evaluated on the
layer's clock. The starter uses it, so the letters resolve left to right without the
project asking for it.

`kin type` publishes the modular scale an agent should be choosing from, with optical
tracking and leading per step, and `kin typeface recommend "<brief>"` turns a brief into a
pairing with a stated reason plus a role assignment. `TYPE-SCALE` closes the loop: a size
off the scale is a defect with the step to snap to, and more than four sizes is reported
with no remedy, because choosing which size to drop is a directing call.

Solids and shapes take a gradient (`set-gradient`, linear or radial, with stops), mixed
in linear light and optionally dithered. A ramp that holds one colour for more than 16 px
is a `BANDING` defect whose `fix_op` turns dithering on — measured, not assumed: the demo
ramp that trips it holds one colour for 92 px of a 1920 px span.

### Shapes: fill, stroke, trim and paths

A `shape` layer is a `rect`, an `ellipse` or a `path`. Its size, radius and fill are
properties, so they animate.

- **Rounded fill.** A rect's `radius` rounds its fill as well as its stroke, clamped to half
  the shorter side. Radius zero is the plain square box.
- **Stroke.** `shape.stroke` is an optional object: `width` (centred on the edge), `color`,
  `trim_start` and `trim_end` (0 to 1 of the outline length, clockwise from the top-left of a
  rect or the top of an ellipse), and `cap` (`butt` or `round`). Width zero draws nothing.
  `set-prop shape.stroke` with an object creates it.
- **Path.** `kind: path` takes `points`, a list of `[x, y]` in pixels from the layer box's
  top-left, and `closed`. A segment is straight unless a handle curves it: `handles` is one
  `[in_x, in_y, out_x, out_y]` per point (offsets in pixels from the point) or none, and the segment
  from point `i` to `i + 1` is a cubic Bezier when point `i` has an out handle or point `i + 1` an in
  handle. Curves are flattened to within 0.1 px before fill and stroke. A closed path
  fills its polygon (non-zero winding); an open one fills as if closed and strokes as a line.
  `radius` rounds each straight corner, clamped per corner to half the shorter adjacent edge; a
  point on a curve is not rounded. Stroke and
  trim run over the full perimeter. Set the whole list with `set-prop shape.points` and the handles with
  `set-prop shape.handles`. Invalid paths are refused with `bad-path-points` (fewer than 2),
  `bad-path-coords` (not finite), `bad-path-fill` (a closed filled path with fewer than 3) or
  `bad-path-handles` (a count that is not one per point, or a value that is not finite).

The example in `crates/kinema-raster/tests/fixtures/play_button.ops.json` builds a circle that
grows, becomes a ring that draws on, and then a rounded play button that fades in. Its test
renders three frames and checks they are stable across runs and differ.

A layer can be cut to another layer through `set-mattes`, by alpha or by luma, in canvas
space so the matte layer's own transform decides where it cuts. The layer doing the cutting
is a source and does not draw itself; `kin render` says so in `matte_sources`, because a
layer disappearing quietly is the failure this feature invites. The same trap bites from the
other side: a matte whose source ink does not reach the layer produces an empty region, not
an error, so `kin probe` both bboxes before wondering where the picture went.

Modifiers are applied, not ignored, and `set-modifier` gives them the same typed op and
inverse as everything else. `blur` softens the layer itself, premultiplying colour first
so a soft edge does not pick up the colour of the transparent pixels next to it;
`drop-shadow` lays the same silhouette down and to the right of the layer, under it; `glow`
blurs the layer's own coverage and adds it to the frame as light under the layer, working only over the layer's box grown by its radius
so a 40 px glow costs what a 40 px box costs rather than what the canvas costs (652 ms a
frame before that crop, 119 ms after). Any other modifier type is an error naming the
layer, because a look produced by a modifier must not render as if it were never there.

`create-comp` makes a comp (with layers, if you have them) and `delete-comp` takes one
away; each is the other's inverse, so a deleted comp comes back with its layers rather
than empty. A comp layer (`"kind": "comp"`, `"source": "<comp id>"`) draws another comp
in its own frame: the layer's start is the nested comp's zero, its position is where the nested frame
sits, and its bbox is the nested comp's size. A comp that contains itself is an error with
the delete-layer that breaks it, not a stack overflow. Nested comps render without the
parent's motion blur, because shutter belongs to the comp being rendered.

Detectors live in this build, twenty of them. `kin check` checks every comp in the document and
tags each finding with its `comp`; `kin check --comp <id>` checks one, and an unknown id is an
error that lists the comps that exist. `kin check --fix` applies every remedy to a
fixpoint: remedies are measured against one snapshot, so CHROMA's remedy and READ's can
disagree, and only re-measuring after each step settles it.

| code | catches | remedy |
| --- | --- | --- |
| TYPE-FAKE | a synthesised italic or bold, or a system fallback face | `fix_op` |
| TYPE-SCALE | a size off the modular scale; a fifth size is advisory | `fix_op` |
| LOOK-DRIFT | a chromatic colour far from the look's accent | `fix_op` |
| STAGGER | more than 70% of layers entering on one frame | `fix_op` |
| EASE-FLAT | linear or symmetric easing on long or large moves | `fix_op` |
| SHUTTER | motion over 1.5 px per frame with no shutter | `fix_op` |
| HOLD-NONE | no still moment in three seconds | advisory |
| RETIME-AUDIO | a keyframed `media.time` ramp, reverse or freeze on a clip whose sound is in the document (the sound stays at real speed) | advisory |
| COMPOSE-STALE | a video layer samples a baked composition whose bake is missing, has missing frames, or whose manifest no longer matches the recorded digest (file existence and the manifest hash; a source edit is seen only by `kin compose bake`) | advisory |
| CHROMA | saturated small text on a saturated ground | `fix_op` |
| PALETTE | a second accent hue (`fix_op`); a rainbow gradient (advisory) | mixed |
| BANDING | a flat or sparse ramp with dither off | `fix_op` |
| READ | contrast (`fix_op`), outside title-safe (`fix_op` when static), over picture with no scrim (advisory, approximate) | mixed |
| MATTE-COVER | a matte that never overlaps the layer it cuts | `fix_op` for a static matte |
| EMPTY-COMP | a comp layer whose nested comp has nothing live | `fix_op` deletes the layer |
| MODIFIER | a modifier this build cannot draw | `fix_op` |
| LOUD | dialogue off -14/-16 LUFS, bed under 6 LU, no ducking, true peak over -1 dBTP | `fix_op` on gain (ducking advisory) |
| CUT-TIMING | a dialogue cut more than six frames after the last speech | advisory |
| JUMPCUT | a same-subject cut with a small framing change | advisory |
| DEPTH-FLAT | a camera comp whose visible layers share one depth (within 5% of the focal length) | advisory |
| CAMERA-INSIDE | a layer within 1% of the focal length of the lens plane at a keyframe | advisory |
| MOTION-KINK | a speed jump between frames over a third of the track's peak, with no stop of three frames or more (speed measured over an eighth of a frame) | advisory |
| MOTION-ABRUPT | a constant-speed move, over 0.2 s, at full speed at its start or end with no ease; a track EASE-FLAT already reports is not repeated | advisory |
| TRANS-ONESIDED | a join (out and in within 0.5 s, both shots covering 60% of the comp) where only one shot moves in the window | advisory, error severity |
| TRANS-VELMATCH | a join where both shots move and their speeds at the cut differ by more than 15% of the larger | advisory |
| TRANS-DEAD | a frame in the join window with no shot on screen and no full-frame background | advisory, error severity |
| TRANS-STROBE | a layer moving over 60 px per frame at 1080p under a 90 degree comp shutter | `fix_op` sets the shutter to 180 |

`kin strip --around <s> [--frames -12:12] [--step 2] [--scale 0.2] -o strip.png` is the pixel side:
it tiles the frames around a moment and reports the flash and dead-frame numbers the document
checks cannot see.

LOUD and CUT-TIMING need the audio, so `kin check` decodes the project's audio files for them;
a bare document checked without its files skips both. LOUD measures the authored timeline, the
one `--audio raw` renders, because the mix levels dialogue and beds itself.

![The starter project rendered at frame 30](docs/first-still.png)

`kin new demo` then `kin render --frame 30`: the CPU tier's first still. The title and the
rule both carry bezier keyframes, the three entrances are staggered, and `kin check` is
clean.

### 2.5D camera

A comp can have a camera. Each layer has a depth, `transform.z`, where 0 is the comp plane and
negative is nearer the lens. The camera (`comp.camera`) has keyframable `position [x, y, z]`,
`focal` (its zoom distance in pixels, default 1.2 times the comp width, about 45 degrees of
horizontal view), `focus_z` and `aperture`. A comp without a camera renders exactly as before,
and its JSON has no camera or `z` keys.

- **Flat planes.** Layers face the lens. There is no per-layer rotation in depth. This is 2.5D:
  flat planes moved in depth, not a 3D scene with meshes or lights.
- **Projection.** A layer at depth `d`, its z minus the camera's z, is drawn at `focal / d` of its
  scale, positioned through the lens onto a plane centred on the comp. A layer on the comp plane
  with the default camera does not move. Layers at or behind the lens are not drawn and are listed
  in `skipped`.
- **Paint order.** Far to near when a camera is present, stable for equal depths. Without a camera
  it is layer order.
- **Depth of field.** A layer's blur is `aperture x focal x |1/d_focus - 1/d|`, capped at 48 px.
  It is applied to the layer's own pixels before its modifiers. Aperture 0, the default, is a
  pinhole. Blurs add in quadrature. The kernel is a box blur, so this is an approximation.
- **Under a camera** a solid covers its projected box rather than the frame, and text glyphs
  follow the projected scale. Outside a camera both behave as before.
- **Moves** are keyframes, so easing and dollies are ordinary tracks. `kin camera create`,
  `push` and `explode` emit the ops, and `kin apply` writes them. Two advisories, `DEPTH-FLAT` and
  `CAMERA-INSIDE`, catch flat depth and planes that sit on the lens.
- **Example.** `crates/kinema-raster/tests/fixtures/camera_scene.ops.json` is a sky, hills, tree and
  title at four depths with a dolly push. Its three frames have stable hashes.
- **GPU tier.** It uses the same projection, order and depth of field. A parity test covers a
  camera comp with depth of field on.

Not built: true 3D (meshes, lights, a camera that rotates), per-layer 3D rotation, and depth of
field on matte sources, which are not blurred.

## Usage

```sh
kin new demo                     # scaffold a project
kin capabilities                 # what this build can do
kin schema                       # JSON Schema for the document
kin apply --project demo --ops ops.json --expect-version 0
kin probe --project demo --at 1.0    # evaluated layer state at a time
kin eval 'sin(t * 2) * 40' --at 0.5  # one expression, on its own
kin render --project demo --frame 30 -o demo/f30.png
kin check --project demo         # craft defects with fix_op remedies
kin check --project demo --fix   # apply them until nothing fixable is left
kin credits --project demo       # licence summary and release gate
kin credits --project demo --emit out/   # also writes credits.json, credits.txt, end_slate_required
kin assets verify --project demo --min-width 1920 --need-alpha   # measure every asset
kin license hero --project demo  # the licence in plain language and its credit line
kin license hero --project demo --spdx CC-BY-4.0 --url https://example.test --author "Jane"
kin audio info tone.wav              # peak, RMS, integrated LUFS, clipping, silence
kin audio hear tone.wav              # the bounded analysis bundle
kin render --project demo --frames all -o demo.mp4   # a video, with the comp's audio mixed in
kin audio synth riser -o r.wav --seed 7
kin audio mix --dialogue v.wav --bed b.wav --target youtube -o mix.wav
kin palette from shot.png            # roles, gamut mapping and proofs from an image
kin template save --from comp:main/layer:title --id headline -o headline.json
kin moves list --family push         # the recipes, with duration ranges and rig hints
kin moves show vertigo               # stages, notes and the limits it admits to
kin moves apply push-in --comp main --targets bg:0.2,title --at 1.0 --duration 1.2 -o ops.json
kin apply --project demo --ops ops.json   # the move is keyframes like any other write
kin skills show motion-moves --markdown   # the vocabulary as a craft skill
kin log --project demo           # the op journal
kin fonts                        # bundled families, weights, licence and attribution
kin type                         # the modular scale with optical spacing
kin typeface recommend "a technical developer video about data"
kin palette --accent '#3b82f6' --scheme dark   # roles with contrast proofs
kin look --project demo          # the stated look, resolved, plus drift and a ready op
kin asset add still.png --project demo --spdx cc-by-4.0 --source-url <url> --author <name>
kin undo --project demo          # replay the journal's inverses
kin verify --project demo --manifest demo/frames/manifest.json --render
kin render --project demo --frames 0-59 -o demo/frames   # sequence + hash manifest
kin apply --project demo --ops -  <<<'{"op":"set-prop","path":"comp:main/shutter","value":180,"reason":"film default"}'
kin render --project demo --frames 0-59 -o demo/frames   # only changed frames redraw
```

Every verb prints JSON. Errors carry `code`, `message`, `hint`, `fix_op` and `doc`:

```json
{"ok":false,"error":{"code":"version-conflict","message":"document is at version 4, you expected 0","hint":"rebase: reload with `kin probe`, re-read the value, and retry with the current version","fix_op":null,"doc":"docs/PLAN.md#contract"}}
```

## Retiming video: `media.time`

A video layer can be remapped with `media.time`, a keyframable property giving the source
time in seconds as a function of layer-local time. When it is present it replaces
`media.offset` and `media.speed` for sampling. When it is absent the document is unchanged.
Keyframes that descend play the clip backwards, a `hold` ease freezes it, and linear or
bezier keys ramp it. Source times past the clip clamp, or loop with `media.loop`, exactly as
speed does. Motion blur samples the remap at each sub-frame instant, and the frame cache
hashes the layer, so editing a ramp re-renders only the frames it shows.

`kin retime` writes the ops for you and does not change the document:

```
kin retime main clip --ramp 1:0.25 --at 1 --duration 2 --ease bezier -o ops.json
kin retime main clip --freeze 3:1 -o ops.json       # holds 1 s, then the clip resumes
kin retime main clip --reverse -o ops.json          # whole layer, or a window with --at and --duration
kin apply --ops ops.json
```

Times in `media.time` are layer-local; `--at` is comp seconds. A freeze inserts its
duration into the clip, so the layer grows by that much and the comp keeps its own length.

Sound is not retimed. The mixer plays files at real speed, so `kin check` reports
`RETIME-AUDIO` when a retimed clip has sound. Mute the clip or detach its sound and cut it by
hand. Only video layers can be retimed.

## Compositions as layers: `kin compose`

A composition written with `@kinema/compose` (React and three.js, see
`packages/compose/README.md`) can be a layer. It is not a second timeline. Kinema bakes it
once to a PNG sequence with alpha, records the frames and digests on a `compose` asset, and a
video layer samples that asset like any clip. Retime, speed, loop, masks, mattes, motion blur,
modifiers and the camera all apply to it, because it is an ordinary clip to the engine.

```
kin compose list packages/compose/examples/apple-insert.tsx
kin compose add packages/compose/examples/apple-insert.tsx --comp apple-insert --as shot \
    --into main --layer shot --at 0 -o ops.json      # emits set-asset and insert-layer; changes nothing
kin apply --ops ops.json
kin compose bake --project . shot                    # renders every frame with a transparent background
kin render --project . --frame 30 -o frame.png       # kin render never starts Chrome
```

The bake is the explicit, cacheable step. It writes the frames to a content-addressed
directory under `.kinema/cache/compose/`, named by the source and props digests, and records
the bake's manifest digest on the asset. A second `bake` with nothing changed is a no-op: it
renders nothing and leaves the document alone. `--force` bakes again. A layer samples frame
`round(seconds * fps)`, clamped to the sequence, where the seconds come from the layer's
`media.time`, speed and offset as for video.

Requirements: Bun on `PATH` (or `KINEMA_BUN`), and a system Google Chrome or Microsoft Edge
(or `KINEMA_CHROME`) for `bake`. Kinema never installs Bun and never downloads a browser.
`kin compose list` and `add` need Bun only.

Typed errors, each with a hint and `fix_op` null:

- `bun-missing`: Bun is not on `PATH` and `KINEMA_BUN` is not set. The hint gives the install
  line.
- `no-chrome`: the renderer found no Chrome or Edge.
- `compose-not-baked`: the layer samples a compose asset with no bake, or a missing frame.
  The hint is the exact `kin compose bake --project <dir> <asset>` command.
- `compose-stale`: the bake's `manifest.json` no longer hashes to the digest the asset
  recorded. The hint is the same bake command.
- `compose-missing` and `entry-missing` name a renderer or entry that is not where expected.

`kin check` reports `COMPOSE-STALE` (advisory) when a bake is missing, incomplete or changed.
It reads the document and the project folder only: file existence and the manifest hash. It
does not know whether the composition's source has changed since the bake. Only `kin compose
bake` checks that, by running `kc info` under Bun, so bake again after editing a component.

Not built: a live preview of a composition inside the editor, a `Video` component for playing
a clip inside a composition, and props that animate across time (props are fixed for a bake).

## Assets: what is measured, what is not

`kin assets verify` measures each asset's file digest, whether it decodes (PNG, JPEG,
BMP stills; video frames on Windows only), pixel size and the cover scale it would need
in each comp (the layer's own scale is not applied), alpha coverage, flat, near-black and
near-white frames, exact duplicates and near duplicates (64-bit difference hash, within 5
bits), the licence record and whether any layer uses it. Its JSON carries a `not_measured`
list: burned-in text, watermarks, NSFW content, licence URL resolution (no network), and
whether an asset fits the scene. Those are never estimated. `kin license` sets the licence
through the journaled set-asset op and refuses SPDX ids it cannot describe.

## Build

```sh
cargo build --release
cargo test
```

The clean-room React and three.js composition runtime and its deterministic renderer
live in [`packages/compose`](packages/compose/README.md).

## Licence

MIT OR Apache-2.0. No GPL code is linked; x264/x265 stay behind an opt-in feature, and
Blender is only ever invoked as a subprocess.
