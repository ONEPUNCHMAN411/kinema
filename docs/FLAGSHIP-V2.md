# Flagship v2: "Motion, written." (storyboard and quality bar)

Status: brief for the rebuild. The v1 flagship (docs/FLAGSHIP-GAPS.md) was a tooling probe built from
flat native shapes; it looked basic and had too little going on for 20 seconds. v2 is a real film.

## What it is

A 24.5 s, 1920x1080, 60 fps brand film for Kinema ("motion for agents"). Original: no Apple assets, no
copied copy, no shot-for-shot remake of any reference. Silent-film test first: it must read without
sound; sound then adds rhythm.

## How it is built

- **Authoring:** each beat is a React composition in `@kinema/compose` (SVG, CSS, three.js), baked to a
  transparent PNG sequence with `kin compose bake`. This is where the graphic richness lives.
- **Assembly:** a Kinema document puts the baked beats on one timeline as media layers. Kinema owns
  the edit: whip transitions (position + motion blur via the shutter), the final collapse, retime,
  audio, `kin check`, render. One command rebuilds everything.
- **Per-beat comps, not one big comp:** a beat bakes in minutes and independently, so iteration is
  cheap and agents can work on disjoint files.
- Files: `packages/compose/examples/flagship-v2/` holds `tokens.ts`, `fonts.ts`, `components/`, one
  `beatN.tsx` per beat, `build.sh`/`build.ps1`, and `assemble.ts` (emits Kinema ops).
  No media committed.

## Design system (tokens.ts is the single source)

- **Palette:** paper `#F4F2ED`, ink `#111214`, dim `#8B8F98`, accent cobalt `#2B50FF` (meaning: the
  thing being made / active), coral `#FF5C39` (meaning: the old way / error), mint `#19C37D` (meaning:
  verified / shipped). Backgrounds are flat paper or flat ink. No other colours. Contrast >= 4.5:1
  for text, >= 3:1 for graphics.
- **Banned (amateur tells):** neon, glow/bloom, gradient text, gradient backgrounds, vignette,
  particle clouds, nebula backdrops, tracked ALL-CAPS HUD labels, bounce on everything, screen
  shake, flicker. Depth comes from overlap, scale, matte shading, soft shadows on cards (one subtle
  shadow style, defined once), blur-by-depth, parallax and camera motion.
- **Type (bundled OFL fonts only, loaded with @font-face from the repo's assets/fonts and gated with
  `delayRender`):** Lato (headlines and UI), Space Mono (code and numbers), a bundled serif (PT Serif
  italic) for the single emphasised word of a headline. Headlines 140-220 px, labels >= 40 px,
  everything inside the 90% title-safe box.
- **Motion tokens:** entrance ease-out `cubic-bezier(0,0,0.2,1)`, exit ease-in
  `cubic-bezier(0.4,0,1,1)`, moves ease-in-out `cubic-bezier(0.4,0,0.2,1)`. Springs are lightly
  damped (overshoot <= 6%). Stagger siblings 3-6 frames at 60 fps = 6-12 frames. One *primary*
  motion at a time, but every beat has continuous *secondary* life (slow drift, parallax, ticking
  numbers, cursor) so nothing is ever dead.
- **Motion budget (the answer to "not enough motion"):** something new enters, transforms or leaves
  every 0.4-0.6 s; at least 3 independently moving layers on screen in every beat (foreground,
  midground, background); the camera (a slow push, drift or orbit) is never still except for the
  last 1.2 s hold; no static frame longer than 0.5 s anywhere else.

## Beat sheet (timings in seconds, 60 fps)

**B1 0.0-3.2 "Dot to line" (paper).** A cobalt dot lands at 0.15 (ease-out scale, 4% overshoot),
squashes and stretches into a streak and travels along a curved path to the left third (motion
blur streak, 0.7-1.3); behind it an SVG stroke draws on, becoming the baseline. The headline
"Motion," slides up per character from line masks (stagger 4 frames, Lato 700, ~200 px) and
"written." follows in the serif italic, cobalt, with a hand-drawn underline that draws on. Secondary:
faint dot grid drifting at ~20 px/s, whole stage pushing in 2%. Hold 0.4 s of calm before the cut.

**B2 3.2-7.0 "Code to cards" (ink, whip in from B1).** Left: a glass-free flat code window (ink-2
`#1A1C20`, Space Mono ~34 px, six syntax-coloured lines of kin ops) enters from below, decelerating,
with a few degrees of 3D tilt that settles; it types ~30 chars/s with a blinking cursor. Right: as
each line "commits" (a quick highlight sweep) an object appears on a stage card: rounded square
scales in, circle, ring that draws on (stroke trim), then a rounded triangle, assembling a
play-button tile. A thin cobalt connector draws from each committed line to its object (10-frame
draw-on). Secondary: both panels float +-6 px out of phase; the stage card grid pans.

