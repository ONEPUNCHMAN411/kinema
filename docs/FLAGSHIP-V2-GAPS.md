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

## Wave 2: beats 3 and 4 (Stack, Depth)

### G13. `kin` renders from the main checkout's `kc.ts`, so worktrees silently see no compositions (high)
- Command: from a scratch project (`kin new <dir>`, then cd into it), `kin compose list <worktree>/packages/compose/examples/flagship-v2/beat3.tsx`.
- Result: `ok: true` with `compositions: []`, and `kin compose add ... --comp v2-beat3` fails with `compose-composition-not-found`, `available: []`. The same entry lists fine from inside `packages/compose` with `bun bin/kc.ts list`. `build.sh` would hit this too, and its `>/dev/null` hides the reason.
- Cause (inferred from `crates/kinema-cli/src/compose.rs`): `kc.ts` is found by `KINEMA_COMPOSE_KC`, else the first checkout above the build or the working directory. A scratch project outside the worktree therefore loads the main checkout's renderer.
- Workaround used: `export KINEMA_COMPOSE_KC=<worktree>/packages/compose/bin/kc.ts`. Everything then works.
- Suggested fix: resolve `kc.ts` from the entry file's own checkout, and print the resolved renderer path in the error and in `compose list`. An empty list with `ok: true` should be an error.

### G14. No one-command render of a single beat (medium)
- Tried: a probe MP4 of one beat, which the existing tooling does not offer. I scaffolded a project, ran `compose add`, `apply`, `compose bake`, then `assemble.ts` with `FLAGSHIP_BAKED=n`, `apply`, and `kin render --frames a-b`.
- Result: it works, but the assembled main comp is shared state. Assembling beat 4 and then rendering beat 3's window returned `ok` with `layers: [base, slot-b2, slot-b3]`, and the MP4 was static after 0.5 s. The render reported no warning that the target layer was a placeholder.
- Suggested fix: `kin compose preview <entry> --comp <id> --frames a-b -o out.mp4` in one step; and a `render` warning (or error) when a frame range covers only placeholder or solid layers.

### G15. `kin ref motion` mean energy hides slow line motion (medium)
- Command: `kin ref motion b3.mp4 --fps-sample 10 --max-seconds 4` (beat 3, final version): `per_second: [0.100, 0.013, 0.007, 0.014]`, mean `0.036`, verdict PASS.
- Result: the mean passes the 0.009 gate, but seconds 1 to 3 are well under it. The energy is luma change per frame, so thin rings, ticks and dot grids barely register; the mean is driven by the first second's card springs. The first 0.3 s is also flagged static every time (the same first-frame behaviour as G8).
- Suggested fix: add a per-second floor to the verdict (for example, no second below 0.009), and a lower still threshold for line-based motion, so slow secondary life is measured rather than missed.

### G16. No depth-of-field or blur-by-depth in the three.js layer (medium, brief item not met)
- Tried: the brief asked for blur on the far band if the tooling supports it. `ThreeCanvas` draws straight to a WebGL canvas, with no post-processing pass.
- Result: depth is conveyed by flat fog only (`THREE.Fog` in the ink colour) plus lighting. No blur on the far band.
- Suggested fix: an optional post pass in `src/three` (a depth-masked blur, software WebGL, deterministic) so far-band blur is available without CSS `blur()`.

### G17. `ThreeCanvas` overwrites the camera pose before `update()` (low)
- Tried: a roll of 3.5 degrees on the camera. `ThreeCanvas` calls `camera.lookAt(spec.lookAt)` before calling `update`, so the spec's position and look target are overwritten each frame.
- Workaround: set `position`, `up` and `lookAt` inside `update` (in `beat4-scene.ts`).
- Suggested fix: accept `up` or `roll` in `ThreeCanvasProps.camera`, or document that `update` owns the pose.

### G18. Brief conflict: "0" counts up but a count from 0 to 0 does not move (low)
- Tried: the brief asks for "0 pixels differ" to count up with ease-out. A count from 0 to 0 is static.
- Result: built as a countdown from 37 to 0 with ease-out, so the result settles on 0. Recorded as a deviation. A small meter bar was also added to each card (not in the brief) so the stack has content at its base; the "Render queued" meter is the card's one moving element.
- Suggested fix: the brief should say "a count that settles on 0", or name a non-zero start value.

