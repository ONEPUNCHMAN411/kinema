# Flagship demo: gaps found while building it

The flagship film (`packages/compose/examples/flagship/build.sh`) was built only from Kinema's
own verbs. Everything below is something that was awkward, missing, buggy or slow. Each entry
says what was tried, the exact command, what happened, severity (blocker, painful, cosmetic),
and a suggested fix. Severity is about the film: a blocker stopped a planned part from being
made, painful meant a workaround was needed, cosmetic meant the output looked worse.

## Sound

### G-01 `kin audio synth` and `kin audio mix` are documented but not in this build (blocker for sound) (WITHDRAWN: the verbs exist; the film was silent because no audio was added)
- **Withdrawn.** Checked with the release binary: `kin audio synth riser -o r.wav --seed 7` and `kin audio synth tick ...` write WAV files, and `kin audio mix --help` prints its usage. The original `not-implemented` text came from a stale binary. One small issue remains: `kin audio --help` (the bare group) returns `not-implemented` rather than a usage listing.
- Tried: `kin audio synth riser -o r.wav --seed 7` (the README's Usage section).
- Command: `kin audio --help`, `kin op --help`.
- Result: `{"error":{"code":"not-implemented","message":"`kin audio` is not in this build",
  "hint":"`kin audio info <file.wav>` measures a file now; `hear`, `compare` and `mix` land in P5"}}`.
  `kin capabilities` lists `audio.decoders: [wav]` and only the measures; there is no synth verb.
- Severity: blocker for the requested synthesized bed and hits. The film is silent. Logged, not
  worked around: no audio file was generated outside Kinema.
- Fix: either build `kin audio synth` and `mix` (P5), or remove them from the README Usage block
  so the docs match the binary. Today the README describes verbs that the binary refuses.

### G-02 The MP4 has no audio track (blocker for sound, follows from G-01) (WITHDRAWN as a blocker: audio muxes into the MP4)
- **Withdrawn.** The render verb muxes audio. Working command, verified: `kin render --project . --audio raw -o out.mp4` with an audio asset (`set-asset` kind `audio`, path to the WAV) and an audio layer (`insert-layer`, kind `audio`, `audio.role` `bed`). The MP4 then has a `soun` track; `--audio none` gives none. `--audio mix` (the default) mixes dialogue, bed and sfx layers by role. Raw mode does not normalise.
- Command: `kin render --project . --frames all -o kinema-flagship.mp4` with no audio layer.
- Result: a silent H.264 file. `kin check` LOUD and CUT-TIMING skip because there is no audio.
- Fix: G-01.

## Compose bridge

### G-03 A composition entry outside `packages/compose` cannot import React (painful)
- **FIXED in 5e435b8.** The bundler resolves bare imports from the package (`packages/compose/src/render/bundle.ts`).
- Tried: `packages/compose`-free location, `examples/flagship/insert.tsx` at the repo root, which
  imports `../../packages/compose/src/index.ts`.
- Command: `bun bin/kc.ts render examples/flagship/insert.tsx --comp flagship-insert --frames 0-2 --out X`
  (run from `packages/compose`). Also `kin compose bake --project . insert`.
- Result: `Could not resolve: "react/jsx-dev-runtime". Maybe you need to "bun install"?` Bun
  resolves bare imports from the entry file's own directory, and the repo root has no
  `node_modules`. The entry was moved under `packages/compose/examples/flagship/` to work.
- Fix: the bundler (`src/render/bundle.ts`) should pass `packageDir` as a resolve root or
  `nodePaths` so any entry resolves the package's dependencies. Until then the docs must say that
  entries live inside the compose package.

### G-04 A bundle failure is reported as `RENDER_FAILED: Bundle failed`, with the cause hidden (painful)
- **FIXED in 5e435b8.** A bundle failure throws `ENTRY_BUNDLE_FAILED` with the bundler messages (`file:line: message`) in `message` and `details.messages`.
- Command: `kin compose bake --project . insert` (with the G-03 bad import), then
  `kin compose bake --project . insert --verbose` (the flag is rejected without a value, so it
  looks like `--verbose` is a switch but it takes a boolean).
- Result: `{"code":"compose-render-failed","message":"Bundle failed","hint":"re-run with --verbose
  to see the page console"}`. The page console does not contain the bundler's message. The real
  text (`Could not resolve: react/jsx-dev-runtime`) only appeared when Bun was called directly.
- Also: `ENTRY_BUNDLE_FAILED` exists in `src/render/bundle.ts` with the messages, but the
  `Bun.build` rejection reaches the caller as `Bundle failed` and is never mapped.
- Fix: catch the `Bun.build` rejection in `bundle.ts`, and include `AggregateError.errors` in the
  error. Make `--verbose` a flag (`kc render ... --verbose`, no value) and document it.

### G-05 `kin compose add` stores the entry as an absolute path (cosmetic)
- **FIXED in 01a4999.** The entry is stored relative to the project, with `..` where it is reachable, and absolute only on another drive.
- Command: `kin compose add <abs path> --comp flagship-insert --as insert ... -o compose.ops.json`.
- Result: the asset records `entry` as `C:/Users/.../insert.tsx`. Moving the repo, or running the
  film from another checkout, breaks the bake (`entry not found`), and `build.sh` must pass the
  absolute path to every step.
- Fix: store the entry relative to the project's directory when it is inside it, and resolve it
  against the project on bake.

### G-06 A second `compose add` into the same layer id fails with a stale asset (cosmetic)
- **FIXED in 01a4999.** A second `compose add` into the same layer id is a journaled delete then insert in one apply.
- Command: `kin compose add ... --layer insert` twice in one project.
- Result: `duplicate-layer`, and the bake then reads the first entry. Fine as a guard, but the
  error does not say to remove the old layer. Hint improvement only.

### G-07 Compose text is outside every craft detector (painful)
- The act A bubble uses `Lato, Helvetica, Arial` in CSS. In the baked PNG the face is whatever
  Chrome resolves, not the bundled Lato, so TYPE-FAKE and the font family check cannot see it.
  `kin check` reads only the document: a baked composition is a `video` layer with no text.
- Severity: painful. The copy's type could be off-scale or a fallback face and nothing would say so.
- Fix: the compose renderer should load the document's bundled fonts (`kin fonts`) by `@font-face`
  from `assets/fonts`, and `kin compose add` should record the families it used so the checks can
  compare them with the bundled list.

## Document, validation and errors

### G-08 A `solid` with a `gradient` still requires `color` (painful)
- **FIXED in 1fc84fc.** `solid.color` is optional when a gradient is present (the first stop stands in); neither is a typed error.
- Command: `kin apply --ops core.ops.json` with `"solid": {"gradient": {...}}` and no `color`.
- Result: `{"error":{"code":"invalid-op","message":"missing field `color`"}}`. The schema lists
  `color` and `gradient` as optional under `solid`, and the message does not say which op or
  layer failed.
- Severity: painful. Worked around by adding a `color` equal to the first stop. The schema and
  the Rust struct disagree.
- Fix: make `solid.color` optional in the Rust type (fall back to the first gradient stop), or
  mark it required in the schema. Name the op index and layer id in `invalid-op`.

### G-09 A scalar `transform.scale` on a solid is accepted by `apply` and fails only at render (painful)
- **FIXED in d53a665.** `apply` refuses a wrong-shaped transform value with `invalid-prop`, naming comp, layer, property and shape; validate reports it for documents on disk.
- Command: `set` of `"transform": {"z": 1500.0, "scale": 1.7}` on a solid, then
  `kin render --project . --frame 480 -o x.png`.
- Result: `invalid-doc: property is not a pair of numbers`. `kin apply` returned `ok`, and
  `kin check` did not flag it. Nothing names the layer. Found by bisecting frames.
- Severity: painful. It cost a full debugging pass.
- Fix: validate prop shapes when the op is applied (scale must be a pair, colour a colour), and
  make `invalid-doc` name the comp, layer and property. `kin check` should report a prop that
  will not render.

### G-10 `kin check` only checks one comp, silently, and an unknown comp is not an error (painful)
- **FIXED in f2e81d2.** `kin check` checks every comp by default and tags each finding with `comp`; `--comp` restricts; an unknown id lists the valid ones.
- Command: `kin check --project . ` (default `main`), then `kin check --project . --comp nope`.
- Result: the default run checked only `main`, so the 13-second act B comp was never checked by
  `build.sh` at first. `--comp scene` then reported 5 LOOK-DRIFT, TYPE-SCALE, READ, STAGGER and
  EASE-FLAT findings. `--comp nope` returned `ok:true`, `counts:{}`, no error.
- Severity: painful for a multi-comp film (hides defects), cosmetic for the unknown comp.
- Fix: `kin check` with no `--comp` should check every comp in the doc (or print the list it
  checked), and an unknown comp id should be `not-found`.

### G-11 `kin new` has no fps option (cosmetic)
- The scaffold is 30 fps. `kin apply --ops` with `set-prop fps [60,1]` works, but the scaffold
  also leaves a starter comp (`main`, a title and a rule) that must be deleted with `delete-comp`.
- Fix: `kin new <dir> --fps 60 --size 1920x1080 --empty`.

## Camera and 2.5D

### G-12 `kin camera explode` assigns depths in layer-list order, not in depth order (blocker for a correct exploded view)
- **FIXED in 9c8acea.** Explode ranks planes by current camera z (nearest first), independent of list order.
- Command: `kin camera explode scene --spread 900 --at 9 --duration 1.5 -o explode.ops.json`
  on a scene whose list runs far to near (sky first).
- Result: the first listed layer (the sky, the farthest) was moved to depth 0 (the comp plane, the
  nearest), and the black ground solid that sat at 2600 moved to depth 0 and covered the frame.
  The explode order is the list order, not the depth order.
- Workaround used: the list is reversed in `make-ops.ts` (near to far), and the black ground is a
  solid in the main comp under the scene, out of the explode.
- Fix: `explode` should sort layers by their current depth, far to near, and keep their order.

### G-13 Projection magnifies about the frame centre: a layer placed high in frame flies off it during a dolly (painful)
- Tried: title at `position [960, 240]`, depth -500, dolly from -2304 to -1250.
- Result: at the end of the push the factor is 3.07, so the title's screen y is about -34, off
  the top. Not an error; it is only visible in the still.
- Workaround: title on the centre line (`y 540`), a smaller size, a shorter dolly.
- Fix: a verb that places a layer at a screen position at a given depth (or a `screen` anchor),
  so a layer can be laid out in screen space and stay there through a dolly. Also a `kin probe`
  line for the projected screen box of each layer. The probe already has `bbox`; print it for
  projected layers.

### G-14 Depth of field: `aperture` has no reference scale, and the blur is heavy at small values (cosmetic)
- `aperture 14` made the whole frame soft; `aperture 4` is still soft at the planes behind focus.
  The README gives the formula but no picked value; the choice was by eye, one still at a time.
- Fix: a `kin camera dof --focus <layer>` helper that picks aperture from a target blur in px.

### G-15 Path shapes have no curves, so statues and round forms are faceted (painful)
- The statue body is a 19-point polygon and the head a 24-point polygon. At 1080p the head edge
  shows facets and the silhouette reads as a low-poly model, not a classical figure.
- Known (README: curved path segments not built). Logged here as the largest craft gap for
  the 2.5D half: without cubic segments the "statue-like silhouette" cannot look professional.
- Fix: cubic segments in `shape.points` (`[x,y]` plus two control points), and points keyframable
  so the ring can morph into the play triangle.

### G-16 Native shapes cannot cast a soft shadow without a modifier that the film does not add (cosmetic)
- The brief asks for soft shadows. Native `dot`, `ring` and `play` have none. `drop-shadow` exists
  as a modifier (`set-modifier`), and was not added to these layers in this build. Only the
  compose bubble and pill have CSS shadows.
- Fix: a `soft-shadow` shorthand or a default look preset, so a shadow costs one op.

### G-17 Explode and the dark ground: the sky fade is the only thing that reveals the ground (cosmetic)
- The dark ground is a solid in the main comp under the scene, faded in by hand. A `kin camera
  explode --ground <colour>` would keep this inside the camera.

## Detectors

### G-18 LOOK-DRIFT flags every landscape colour in act B against the act A accent (painful)
- **FIXED in 1a90b23.** A comp can carry its own `look` (set with `set-prop comp:<id>/look`); LOOK-DRIFT uses it when present.
- `kin check --comp scene` reported 5 LOOK-DRIFT findings: the greens, the sky blue and the stone.
  The look is one accent for the whole document. The 2.5D scene is a landscape palette by design.
  The detector's fix_op would recolour the landscape to the accent hue, the wrong picture; the
  build applies it anyway and the result is judged in the final report.
- Fix: a look per comp (or an exemption for natural colours), so a comp can declare its own
  palette and the detector measures against that.

### G-19 EASE-FLAT: fix_ops replace a symmetric ease with a fast-out one for a 0.45 s fade (cosmetic)
- `kin check --fix` changed the dot's opacity ease and two others to `bezier(.2,.9,.1,1)`. For a
  short fade the change is right, but the detector counts any symmetric ease on any move over
  200 ms, so a 0.45 s fade out is "long". Acceptable.

### G-20 READ and TYPE-SCALE fixes on the scene title (cosmetic)
- The scene check (`kin check --comp scene`) asked for 119.21 px on a 150 px title (TYPE-SCALE).
  The title was later set to 96 px by hand, off the scale, so a detector finding stayed open;
  see the final check output in the report.

## Rendering and speed

### G-21 Single frames are fast; the MP4 path is the cost (measured, not a gap by itself)
- A 1080p still of act B takes about 74 ms (`kin render --frame`). The full MP4 is recorded in the
  final report with its wall time.

### G-22 Withdrawn
- First written as "render cannot name a comp". `kin capabilities` shows `render --comp <id>` and
  `check --comp <id>` both exist, so this was not a gap. Kept here so the numbering stays stable.

## Things that worked and are worth recording

- `kin camera push` and `kin camera explode` emit ops with a `reason`, apply cleanly, and
  `kin undo` can reverse them.
- `kin compose add` plus `kin compose bake` gave a 270-frame, 1920x1080 alpha bake in about 12 s,
  and `kin render` then sampled it as a video layer with no extra code.
- `kin check --fix` reached a fixpoint with EASE-FLAT removed and nothing else changed.
- Stroke trim on an ellipse draws the ring from 12 o'clock as the brief asks.
