# Handoff for the DeepSeek agent: Kinema engine tasks (2026-11-26)

You are continuing engine work on Kinema, a headless, agent-native motion engine (Rust workspace + `packages/compose`,
TypeScript with three.js). **Do only the tasks in this file, in this order.** They were chosen because each has a
clear spec and can be proven by tests. Claude is building the visual work (effects, worlds, shading, figures,
look-dev) in parallel on another branch; the file ownership rules below keep you out of each other's way.

## 0. Rules (break none)

1. **Branch:** create `track/deepseek-plumbing` from the current tip of `track/flagship-v8`
   (`git switch -c track/deepseek-plumbing track/flagship-v8`). Commit only there. **Never push. Never merge.**
   Claude reviews and merges.
2. **Commit message footer, exactly:**
   ```
   🤖 Generated with Codebuff
   Co-Authored-By: Codebuff <noreply@codebuff.com>
   ```
   No backticks in commit messages. One task = one commit (or a few).
3. **No video production.** Do not make or edit any film (no `examples/flagship-*`, no v8).
4. **No new dependencies, downloads or installs.** Everything below uses crates and packages already in the
   repo. If a task seems to need one, stop that task and write why in your report.
5. **Licences:** write your own code. Never copy GPL code. Third-party product names never become Kinema
   feature, file or CLI names.
6. **Do not touch these files or folders** (Claude owns them right now):
   - `packages/compose/src/three/` (all of it), `packages/compose/src/preview/`, `packages/compose/src/anim/`
   - `packages/compose/examples/` (except new folders you create, named in a task)
   - `crates/kinema-cli/assets/blender_render.py`, `crates/kinema-cli/src/blender.rs`
   - `docs/UPGRADE-PLAN.md`, `docs/PLAN-*.md`, `docs/HANDOFF-2026-11-25-*.md`
   If a task needs a change there, stop and report it instead.
7. **Verify before you claim.** After each task run the commands in §1; all must pass. Report what you could
   not verify. Never write "done" without the test output.
8. **Commands:** keep foreground commands under about 3 minutes; run longer builds and tests in the background.
   Never `rm -rf` anything you did not create.
9. **Secrets:** never open `C:\Users\user\.kinema\sketchfab-token.txt`.

## 1. Build and test (after every task)

```
cd C:\Users\user\Downloads\projects\kinema
cargo test --release --workspace --no-fail-fast --target-dir target/ds-build
cargo clippy --release --workspace --target-dir target/ds-build -- -D warnings
cd packages\compose
bunx tsc --noEmit -p .
bun test
```
Use `--target-dir target/ds-build` so you never fight Claude's or the preview's build over `kin.exe`.
New check codes must be added to `DETECTORS` in `crates/kinema-taste/src/lib.rs` (a test enforces it).

## 2. How the code is laid out (read before starting)

- CLI verbs: `crates/kinema-cli/src/main.rs` (`dispatch`), helpers `get`, `has`, `positionals`, `usage`, `io_err`.
  Flags that take a value must be added to the `value_flags` list in `positionals()`.
  Recent examples of whole verbs in their own module: `src/asset_check.rs` (`kin asset check`, `kin detail`),
  `src/ext.rs`, `src/learn.rs`, `src/text_shape.rs`. Copy their structure.
- Images: `kinema_media::image::decode_image(bytes) -> Image { width, height, rgba }` and `image_info`.
- Audio: `kinema_audio::{parse_wav, integrated_lufs, momentary_lufs, analyze}`, `master::{loudest_window_lufs, limit_peaks, audit}`,
  `shape::{fade, peaking_eq, band_share, de_harsh, duck_curve, pan_gains, pulse}`, `kinema_media::audio::decode_audio`.
- Checks: `crates/kinema-checks/src/` (one module per family; `Defect` in lib.rs; wired in `cmd_check` in main.rs).
- The text manifest a bake writes (`text-manifest.json`): per sampled frame, `samples[]` with `text`, `size`,
  `bbox {x, y, w, h}` in composition pixels (`packages/compose/src/runtime/text.ts`, `src/render/textManifest.ts`).

