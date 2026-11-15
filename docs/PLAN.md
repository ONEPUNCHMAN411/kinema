# Kinema — the plan

The approved plan is preserved verbatim in [`PLAN-ORIGINAL.md`](PLAN-ORIGINAL.md). That
file is the authority; this one expands it into reference documentation and records what
is actually built, so a change here can never quietly rewrite what was agreed.

Kinema is a headless motion engine for AI agents. CLI `kin`, crates `kinema-*`, no
reused code. There is no human UI: every surface is a tool call, a schema, or a
checkable result.

## Design

Code-first engines render a *projection of code*; After Effects renders a *document*.
Agents write code well but can't inspect it, and patch documents well. So Kinema keeps
one typed document, offers code frontends, and evaluates it in one deterministic pass.

- **One typed document.** Everything — comps, layers, properties, assets, licences,
  look — is a value in `doc.json`. Code frontends compile to it; the evaluator only
  ever sees it.
- **Blender's depsgraph.** Layers are datablocks; a layer's output is a pure function of
  its inputs at a tick. Change one input and only its dependants are re-evaluated.
- **Hash-based incrementality.** A frame is named by a hash of everything it depends on,
  so "re-render only what changed" is derived rather than declared.
- **Stateless calls.** Everything reconstructs from the document plus the op journal.
- **CAS writes.** `--expect-version` makes every write compare-and-swap, so parallel
  agents collide loudly instead of silently.
- **Compact JSON**, `--fields` for projection.
- **Errors are `{code, message, hint, fix_op, doc}`** and `fix_op` is directly
  applicable. Every op carries a `reason`, so a critic agent can audit another's work.
- **Honesty.** An unbuilt verb returns typed `not-implemented` with a hint. It never
  fakes success.

## What it takes from where

| Source | Taken |
| --- | --- |
| RAEA (FSL, docs only) | browserless GPU frames, NV12 → hardware encode, dependency-tracked incremental bake, timeline as queryable data |
| HyperFrames (Apache-2.0) | declarative timing, seek-don't-play determinism, nested comps, typed ops + undo, the 9-skill contract |
| Remotion | composition registry, `inputProps`, frame-pure render, chunked resumable render, parallel encode |
| After Effects | precomps, bezier editor, expressions, mattes, adjustment layers, time remap, motion blur, shape ops, text animators, Essential Properties |
| Blender | ID datablocks with linking, depsgraph, node graphs as data, modifier stack, AOV/EXR/OCIO |

## Type and colour

Agents default to *italics on a purple gradient* because they have neither faces nor
tokens. Kinema supplies both.

- `kin fonts` ships ~40 OFL families with classification, x-height, contrast, variable
  axes, subsets, licence and pairings. `font add google:Name|<file>` captures licence and
  attribution.
- **Fake italic, bold and small caps are rejected** (`TYPE-FAKE`). Synthesised oblique is
  the tell.
- `typeface recommend --for "editorial explainer" --roles display,body,mono` returns real
  pairings with reasons. `type set --scale 1.25` applies a modular scale with per-size
  tracking and leading.

Built in P0: `kinema-text` bundles ten faces across five families — `Lato` 400/700/italic,
`Space Mono` 400/700, `PT Serif` 400/700/italic, `Abril Fatface` and `Bebas Neue` — with
their OFL text, resolves family + weight + style to a real face, lays out
lines with kerning, tracking, leading and alignment, and rasterises outlines with
coverage. `kin fonts` is the catalogue; `TYPE-FAKE` now fires only where the bundle truly
has no such face. The ~40-family library, classification fields, pairings and
`typeface recommend` remain P4.

Built in P0 as well: `kinema-type` — the house scale (16 px × 1.25), optical tracking that
tightens display and opens small text, leading that runs 1.5 → 1.1 with size, pairings
with a stated reason and a role assignment, and the `TYPE-SCALE` detector that snaps an
off-scale size and reports a fifth size as advisory.

A document states its design system in `look` — accent, scheme, scale, pairing — through a
`set-look` op with an inverse, so a look change is undoable and journaled like anything
else. `kin look` resolves it (tokens with proofs, the ladder, the pairing reason, current
drift) and returns the op that would write it. `TYPE-SCALE` then measures against the
document's scale, and `LOOK-DRIFT` reports a chromatic colour more than 25° from the accent
hue and offers the accent as the remedy.

