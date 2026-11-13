# kinema-ref: the reference probe

`kin ref` measures a reference video so a render can be compared with it. A reference
is a measurement, never a creative decision: the agent decides the motion.

## Verbs

| Verb | What it does |
|---|---|
| `kin ref probe <video> --out <dir> [--max-seconds N] [--fps-sample N] [--sheet-every S]` | Decodes through `kinema-media` (Media Foundation on Windows), runs the analysis, writes `<dir>/reference.json` and `sheet-NN.png` contact sheets. |
| `kin ref diff <reference.json\|video> <render.mp4\|render.json> [--tolerance S]` | Measures both sides, compares them, prints scores and findings. Deterministic. |
| `kin ref motion <video> [--max-seconds N] [--fps-sample N] [--max-static S] [--min-energy E] [--tolerate-end-hold S]` | Motion gate: energy, per-second energy, static spans, the longest dead stretch and a pass/fail verdict per criterion. Prints JSON. Measures only. |
| `kin ref acquire <url> [--out <dir>]` | Prints the exact `yt-dlp` command and a provenance skeleton. Runs nothing. |
| `kin ref doctor` | Reports whether `yt-dlp` is on PATH and the exact install commands. Installs nothing. |

No ffmpeg is used. Video is decoded only through `kinema-media`.

## What the probe measures

- **Hard cuts.** Luma histogram distance against an adaptive threshold (median plus
  8 robust sigmas, floored at 0.15). A candidate must also change at least 30% of pixels,
  so a fade or a white-field insert is not a cut. A candidate must then hold over a
  0.5 s window: the frames 0.5 s before and after must differ by the same histogram and
  pixel tests and change at least 72 of the 144 tiles. A dip that returns to the same
  background, or an object entering a stable background, is therefore not a cut.
  Calibration on `ref1.mp4` (first 20 s): at 10 and 15 fps sampling, the only cut is
  10.0 s (the earlier 6.0 and 7.0 s candidates are rejected). At 4 fps the 0.5 s window is
  only two samples and a 6.0 s candidate in a card zoom survives; use `--fps-sample` of
  at least 10 when counting cuts. The `kinema-flagship.mp4` cuts at 7.0 s (white field to
  scene) and 16.7 s (scene to dark ground) are real and kept.
- **Graphic inserts.** Stretches with no cut but localized change, found on a 16x9 tile
  grid. Still stretches between two localized pieces (up to 4 s) join the insert.
- **Camera motion.** Four blocks block-matched over a +-6 px window, fitted to a
  translation and a radial zoom. A small residual means the whole frame moved coherently.
- **Fade.** Whole-frame change with no motion and a mean-luma change.
- **Static and motion.** Everything else.
- **Energy.** Per-frame mean absolute luma change, 0..1, kept per segment.
- **Palette.** Five dominant colours in OKLab (deterministic farthest-first k-means),
  a background class (`white`, `black`, `mid`) and an accent.
- **Audio.** Integrated loudness (BS.1770) and onsets (rise of a 10 ms RMS envelope).
  When audio cannot be decoded, `audio` is `null` and `audio_reason` says why.

Segment `type` values: `cut` (a zero-length row at each hard cut), `graphic-insert`,
`static`, `camera-motion`, `fade`, `motion`. The classification is a heuristic; the
thresholds are constants in `src/analyze.rs`.

## reference.json (schema `kinema-ref/1`)

```
schema          "kinema-ref/1"
measurement     statement that this is a measurement
source          path, width, height, fps, duration_s, has_audio
sampling        fps_sample, max_seconds, frames, analysed_s, sheet_every_s
params          hold_tolerance_s, min_segment_s, cut_floor, cut_sigmas, palette_k
analysis        frames, duration_s, cut_threshold,
                cuts[]       frame, t, hist, changed
                segments[]   type, start_frame, end_frame, start_s, end_s, duration_s,
                             energy, energy_curve[], regions, camera{...}, palette{...}
audio           { lufs, onset_count, onsets_s[], hop_s, method } or null
audio_reason    null, or why audio is null
sheets          ["sheet-01.png", ...]
```

Bump `SCHEMA` in `src/lib.rs` when a field changes meaning.

## diff