## 3. Tasks, in order

Each task: what to build, exactly where, the algorithm, and the acceptance tests you must write and pass.

### T1. Flash safety check (FLASH-SAFETY): `kin qc flash <frames-dir> --fps <n>`
- **File:** new `crates/kinema-cli/src/qc.rs` (module `qc`), verb `qc` with subcommand `flash`.
- **Input:** a folder of PNG frames named `frame-NNNNNN.png` (what `kc render` writes), in order.
- **Algorithm (WCAG 2.3.1 general flash):**
  1. Per frame, relative luminance per pixel: linearise sRGB (`c <= 0.04045 ? c/12.92 : ((c+0.055)/1.055)^2.4`),
     then `L = 0.2126 R + 0.7152 G + 0.0722 B`.
  2. Work on a downsampled grid (e.g. 64 x 36 cells, mean L per cell) to keep it fast.
  3. A cell has a **transition** between consecutive frames when `|L1 - L0| >= 0.10` and the darker of the two
     is `< 0.80`.
  4. A frame "flashes" when the cells with a transition cover **at least 11.1% of the frame area** (the WCAG
     reference: 341 x 256 px on 1024 x 768, about 10 degrees of view).
  5. A **flash** is a pair of opposing transitions (up then down, or down then up). Count flashes in every
     sliding 1-second window (`fps` frames).
  6. **Fail** (error `FLASH-SAFETY`) when any window has **more than 3** flashes; report the window start time and
     the count. Red flash: do not implement; write in the code comment that the red-flash threshold must be taken
     from the official W3C text before it is added.
- **Output JSON:** `{ ok, code: "FLASH-SAFETY", windows: [{ start_s, flashes }], worst }`.
- **Tests:** synthetic frames in a temp dir: (a) 30 fps, full-frame black/white toggling every 3 frames
  (5 flashes per second) fails; (b) toggling every 15 frames (1 per second) passes; (c) a small 5% patch
  toggling fast passes (under the area threshold); (d) a dim change (L 0.05 to 0.12) passes (under 10%).

### T2. Final technical QC: `kin qc frames <frames-dir> --fps <n> [--audio <wav>]`
- **File:** `crates/kinema-cli/src/qc.rs`.
- **Checks, each a finding with a timecode (`HH:MM:SS:FF`):**
  - `QC-BLACK`: a frame whose mean luma (0-255) is under 2.
  - `QC-FROZEN`: 3 or more consecutive identical frames (byte-identical RGBA) that are not black. Report the run.
  - `QC-GAP`: missing frame numbers in the sequence.
  - With `--audio`: `QC-LOUDNESS` when integrated LUFS is outside -14 +/- 1; `QC-TRUEPEAK` when the sample
    peak over 4x oversampling exceeds -1 dBTP (reuse the existing true-peak code path in `kinema-audio`;
    if it is private, add a small `pub fn` wrapper in `kinema-audio`, with a test); `QC-MONO` when the
    mid/side check shows the mono sum loses more than 3 dB of loudness versus the stereo (compute LUFS of
    (L+R)/2 vs the stereo integrated LUFS); `QC-DURATION` when the audio length differs from
    `frames / fps` by more than one frame.
- **Output JSON:** `{ ok, errors, warnings, findings: [{ code, severity, timecode, message }] }`. Black and gap are
  errors; frozen, loudness, true peak, mono and duration are warnings.
- **Tests:** synthetic sequences for each code, plus a clean sequence with a -14 LUFS sine that passes.

### T3. Safe areas (SAFE-AREA) from the text manifest
- **File:** new `crates/kinema-checks/src/safe.rs`, wired into `cmd_check` next to `text_defects`.
- **Rule (SMPTE ST 2046-1):** title-safe is the centred 90% of width and height; action-safe 93%. Every text
  sample's `bbox` must lie inside title-safe. Error `SAFE-AREA` per offending block, naming the frame, the text
  (first 40 characters) and how far it goes outside (in px and % of the frame).
- **Option:** a document-level or comp-level flag is not needed; just the check.
- **Tests:** manifests (JSON written in the test) with a box inside, a box crossing the 5% margin, and a box at
  exactly 5% (passes).

