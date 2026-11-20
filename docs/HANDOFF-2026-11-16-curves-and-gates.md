# Handoff: curves, gates, cue placement and the two renderers (2026-11-16)

State of the work described in `PLAN-QUALITY-AND-STUDIO.md`, phases 1–4, plus the cue-placement
gap that phase 3 left open. Nothing is committed; the worktree carries this plus the earlier v3
changes. Continued in `HANDOFF-2026-11-16-skills-and-studio.md`: the brief artefact, `kin requests`,
and the studio (phase 5), which this document lists as not built.

## What landed

**1. Curve science from the two Premiere packs** (`crates/kinema-moves/src/curves.rs`,
`crates/kinema-moves/assets/curves.json`).

- A reader for `.prfpset` (`<Keyframes>` tuples, 254,016,000,000 ticks/second) and a fitter that turns
  Premiere's influence/speed handles into a cubic Bézier, scored by residual against the sampled
  curve. Both candidate field maps are scored over a whole pack and the better one wins, so the map is
  proven rather than assumed.
- Catalogued: **21,332 segments**, 98.7 % explained by the compositor model (the rest are discarded, not
  guessed). Measured families: bell 20,575, glide 325, settle 80, flat-start 67, snap-out 16,
  **linear 0**. Timing bands: impulse 3,486 segments (median 2.5 f), snap 81 (11 f), move 9,698 (35.8 f),
  hold 7,798 (116 f).
- `kin moves curves --from <pack> [--from …] [--field-map auto|a|b] [--min-count n] [-o out.json]` decodes
  and prints the catalogue; `kin moves presets` prints the timing bands and the bundled curves.
- New skill `motion-curves` (`crates/kinema-taste/assets/skills/motion-curves.json`, registered, 29
  bundled skills): three tables, five anti-patterns, one worked example, four asserts (`EASE-FLAT`,
  `MOTION-KINK`, `MOTION-ABRUPT`, `STAGGER`), three sources. A test asserts the catalogue contains
  numbers and no pack bytes.

**2. The motion manifest** (`packages/compose/src/runtime/motion.ts`, `render/motionManifest.ts`,
`render/renderer.ts`, `runtime/browser.tsx`). Every bake writes `motion-manifest.json` next to the
frames: per frame, each layer's matrix (stride 3). Schema `kinema.compose.motion/1`.

**3. Gates that read it** (all in `crates/kinema-checks/src/`):

| module | codes | source of truth |
|---|---|---|
| `layout.rs` | `LAYOUT-OVERLAP` (>12 % of the smaller box), `LAYOUT-CLIP`, `LAYOUT-SAFE` (5 %), `LAYOUT-CROWD` | `text-manifest.json` |
| `camera.rs` | `CAMERA-FROZEN` (three identical frames), `CAMERA-LINEAR` (speed CV < 5 %), `CAMERA-ACCEL` (>2.5× step), `CAMERA-ROLL` (>3°/s) | bake `manifest.json` hashes + `motion-manifest.json` |
| `cue.rs` | `CUE-ALIGN`, `CUE-SILENT` | `kin events`' events: cuts at each shot's entry, type arrivals from the text manifest |
| `light.rs` | `LIGHT-SUN`, `LIGHT-KEY`, `LIGHT-ENV`, `LIGHT-EXPOSURE`, `LIGHT-SPEC` | `assets/scenes/<name>.json` |
| `palette.rs` | `PALETTE` (saturated hue families, saturated field) | the baked frames' pixels |

Panel occlusion is out of scope and says so in `layout.rs`'s header. `CUE-SILENT` grades cuts only,
and not in a comp with no audio.

**4. Cue placement from the event stream** (`crates/kinema-cli/src/cue_events.rs`,
`crates/kinema-cli/src/events.rs`). This is the gap phase 3 left: the gate could grade placement but
nothing could produce it.

```sh
kin events --project <dir> --comp main --out events.json
kin audio cue --events events.json --pool assets/audio --project <dir> \
    --ops cue.ops.json -o cue.sheet.json
kin apply --project <dir> --ops cue.ops.json
```