Scores are 0..1, 1 is identical. The overall score is
`0.25 cut_alignment + 0.20 shot_durations + 0.20 energy_correlation + 0.15 palette + 0.20 insert_vs_cut`.

- Cut alignment is F1 of greedy matching within `--tolerance` (default 0.25 s).
- Shot durations pair shots by start time (within 1 s) and score `1 - |ln(ratio)|`.
- Energy is the Pearson correlation on the reference's time grid, clamped at 0.
- Palette is the share-weighted OKLab deltaE from each reference colour to its nearest
  render colour, averaged over matched shots; zero at deltaE 0.25.
- Insert vs cut matches inserts by 50% overlap and flags a render cut inside a reference
  insert.

Findings use the repo check shape (`code`, `severity`, `comp`, `layer`, `frame`,
`evidence`, `hint`, `fix_op`, `doc`). Codes: `ref-cut-missing`, `ref-cut-extra`,
`ref-shot-missing`, `ref-shot-duration`, `ref-energy-mismatch`, `ref-palette-distance`,
`ref-insert-missing`, `ref-insert-as-cut`, `ref-insert-extra`.

## Errors

`ref-missing-file`, `ref-undecodable`, `ref-no-duration`, `ref-empty-window`,
`ref-bad-option`, `ref-bad-frame`, `ref-bad-document`, `ref-bad-url`, `ref-write`,
`ref-sheet`. Each carries a `hint`.

## Motion gate (`kin ref motion`)

For film-building agents: does a film have dead stretches? It reuses the analysis core.

- **Energy.** Per frame, the mean absolute luma change against the previous frame on the
  160x90 thumbnail, divided by 255 (0 identical, 1 a full black-to-white flip). The gate
  reports it per second (`energy.per_second`); `reference.json` keeps it per frame in
  each segment's `energy_curve`.
- **Still frame.** Energy below 0.001 (`still_threshold`).
- **Static span.** A run of still frames lasting at least 0.3 s. A span that runs to the
  end of the video is a final hold; up to `--tolerate-end-hold` (default 1.5 s) of it is
  forgiven, and only the excess counts as dead time (`longest_static_s`).
- **Moving-layer proxy.** Mean number of connected changed-tile regions per sampled frame.
- **Verdict.** `dead_stretch` passes when `longest_static_s <= --max-static` (default 0.5 s).
  `mean_energy` passes when the mean energy is at least `--min-energy` (default 0.009).
  The overall pass needs both.

Calibration, measured with `--fps-sample 15` (the default), on the first 60 s of `ref1.mp4`
and on the whole `kinema-flagship.mp4` (20 s):

| Clip | Mean energy | Longest counted dead stretch | Static spans of 0.3 s or more | Final hold | Mean regions |
|---|---|---|---|---|---|
| ref1, first 60 s | 0.0174 | 2.67 s (43.7 to 46.3 s, a still screen recording) | 17 | 2.07 s | 1.16 |
| kinema-flagship, 20 s | 0.0047 | 5.07 s (10.8 to 15.9 s) | 7 | 3.07 s | 0.66 |

Per-frame energy quantiles for ref1 60 s: p25 0.0003, p50 0.0034, p75 0.0140, p90 0.0326.
For the flagship: p25 0.0000, p50 0.0002, p75 0.0016, p90 0.0069.

What the numbers say:

- `--min-energy` separates the two clips cleanly: 0.0047 fails and 0.0174 passes, so the
  default 0.009 is the geometric mean of the two means.
- The dead-stretch criterion does not pass ref1 at 0.5 s. Ref1 holds a still screen for
  2.7 s, and those frames change by zero, so no energy threshold can forgive them. Both
  clips fail that criterion at the default; the flagship's longest stretch is about twice
  ref1's. Raising `--max-static` to about 3 s would pass ref1 on that criterion, but that
  is a decision for the film builder, not a default this measurement can justify.

## Limits

- Analysis holds one 160x90 thumbnail per sampled frame (about 60 KB), so memory grows
  with duration times sample rate. Use `--max-seconds` and `--fps-sample` on long files.
- Graphic inserts holding still for longer than `hold_tolerance_s` split into pieces.
- Onsets and palettes are measurements; they do not say what made a sound or why a colour
  was chosen.
