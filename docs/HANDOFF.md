# Kinema — session handoff

> **Current handoff:** [`HANDOFF-2026-11-14.md`](HANDOFF-2026-11-14.md). Earlier:
> [`HANDOFF-2026-11-13-session2.md`](HANDOFF-2026-11-13-session2.md).
> Earlier: [`HANDOFF-2026-11-13.md`](HANDOFF-2026-11-13.md) (partly stale). The 2026-11-12
> brief below is retained for history.

Written 2026-11-12. This is the brief for whoever (or whatever) picks Kinema up next.

## What Kinema is

A headless motion-graphics engine for AI agents. No GUI, no timeline, no mouse: a typed
document plus typed ops, a deterministic CPU renderer, and craft detectors that ship the
`fix_op` that repairs what they find.

- Repository: `github.com/ONEPUNCHMAN411/kinema`
- Licence: MIT OR Apache-2.0
- Language: Rust, workspace of ten crates, CLI binary named `kin`
- Windows dev host in this session; CI runs `ubuntu-latest` and `windows-latest`

## The plan

- `docs/PLAN-ORIGINAL.md` — the original plan, verbatim and never edited. Treat it as the
  brief; do not "clean it up".
- `docs/PLAN.md` — the working plan: phases, detector table, contracts. This is the one
  that gets updated as things ship.
- `README.md` — the public status: what actually works today, with the limits stated.

Detector table in `docs/PLAN.md` is the source of truth for what each detector measures and
which phase it belongs to.

## Standing preferences from the user

These were said explicitly and shape every session:

1. **Headless only, and only agents use it.** Every affordance exists for a program
   reading JSON, not a person looking at a panel.
2. **Commit in larger steps rather than small steps.** One commit per coherent feature
   with a real message, not a commit per file edit.
3. **"Continue, don't stop."** Keep shipping until told otherwise.
4. **Chase a commit count.** Near the end of this session: "don't stop working til you
   have 30 commits done". The repository was already at 34 commits when that was said, so
   the literal target was met; the spirit was "keep the commits coming".
5. **Commit footer, verbatim:**

   ```
   🤖 Generated with Codebuff
   Co-Authored-By: Codebuff <noreply@codebuff.com>
   ```

   Word commit messages so they contain no backticks: the message goes through a shell
   heredoc and backticks get expanded.

## Contracts that must not drift

- **Errors** are `{code, message, hint, fix_op, doc}`. A detector either ships a `fix_op`
  that a machine can apply, or is advisory with `fix_op: null` because the remedy is a
  directing call. No third option.
- **Every op carries a `reason`** and has an inverse; `kin apply` returns them.
- **Calls are stateless.** All state lives in `doc.json` plus the journal.
- **CAS:** `--expect-version` on writes.
- **Determinism:** 90 kHz ticks, integer frames, no wall clock, no ambient randomness.
- **Optimisations must be pixel-identical** unless the old behaviour was a bug; when a
  change cannot be, say so with numbers instead of claiming identity.

## Crate layout and layering

```
time → expr → text → type → palette → doc → deps → raster → checks → cli
```

- `text` does not depend on `doc`; `type` depends on `text`; `palette` depends on `doc`.
- `doc` must not depend on `palette` or `type`.
- `raster` is the `strict` CPU tier and the reference the future GPU tier is checked
  against, so it stays small and obviously correct.
- `kinema-doc/src/lib.rs` has `#![recursion_limit = "256"]` for the deep `json!` schema.

## State at handoff

- Last session ended at `c0d7653`. The follow-up added `kinema-audio` (info, hear, fingerprint, compare, synth, mix), `palette from`, and `kinema-templates` with `kin template save/check/apply`; five of those modules were written by parallel subagents and then integrated, run end to end on real files, and corrected (see git log).
- The GPU tier shipped as a render path (see below), masks and nested-comp audio closed their
  gaps, templates promote a constant position, assets carry their own metadata, and the taste
  layer shipped as `kinema-taste` (24 skills in six packs plus the corpus), and asset collection
  has a shared request governor in `kinema-net`. The `depth` pack and
  `docs/RESEARCH-TASTE.md` add the researched second layer.
  **466 tests pass**, 0 fail (2 ignored by their own guards),
  `cargo clippy --all-targets -- -D warnings` is clean, and nothing is pushed.