Text animation is in the document, not bolted on: `text.anim` is `reveal` or `rise`, per
character, word or line, with stagger, duration, easing and travel distance, evaluated per
glyph on the layer's own clock. The starter uses it, because a staggered resolve is the
difference between a title and a template.

Colour: `kinema-palette` builds a palette from one accent in OKLCH — a ground, a raised
surface, text, a muted tone that still passes at 4.5:1, and an accent proven at 3:1 on the
ground with its ink proven at 4.5:1 on itself. Chroma is clamped by bisection to what sRGB
can actually show, and the neutrals carry the accent's hue at low chroma so the ramp reads
as one system. `kin palette` prints the tokens with their proofs. Extraction from an image
still waits for the media crate.
- `palette from <image|brand|video>` extracts in OKLab, assigns roles (bg, surface, text,
  muted, accent), gamut-maps to Rec.709 so video never clips, and proves every
  text-on-surface pair with contrast ratios. One accent, one neutral ramp, no rainbow
  gradients.
- A **look** binds palette + type + curves + sound look, so a project reads as one design.

## Motion taste

**Skills** — **built.** 25 skills in six packs, bundled as typed JSON in `kinema-taste`:

| Pack | Skills |
| --- | --- |
| `craft` | `craft-contract`, `critique`, `polish-pass` |
| `design` | `shot-composition`, `colour-system`, `typography`, `brand-look`, `accessibility`, `asset-direction` |
| `motion` | `motion-principles`, `kinetic-type`, `captions`, `lower-thirds`, `data-story`, `beat-sync` |
| `stage` | `3d-stage`, `sound-design` |
| `assets` | `asset-collection` |
| `depth` | `agent-tells`, `taste-calibration`, `colour-pipeline`, `camera-language`, `3d-asset-craft`, `asset-legal` |

Each follows HyperFrames' contract: trigger → procedure → exact tables → anti-patterns →
example → `assert` gates. Content is written for Kinema against researched sources
(LottieFiles' motion checklist and Disney values, Material 3 and Carbon tokens, the
Anthropic frontend-design and brand skills, OKLCH/APCA contrast guidance, Blender
look-dev, EBU R128), and every source is cited with an https URL. Asserts may only name a
real detector, `rubric:<name>` or `manual:<name>`; unknown detectors fail vet. `kin skills
list|show|vet|add` reads, renders, gates and installs them; a project pack overrides a
bundled skill with the same id.

The `depth` pack is the second layer, built from research rather than a restatement of the
first: a diagnostic index of agent tells, a calibration method that defines the standard
before work, the colour transform chain, camera direction, 3D asset validation and rights
clearance. The evidence is collected in [`RESEARCH-TASTE.md`](RESEARCH-TASTE.md), with the
boundary between each new skill and the existing one stated explicitly.

**Corpus** — **built.** One JSON document in six sections (`motion`, `colour`, `type`,
`camera`, `stage`, `sound`) carrying duration by distance, the easing family in Kinema's
real string syntax, stagger and hold values, contrast floors, the 1.25 ladder, focal
lengths, three-point ratios and mix targets. `kin corpus [section]` serves it.

**Judge** — the rubric, evidence rules, skeptic pass and subtraction pass ship as the
`critique` and `polish-pass` skills. The `judge` verb itself is still to come; blind
pairwise scoring and a calibration set are not built.

## Templates and reuse

Reusables are datablocks with ID, version and licence: comp, component, **transition**,
effect, animation preset, look, sound look, capture recipe, shot recipe.

Manifest fields: typed `params`, `slots`, `expose`, `requires`, `presets`, `bounds`,
`asserts`, `examples`, `licence`.

`save --from comp:main/layer:intro` extracts a reusable and promotes literals to slots;
`apply --at 0:12` instantiates it with overrides. Instances link by ID, so a library fix
re-renders only affected frames.

**Transitions** take two inputs, declare `handles`, verify them (freeze/stretch
fallback) and land on the beat. `library promote` lifts approved work.

## Assets

`assets search` ranks by fitness, not popularity: slot aspect, duration, ≥2× pixels,
alpha, isolation, palette, style, loopability, BPM — returning preview, `describe`, size
and licence.

Sources: Poly Haven (CC0 API, named UA + credit), ambientCG, Poly Pizza, Kenney,
Quaternius, Openverse, Wikimedia, Freesound, Pexels, Sketchfab CC, Google Fonts, Iconify.