### T4. Colour-blind check: `kin look cvd <frame.png> [--pairs auto]`
- **File:** `crates/kinema-cli/src/look_cvd.rs`, verb `look-cvd` (or a `cvd` subcommand if `cmd_look` allows it
  without touching other code paths; a new verb is fine).
- **Algorithm:** simulate protanopia and deuteranopia with the Machado, Oliveira and Fernandes (2009) severity-1.0
  matrices applied in linear RGB (write the matrices in the code with the citation). Find the 6 most common colours
  (k-means with a fixed seed or the existing `kinema-palette` extractor if it exposes one). For each pair of those
  colours, compute the CIE76 delta E (convert to Lab) before and after simulation.
  Warning `CVD-CONTRAST` for each pair whose delta E is above 20 normally but below 10 under a simulation.
- **Tests:** red vs green swatches warn under deuteranopia; blue vs yellow do not.

### T5. Shot matching (TIER-MATCH helper): `kin look match <a.png> <b.png>`
- **File:** `crates/kinema-cli/src/look_match.rs`, verb `look-match`.
- **Measures, for each image:** mean luma; 5th and 95th percentile luma (black level, highlights); mean chroma
  (in Lab); mean a* and b*; grain estimate (standard deviation of the high-pass luma: luma minus its 3 x 3 box
  blur, over pixels whose blurred luma is between 0.2 and 0.8); sharpness (variance of the Laplacian).
- **Report** each measure for both and their difference; warning `TIER-MATCH` when the black level differs by more
  than 0.03, mean luma by more than 0.08, a* or b* by more than 4, or grain by more than 50%. Mark these thresholds
  as "to calibrate" in the output.
- **Tests:** an image vs itself (no warnings); vs a brightened copy (luma warning); vs a copy with added noise
  (grain warning).

### T6. Banding check (BANDING): `kin look banding <frame.png>`
- **File:** `crates/kinema-cli/src/look_banding.rs`, verb `look-banding`.
- **Algorithm:** in regions that are smooth (3 x 3 Laplacian of luma under a small threshold) and dark (luma under
  0.35), find horizontal and vertical runs of constant 8-bit value at least 12 px long that step by exactly one code
  value to a neighbouring run (a staircase). Report the share of smooth dark pixels that sit in such staircases;
  warning `BANDING` above 20%.
- **Tests:** a synthetic 8-bit dark gradient over 1920 px warns; the same gradient with ±0.5 LSB triangular dither
  added before quantising does not.

### T7. Sound: randomised containers, stems, contrast, sub layer (Workstream I7, I9, I11, I12)
- **Files:** `crates/kinema-audio/src/` (new module `containers.rs` for I7; add to `master.rs` only through new
  functions, do not change existing behaviour or defaults).
- **I7 randomised containers:** `pick_variant(candidates: &[String], cue_index: usize, seed: u64, no_repeat: usize) -> usize`
  (deterministic, never repeats within the last `no_repeat` picks) and `variation(seed, index) -> { pitch_semitones in [-1.5, 1.5], start_offset_ms in [0, 30], gain_db in [-1.5, 0] }`.
  Tests: 100 picks from 4 candidates with `no_repeat = 2` never repeat within 2; same seed, same sequence.
- **I9 stems:** a function that renders the mix as four stems (dialogue, music, effects, ambience) from the existing
  sheet roles and writes `stems/<role>.wav`; their sum must equal the full mix within 1e-6 (test it).
- **I11 contrast:** a cue-sheet flag `"accent": true` on a cue; the mixer dips all other roles by 4 dB over the
  0.6 s before it with a 0.25 s release (test the gain curve numerically). New warning `SFX-NO-CONTRAST` when an
  accent cue has no dip because the level before it is already silent or the flag is missing on the loudest impact.
- **I12 sub layer:** `sub_layer(x, rate, cutoff_hz = 100, gain_db)`: a low-passed copy (2-pole) mixed under an
  impact; test that the energy below 100 Hz rises by the gain and the energy above 1 kHz is unchanged within 0.5 dB.