**B3 7.0-10.5 "Stack" (paper, whip).** Five notification cards spring in from the lower right with 8-frame
stagger and stack with depth (scale 1, 0.96, 0.92 behind; slight vertical offset): "Render queued",
"19 of 19 checks passed" (mint dot), "Frame 412 verified", "Audio at -14 LUFS", "Shipped" (mint).
Left: two huge tabular numerals count up with ease-out: "60" with label "fps" and "0" with label
"pixels differ", the labels in Space Mono. Underline sweeps under each number. Secondary: cards and
numerals drift in opposite directions ~8 px for parallax.

**B4 10.5-15.0 "Depth" (ink, real three.js).** A field of ~40 flat-shaded rounded slabs (instanced
boxes, matte standard material, ONE key light + soft ambient + weak rim, flat fog colour for depth
fade, camera FOV 38) arranged in three depth bands like a city of cards. The camera dollies forward on a
gentle S-curve with 3-4 degrees of roll while slabs rise from below in a stagger wave as it
approaches; cobalt slabs appear sparingly as accents. Blur-by-depth on the far band. At 13.8 the
camera settles and the title "Depth, not decoration." reveals through mask lines (Lato + serif italic
on "decoration"). Verify determinism of the three.js scene (same frame twice = same bytes).

**B5 15.0-19.0 "Time is a keyframe" (paper).** A row of 24 square frames (numbered, Space Mono) scrolls
across with parallax against a ruler; a cobalt playhead rides the strip. Playback accelerates: slow
(frames lingering) to fast (blurred streaks with echo copies at fixed frame offsets) and back, with a
speed-ramp curve drawing on below. A cobalt ball crosses on the same ramp, leaving a fading
frame-echo trail. Headline "Time is a keyframe." with "keyframe" in the serif italic. Secondary: tick
marks, a counter running timecode.

**B6 19.0-22.0 "Hits" (alternating paper / ink / cobalt, hard cuts and whips).** Five hits at 19.0,
19.55, 20.1, 20.65, 21.2 (about 109 BPM feel), each a different bold graphic with a 1.0 to 1.06 to 1.0
scale punch and 2-frame motion-blur whip in: a colour-block wipe with the word "frames", a giant
numeral "19", a ring drawing on, a tile grid flipping in a stagger wave, a pill sliding with
"checked". Cuts alternate backgrounds so the rhythm reads. Each hit has secondary motion for its
entire 0.55 s.

**B7 22.0-24.5 "Resolve" (cobalt to paper).** Everything collapses into a single cobalt circle that
scales up to flood the frame, resolves to a ring, then a play triangle, then settles; the wordmark
"Kinema" (Lato 700) and the line "Motion for agents." (serif italic) enter with a mask reveal. Final
hold 1.2 s with a barely perceptible push-in.

## Sound (planned from the start, added after the picture works)

Use the repo's synth and mix verbs (`kin audio synth <riser|tick|impact|whoosh>`, `kin audio mix`).
Cue table: soft tick at each B1 dot landing; low impact at the headline settle; tick per committed
code line; whoosh on every whip (start 10-20 ms early); tick per notification card; riser through B4
into a soft impact at 13.8; ticks on the frame row; five hits in B6 on the beat; riser into the B7
collapse, impact on the circle flood, a final soft chime-like tick on the wordmark. One SFX per beat
at most besides B6. A sparse synthesized bed under everything at about -26 LUFS under the hits. Mix
to -14 LUFS, true peak <= -1 dBTP, `kin check` LOUD must pass.

## Quality gates (a beat is not done until all pass)

1. Bake the beat, then render 4-6 stills at the key cue frames and LOOK at them (Read the PNGs). Judge
   against the banned list and the motion budget. Iterate at least once.
2. `kin ref probe` the rendered beat (or the assembled film): there must be no `static` segment longer
   than 0.5 s except the final hold, and mean motion energy must be clearly above the v1 flagship's.
3. Grep the sources for `gradient`, `blur(`, `drop-shadow`, `boxShadow`, `textShadow`, `glow`, `bloom`
   and justify every hit (the one soft card shadow is the only expected one; blur only for depth and
   motion blur).
4. Text at least 40 px, inside the 90% box, contrast checked.
5. Determinism: baking the same beat twice gives identical frame hashes (the compose tests already
   assert this for the runtime; assert it for each beat's still frames).
6. Final film: `kin check` with no errors, every finding either fixed or explained, loudness passes,
   the MP4 has an audio track and plays with seeking.

## Honest limits to record, not hide

If a beat cannot reach this bar with the current tooling, write the gap in docs/FLAGSHIP-V2-GAPS.md
(what was tried, the command, what happened, severity, suggested fix) and ship the best honest version.