**Built today:** `kin asset add` records a file, its digest, its size and its licence;
`asset-collection` is the skill that decides what to fetch and what to reject. Heavy or
parallel collection is governed by `kinema-net`: one file-locked token bucket per host under
`.kinema/net`, `kin net wait` to reserve a slot, `kin net cooldown` to pause every process
after a 429, and `kin net retry` to honour `Retry-After` or fall back to capped exponential
backoff with full jitter. The governor makes no HTTP requests; it reserves the slot and the
agent makes the request. Search, ranking and the automatic verifier below are still to come.

Licence is a datablock field:

```json
{"spdx": "CC0-1.0", "source_url": "…", "author": "…", "retrieved_at": "2026-11-12",
 "attribution_required": false, "commercial_ok": true, "derivatives_ok": true,
 "share_alike": false, "model_release": false}
```

`license <id>` gives plain language plus the credit line; `--release` fails on `unknown`
or a missing credit; `credits` emits `credits.json`, an end-slate and a description.
Never guessed. `verify` checks dimensions, alpha, frames, audio, burned-in text,
watermarks, NSFW, duplicates, and that the licence URL resolves.

## Capture

`capture` → deterministic frames: `url` (headless, fixed viewport/DPR/fonts, motion
frozen, overlays stripped, 2×), `selector`, `--steps` walkthroughs as stepped frames,
`terminal --cmd`, `code --diff`, `blender --turntable`.

`--check` catches upscaled blur, illegible text, clipping, spinners or banners mid-state.
Rights travel with the capture; public sites are `redistribute=review` until
acknowledged; PII is auto-redacted.

## Audio

Agents cannot hear, so the engine hears for them. `audio hear <f>` returns one bounded
bundle: per-second LUFS/true peak, LRA, band energies, noise floor, hum, clipping, width,
mono-compat, VAD, diarisation, word timings, onsets, tempo/beat grid, key, sections,
reverb.

**Whoosh 1 vs whoosh 2.** Every sound gets a fingerprint (attack, centroid, slope,
low/high split, tonal vs noise, glide, RT60, width, loudness, loopability) and a **role
spec** decides fitness:

| Slot | Requires |
| --- | --- |
| riser into a cut | upward glide, tail ≤ lead-in |
| impact | < 10 ms attack, tail inside the beat |
| transition | noise-dominant mids |
| bed | loopable, no 1–4 kHz under dialogue |

`compare a b --slot cut3` loudness-matches, aligns onsets, prints differing axes in
numbers and words, names the winner and why. `--sheet` renders labelled spectrograms so a
multimodal agent can *see* what it cannot hear.

Traps caught: louder reads as better, near-duplicate SFX, repetition fatigue, key clash.

`mix --target youtube|podcast|broadcast` measures dialogue, beds −6 LU under, 80–150 /
300–500 ms duck, HPF 100 Hz, limits −1 dBTP, and reports every change. `synth` keeps
risers and ticks rights-clean; a `sound look` holds one library's character.

## Detectors

The document model kills per-shot regeneration tells; the rest is amateurism, and it is
measurable. Each gate is an `assert` with a `fix_op`.

| code | detector | status |
| --- | --- | --- |
| STAGGER | >70% of layers enter on one frame | **P0** |
| EASE-FLAT | linear/symmetric easing on moves >200 ms or >2% of frame | **P0** |
| HOLD-NONE | no still frame in 3 s; constant motion is the loudest tell | **P0** (advisory) |
| SHUTTER | >1.5 px/frame with <8 subframe samples; 180° = 1/(2·fps) | **P0** |
| CUT-TIMING | dialogue cut >6 frames after last speech (Ford: 35% within one) | P3 |
| JUMPCUT | same subject across <30° camera or <30% scale change | P3 |
| TYPE-FAKE | synthesised italic/bold/small caps, or a system fallback face | **P0** |
| PALETTE | out-of-Rec.709 colours, multiple accents, rainbow gradients | **P0** (accents) |
| CHROMA | saturated text <32 px on saturated ground; 4:2:0 destroys it | **P0** |
| BANDING | flat gradient >2% of frame, <2 codes/100 px, no dither | **P0** (dither) |
| READ | contrast <4.5:1, outside title-safe, over busy unprotected area | **P0** (contrast) |
| LOUD | dialogue off −14/−16 LUFS, bed >−6 LU under, ducking or TP wrong | P5 (measurement and `kin audio mix` ship; the detector needs audio layers with roles in the document) |