### G19. Beat 4's final second is a hold (low, allowed by the brief)
- Result: the camera settles at local 3.3 s; from 3.3 s to 4.5 s only the headline (done by about 4.3 s) and the slab bob of 0.12 units move. `kin ref motion` reports `per_second: [0.093, 0.048, 0.059, 0.012, 0.003]`, with `final_hold` 0 under the default 1.5 s tolerance. This is the brief's 1.2 s final hold, so it is accepted; the probe's end-hold detection does not classify it as one.
- Suggested fix: pass `--tolerate-end-hold` aligned to the beat's own hold, or report the hold per beat.

### Results (beats 3 and 4)
- Gate 1 (stills, judged with the Read tool): beat 3 at frames 20, 30, 45, 75, 110, 120, 150, 165, 170, 200, 205; beat 4 at frames 0, 90, 120, 230, 250. Two design passes on each beat. Changes after judging: beat 3 numerals enlarged from 300 to 340 px and the middle third filled with a midground ring; cards gained a progress meter (their bottoms were empty); beat 4's headline went from 200 to 150 px and the camera aim rises at settle (paper text was losing contrast on lit slabs).
- Gate 2 (probe): beat 3 mean 0.036, longest static 0.30 s (the first frames), per-second as G15. Beat 4 mean 0.048, longest static 0.30 s, per-second as G19. Both pass the mean gate and the 0.5 s dead-stretch gate.
- Gate 3 (grep for gradient, blur(, drop-shadow, boxShadow, textShadow, glow, bloom in beat3*, beat4*): no hits. Beat 3 uses the shared `Card` and so the one `CARD_SHADOW` token.
- Gate 4 (type): beat 3 numerals 340 px, labels and card titles 44 px; beat 4 headline 150 px. All text inside the 90% box. Contrast: ink on paper about 17:1; paper on ink about 17:1; cobalt tint on ink about 7:1.
- Gate 5 (determinism): `kc still` of beat 3 frame 110 twice gives the same sha256 (`93ba54ad...` before the card-drift change; after it, two runs gave `fe5dcf10ba39576c3573f264501878d6721bc47bcfafbba4028ed696f31a8d36` and `fe5dcf10ba39576c3573f264501878d6721bc47bcfafbba4028ed696f31a8d36`). Beat 4 frame 150 twice: `56013211bc29d6ae6c0512bfc01cb79b7346439a71a6bde76c0f021137708c7e` both times.
- Gate 6 (final film): not reached; beats 5 to 7 do not exist and there is no audio.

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

### G25. kin audio mix cannot level a project with no dialogue (medium, worked around)
- Command: `kin audio mix --dialogue silence.wav --bed bed.wav --sfx cue@t ... --target youtube`.
- Result: the sum came out at -23.9 LUFS. The mixer levels everything against the dialogue, and a
  silent dialogue track has no loudness to measure ("not measurable (under 400 ms or silent)").
- Workaround: `sound.py` gives the bed enough body to carry the integrated level, sums the cues with
  `kin audio mix`, then applies one gain and a soft ceiling to land on -14 LUFS (measured -14.03,
  true peak -1.94 dBTP; the MP4 probes at -14.06 LUFS). `kin render --audio raw` muxes it.
- Suggested fix: let `kin audio mix` take `--lufs <n>` (or a `music` target) that levels the whole
  sum when there is no dialogue, with a true-peak limiter instead of leaving the caller to do it.

### G26. Sound is a cue sheet written by hand against timings read off stills (low)
- The cue times in `sound.py` come from the beat sheet and a few stills (for example the B7 flood
  at about 22.7 s, B3 cards at about 7.45 s), not from the baked comps. If a beat is retimed the
  cues drift silently. `kin audio hear` reports 273 onsets; nothing checks them against picture.
- Suggested fix: a verb that lists visual events (layer entries, big pixel changes) with times so
  a cue sheet can be generated and verified against them.

### G27. Quiet seconds the probe still reads as quiet (medium, partly fixed)
- The first full render had near-zero energy at 1-3 s (B1), 4-7 s (B2), 8-9 s (B3) and a 1.2 s
  frozen tail in B4. Fixes: `extras.tsx` (`FrameRow`, `Ticker`) adds constant-velocity frame
  squares to B1 and scrolling frame counters to B2, B3 and B6; B4 got tonal variety (three greys
  plus cobalt accents), 50% more slabs, varied footprints and a camera that keeps creeping after the
  settle.
- Result: moving-layer proxy 1.65 to 2.19; mean energy 0.0477 to 0.0483; B4's last second rose from
  0.003 to about 0.017. Seconds 1-2 and 4-6 still read 0.004 to 0.008.
- Why: `kin ref motion` measures mean luma change on a 160x90 thumbnail, so thin outlines and small
  text barely register even when they move at 400 px/s. The picture has more going on than the
  number says. Suggested fix: weight by changed-tile count or edge change, not mean luma.
- Still open: B4 has no depth-of-field (no post pass in `ThreeCanvas`); the far band is fog only.

### G28. Sound take 1 was timed from the beat sheet and sounded off (fixed in take 2, measured not heard)
- Problem: every whoosh started 15 ms before a beat boundary, but the whip peaks 0.28 s after it
  (frame-difference peaks from a 0.1x PNG sequence: 3.48, 7.25, 10.78, 15.2 s), so each whoosh was
  early and over before the picture moved. Ticks were one identical sample, the bed was a constant
  A drone in sines, the mix was mono, and the tanh clipper distorted impacts at -14 LUFS.
- Fix (`sound.py`, take 2): cue times from the code's own timing constants and the measured peaks,
  whoosh envelope peak (0.27 s into the sample) aligned to the whip peak, pitched pentatonic ticks, a
  chord pad per beat that ducks under impacts, stereo placement, a 5 ms look-ahead limiter. Measured:
  -14.0 LUFS, true peak -2.29 dBTP, no limiter reduction needed, mono fold-down loss 0.36 dB,
  inter-channel correlation 0.84, MP4 audio probes at -14.02 LUFS. Nobody has listened to it: the
  agent cannot hear, so this is checked by numbers and by alignment, not by ear.
- A first attempt at width (left/right detuned pad voices) decorrelated the channels (mono loss
  2.8 dB, phase cancellation in mono); voices are panned instead.
- Suggested tooling: `kin audio hear` could report onset times against a video's visual events so
  alignment can be asserted instead of derived by hand (see G26).

### G29. Transitions are a pair: an exit and an entrance on one speed (closes G5, G6 for `kin new`)
- Command: `kin transitions apply whip-left --comp main --out <layer-a> --in <layer-b> --at <s> --duration 0.3 -o ops.json`
  (or `push-left`, `scale-through`, `cross-dolly`, and the other pairs in `kin transitions list`).
- What changed: a transition is two stage lists over one window, `out` for the outgoing shot and `in`
  for the incoming one, paired by index on one ease. Both shots therefore move at the same edge speed
  at every instant. `apply` writes whole tracks for both layers, keeps the keys of an earlier transition
  outside its window (so an entrance survives a later exit on the same layer), and refuses a speed
  mismatch at 0.02 or more. The flagship's beat joins now use `whip-left` pairs (`build.sh`, `build.ps1`).
- Measured on the ops themselves, through the document's own keyframe evaluator, 1920x1080, 200 samples:
  - `push-left`, 0.4 s: both sides peak at 13,709 px/s; the speed at the cut and at the end is 3.8 px/s
    on each side; `speed_match_error` 0.0; opacity rate error 0.0.
  - `whip-left`, 0.3 s: both sides peak at 31,925 px/s; 3.3 px/s at the cut and the end on each side;
    `speed_match_error` 0.0. The sharper ease peaks at 5.0 times the average speed, against 2.9 for the push.
  - All eight transitions match within 0.02 on landscape and portrait (unit tests); each side is a single
    bell with no jump between samples.
- Shutter: the document has one shutter per comp, not one per layer or per window. A whip raises the comp
  to 360 for the whole comp and never lowers it. Consequence for the flagship: the whole film's comp
  shutter becomes 360 once the whips are applied, not only at the whips. Check a still away from a whip
  before judging the film.
- G5 (`whip-left` is an exit only): closed. The incoming shot now moves with the outgoing one, and both
  are on screen for the whole window.
- G6 (new comps default to shutter 0): closed for `kin new`. The starter already writes `comp main`
  with shutter 180 (checked on a fresh project). The `create-comp` op still defaults to 0 (`ops.rs`);
  it was not changed, because the request was for `kin new` and that op is used by other verbs.
- Limits, stated where the tool checks them:
  - `set-prop` cannot move a layer's start, so the incoming layer must already start at or before the
    cut. The overlap is the window itself: both shots must be on screen for the whole window, and the
    window must hold at least `overlap_frames` frames. A refusal names the layer and its start.
  - `scale-through` and `cross-dolly` need the incoming layer above the outgoing one (`stack: in-above`);
    the apply refuses otherwise. `whip` and `push` do not care about the stack.
  - One ease per property track: a chained track takes the ease of its latest transition. Keys after the
    window are kept at their values, so a track that already has keys after the cut is not re-derived.
  - Stage now carries an opacity multiplier. Moves refuse it in `vet`, because only transitions write opacity.
- Not done: the flagship build was not run (the request was to change the script and type-check it). The
  rendered film, its stills and its sound were not checked, and the 360 shutter is unseen on the film.

### G30. `kin check` could not see a bad transition: motion and join detectors added, pixel flashes only in `kin strip` (high, partly closed)
- Why: the film's transitions were not smooth and `kin check` passed them with 0 errors. It had no detector for velocity
  discontinuities, for a join where only one side moves, for a blank gap at a cut, or for speeds that differ at the seam.
- Added (`crates/kinema-checks/src/motion.rs`, wired once in `run_with`; each is in the taste whitelist):
  - MOTION-KINK (warn): per keyframed position, scale or rotation track, a speed jump between adjacent frames over 35% of
    the track's peak, unless one side is a stop of three frames or more. Speed is an instantaneous forward difference over
    an eighth of a frame: a 12-frame push read by frame steps showed a 36% step at its peak, which was sampling, not motion.
  - MOTION-ABRUPT (warn): a constant-speed move over 0.2 s with full speed at an end. It is not reported where EASE-FLAT
    already reports the track, so on a linear slide only EASE-FLAT speaks. In practice it fires only on a constant slide
    built from short segments, which EASE-FLAT's 0.2 s and 2% rules miss. Spinners (over one turn) are skipped.
  - TRANS-ONESIDED (error), TRANS-VELMATCH (warn), TRANS-DEAD (error), TRANS-STROBE (warn): a join is an outgoing and
    incoming full-frame shot (60% of the comp box) whose out and in times are within 0.5 s. The window runs 0.4 s either side.
  - Measured on a `kin transitions apply push-left` project (1920x1080, 30 fps, shots 0 to 1.4 s and 1.0 to 3.0 s): 0 errors;
    the five transition and kink detectors are silent; the only warnings are EASE-FLAT (symmetric) on the recipe's own
    `bezier(0.65,0,0.35,1)`, which the library writes on purpose. That conflict is open: see below.
- `kin strip --comp <id> --around <s> [--frames -12:12] [--step 2] [--scale 0.2] -o strip.png` (`crates/kinema-cli/src/strip.rs`):
  tiles the frames into a 6-column PNG with a 4 px gutter, and prints frames, times, mean Rec. 709 luminance per frame, the
  largest step between neighbouring samples, `flash` when that step exceeds 0.25, and `dead_frames` (every pixel one colour).
- What the document checks cannot see, and what they assume:
  - A flash is a pixel fact. `kin check` never renders, so a white frame, a dropped frame or a blown exposure is invisible
    to it. Only `kin strip` sees a flash, and only on the frames it samples: with the default `--step 2`, a flash that falls
    on an odd frame between samples is missed. Use `--step 1` to read every frame; the output says so when the step is above 1.
  - A solid-colour shot is one colour on every frame, so every frame of a test project's solid shots counts as dead. On real
    footage dead frames mean a real blank.
  - Blur is not measured. A 180 degree shutter smears a fast move, and the strip shows the smear as a mixed frame, which is
    correct; the document checks only that a shutter is set, not that it blurs the move.
  - The joins are found from layer times. A cut made by two layers that do not meet within 0.5 s is not a join, and a
    small layer (under 60% of the comp) is never a shot, so a split-screen or a picture-in-picture cut is not checked.
  - TRANS-VELMATCH compares position speed only. A scale-through is one-sided in position and is judged on TRANS-ONESIDED
    by its scale tracks, which that check counts as motion, but it is not speed-matched.
  - No detector reads the velocity curve's shape. MOTION-KINK finds jumps; whether the bell is the right bell is still a
    reviewer's call on the strip.
- Open conflict, not changed here: EASE-FLAT marks `bezier(0.65,0,0.35,1)` as symmetric, the recipe `transitions apply` writes
  for `push-left`. A good join therefore carries EASE-FLAT warnings by design. Either EASE-FLAT should exempt a join's
  recipe, or the recipe should not be symmetric. Decision for the directing side.
- Not done: the detectors were not run on the film or on any real footage; the thresholds (35%, 15%, 60 px at 1080p, 0.25
  luminance) are the spec's numbers, not measured on a human test. `kin check` still prints "every defect carries a fix_op"
  in its note, which is untrue for the advisory codes, including these.

### G31. Baked text was outside the type rules; the text manifest closes G-07 for fonts (medium, closed for fonts)
- Tried: `kin compose bake` on the untouched beats 1, 4, 5 and 7, then `kin check`. The bake now writes
  `text-manifest.json` (every visible run, sampled on frame 0, the last frame and every 6th frame), and
  `kin check` runs TYPE-MIXED-RUN, TYPE-ITALIC-EMPHASIS, TYPE-FAKE (error) and TYPE-SCALE on it.
- Result on the untouched beats: beat 4 "decoration.", beat 5 "keyframe." and the beat 7 tagline were
  flagged as a serif italic inside a Lato line (TYPE-MIXED-RUN and TYPE-ITALIC-EMPHASIS). Beat 1 was NOT
  flagged: its two headline lines are separate mask lines, and each line is its own block by default. A
  headline only counts as one block when it carries `data-block`, which is why the fixed beats do.
- The beat 1 FrameRow highlight (a paper number on a cobalt cell) was flagged as a colour swap. Each
  numbered cell now carries its own `data-block`, since each cell is its own object with its own fill.
- Fix on the film: every headline is one block in Lato, one colour (ink on paper, paper on ink), no
  slant. Emphasis is a drawn cobalt bar under "written." (beat 1), "decoration." (beat 4) and "keyframe."
  (beat 5). Beat 7's wordmark and tagline are separate blocks, and the tagline is Lato regular in the dim
  colour, with a taller line box so the "g" descender is not clipped by the wipe. After the fix,
  `kin check` on beats 1, 4, 5 and 7 reports 0 errors and no type warnings.
- Not done: emphasis by weight inside a headline. `MaskText` takes one weight per block, so a 400 to 700
  step within a line needs a change to `components/MaskText.tsx`, which this pass did not touch.
- What the manifest cannot see:
  - text drawn on a canvas (2D `fillText`) or in WebGL or three.js, which the DOM walk never reaches;
  - text inside an image or a rasterised asset;
  - text that exists only between sampled frames: a word on screen for less than 6 frames can be missed;
  - a multi-line headline with no `data-block`, which is judged line by line.
- Bakes made before this change have no text digest. The next `kin compose bake` re-renders them once to
  record it, and until then COMPOSE-STALE and the type detectors treat their text as unknown.
- Suggested fix: extend `MaskText` with a per-segment weight, so a headline can emphasise by a weight step;
  sample every frame for short-lived text if a film needs it; a canvas text hook for the runtime.

### G33. Camera rig, motion blur and what the 3D layer still lacks (medium, partly closed)
- Tried: beat 4 moved on a hand-rolled smoothstep S-curve with a sine sway and 3.5 degrees of roll, then a constant creep, with the look-at target moving separately from the position. Replaced by a reusable rig in `packages/compose/src/three/rig.ts` (exported from `@kinema/compose/three`):
  - `cameraPath`: centripetal Catmull-Rom, re-parameterised by arc length.
  - `progressAt`: minimum-jerk time profile with a small skew (|skew| <= 0.3) and a hold after the move.
  - `rigAt`: position on the path; look-at target is a point a fixed arc distance ahead, smoothed by two cascaded first-order lags (a critically damped response, advanced exactly from frame 0, so the same frame gives the same bytes in any call order); up is world up unless `roll` is set; fov from config.
  - `kinematics` and `validateRig`: speed, acceleration and jerk per frame; flags roll, fov outside 25 to 35 degrees, peak speed and acceleration over limits, adjacent-frame speed jumps over 5 percent of peak, and non-zero start or end speed.
- Beat 4 numbers (48.1 world units, 198 frames of move, 72 frames of hold, 60 fps, limits 32 units/s and 36 units/s^2): peak speed 30.22 units/s, peak acceleration 29.83 units/s^2, peak jerk 268.9 units/s^3, largest adjacent-frame speed change 0.497 units/s (1.6 percent of peak), start speed 0.0007, end speed 0. `validateRig` returns no problems.
- Motion blur: `<ThreeCanvas shutter={180} samples={8}>` draws sub-frames at midpoints across the shutter, reads them back (8-bit RGBA), sums them in a Float32 accumulator in JS, and shows the mean through a full-screen quad. No float render targets are needed, so it runs on any WebGL context. Sub-frames are 8-bit; the accumulation is float. `shutter` 0 (default) runs the original single-draw path.
- Beat 4 assets: ground plane in ink2 that fades into the ink fog, a hemisphere light plus one key light, skyline height clusters, four cobalt hero slabs (the nearest slab to the path in each of the first four depth rows).
- Verified: 130 bun tests pass (rig, shutter and existing suites), `tsc --noEmit` is clean, and beat 4 bakes (270 frames). Frame 120 rendered twice in separate processes gives the same sha256 (e90e3775...). Stills at frames 0, 40, 80, 160, 197 and 240 were viewed; frame 120 with and without shutter was compared (the blur is visible as soft edges along the motion).
- Not verified: a shutter-0 byte comparison against the old code (the old beat no longer exists); `kin ref motion` on an MP4 (no ffmpeg on this machine, and the MP4 path was not run); all 12 consecutive frames were viewed only at 100 and 111.
- What the stills show, honestly: the headline "decoration." is set over the nearest white slab in the field, so the "n" is partly covered at frame 197 and 240; the near rows rise late (rise 100 to 140 frames), so the first half of the push shows only far slabs and the near field pops up from the ground during the move (a smooth 40 frame rise, but it reads as an arrival); the cobalt hero slab nearest the camera is large and sits in the bottom right corner at the hold.
- Still missing for a film-grade 3D layer:
  - depth of field: no bokeh pass; the lens is a pinhole, so the focus plane never moves with the rig;
  - ambient occlusion: contact shadows under slabs and where slabs meet the ground are absent;
  - HDRI or image-based lighting: lighting is one hemisphere and one key light, with no environment map;
  - glTF assets: slabs are procedural instanced geometry, not authored models or imported meshes;
  - shadow maps: the key light casts no shadows;
  - float HDR: the blur accumulates 8-bit sub-frames, so highlights clip before averaging;
  - a per-config test that renders the blur in a browser (the blur unit tests cover the averaging math only).
- Suggested fix: move the aim point or the field so the headline has clear ink above the skyline (try a higher `aimOffset`); bring near rows up earlier in the rise order; add a float target path when the runtime exposes EXT_color_buffer_float; add a DOF pass keyed to the focus distance in the rig config; add an AO pass or baked contact shadows; load glTF through an asset hook when the runtime has one.
- G33 follow-up (fixes to the three weaknesses above):
  - Headline legibility: the aim is now 0.45 units below the path point, so the horizon sits about 45 percent down the frame and every slab top (all below the eye) projects under it. On the headline-free hold frame (269) the top 45 percent has 0 of 691,200 pixels off the ink colour. Contrast of paper (#F4F2ED) against the background behind the headline box (110,120 to 1000,440): worst case 5.08 to 1 (brightest pixel, a slate slab edge), 99th percentile 5.82 to 1, median 16.75 to 1. Passes 4.5 to 1.
  - No popping: the rise animation is removed, so every slab stands fully risen from frame 0. Frames 100, 101 and 102 were viewed: slabs do not grow; the only change is camera parallax and motion blur.
  - Cobalt: hero slabs are now in depth rows 5 to 8 (at least 25 units beyond the camera's end point), limited to 3.5 units tall. The oversized slab in the lower right of the hold is gone. Cobalt sits in the centre and mid-field.
  - Tests: 130 pass, tsc clean; beat 4 bakes (270 frames); stills viewed at frames 0, 80, 160, 197 and 269.
  - Remaining weaknesses: the frame is bottom-heavy (the top 45 percent is empty ink, so the field is a band across the lower half); the headline's worst-case contrast of 5.08 to 1 depends on one slate slab that reaches the box edge; two slabs still crop at the bottom edge at the hold; no DOF, AO, HDRI or glTF (as listed above); `kin ref motion` not run.

### G34. The 3D layer had procedural boxes, a pinhole lens and no real assets (medium, partly closed)
- Tried: beat 4 is procedural instanced boxes under one hemisphere light and one key light, with no lens model, so nothing softens with distance and the 3D layer reads as a diagram. Closed in this step:
  - glTF and HDR loading: `useGltf` and `useHdr` in `packages/compose/src/three/studio.ts` hold the frame with delayRender until the file has loaded, through the read-only entry-folder asset server (src paths are relative to the entry file, absolute and remote paths are refused).
  - Studio lighting: `studioLighting` sets the HDR as `scene.environment` only (the background is never set), ACES tone mapping, PCF soft shadows and one soft key light; `shadowCatcher` is a flat shadow-only ground; `normaliseModel` scales a model to a given longest side and stands it on the origin.
  - Depth of field: `<ThreeCanvas aperture focus>`. `apertureOffsets` (`packages/compose/src/three/shutter.ts`) gives deterministic offsets on a disc (a golden-angle spiral in opposite pairs, so the mean is zero; an odd count adds the centre). Each sample moves the eye on the disc and aims at the focus distance. Shutter and lens share one accumulator, and with both at 0 the single-draw path is unchanged. `setup` now receives the renderer.
  - Demo: `packages/compose/examples/flagship-v3/beat6.tsx` (comp `v3-beat6`, 4.0 s), a Poly Haven Camera_01 model (CC0) under studio_small_09 (CC0), on a 3.4 s rig push with a 180 degree shutter, aperture 0.18, focus following the rig's distance to a body point, a Lato headline in ink on paper and a cobalt bar. The asset binaries are not committed (`examples/flagship-v3/assets/.gitignore`); `fetch.py` and `CREDITS.json` are.
- Verified: 143 bun tests pass (including `apertureOffsets`: count, zero mean, centre point for odd counts, radius bound, aperture 0 gives zeros, determinism; and the `ThreeCanvas` aperture and focus prop types), `tsc --noEmit` clean. The rig passes `validateRig` for beat 6 (peak speed 3.45 units/s, peak accel 3.31 units/s^2, no speed jump, start and end speed about zero). Stills were rendered with `kc still` (single frames, not a bake) at frames 0, 120, 170 and 239 and viewed. At 239 (hold) the headline is legible (ink on paper, about 17 to 1 by the usual formula; not measured in pixels), the camera is recognisable, the lens face is sharp, and the top of the body and the strap ring soften. At 120 the motion blur and the lens softening both show.
- Not verified: a full `kin compose bake` of beat 6 and a `kin render` through a main composition (not run, and no MP4 was made); pixel-level contrast measurement of the headline; render time per frame with 16 lens and shutter samples (not measured); whether the shallow DOF reads at real playback speed.
- What the stills show, honestly:
  - the depth of field is a 16-sample disc, so the blur is stacked copies, not a smooth bokeh; the top rim of the body shows visible stepping at the hold;
  - focus is the distance to a hand-set body point (`BODY` in beat6.tsx), not measured from the mesh; the front and back of the body soften only modestly at aperture 0.18;
  - the longest part of the asset is the strap loop, so `normaliseModel` sizes the strap, and the body is about half of `MODEL_SIZE` (the framing was tuned by eye);
  - the frame at 0 is a small model in a wide empty field, which reads as an opening shot, not a hero.
- Still missing for a film-grade 3D layer:
  - bokeh quality: more lens samples, or a post pass that blurs by the circle of confusion, so the blur is smooth;
  - measured focus: derive the focus distance from the mesh bounds or a named node, not a constant;
  - ambient occlusion beyond the single key-light shadow;
  - float HDR: the blur still accumulates 8-bit sub-frames (the G33 caveat);
  - a browser test of the lens path (the unit tests cover the offsets and the prop types only);
  - a second model or a second beat using the same loader, so the pattern is proven beyond one asset.
- Suggested fix: raise the lens sample count in beat 6 and time one frame before deciding; add a `focusNode` option that reads a named node's world position; move the DOF blur to a post pass once the runtime exposes a float target.