### T8. Music edited to the picture (S35): `kin audio fit-music`
- **File:** `crates/kinema-audio/src/musicfit.rs`, verb under `kin audio` (`fit-music`).
- **Input:** a music WAV, its tempo (`--bpm`) and first downbeat (`--downbeat` seconds) given by the user or by
  the existing `pulse()` result, and a target length (`--length` seconds) and an optional ending (`--end tail|cut`).
- **Algorithm:** build the bar grid (4/4). To shorten: remove whole bars from the middle (never the first two or
  last two bars), joining at bar lines with 50 ms equal-power crossfades. To lengthen: repeat whole middle bars.
  Land the end on a bar line; with `tail`, keep the original last bar's decay after the end bar.
- **Output:** the WAV plus a JSON edit list (which bars were removed or repeated).
- **Tests:** a synthetic click track at 120 BPM: after fitting to 10.0 s the clicks still land on a 0.5 s grid
  (within 1 ms) and the length is within one bar of the target and on a bar line.

### T9. Render queue (M2): `kin render queue <queue.json>`
- **File:** `crates/kinema-cli/src/queue.rs`.
- **queue.json:** `{ "shots": [ { "id", "entry", "comp", "frames": "a-b", "tier": "raster"|"path", "out" } ], "workers": [ { "name": "local", "kind": "local" } ] }`.
  (Remote Blender workers are Claude's; support only `local` workers running `bun packages/compose/bin/kc.ts render`.)
- **Behaviour:** split each shot into chunks of 24 frames; skip chunks whose frames already exist with the
  manifest's sha256 (resume after a crash); run one chunk per worker at a time; retry a failed chunk twice; write
  `queue-progress.json` (per shot: frames done, frames total, failures, last error) after every chunk. Hero
  shots (`"priority": 1`) first.
- **Tests:** a fake runner (inject the command so tests do not launch Chrome): resume skips done chunks, a failing
  chunk is retried twice then reported, priority order holds.

### T10. Project packaging (S45): `kin package <project> --out <dir>`
- **File:** `crates/kinema-cli/src/package.rs`.
- **Behaviour:** copy the project document, every asset the document references (using the existing asset paths),
  its licence records and credits, the compose entries the project uses (`kin compose` assets), and write
  `package.json` listing the tool versions (`kin --version`, bun version, Chrome version from the last manifest),
  every file's blake3 hash, and the licence of each asset. Refuse to package when an asset has no licence record
  (the same rule `kin credits` applies).
- **Tests:** a temp project with two assets packages to a folder whose hashes match the sources; a project with an
  unlicensed asset is refused with a typed error.

### T11. Extension sharing (R6): `kin ext export <id> --out <file.zip|dir>` and `kin ext import <dir>`
- **File:** `crates/kinema-cli/src/ext.rs` is Claude's earlier work, but this task may add **new functions at the
  end of it and new subcommand arms only**. Export copies the extension folder (excluding `out/` and the report)
  plus its current registry entry into a folder; import validates it with the existing `validate_manifest` and
  `gpl_scan`, then registers it as **candidate** (never verified or trusted: it must pass `kin ext test` here).
- **Tests:** export then import the sample `packages/compose/examples/ext-twist` into a temp project; the imported
  entry is a candidate; a folder with a GPL header is refused.

## 4. Report when you stop

Write `docs/DEEPSEEK-REPORT-2026-11-26.md`: per task, the commit, the test output summary, what you could not
verify, and anything you stopped on and why. Then stop. Do not start tasks that are not in this file.

## 5. Reserved for Claude (do not build any of these)

Effects (Workstream E), particles, simulations and cloth (F, L4, P9, P2, P7, P16), worlds and skies (K, M4),
path tracer and shading (G, S2, S5, S9, S10, S11), figures and dance (J, L3, M1), hero assets (L1, L2, C1, C6,
S18), the finishing stage, the preview, style kits and effect learning (Q2, Q3, Q5, Q7), ship flight (N2),
lens behaviour (N3), alternative angles (N6), platform versions (N7), HDR (N8), Gaussian splats (P1), and every
item judged by looking at images.
