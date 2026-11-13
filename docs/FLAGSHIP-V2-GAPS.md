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

### G9. Probe found a 0.75 s static segment in beat 1 (fixed)
- First probe on the preview: `static` 0.25 to 1.00 s (energy 0.159), which breaks gate 2.
- Fix: a landing ripple from the dot at 0.15 s (`beat1.tsx`, `DotAndBaseline`). The second probe
  is in the Results section below.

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

## Results

See the final report for the measured probe numbers. Each gate was checked as follows:

- Gate 1 (stills): beat 1 at frames 4, 20, 24, 50, 90, 120, 150, 186; beat 2 at 60, 150, 215.
  Two passes on beat 1 and one on beat 2.
- Gate 2 (probe): run on the assembled preview (beats 1+2), see the report.
- Gate 3 (grep): `gradient`, `blur(`, `drop-shadow`, `textShadow`, `glow`, `bloom`: no hits.
  `boxShadow`: two hits, both the single `CARD_SHADOW` token in `Card.tsx` and `CodeWindow.tsx`.
- Gate 4 (type): every size is 40 px or more; headline 200 px; text inside the 90% box.
- Gate 5 (determinism): see the report.
- Gate 6 (final film): not reached; beats 3-7 do not exist yet and there is no audio.
