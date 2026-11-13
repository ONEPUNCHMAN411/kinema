# Kinema — session handoff, 2026-11-13 (session 2)

Supersedes [`HANDOFF-2026-11-13.md`](HANDOFF-2026-11-13.md), which is now stale in places
(it says `kinema-moves` is uncommitted and unwired; it is committed and wired). The approved
plan is still [`PLAN-ORIGINAL.md`](PLAN-ORIGINAL.md), verbatim and untouchable; the working
plan is [`PLAN.md`](PLAN.md), which now ends with the 2026-11-13 amendment.

## TL;DR

- `main` is **about 60 commits ahead of `origin/main`, nothing pushed**, clean working tree, no
  agents running, every track merged.
- Last verified on `main` at `9ffbf65`: **`cargo test` 646 passed, 0 failed; clippy
  `-D warnings` clean; `cargo build --release` OK.** (`packages/compose`: 91 tests, `tsc` clean.)
  Compose is now integrated as a layer source: `kin compose list|bake|add`, a `compose` asset
  kind baked to a content-addressed PNG sequence under `.kinema/cache/compose/`, the
  `COMPOSE-STALE` advisory, `kc render --transparent`, `kc info`, `useTimeline()`. Needs `bun`
  and a system Chrome/Edge to bake; `kin render` itself never runs Chrome.
- Landed this session: `kin moves`, `unset-prop`, animatable shape size/radius/fill, shape
  stroke with trim and caps, rounded fill fix, path shapes, `@kinema/compose` v0, 17 detectors,
  `kin assets verify` / `kin license` / `kin credits --emit`, `kin ref probe|diff|acquire|doctor`,
  keyframable time remap plus `kin retime`, the 2.5D camera plus `kin camera`, the PLAN amendment.
- A spec-vs-code audit (taken before most of this landed) found about 50 done, 30 partial, 33
  missing. Still open: full 3D, colour management/EXR, asset search and capture, text depth,
  compose integration. See "Gaps" (items closed afterwards are listed there).
- The free delegate backend (Token Harbor) went down mid-session and the user chose Claude
  haiku subagents; those then hit the 5-hour usage limit once and were resumed. See "How work
  was run".

## What landed on main, in order

| Commit | What |
|---|---|
| `c57b6d3` | `kinema-moves` crate (13 recipes), `kin moves list\|show\|apply`, capabilities entry, `motion-moves` skill content in `motion.json`, README. Plus **`unset-prop`** op and leaf-creating `set-prop` (below). |
| `dc970fe` | PLAN.md amendment (composition runtime + 3D track) and the first 2026-11-13 handoff. |
| `0265b88` | Shape `size`, `radius`, `color` are real keyframable properties (`shape.size`, `shape.radius`, `shape.color`), backward compatible. Committed by an agent that then crashed; verified afterwards (488 tests). |
| `3be4775` / `cea9840` | Shape **stroke**: width, color, `trim_start`, `trim_end`, cap `butt\|round`; fill now optional; new `crates/kinema-raster/src/shape.rs`. |
| `0fb38c4` (merge) | **`@kinema/compose` v0** in `packages/compose/` (45 files). |
| `5316fee` (merge) | Detectors **LOUD, CUT-TIMING, JUMPCUT** (17 total), fix_ops for MATTE-COVER and EMPTY-COMP, rainbow PALETTE, codes-per-100px BANDING, title-safe and busy-media READ, README status line, stale `prop.rs` comment, PLAN counts. |
| `6377cb7` (merge) | **Rounded fill** (rect fill now honours `radius`; one golden changed: starter bar `d42ffd18...` to `734ed280...`, because the radius 4 ends are now round) and **path shapes** (`ShapeKind::Path`, points, closed, rounded corners, fill + stroke + trim, `shape.points` set-prop, typed errors, GPU parity). Example: `crates/kinema-raster/tests/fixtures/play_button.ops.json`. |
| `54150c9` (merge) | `kin assets verify`, `kin license`, `kin credits --emit`; optional `credit` field on `Licence`. |
| `d9ccb47` (merge) | `kin ref probe\|diff\|acquire\|doctor` (new crate `kinema-ref`). |
| `e771962` (merge) | **Time remap**: optional keyframable `media.time` (layer-local seconds; replaces speed and offset), `kin retime`, advisory detector `RETIME-AUDIO`. |
| `281fded` (merge) | **2.5D camera**: `Transform.z`, `Comp.camera` (position, focal, focus_z, aperture), `set-camera` op, projection and far-to-near depth sort, depth of field, `DEPTH-FLAT` and `CAMERA-INSIDE` advisories, `kin camera create\|push\|explode`. |

