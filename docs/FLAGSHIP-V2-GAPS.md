# Flagship v2: gaps and honest limits (wave 1, beats 1-2)

Each entry: what was tried, the exact command, what happened, severity, suggested fix. Severity:
high = blocks the film or a gate; medium = costs quality or time; low = cosmetic or convenience.

## Brief and design conflicts

### G1. Code type size: storyboard 34 px vs gate 40 px (low)
- Tried: the storyboard puts B2 code in Space Mono about 34 px; quality gate 4 says text at least
  40 px.
- Result: built at 40 px (`TYPE.code` in `tokens.ts`). Six lines of about 25 characters fit the
  900 px window at 40 px.
- Suggested fix: the brief should pick one. 40 px is the chosen value.

### G2. Typing speed: 34 characters/s, not the brief's ~30 (low)
- Tried: 111 characters across six lines must finish before 3.8 s with the first line starting at
  0.33 s. At 30 characters/s that is 3.7 s of typing and leaves no commit time for line 6.
- Result: `CPS = 34` in `beat2.tsx`. Last commit at frame 216 of 228.
- Suggested fix: keep 34, or shorten the ops.

### G3. Six objects for six lines (low)
- Tried: the brief names four objects (square, circle, ring, triangle) but says each committed line
  adds one.
- Result: a mint status dot and a progress bar are the fifth and sixth objects. The bar is a
  placeholder-looking element in the stage card. Expect a design pass here.

### G4. Dot squash and stretch is a capsule, not a deformation (low)
- Tried: the storyboard says the dot "squashes and stretches into a streak".
- Result: the dot stays round. A capsule (`<line>` with round caps) from the previous position
  shows the streak. The effect reads as a motion streak, but the dot itself does not deform.
- Suggested fix: scale the dot along the velocity vector with an SVG transform per frame.

## Kinema engine findings

### G5. `whip-left` is an exit only (medium)
- Command: `kin moves apply whip-left --comp main --targets beat2 --at 3.2 --duration 0.3`
- Result: the keyframes move the layer from x=960 to x=-540, so the layer slides out to the left.
  Applied to the incoming beat it removes that beat, so there is no incoming whip.
- Workaround used: each beat whips out over the next one. The beat's layer runs 0.3 s past its
  boundary, and the later beat sits underneath. Verified: a still at frame 200 shows the blur and
  the reveal.
- Suggested fix: a `whip-right` recipe or an `--direction in|out` option for `kin moves apply`.

### G6. New comps default to shutter 0, so fast moves strobe (medium)
- Command: `kin check --project . --comp main` after the whip.
- Result: `SHUTTER` defect, 83 px per frame, `shutter_deg 0`. `build.sh` avoids it by writing
  `comp:main/shutter = 180` in `assemble.ts`.
- Suggested fix: default `shutter` to 180 in `kin new`, or in `kin moves apply` when a move crosses
  the threshold.

### G7. `kin ref probe` samples at 4 fps (medium)
- Command: `kin ref probe "C:/Users/user/Downloads/kinema-flagship-v2/preview-b1-b2.mp4" --out <dir>`
- Result: `frames: 28` for 7.0 s (`fps_sample: 4`). A 0.15 s dot landing, a 0.3 s whip and the
  0.4 s hits are each one or two samples. Static and energy numbers are coarse.
- Suggested fix: a `--fps` option, default at least 15 for motion work.

### G8. Probe reports a grey first frame that the film does not have (low)
- Command: the same probe. The first segment's palette is `#7b7977`, share 0.74, background
  "mid".
- Check: `kin render --project <film> --frame 0 -o film-f0.png` is paper `#F4F2ED`, as designed.
- Result: the difference is in the encoded MP4's first frame or in the probe's decode. The probe's
  "cut at 0.25 s" comes from the same first frame.
- Suggested fix: find out whether the first encoded frame is correct, using ffprobe or a decode of
  frame 0 from the MP4 itself.

### G9. Probe found a 0.75 s static segment in beat 1 (fixed, with a caveat)
- First probe on the preview: `static` 0.25 to 1.00 s, which breaks gate 2. The reported energy
  (0.159) is inflated by G8; the real per-sample energy in that window was about 0.001.
- First fix: a landing ripple (a thin ring, 0.6 alpha, 110 px) from the dot at 0.15 s. The
  re-probe still showed a static segment: the ring was too faint to register.
- Final fix: a stronger ring (5 px, 0.9 alpha, 170 px, 0.6 s), a headline that starts at 0.9 s
  instead of 1.0 s, and a slower underline (0.8 s). The probe then shows no static segment over
  0.5 s, but the per-sample energy in the 0.25 to 1.0 s window is still low (see G12).

### G10. The MP4 has no audio stream (planned, not a bug)
- Command: `kin ref probe` reports `"audio": null, "audio_reason": "the container has no audio
  stream"`.
- Result: audio is the next wave (`kin audio synth`, `kin audio mix`, `kin check` LOUD). The
  final gate "MP4 has an audio track" is not met yet.

### G11. Every build re-bakes in a fresh project (low)
- Command: `build.sh` makes a new temp project, so each run bakes all beats again. One beat bakes
  in about 15 s (192 frames), and the 420-frame preview render takes 151 s.
- Suggested fix: `FLAGSHIP_PROJECT` to reuse a persistent project directory, so bakes hit the
  cache.

## Visual limits (what still looks weak)

- Beat 1 is sparse. The right half is empty until the headline and baseline arrive, and nothing
  has depth. The brief asks for depth by overlap and scale; wave 1 has none.