- `kin events` now reports `entry_t` / `entry_frame` / `exit_t` on every cut (the midpoint is still
  `t`, where a transition is half done) and an `arrivals` array with each run's block and small flag.
  Both the placer and `CUE-ALIGN` read those, so the two cannot disagree about what a cut is — which
  is exactly what went wrong on the first attempt: cues were placed on join midpoints and the gate
  graded shot entries, 0.2 s apart.
- The placer puts a **hit** on each cut's entry (impacts on the louder half by energy at that frame,
  whooshes on the rest), **one tick per text block** on its first frame, and **one riser** into the
  last cut with its head trimmed to a two second lead. It emits the cue sheet for `kin audio master`
  and the `insert-layer` ops for `kin apply`, so no cue value is hand-written.
- Gains come from measurement: each file's own integrated loudness against the role table in
  `kin audio master` (−18 impact, −24 whoosh, −25 riser, −27 tick), plus a −2 LU headroom, so adding
  the sheet to a mixed film does not push the true peak past −1 dBTP.
- The gate changed in one respect only, and not in its windows: `CUE-ALIGN` now picks the nearest
  event **its role suits** as the anchor rather than the nearest event of any kind. A tick that lands
  on a type arrival in the same frame a shot enters was being failed for the cut being nearer. The
  windows are untouched (2 frames for ticks, 8 for hits, a 2 s lead for risers) and v3's authored cues
  still fail exactly as before.

**5. `kin review`** (`crates/kinema-cli/src/review.rs`): evenly spaced frames tiled into one sheet,
with each cell's frame and seconds as JSON: the loop that catches what a gate cannot.

**6. `kin blender`** (`crates/kinema-cli/src/blender.rs`, `assets/blender_render.py`): path-traced
frames through Cycles on the local GPU, built from the same scene spec the `LIGHT-*` gate reads.
`kin blender check` found Blender 5.1.1 at `C:\Program Files\Blender Foundation\Blender 5.1`. Verified
end to end: a 320×180, 16-sample demo frame rendered in 2.0 s with a real cast shadow and sky bounce.

**7. The three.js side of the same spec** (`packages/compose/src/three/sceneSpec.ts`, exported from
`@kinema/compose/three`): `parseSceneSpec` applies the `LIGHT-*` rules on the browser side (sun above
the horizon, a key that casts a shadow, a sky or an HDR, an exposure a camera has) and throws
`SCENE_SPEC_INVALID` with the reasons; `applySceneSpec` turns the spec into a sun with a real shadow
camera, a bounce fill, tone mapping and exposure. The spec is now read by three consumers: the gate,
the Cycles bridge, and the preview.

The demo `packages/compose/examples/scene-spec/lit.tsx` imports the fixture
`crates/kinema-checks/assets/scenes/avenue.json` — the same file `light.rs`'s test reads — and renders
a cube on a floor under its 24 degree sun. `target/scene-spec/lit.png/frame-000020.png` is the proof:
a sky, a lit cube, a cast shadow. Two real bugs were found by looking at that frame and are fixed:
the spec's exposure is in stops, which three's linear `toneMappingExposure` needs exponentiated (0
meant black at first), and the bounce fill is a fraction of the key rather than an absolute number.

**8. `PALETTE` measured from pixels** (`crates/kinema-checks/src/palette.rs`): each sampled pixel
becomes an Oklab chroma; pixels above **0.14** are binned by hue in 30° slices; a slice holding 10 % of
that mass is a *family*; more than one family is an error and more than 55 % of the frame above the
ceiling is a warning. Three frames per bake (first, middle, last), every 13th pixel. Measured chroma:
cobalt `#2B50FF` 0.259, coral `#FF5C39` 0.205, mint `#19C37D` 0.164, tinted neutrals 0.011–0.025.
`colour-system` carries the ceiling as a table row, an anti-pattern and the `PALETTE` assert's reason.

**9. `docs/FLAGSHIP-V4-PROMPT.md`**: the brief for the next agent, with the measured curve table, the
pipeline order, the review loop, the trap list and the acceptance gates.