- A stopped subagent's worktree (`.claude/worktrees/agent-a51ae361e987eb0f8`) was the source of
  the GPU render work; it is now merged into `main` and the worktree can be removed with
  `git worktree remove .claude/worktrees/agent-a51ae361e987eb0f8`.
- Demo projects live under `target/` and are gitignored: `target/grad`, `target/band`,
  `target/matte`, `target/pre`, `target/glow`, `target/mod`, `target/shadow`, plus the
  older `target/perf`, `target/fonts`, `target/faces`.

### In flight (uncommitted)

`crates/kinema-cli/src/main.rs` — `kin probe` now reports `source`, `modifiers`, `matte`
and `draws` per layer, so a matte source that will not draw itself is visible in the probe
instead of only in the render report. It compiles and the full suite passes (165); the
probe output itself was not eyeballed before the session stopped, so verify that first and
then commit it.

## What shipped this session, in order

| Commit | What | Why it mattered |
| --- | --- | --- |
| taste layer | `kinema-taste`: 17 skills in four bundled packs, a six-section corpus, `kin skills list/show/vet/add` and `kin corpus` | an agent can read the craft rules, exact values, anti-patterns and assert gates offline; untrusted packs are gated by vet before install |
| asset collection | `kinema-net` plus the `asset-collection` skill: shared token buckets, host cooldown, Retry-After-aware backoff, working budgets and provenance | concurrent agents queue on one budget instead of bursting a provider into 429s, and a 429 pauses all of them |
| depth pack | six researched skills and `docs/RESEARCH-TASTE.md`: agent tells, taste calibration, colour pipeline, camera language, 3D asset craft, asset legal | covers failure diagnosis, transform chains, camera direction, asset validation and rights clearance that the first layer did not |
| `029e83c` | memcpy full-canvas solids, glyph cache, lazy face parsing | 360 → 81 ms a frame at 8 subframes, 4.4×, golden hash unchanged |
| `bd3cdea` | PT Serif (400/700/italic), Abril Fatface, Bebas Neue; `editorial-serif`, `poster`, `condensed` | 10 faces / 5 families; verified by rendering |
| `ac816ce` | gradients + dither + `BANDING` + `set-gradient` | linear-light stops; dither applied before quantisation; 2294 → 292 ms |
| `db577e7` | cache the tabulated ramp | 292 → 117 ms; subframes reuse it, byte-identical |
| `c9e8d5b` | mattes (alpha/luma), `set-mattes`, `matte_sources` | cut a layer to another; source does not draw itself |
| `c162b6b` | nested comps | own clock, bbox placement, cycle → `fix_op`, nested stays sharp |
| `713dd84` | `create-comp` / `delete-comp` | comps authorable through ops; delete's inverse restores layers |
| `1190c38` | `glow` + refusal for unknown modifiers | 652 → 119 ms, sliding-window blur, zero-padded edges |
| `2a24818` | `blur` + `set-modifier` | premultiplied before blur so soft edges keep their colour |
| `7d0ecd5` | `drop-shadow` | shares one silhouette path with glow; offset sampling |
| `53ba532` | `MATTE-COVER`, `EMPTY-COMP` detectors | the two ways a composed frame silently comes out empty |
| `f2905a3` | exposure / contrast / saturate + adjustment layers | grades in linear light; adjustment bbox bug fixed |
| `de5b5b5` | `MODIFIER` detector | catches an unknown modifier before a render, ships the fix |

## What shipped in the GPU-tier session

| Commit | What | Why it mattered |
| --- | --- | --- |
| this one | `kin render --tier gpu` | the wgpu compositor was built and unplugged; now it draws frames, and a whole-frame parity test guards it |
| same | `render.rs` parity test | only individual ops were tested before, so nothing would have caught the tier walking a comp differently |
| next | `mf::usable()` probe and test guards | a Windows runner without the H.264 encoder would have failed CI for a reason that is not a bug |
| this | `--cache-max-mb`, LRU prune | the cache had no size limit, so a long render could fill the disk; the frame being written always survives its own prune |

## What shipped after the GPU session