### `set-prop` / `unset-prop` (core contract change, read this)

`set-prop` used to fail with NotFound when the target leaf was omitted from the serialized
doc (an optional leaf such as `transform.scale` on a layer whose transform is `{}`). Motion
recipes need to write such leaves. Now:

- `set-prop` **creates the leaf if its parent object exists**; a path that is not a real
  schema property still fails with `that path is not a property of this document`, leaving
  the doc unchanged.
- New op **`unset-prop {path, reason}`** removes a leaf. It is the inverse of a creating
  `set-prop`, and a removal's inverse is the `set-prop` restoring the old value. Unsetting an
  absent leaf is a harmless no-op. This keeps the "every op has an inverse" contract.
- Known hole: `unset-prop` on an array-index final segment (for example `transform.anchor.0`)
  is a silent no-op, and no test covers it.
- `set-prop` only creates a leaf whose **parent exists**. So `shape.stroke` must first be set
  as a whole object before `shape.stroke.width` is addressable.

### `kinema-moves`

13 deterministic recipes (`push-in`, `slow-push`, `crash-in`, `pull-back`, `aerial-pullback`,
`arc-left`, `orbit`, `vertigo`, `bullet-time`, `impact-punch`, `whip-left`, `rise`, `rack-in`).
`kin moves apply <id> --comp C --targets L1,L2 --at T --duration D [--intensity X]` emits
`set-prop` ops with absolute keyframes; it does not mutate the doc. Only move/scale/roll/
opacity; no camera, depth, morph or 3D. `bullet-time` only works on frozen sources.

### Shape stroke

Anti-aliased signed-distance stroke for Rect (with corner radius) and Ellipse, trim by
arc length, round and butt caps. GPU tier gets the shape pixels from the CPU draw path, so
stroked shapes have parity (a test shows max channel diff 0 on a real adapter).

**Known bug being fixed in flight:** the rounded **fill** ignores `radius` (the fill rasterizer
has no radius parameter), so a rounded pill has square fill corners under a round stroke.

### `@kinema/compose` v0 (`packages/compose/`)

Clean-room React + three.js runtime. **No Remotion anywhere** (verified by grep of
`package.json`, `bun.lock`, source). Verified: `bun test` 85 pass, `bunx tsc --noEmit` clean,
byte-identical PNGs and manifests across two renders (real Chrome).

Provides `Composition`, `Sequence`, `Series`, `Fill`, `Stack`, `useFrame`, `useVideoConfig`,
`interpolate` (+ easings, cubic-bezier), closed-form `spring`, `stagger`, seeded `random`,
`Audio`, `Img`, `delayRender`/`continueRender`, `ThreeCanvas`, CLI `kc list|still|render|lint`
(`bun packages/compose/bin/kc.ts ...`), JSON errors with stable codes (`NO_CHROME`,
`RENDER_TIMEOUT`, `FRAME_OUT_OF_RANGE`, `IMPURE_API`), and `examples/apple-insert.tsx`.

Gaps: `useTimeline()` from the amendment is not implemented; `<Video>` is a typed stub that
fails with `VIDEO_EXTRACTOR_MISSING`; `kc lint` is a token scan and ignores `${...}`
placeholders; fonts are not loaded by the runtime (callers wrap loading in `delayRender`);
entries outside the package must resolve `react` and `@kinema/compose` themselves. It is
**not yet wired into Kinema** as a layer source (the amendment's "one document, one timeline"
integration is still to do).

### Detectors (17 now)

New: `LOUD` (reuses `kinema-audio` LUFS, adds true-peak wrapper; fix_op sets `audio.gain_db`),
`CUT-TIMING` (advisory, cuts >6 frames after dialogue ends within 1 s), `JUMPCUT` (advisory;
rotation under 30 degrees and x-scale change under 30% as a stand-in because there is no
camera). Honest limits: beat-grid/onset rule for CUT-TIMING not implemented (spec gives only
the dialogue threshold); out-of-Rec.709 skipped (colour is 8-bit sRGB, cannot leave gamut);
READ busy-area is approximate (checks crate does not read pixels); HOLD-NONE stays advisory;
nested-comp audio is not measured by LOUD. PLAN.md's status column still shows LOUD as P5 and
CUT-TIMING/JUMPCUT as P3; only counts were edited.

## Branches and worktrees