## Build

Crates: `time doc deps graph anim expr raster(wgpu) text media audio encode`
(NVENC/QSV/AMF/VideoToolbox/openh264/rav1e + muxide) `cache render comp(EXR/OCIO) html
blender assets capture templates taste skills checks mcp cli`.

Tiers:

- **strict** — CPU, bit-identical.
- **gpu** — cross-machine SSIM ≥ 0.999.
- **fast** — throughput first.

CI runs 40-comp goldens, play == render, A/V clapper.

Public GitHub repo, MIT OR Apache-2.0, CI on push, tagged canaries. Conventional commits,
no secrets.

## Phases

| Phase | Weeks | Deliverable |
| --- | --- | --- |
| P0 | 0–2 | toolchain, repo, doc/deps, capabilities, CPU still |
| P1 | 2–7 | GPU compositor, decode, NVENC, first MP4 |
| P2 | 7–13 | keyframes, text, shapes, masks, audio graph, cache |
| P3 | 13–19 | node graphs, compositor + EXR/OCIO, check/assert |
| P4 | 19–26 | mattes, adjustment layers, expressions, text animators, fonts + palette, taste corpus, judge, templates |
| P5 | 26–32 | assets + licences, capture, audio fingerprints/compare, transitions, HTML/TSX, MCP |
| P6 | 32–38 | Blender bridge, pool, OTIO/Lottie, v1.0 |

### Where P1 and P2 stand

| Item | Status |
| --- | --- |
| first MP4 | **done.** `kin render -o out.mp4`: H.264 and AAC through Windows Media Foundation (hardware NVENC verified by encoder name), AV1 through rav1e with an MP4 muxer written here as the portable fallback (video only). Both decode in Chromium at the right size and duration with colours within a few levels. |
| encode | Media Foundation and AV1 backends. QSV, AMF, VideoToolbox and openh264 are reached only through Media Foundation on Windows; there is no direct backend for them. |
| decode | **done for the formats Windows can read and the pure-Rust ones.** Images (PNG, JPEG, BMP) in pure Rust; video frame-accurate through Media Foundation, so HEVC, VP9 and AV1 depend on installed codecs; audio files through symphonia. |
| GPU compositor | **the render path, opt-in.** `kinema-gpu` composites blend modes, mattes, motion-blur accumulation, blur and grade on wgpu; `kin render --tier gpu` walks the comp with it and returns the CPU tier's layer list, skipped list and errors. Layer pixels stay on the CPU. Byte-identical on the demo comp measured; the tiers are not guaranteed identical, so the frame cache keys on the tier. Slower than the CPU on small frames (upload and readback dominate), faster where compositing does. |
| keyframes, text, shapes | done earlier (P0). |
| masks | **done on the CPU tier.** Rect, ellipse and bezier path; add, subtract, intersect, difference; feather, expansion, invert. Position, opacity, feather and expansion are properties, so a mask animates; a path's points are static. |
| audio graph | **done as a pipeline, not a node graph.** Audio layers with roles are trimmed, faded, placed on the timeline, mixed to a loudness target (dialogue, beds under it, ducking, true-peak ceiling) and muxed. Sound inside nested comps is included: a comp layer moves the nested clock by its start and cuts the sound where it ends. |
| cache | **done.** Frames are stored by content hash and reused across runs; editing one layer re-renders only the frames that show it. The hash covers nested comps and media assets. |
| image and video layers | **done** (plan: assets/decode). Fit, mirror, loop, digest check. |
| rotation | **done**, which the CPU tier had silently ignored until now. |

## Environment

Windows, RTX 4060 (8 GB → tiles), NVENC primary. Rust 1.99.1 MSVC with the VS 2022 Build
Tools linker; no admin needed.

## The vertical slice

```sh
kin new demo
kin apply --project demo --ops ops.json
kin render --project demo --frame 0 -o demo/frame0.png
kin probe --project demo --at 1.0
kin check --project demo
```

That loop — write, apply, render, inspect, check — is the whole product. Everything after
P0 widens it; nothing replaces it.

## Amendment 2026-11-13: composition runtime and 3D track