| Commit | What | Why it mattered |
| --- | --- | --- |
| this | masks animate | position, opacity, feather and expansion became properties, resolved on every subframe; the shape stays literal, so a path does not morph |
| this | nested-comp audio is mixed | a precomp's sound lands where the comp layer sits and stops where it ends, and its role travels with it; a comp that contains itself is a `comp-cycle` error, not a recursion |
| this | `point` params | a constant position is promoted and overridable, so two instances no longer overlap because both kept the source layer's position |
| this | asset metadata | `kin asset add` records width, height, duration, sample rate, channels and audio presence, read from the file; a format it cannot read leaves them absent and the report says why |

### Dead ends, measured (so nobody repeats them)

The GPU tier losing to the CPU on small frames is not allocation overhead. Three attempts,
each measured on `target/matte`, 31 frames at 768x432, cache off:

| Attempt | Result |
| --- | --- |
| reuse the pass parameter buffer and the readback staging buffer | 1348 → 1235 ms in a single run, but a controlled 5-run A/B says 1252 → 1231 ms mean. **1.7%, inside the noise. Reverted.** |
| batch every pass of a frame into one submission | 1250 ms, no better than before; and it broke parity in about half of parallel test runs. **Reverted.** |
| one command stream for the whole device, parameter slices per pass | fixed parity but made parallel tests flaky (10/12, different tests each run); serial runs passed. **Reverted.** |

Where the time actually goes: per frame, every layer uploads its pixels and the frame reads
back to the host, and each pass costs about 1.5 ms on this machine whatever its size
(15 ms for eight full-HD layers). At 768x432 the uploads and readbacks dominate, so the GPU
cannot win there. What would change it: keep a sequence on the device and encode from a GPU
buffer instead of a host canvas, which is an encoder change, not a compositor one.

Also learned: **do not share one uniform buffer across passes** even when each pass submits
before the next writes — that is what made the parallel tests flaky. A buffer per pass, as
`Gpu::run` does today, is the version that passes.

## Hard-won gotchas

- **A matte hides its source layer.** That is deliberate (AE-like), and `kin render`
  reports it in `matte_sources`. The twin trap: a matte whose source ink does not reach the
  layer is legitimate and silent — the bbox can even overlap by a pixel and still be
  empty. Read both boxes with `kin probe` before wondering where the picture went. This is
  what `MATTE-COVER` now catches.
- **Dither must be applied before quantisation.** Adding a bias to an 8-bit value can only
  return that value; the test that failed here is why `Gradient::sample_linear` exists.
- **Interpolate in linear light**, never on encoded values: black-to-white otherwise goes
  grey in the middle.
- **Crop the work, not the output.** The glow was 652 ms because it blurred and blended the
  whole canvas; restricting to the layer's box plus radius made it 119 ms. The first crop
  clamped at the edge and invented light there — zero padding is the correct boundary.
- **Float summation order matters a little.** The cropped glow differs from the whole-canvas
  one on 2981 of 627k pixels by at most 2/255. Rounding, not structure; stated in the commit
  rather than hidden.
- **`cargo fmt` reindents, so re-read a region before editing it.** Several `str_replace`
  misses this session came from stale indentation.
- **Never `write_file` over an existing source file** unless the whole content is in hand;
  it truncated `kinema-doc/src/lib.rs` once and had to be recovered with `git checkout --`.

## Next steps, roughly in value order

1. **Document model: audio and instances.** The next structural decision. `LOUD`, `CUT-TIMING`
   and `JUMPCUT` all need the document to know which layer is dialogue and which is a bed (an
   audio layer kind with a role), and templates need somewhere to store an `InstanceLink` so a
   library fix can re-render only affected frames. Both are `kinema-doc` changes; decide them
   together. `kin audio mix` and `kin audio compare` already know about roles.
2. **Template gaps.** `save_from` does not promote layer position, so an instance lands where
   the original sat (seen when rendering two instances: they overlapped). Slots, presets,
   examples and asserts are validated but never acted on. Matte re-pointing in `instantiate` has
   no test.