Nothing is in flight. Every `track/*` branch is merged into `main`; their worktrees under
`C:\Users\user\Downloads\projects\kinema-wt\` are disposable (`git worktree remove <path>`;
the branches can be deleted after that). Two reference-only branches exist:
`wip/shape-partial` (first broken stroke attempt, does not compile) and
`worktree-agent-a51ae361e987eb0f8` (`ddff365`, snapshot of an old GPU render-path worktree; the
same feature is on main as `7722daf`, so do NOT merge it).

**To merge a future branch:** the main checkout must be clean, then
`git merge --no-ff track/<name>`, then run the verification commands below on `main` yourself.
`Cargo.lock` conflicts are fixed with `git checkout --ours Cargo.lock && cargo build`;
`crates/kinema-cli/src/main.rs` conflicts have always been additive (module list, verb
dispatch, `positionals()` flag list, capabilities lists, the `help()` verb list): keep both.
If an agent died, inspect its worktree (`git -C <wt> status --short`,
`git -C <wt> log --oneline main..HEAD`) before relaunching, or resume it with SendMessage.

## New behaviour and its limits (read before building on it)

- **Rounded fill and paths:** path points are pixels from the layer box's top-left, straight
  edges only (curves are future work), points are not keyframable, the three invalid-path errors
  (`bad-path-points`, `bad-path-coords`, `bad-path-fill`) carry no `fix_op`, and path fill is
  O(pixels x edges) with no culling.
- **Assets verify:** measures digest, decode, size, cover scale, alpha, blank frames, exact and
  near duplicates (dHash distance 5 or less), licence and credit completeness, unused assets.
  NOT measured (listed in `not_measured`): burned-in text, watermarks, NSFW, licence URL
  resolution, scene fit. Duplicates are only found among the selected assets, the upscale check
  ignores layer scale, video verification was not tested on a real video, and
  `LicenseRef-Proprietary` is not an accepted id.
- **Reference probe:** the smoke check on the first 20 s of `ref1.mp4` found cuts at 6.0, 7.0 and
  10.0 s. The 10.0 s cut matches the earlier handoff list (9.98 s); **6.0 and 7.0 s look like
  false positives** from object-level transitions on the phone mockup, so the classification
  thresholds in `crates/kinema-ref/src/analyze.rs` need tuning on real footage. The full 3:00
  (13 expected cuts) was not run. Audio in that file could not be decoded (reported in the
  output). Memory is about 60 KB per sampled frame; use `--max-seconds` or a lower
  `--fps-sample` on long files.
- **Time remap:** `media.time` is evaluated in layer-local seconds while other props use comp
  time. `kin retime` emits dense per-frame linear keys (Prop has one ease per track); a freeze
  grows the layer and the comp keeps its length. Nested comp layers cannot be retimed (no media
  fields). Audio does NOT follow a ramp (the mixer has no rate control); `RETIME-AUDIO` flags it.
  No pixel-level freeze test (no synthetic video fixture) and no end-to-end run of `kin retime`
  on a real project.
- **2.5D camera:** layers are flat planes facing the camera, with no per-layer 3D rotation, no
  meshes and no lights. Projection is about the image-plane centre; default focal is 1.2 x comp
  width; the default camera sits one focal length in front of the comp plane. Paint order is far
  to near when a camera exists; layers at or behind the lens are skipped. The DOF circle of
  confusion is `aperture x focal x |1/d_focus - 1/d|`, capped at 48 px, a box-blur
  approximation. Under a camera, solids and text glyphs follow the projected scale; without a
  camera, text still ignores `transform.scale` as before. Not tested: image and video layers
  under a camera, DOF on matte sources; the DOF look was only checked by a variance test.

## Gaps against the original spec (audit of 2026-11-13, taken BEFORE most tracks above landed)

Closed since the audit: shape language (path, stroke, rounded fill; mask path morph and curves are still open), time remap, 2.5D camera and DOF, LOUD/CUT-TIMING/JUMPCUT, asset verify (partial by design), the reference probe, and `@kinema/compose` v0 (not yet integrated). Still open: items 1 (the full 3D part), 3, 5, 6, 8, 9 and 10 below.

Counts: ~50 DONE, ~30 PARTIAL, ~33 MISSING. Impact-ordered:

1. **No 3D or camera**: no Z, depth sort, DOF, perspective, three.js scenes, particles,
   tracking. The flagship demo's layered 2.5D half cannot be built yet.
2. **Shape language** (in flight): path, stroke done, mask path morph still missing, curved
   path segments missing.
3. **`@kinema/compose` not integrated**: no layer-source bridge into the document, no
   `useTimeline`, `<Video>` is a stub, no props registry, no parallel or chunked render.
4. **No time remap**: `media.speed` is a constant; no ramps, reverse, or freeze.
5. **No colour management**: no EXR, OCIO, HDR, working-space transform; the
   `colour-pipeline` skill describes a chain the engine cannot run.
6. **No `assets search`, no capture, no HTTP**: `kin capture` returns `not-implemented`.
7. **Asset `verify`** (in flight, partial by design).
8. **Text is thin**: 5 families (10 faces) of the spec's ~40, no wrapping, two animation
   kinds, no `font add`.
9. **Missing infrastructure**: no MCP server, HTML/TSX frontends, Blender bridge, OTIO/Lottie,
   node graphs (`Prop.graph` returns `not-implemented`), fast tier, 8 GB tiling, and none of
   the spec's CI goldens, play==render check, or A/V clapper check.
10. **CLI spelling deviations** from the spec: `type set --scale`, `typeface recommend
    --for/--roles`, `--at 0:12` timecodes, `library promote`, a `transitions` verb,
    `font add`, `palette from brand|video`. Behaviour mostly exists, names differ.

Capability lists as verified: layer kinds (solid, text, shape, image, video, audio, comp,
adjustment); blend modes (normal, screen, multiply, overlay, add); effects (blur, glow,
drop-shadow, exposure, contrast, saturate); ops (18 with `unset-prop`); export PNG, MP4
H.264+AAC (Media Foundation), AV1 via rav1e, WAV; import PNG/JPEG/BMP and several audio
formats, video through Media Foundation. No ProRes, EXR, WebM, GIF, WebP, SVG.

Where Kinema leads other tools: one typed document with an op journal and inverses, CAS
writes, typed errors with `fix_op`, 17 craft detectors, deterministic frame cache, licence
datablocks with a credits gate. Where it trails: feature depth versus After Effects (3D,
paths, time remap, effects), Remotion/Motion Canvas (React components, props, parallel
render), Blender (3D, EXR), Rive/Lottie (vector morph), Resolve (grading, codecs).

## Next steps, in value order

1. **Compose follow-ups** (the bridge itself is DONE, commit `9ffbf65`): a real `<Video>`
   component (it is still a typed stub), props animated across time, a live preview, and making
   `COMPOSE-STALE` notice source edits (today only `kin compose bake` sees them, via `kc info`).
2. **Flagship demo** (20-30 s, one Apple-style insert plus one layered 2.5D scene, 1080p60,
   deterministic, one command, checks clean, no Apple assets, no copied copy, no shot-for-shot
   remake). Paths, stroke, camera, retime and compose all exist now; building it will expose the
   real gaps. Do this soon.
3. **Tune the reference probe** on the full 3:00 and the 14:58 reference, fix the 6.0/7.0 s false
   positives, then use `kin ref diff` to score the demo against its reference.
4. **Measurable visual checks** so agents can verify without seeing: `GRAPHIC-CUT`, plus
   perceptual checks on camera scenes (`DEPTH-FLAT` exists).
5. **Camera follow-ups**: image/video layers under a camera, matte DOF, per-layer 3D rotation
   (needs projective rasterization), a camera recipe family in `kinema-moves`; then full
   three.js 3D (meshes, glTF, lights) per the amendment, then the Blender bridge.
6. **Colour management and EXR**, then **asset search** (the `kinema-net` governor exists, there
   is no HTTP yet), then **capture**.
7. **Text depth**: more families, wrapping, per-glyph animators. Adding fonts means downloading
   OFL font files; ask the user before fetching anything.
8. **Shape follow-ups**: curved path segments, mask path morph, keyframable points, `fix_op` on
   invalid-path errors, spatial culling for big paths.
9. **Spec CLI spelling deviations and remaining infrastructure**: `type set --scale`,
   `typeface recommend --for/--roles`, `--at 0:12`, `library promote`, a `transitions` verb,
   `font add`, MCP server, OTIO/Lottie, node graphs, the spec's CI (goldens, play==render,
   A/V clapper).

## Decisions taken without the user (defaults; revisit if wrong)

The user said to continue and fix the gaps, so these recommended defaults from the PLAN
amendment were applied. None of them is user-confirmed:

- Composition runtime is **React-based** (`@kinema/compose`), not Rust-native.
- First vertical slice is the **Apple-style 2D insert**, then the 2.5D camera, then full 3D.
- Reference probe starts with cuts/timing/onsets plus object-level insert detection.
- `kin doctor` / `kin ref` only **report** install commands for yt-dlp and ffmpeg; nothing is
  auto-installed.

Still genuinely open: whether first-milestone full three.js mesh/glTF 3D is required, and
whether the compose runtime should stay React or become a Rust-native component model.

## How work was run (read before starting more agents)

- Main-session rule from the user: delegate, do not do the work directly. Preferred path was
  the `th-delegate` MCP (`delegate_start` plus the `Monitor` watch command it returns).
  **Token Harbor stopped responding mid-session** (~21:22 local): all runs hung and both models
  timed out on a 90 s ping with 0 turns, with no `fallback: haiku` signal. The user then
  explicitly chose **Claude haiku subagents**, which draw on their Claude usage. Check whether
  Token Harbor is back before reusing it (`delegate_start` a trivial "reply pong" job with
  `max_turns: 3`, `timeout_s: 90`).
- Delegate lessons: the blocking `delegate` tool now requires a `job` field; use
  `delegate_start`. Free models burn turns fast (60 and 120-turn runs ended mid-fix), and one
  run crashed with "Prompt is too long" after re-reading huge files. Give every agent explicit
  context-discipline rules (never read a whole file over ~300 lines, grep then read with
  offset/limit, tail cargo output) and small scoped stages. A run showing 0 turns for many
  minutes is hung; cancel and relaunch.
- Isolation: every parallel track gets its own git worktree and branch under `kinema-wt/` so a
  half-broken build in one cannot block the others. Agents commit locally on their branch only.
- Agents have left broken or partial states several times (a call to an undefined function, a
  half-written rasterizer). The main session re-ran tests, clippy and the release build itself
  after each merge.

## Contracts that must not drift

Unchanged from the earlier handoff and still binding:

- Headless and agent-only; every surface is a tool call, a schema or a checkable result.
- One typed document; code frontends compile to it.
- Stateless calls; CAS writes with `--expect-version`.
- Errors are `{code, message, hint, fix_op, doc}`; every op carries a `reason` and has an
  inverse (`unset-prop` exists to keep this true).
- Determinism: 90 kHz ticks, integer frames, no wall clock, no ambient randomness.
- Optimisations must be pixel-identical unless the old behaviour was a bug; say so with numbers
  when not (the rounded-fill fix may legitimately change one golden; it must be reported).
- Commit in larger coherent steps. **Footer, verbatim:** `🤖 Generated with Codebuff` and
  `Co-Authored-By: Codebuff <noreply@codebuff.com>`. Messages contain no backticks. This
  project convention was used for every commit this session.
- `PLAN-ORIGINAL.md` wins over `PLAN.md` and the README. Never edit it.
- Remotion is not MIT; keep it out of the dependency tree.

## Gotchas

- `Ease::parse` accepts only `linear`, `hold`/`step`, and `bezier(x1,y1,x2,y2)`.
- `positionals()` excludes known value flags; a new value-taking flag must be added there.
- `Transform` is 2D (`position`, `scale`, `rotation`, `anchor`); no z, no camera.
- `LayerKind` has no mesh, camera or light. `kinema-gpu` is a 2D compositor.
- `media.speed` is a constant per instance, not a time remap.
- `cargo fmt --check` already fails on `kinema-cli/src/main.rs` and `kinema-moves` at the base;
  that drift predates this session.
- The README says GPU output is "identical to the last bit" for the demo comp, while
  `capabilities` only guarantees "within a few 8-bit levels". Tighten the README wording.
- MiMo V2.6 cannot see images and hallucinated a contact-sheet description. Never ask a
  delegate model to describe an image or video.
- The reference-analysis media and the yt-dlp venv live in the main checkout's
  `target/ref-analysis/` (gitignored). `ref1.mp4` is the 3:00 Apple-style reference. Do not
  commit media. `yt-dlp` and `ffmpeg` are NOT on PATH.

## Verification commands

```bash
export PATH="$USERPROFILE/.cargo/bin:$PATH"
cd projects/kinema
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
# compose package
cd packages/compose && bun test && bunx tsc --noEmit
```

Baseline on `main` at `9ffbf65`: 646 passed, 0 failed (a few suites ignored by guards; three
consecutive `cargo test --no-fail-fast` runs agreed), clippy clean, release build OK, compose 91
passed and `tsc` clean (`bun install --frozen-lockfile` first in a fresh worktree).

**One unexplained transient failure:** the very first `cargo test` after merging
`track/compose-bridge` reported 1 failed (cargo stopped at 185 passed); it did not reproduce in
four later runs and the failing test was not captured. Suspects are the Chrome end-to-end compose
test (it shares machine state with any running browser) or a timing-sensitive test. If it
recurs, run `cargo test --no-fail-fast 2>&1 | grep -E "FAILED|panicked"` and fix the root cause.