Decisions recorded from the 2026-11-13 session handoff. This is direction and
rationale, not built scope — nothing described here exists yet. Where this amendment
disagrees with the phase list above, this one wins; `PLAN-ORIGINAL.md` still wins over
both. The contracts listed in the handoff (headless only, one typed document, stateless
calls, CAS writes, typed errors, determinism, pixel-identical optimisations,
`PLAN-ORIGINAL.md` authority) still apply and are not restated here.

### Reference-driven editing pipeline

Decision: the editing loop is reference-driven end to end:

```
reference URL
  -> yt-dlp acquisition + provenance
  -> probe: cuts, durations, motion energy, onsets, colour
  -> reference.json (shot ladder)
  -> agent writes edit-plan.json
  -> native layers / composition runtime / three.js / Blender plates
  -> Kinema document -> check -> ref diff -> render
```

Rationale: the target behaviour is acquire a reference, measure it, let the agent write a
shot plan, rebuild the shots with its own assets and motion, then diff the result against
the reference. `reference.json` is a measurement, not a creative decision — the agent
decides the motion. A cut-only probe is not enough: object-level transitions in
white-ground graphic inserts produce almost no full-frame scene change, so the first
probe covers cuts/timing/onsets and gains energy/object segmentation later.

### Composition runtime: clean-room `@kinema/compose`

Decision: build a clean-room `@kinema/compose` runtime from React (MIT) plus three.js
(MIT), with Kinema-owned components and a headless Chromium frame renderer. No Remotion
dependency: Remotion 4.0.543 is not MIT (`SEE LICENSE IN LICENSE.md`, company licence
above three people), so it must not be vendored into the MIT/Apache core — no package, no
`@remotion/three`, no copied source. The React-vs-Rust-native choice is **RECOMMENDED
React** (it keeps the React/three ecosystem and the language agents know best), and
remains open for user confirmation; the alternative is a Rust-native component model with
no JS, more deterministic and smaller but without that ecosystem.

Equivalents to build:

- `<Composition id width height fps duration>`
- `<Sequence from duration>` and `<Series>`
- `<Fill>` / `<Stack>` layout primitives
- `useFrame()` / `useTimeline()` — frame and fps from context, never a wall clock
- `interpolate()` with easing, clamping and extrapolation
- `spring()` with an original implementation
- `stagger()` helpers
- `<Audio>` with start offset and volume
- `<ThreeCanvas>` using three.js directly
- `<Image>` / `<Video>` with local assets
- `delayRender()` / `continueRender()` for fonts and assets
- a manifest, a renderer and typed errors

The renderer runs React in headless Chromium frame by frame, outputs PNG sequences plus
audio, and lets Kinema cache and composite them. The 3D path uses three.js; the 2D path
can remain native Kinema layers.

### One document, one timeline

Decision: a composition project is a **layer source**, not a second master timeline. It
produces frames or ops; Kinema owns the edit, the cache, the checks and the final
composite.

Rationale: if both the document and the composition own time, they will drift.

### Sequencing: 2.5D camera first, full 3D second, Blender bridge third

Decision, in order:

1. **2.5D camera** — camera node, Z per layer, perspective projection, depth sorting,
   per-layer DOF, text in Z, camera easing; reproduces the reference's flat-plane stage.
2. **three.js full 3D** — meshes, glTF, lights, materials, true orbit.
3. **Blender bridge** — hero shots, simulations and geometry nodes, render plates into
   Kinema. Remains a subprocess; no GPL code is linked.

This re-sequences the original plan: `PLAN-ORIGINAL.md` schedules the Blender bridge at
P6 (W32–38) and contains no three.js or 3D renderer at all — only Blender's data-model
ideas. Full 3D is therefore a deliberate re-sequencing, not already-built scope, and
`PLAN-ORIGINAL.md` is not to be edited to reflect it.

### Native shape geometry gaps

Decision: close the native shape-geometry gaps before anything that depends on them:

- a path shape kind (`ShapeKind` is only `Rect` and `Ellipse`)
- stroke (the reference's play-button ring needs one)
- animatable size, radius and fill (they are literal fields, not properties, so a circle
  cannot animate its radius)
- mask path morph (mask position/opacity/feather/expansion animate; points are static)

Rationale: these are the requirement for the Apple-style vertical slice (white field,
pills, chat bubbles, product card, staggered type, circle → ring → play), which is the
recommended first slice.

### `kinema-moves`

Decision: the `kinema-moves` crate is the native 2D motion vocabulary — 13 recipes —
being wired to `kin moves` (`list|show|apply`), with a skill and a capabilities entry.
It is uncommitted and not wired today; its fate (wire and commit, or drop before the 3D
work starts) is an explicit next step, not silent scope.

### Next steps, in value order

1. Write this amendment into `PLAN.md` (this section). Do not touch `PLAN-ORIGINAL.md`.
2. Decide the fate of `kinema-moves`: wire `kin moves list|show|apply`, add a skill and
   commit it as the native 2D vocabulary, or drop it before starting 3D.
3. Build the `@kinema/compose` skeleton: one React composition, one headless Chromium
   frame renderer, one deterministic still, one lint rule for frame impurity.
4. Add native shape geometry: path shape kind, stroke, animatable size/radius; then the
   Apple-style vertical slice.
5. Add the 2.5D camera: camera node, Z, perspective, depth sorting, DOF, text in Z,
   exploded view; then the layered statue/grass/tree scene with original assets.
6. Build the reference probe: `yt-dlp` acquisition, frame extraction, cut/energy
   segmentation, shot ladder, `edit-plan.json`, `kin ref diff`.
7. Add the runtime skills (`composition-runtime`, `shape-language`, `layered-depth`,
   `reference-edit`) and new checks (`GRAPHIC-CUT`, `DEPTH-FLAT`) alongside the existing
   `EASE-FLAT`, `SHUTTER`, `HOLD-NONE` and `STAGGER`.
8. Ship the flagship demo: 20–30 seconds, one Apple-style insert, one layered 2.5D
   scene, 1080p60, deterministic, one command, checks clean, no Apple assets, no copied
   copy, no shot-for-shot remake.

### Open decisions and recommended defaults

| Decision | Options | Recommended default |
| --- | --- | --- |
| Composition runtime | React-based `@kinema/compose`, or Rust-native component model with no JS | **React** — open for user confirmation |
| First vertical slice | Apple-style 2D insert, or the layered 2.5D camera scene | **Apple-style 2D insert** (forces shape stroke/morph into the document model) |
| Full 3D priority | three.js mesh/glTF in the first milestone, or the 2.5D camera stage first | **2.5D camera first**, full 3D immediately after |
| Reference probe depth | cuts/timing/onsets, or motion direction/zoom in the first version | **cuts/timing/onsets** (reliable; motion estimation comes later) |
| Install posture | should `kin doctor` install `yt-dlp`/ffmpeg, or only report commands | **report only** — no auto-install without the user's say-so |

## Story layer

A film needs a script before it needs motion. The story layer puts that script inside the
document, so a beat's claim and its proof are checked like any other part of the file.

- **Model.** `Doc.story` is optional and skipped when absent, so older documents and golden
  hashes are unchanged. It holds `beats`, in play order. A `Beat` has an `id`, a `role`
  (`hook`, `problem`, `action`, `proof`, `cta`), a one-sentence `claim`, a `proof`, a `start`
  and `duration` in seconds, and optional `comp`, `metaphor` and `note`.
- **Proof.** `proof.kind` is `artifact` (a real product output is shown), `cause-effect` (an
  input visibly causes an output), `number` (a measured figure is shown, with a `ref` source),
  `comparison`, or `none`. `proof.what` says what the viewer sees. A beat with no proof is
  decoration.
- **Ops.** `set-beat` inserts or replaces by id (an `index` places a new beat); its inverse
  restores the old beat or removes the new one. `remove-beat` is undone by putting the beat back
  at its index. `move-beat` reorders by position and is undone by moving back. Removing the last
  beat clears the story, so undoing the first beat restores the document exactly.
- **Checks.** `kin story check` runs five detectors: `STORY-PROOF` (error: a beat with no proof,
  an empty proof or an empty claim), `STORY-CLAIM` (warn: long, multi-sentence or vague claims),
  `STORY-ARC` (warn: no hook, action or proof, or cta, or roles out of order), `STORY-REAL` (warn:
  under 40 percent of beat time shows real evidence) and `STORY-TIME` (warn: a beat that disagrees
  with its comp's length, or beats that overlap or leave a gap over 0.1 s).
- **Animatic.** `kin animatic --comp main -o sheet.png` renders the main comp at the midpoint of
  each beat, tiles the frames in order, and prints each beat's claim, proof and timing, with the
  share of time per proof kind. A beat whose comp is still empty is a grey slate marked
  `placeholder`. The animatic is for sign-off before anything is animated.