3. **Audio measurement trust.** The agent-written DSP was checked on synthetic signals and one
   30-minute speech file, not against a reference meter. Before relying on them: compare
   `lufs_integrated`, LRA and true peak against `ffmpeg ebur128` on a few real files (ffmpeg is
   not installed on this host), and give RT60 a test (it has none). Mix is tested mostly in
   mono. Tempo, key, VAD, diarisation, word timings, sections and reverb are `not_measured`.
4. **`image` layers.** The `png` crate is already a workspace dependency, so a decoder exists;
   what is missing is the layer kind and its raster path.
5. **`kin render --frames` reuse across processes** (184 ms/frame cold, measured).
6. **`text.anim` "pop"**: measure the glyph-cache miss before shipping.
7. **Docs drift.** `docs/PLAN.md` phase rows still describe the original schedule.

## Next steps after P1/P2 (written when the usage limit was reached)

1. **GPU tier is now the render path, opt-in — done.** `kin render --tier gpu` walks the comp
   in `kinema-gpu/src/render.rs`: layer pixels are still drawn on the CPU through the public
   functions raster exposes (`draw_layer_content`, `apply_layer_masks`, `own_modifier`,
   `adjustment_modifier`, `resolve_matte`, `comp_source`, `canvas_size`, `check_nesting`), then
   compositing, mattes, glow, drop-shadow, blur, grades, adjustment layers and motion-blur
   accumulation happen on the GPU. It returns the CPU tier's layer list, skipped list and
   errors. The tier is part of every cache key and every manifest.
   What is left here: the tier is exact on the comps measured but not guaranteed to be, and it
   is **slower than the CPU on small frames** (31 frames at 768×432: 1254 ms GPU, 613 ms CPU)
   because each layer uploads and each frame reads back. Making it win means keeping the frame
   on the device across a whole sequence instead of per frame, and reusing the device, which is
   still created once per command. A tile path for canvases past the device limit is unbuilt.
2. **Media Foundation tests are guarded — done.** `kinema_encode::mf::usable()` opens a writer,
   pushes one 64×48 frame and finalises, because enumerating an encoder is not the same as being
   able to use one. Every MF test in `kinema-encode` calls it through a `require_mf!` macro and
   every fixture-driven test in `kinema-media/src/video.rs` through `mf_ok()`; both print the
   reason they skipped, so CI shows a skip rather than a silent pass. `kinema-media` takes
   `kinema-encode` as a dev-dependency for the probe only. On this host the probe passes, so the
   tests genuinely ran — checked with `--nocapture` and no skip line printed. The skip path
   itself has not been exercised on a machine that lacks the encoder.
3. **Not verified:** MSRV is now 1.88 by declaration only; the whole GPU/AV1/MF stack was built on
   1.99 only. The loudness, true-peak and LRA figures have never been compared with a reference meter.
4. **Gaps by design:** a mask's position, opacity, feather and expansion animate but a path's
   points do not morph; a keyframed
   template position is copied rather than promoted; a saved template's licence is `unknown`;
   slots/presets/asserts are validated but not acted on.
5. Still from the original plan: node graphs, EXR/OCIO, `LOUD`/`CUT-TIMING`/`JUMPCUT`, the
   `judge` verb (its rubric ships as the `critique` skill), assets search, capture, MCP,
   Blender bridge, OTIO/Lottie.

## How to verify a change

```bash
export PATH="$USERPROFILE/.cargo/bin:$PATH"   # Windows dev host
cd projects/kinema
cargo fmt --all
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release

# render something and look at it
./target/release/kin.exe new target/demo --force
./target/release/kin.exe apply --project target/demo --ops ops.json
./target/release/kin.exe check --project target/demo
./target/release/kin.exe render --project target/demo --frame 45 --scale 0.55 -o target/demo/f.png
```

A visual change you did not look at is unverified. Say so, do not imply you checked it.

## Where the story is

The interesting thread of this session was not features but **silent lies**: things the
document could say that the renderer quietly ignored — mattes, comp layers, modifiers, an
adjustment layer with a zero-sized box. Each one was fixed by making it real or making it
an error with a `fix_op`, and the two detectors shipped at the end (`MATTE-COVER`,
`EMPTY-COMP`, `MODIFIER`) exist because those silences cost time to diagnose. Keep that bar:
if a document can ask for something, either draw it or refuse it loudly.