- Beat 2 is a clean product explainer, not yet a film. The stage card is flat paper with a grid,
  and the tile is flat shapes with no matte shading. The connectors fan into the tile and cross
  the card edge.
- The code window uses the default Space Mono colours with no real syntax theme.
- No camera depth and no 3D in beats 1-2. The 2% push is the whole camera.

### G12. Beat 1 is below the v1 flagship's motion energy (medium, open)
- Command: `kin ref probe` on `Downloads/kinema-flagship-v2/preview-b1-b2.mp4` and on the v1
  `Downloads/kinema-flagship/kinema-flagship.mp4`.
- Result: time-weighted energy is 0.0659 for the preview and 0.0159 for v1. That number is
  inflated: the first sample pair has a 0.47 energy from the grey first-frame artifact (G8), and
  the whip at 3.2 s adds a 0.13 to 0.56 spike. Without those, beat 1 measures about 0.006 per
  sample, below v1's average, and beat 2 about 0.005 to 0.01 between spikes. The brief's gate 2
  ("clearly above v1") is not met for beat 1.
- Why: the storyboard keeps beat 1 calm (a dot, a headline, a line) and the probe weights the
  area that changes. Bigger moves are a design change, not a fix in the tooling.
- Suggested fix: decide with the brief's author whether beat 1 should carry more area change
  (for example a larger headline move or a wider stage push), then re-measure with G7's fps fix.

## Results

Gates, as checked for beats 1-2:

- Gate 1 (stills): beat 1 at frames 4, 20, 24, 40, 50, 60, 90, 120, 150, 186; beat 2 at 60, 150,
  215. Beat 1 had two design passes (the arc guide and ticks; then the landing ripple and a longer
  underline). Beat 2 had one pass, which fixed the code size to 40 px.
- Gate 2 (probe, preview with beats 1+2, 0 to 7.0 s): after the landing ripple and the slower
  headline timing, no segment is static for more than 0.5 s. The only static entry is the
  0 to 0.25 s artifact of G8. Mean energy is not clearly above v1; see G12.
- Gate 3 (grep for gradient, blur(, drop-shadow, textShadow, glow, bloom): no hits.
  boxShadow: two hits, both the one `CARD_SHADOW` token in `Card.tsx` and `CodeWindow.tsx`.
  Every use is that token; there is no second shadow style.
- Gate 4 (type): every size is 40 px or more (headline 200 px, code 40 px, labels 40 px). Text is
  inside the 90% safe box. Contrast: cobalt on paper about 6.3:1, paper on ink about 17:1,
  the cobalt tint on ink about 7:1.
- Gate 5 (determinism): `kc still` of beat 2 frame 150 and beat 1 frame 90, twice each, gives the
  same sha256 both times.
- Gate 6 (final film): not reached. Beats 3-7 do not exist yet, and the preview has no audio.

## Tooling gaps found while building beats 5-7 (wave 3)

### G20. `kin compose list|add|bake` silently use the main checkout's renderer (high, worked around)
- Command: `kin compose list <worktree>/packages/compose/examples/flagship-v2/beat5.tsx` run from a scratch project.
- Result: `ok: true` with `compositions: []` for every beat, so `compose add` fails with
  `compose-composition-not-found` and `apply` then fails with `unknown-asset`. The binary finds
  `packages/compose/bin/kc.ts` by walking up from the binary (the main checkout), not from the entry file.
- Workaround: `export KINEMA_COMPOSE_KC=<worktree>/packages/compose/bin/kc.ts` before every `kin compose` call.
- Suggested fix: resolve kc.ts from the entry's own checkout, or print the resolved renderer path in the
  JSON; and make an empty composition list an error, not `ok: true`.

### G21. `kin ref motion` takes only a video, so a beat cannot be probed on its own (medium, worked around)
- Command: `kin ref motion <beat>.mp4 --max-seconds 4 --fps-sample 10`.
- Workaround: `FLAGSHIP_BAKED=5 bun assemble.ts` in a scratch project (other beats stay placeholders),
  `kin apply`, then `kin render --project . --frames 900-1139 -o b5.mp4`. This takes about 90 s.
- Suggested fix: `kc render --transparent` output or `kin compose render <asset> -o beat.mp4`, so a beat
  is measured directly; or let `kin ref motion` take a PNG sequence directory.

### G22. Still rendering needs the worktree's kc, and `kc still` prints JSON with a sha256 (low)
- Result: `bun bin/kc.ts still ... --out x.png` prints `{ bytes, sha256 }`. Determinism is checked by
  comparing two runs' sha256 (beat 5, frame 150: identical). Fine, but the output is verbose; a `--quiet`
  flag would make gate 5 a one-line shell check.

### G23. `kin ref motion` moving-layer proxy undercounts large graphics (low, open)
- Command: `kin ref motion b6.mp4` and `kin ref motion b7b.mp4` (beats 6 and 7).
- Result: the proxy (mean connected changed-tile regions per sample, 16x9 grid) reads 1.13 for beat 6 and
  0.56 for beat 7, although each frame has several independent moving parts. A full-frame flood or a
  single large hit is one connected region, so the proxy cannot see layer count.
- Suggested fix: count moving layers from the comp (per-layer changed area) instead of the pixels, or
  report the number of changed regions at a finer tile size next to the current figure.

### G24. Stage background cannot change within a beat without a remount (low)
- Result: beat 6 and beat 7 change the Stage background per hit or at the flood, so the root uses `key`
  on `Stage` (beat 6) or a conditional background (beat 7). Works and stays pure, but is an ad hoc pattern.
- Suggested fix: a `Stage` that accepts a per-frame background function, documented in the README.