## What the gates say about v3

| | errors | warnings | CUE-ALIGN | CUE-SILENT | PALETTE | AUDIO-SAME | AUDIO-FLAT |
|---|---|---|---|---|---|---|---|
| v3 as authored | 63 | 59 | 5 | 1 | 7 | 0 | 0 |
| after `kin audio cue --events` (23 cues replacing the 7 hand-placed ones) | 79 | 53 | **0** | **0** | 7 | 15 | 1 |

- **The cue result is the point**: every one of v3's 6 cuts and all 16 text blocks are cued, and
  `CUE-ALIGN` and `CUE-SILENT` are both empty. `LOUD` was also cleared by the −2 LU headroom.
- **What the placer legitimately leaves**: `AUDIO-SAME` ×15 — the pool holds two tick files and two
  impacts, so 16 ticks and 3 impacts must repeat a file inside their role; that is a pool problem, not
  a placement one, and the fix is more files, not a looser rule. `AUDIO-FLAT` — the film's loudness
  range is 4.45 LU against a 6 LU gate, because one tick per line fills the passages that used to be
  quiet; a film that wants that range cues fewer blocks or masters a hole for the hit.
- Nothing was dropped for being out of tolerance: 0 placements, 0 unregistered assets, 0 missing
  roles.
- `PALETTE` now fires on the film's own pixels: beat1–beat6 each show two or three saturated hue
  families (cobalt 267°, mint 158°, coral 34°) and beat7 is 97 % saturated field. It reported nothing
  before because the document-level rule could only see layer colours, and v3's palette lives inside
  the baked TSX. The old "0 warnings" was a measurement gap, not a clean film.

The authored doc is unchanged; the cued version is kept at `target/film-v3/doc-cued-events.json`, and
the check JSONs are `check-before.json` and `check-cued.json` next to it.

### Two camera fixes on 2026-11-16

Re-baking v3 with the motion manifest in place exposed two faults in the measurement, both fixed:

- `CAMERA-FROZEN` now needs a track's transform **and** opacity to hold. An element that arrives by
  fading keeps one matrix while it becomes visible; reading that as a stall reported every entrance
  as a freeze (42 false positives on v3 alone). `frozen_runs` over a bake's frame hashes is
  unchanged — identical pixels are identical pixels.
- `mergeMotionSamples` (`packages/compose/src/render/motionManifest.ts`) now keeps only tracks that
  change transform or opacity at least once. The page reports every element carrying a transform,
  including the constant `translate(-50%, -50%)` centring wrappers, and a constant track fired
  `CAMERA-FROZEN` once per sample: beat3 alone produced 79 of 134.

Tests: `crates/kinema-checks/src/camera.rs` (`a_fade_in_that_holds_its_matrix_is_not_a_freeze`,
`a_track_that_truly_stalls_is_still_a_freeze`) and `packages/compose/test/motionManifest.test.ts`.

## What is not built, and why

- **The studio app (phase 5).** Looked unbuilt when this was written; it landed the same day in
  `packages/studio` with `kin studio` and `kin requests`, and is documented in
  `HANDOFF-2026-11-16-skills-and-studio.md`. Its S3 (a real multi-track timeline) is still not
  started, and the engine is still headless: the studio shells out to `kin` for every read and write.
- **A cue pool worth repeating.** The placer repeats files because the pool is thin; `AUDIO-SAME` is
  the gate saying so. Sourcing more variants per role is the fix.
- **Panel occlusion in `LAYOUT`.** A bbox is not a shape; documented as out of scope in `layout.rs`.

## Verification run on 2026-11-16

- `cargo test --no-fail-fast`: every target ok.
- `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo build --release`: finished.
- `packages/compose`: `bun test` 164 passed, 0 failed; `bunx tsc --noEmit` exit 0.
- `kin check` on v3 as tabulated above; `kin blender render` and the three.js demo render as
  described.
- Not verified: the Cycles bridge on the v3 skyline itself (its glTF and HDRI stay in `target/`, and
  the film was not rebuilt this pass); and anything on another machine — Cycles output is
  version-specific.
