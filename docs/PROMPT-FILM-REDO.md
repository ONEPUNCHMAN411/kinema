# Prompt for the film-redo agent

Copy everything between the rules into a fresh agent session that starts in
`C:\Users\user\Downloads\projects\kinema`.

---

## Your job

Re-cut the Kinema flagship film so it reads like craft, not like the last four passes: a new look,
a slower cut, and transitions you cannot spot. The engine, the studio and the skills already exist
in this repo — your work is to obey the skills and to prove it with measurements, not to build new
tooling.

Nothing is committed. Do not commit, push, open a PR or merge. Work in the working tree.

## Where things are

- Repo root: `C:\Users\user\Downloads\projects\kinema`. Binary: `./target/release/kin.exe`
  (`kin` below). Prefix PATH with `$USERPROFILE/.cargo/bin` for `cargo`.
- The film project: `target/film-v3/film` (doc `doc.json`, journal `.kinema/journal.jsonl`,
  asset pool `assets/audio`, bakes `.kinema/cache/compose/v3-beat*`).
- The beats: `packages/compose/examples/flagship-v3/beat1.tsx` … `beat7.tsx`, plus `camera.tsx`,
  `assemble.ts` (the timeline and the six joins), `build.sh` (the full pipeline).
- The design tokens the beats share: `packages/compose/examples/flagship-v2/tokens.ts`
  (`COLOR`, `FONT`, `TYPE`, `EASE`, `SPRING`, `STAGGER`, `SAFE`) and
  `packages/compose/examples/flagship-v2/fonts.ts` (bundled OFL faces, loaded from `assets/fonts`:
  Abril Fatface, Bebas Neue, Lato, PT Serif, Space Mono).
- The skills: `kin skills list`, `kin skills show <id> --markdown`, `kin skills for <DETECTOR>`.

## The verdict you are answering

The last cut was sampled at 5 s and the response was: it feels the same — the colours and the font
too; the skills were not followed; it is far too fast; and it uses the same transition, and you can
tell it is a transition. Treat that as the acceptance test. A new cut that still opens dark with
cobalt and a mono terminal has failed, whatever its check score says.

## The reference, and what "you cannot tell" means

The bar is Google Workspace's launch film **"Introducing Google Vids"**
(`https://www.youtube.com/watch?v=4SCjXcBeW1E`, 86.7 s at 29.97 fps). It has been pulled and
measured: **read `docs/REFERENCE-GOOGLE-VIDS.md` before you design anything**, and open the three
17-frame strips at 3-frame steps that prove it (`target/ref-google-vids/analysis/cut-01.png`,
`cut-19.png`, `cut-42.png`). The video itself is at `target/ref-google-vids/4SCjXcBeW1E.mp4`
(git-ignored, measurement only, never an asset).

What was measured, and what it corrects:

| measurement | value |
|---|---|
| cuts | 45 in 86.7 s — one every **1.93 s** |
| mean frame-to-frame difference | **4.78 / 255**; **zero** static passages |
| luminance change across a cut | **median 12.6**; 23 of 45 cuts change less than 15 levels |
| motion just before / just after the cut | **3.63 / 14.56** — the incoming shot is already moving ~4× faster |
| direction agreement across the cut | only **28 %** within 30° |

The first guess — "both sides share one velocity, and the cut hides in that match" — is **wrong** and
must not be implemented. The real recipe is: **cut into an accelerating shot, keep the exposure,
carry an object across.** The six mechanics the film actually uses, in order of appearance:

1. **Typographic match cut.** A phrase is full-bleed in shot A and a small UI chip in shot B, same
   family, same position, same gradient (9.78 s).
2. **Container morph.** A pill stays exactly where it is while its contents change — `Play` becomes
   `AI powered` inside the same pill, glow rings scaling out around it (78.6 s). No cut at all.
3. **Carry-over scroll.** Rows of gradient pills scroll vertically; the next screen arrives with the
   same pill language in the same columns (41.2 s).
4. **Text swap inside a live field.** A caret types; the line is cut away mid-word; the next shot is
   the same field, already typing the next line (18.0 s, 35.1 s).
5. **One act break through black.** The film's only fade: light scene, aperture icon, down to black,
   dark act opens on a red record button scaling from the same centre (65.2 s). One, not five.
6. **Speed-blur type wipe.** A word enters with motion blur fast enough that the blur is the join
   (78.6–86 s).

Also visible in the frames: the ground is a **pale gradient**, never flat; surfaces are translucent
rounded pills with a thin rim light; the type is a calm grotesk at poster size; the palette is one
blue family with a violet and an orange accent appearing inside gradients, not as separate accents.

The film does not have to be about Google or look like a Google ad, but it must be built with that
mechanic: light, gradient-lit, soft, cut into motion, and joined by objects that carry across.

## Read first, in this order

1. `kin brief --for "<the film, in one sentence>" --project target/film-v3/film --save`
   then `kin brief --check --project target/film-v3/film`. This writes `.kinema/brief.json` and is
   what `SKILL-BRIEF` and `SKILL-GAP` grade. Do it before you touch a beat, not after.
2. `kin skills show craft-contract --markdown` — the bar every pass is held to and the order of work.
3. `kin skills show agent-tells --markdown` — the index of tells that make work read as generated.
4. `kin skills show colour-system --markdown` — one accent, neutral ramp, roles, 60/30/10, contrast.
5. `kin skills show typography --markdown` — two families, one ratio, four sizes, tracking by size.
6. `kin skills show motion-curves --markdown` — the measured bands and curves (numbers below).
7. `kin skills show motion-direction --markdown` — one personality per film, three layers per beat.
8. `kin skills show transitions --markdown` — a transition is a pair, motivated, both shots live.
9. `kin skills show kinetic-type --markdown` and `kin skills show shot-composition --markdown`.
10. `kin corpus motion`, `kin corpus colour`, `kin corpus type`, `kin corpus camera` — the numbers.
11. `kin fonts recommend "<your look in a sentence>"` before you choose type.

## The numbers you must obey (from the skills, not from taste)

Motion (`motion-curves`, measured on 21,063 segments from two professional Premiere packs):

- bands at 60 fps: impulse 1–6 frames (median 2.5), snap 7–18, move 19–60 (median 57.5), hold > 60;
- default move curve is the bell `cubic-bezier(0.333, 0, 0.667, 1)` over 30–60 frames — 97.7 % of
  measured segments are this shape; do not decorate it;
- settles use `cubic-bezier(0.333, 0.722, 0.667, 1.556)` at 25–35 frames; flat landings
  `cubic-bezier(0.167, 0, 0.833, 1)` at 28–55; long drifts `cubic-bezier(0.333, -0.217, 0.667, 1)`
  at 100–250 frames;
- not one linear segment exists in the corpus. Any linear move, and any keyframe that holds the same
  value for three sampled frames inside a move, is a defect the checker will name.

Type (`typography`):

- at most two families, and they must differ in structure, not weight; utility (mono) only for data
  or code, never for the headline of a film about craft;
- ladder at 1080p: display 100–125, headline 64–80, subhead 40–50, body 24–32, caption 40,
  utility 16–20; four sizes or fewer in one piece; tracking −0.02 em on display, 0 on body;
- bundled display faces are Abril Fatface and Bebas Neue; body Lato or PT Serif; there is no italic
  mono and no invented weight.

Colour (`colour-system`):

- one accent hue with one job; neutrals tinted toward it at chroma ≤ 0.02; roles are ground,
  surface, text, muted, accent; proportions 60/30/10;
- body text 4.5:1, large text and UI 3:1; on a dark ground push text to L 0.85 or above, on a light
  ground keep it at L 0.32 or below;
- no second accent, no saturated text under 32 px on a saturated ground, no rainbow.

Transitions (`transitions`):

- a transition is a pair: the outgoing move on shot A and the incoming move on shot B share one
  speed profile across the boundary; both shots are live during it; and something both shots share
  motivates it (a line, a colour, a shape, a direction of travel);
- a fade, a wipe or a stamped-in preset is what the audience reads as "a transition".
  `TRANS-VELMATCH`, `TRANS-ONESIDED`, `TRANS-DEAD` and `TRANS-STROBE` are the detectors; a
  zero-velocity side or a dead half is an error.

## What the film is now, measured

`kin check --project target/film-v3/film` today: **106 errors / 59 warnings**, document hash
`a4534da1`, version 541, seven GPU bakes recorded in the document at 18 handles each.

| code | count | what it means |
|---|---|---|
| `LAYOUT-SAFE` | 44 | type outside the 5 % safe box (visible in the 5 s sample: the `1920×1080` label is cut by the frame edge) |
| `LAYOUT-OVERLAP` | 29 | boxes colliding |
| `LAYOUT-CLIP` | 13 | type running out of its box |
| `LAYOUT-CROWD` | 8 | too many boxes in one region |
| `CAMERA-FROZEN` | 35 | 17 whole-frame stills (19-frame pre-roll/post-roll clamp on every beat, the opened join slide) + 18 element stalls |
| `CAMERA-LINEAR` | 14 | constant-velocity wrappers — linear moves |
| `PALETTE` | 7 | saturated hue families per beat; the film's own pixels |
| `CUE-ALIGN` / `CUE-SILENT` | 5 / 1 | sound not landing on the picture |
| `SKILL-BRIEF` / `SKILL-GAP` | 1 / 8 | no brief at `.kinema/brief.json`; eight required skills unread |

The current design system: ground `#111214`, paper `#F4F2ED`, accent cobalt `#2B50FF`, mint
`#19C37D`, coral `#FF5C39`; Lato for headlines, Space Mono for code, PT Serif for one italic word.
`TYPE` lists seven sizes — display 220, headline 200, title 150, numeral 300, body 56, label 44,
code 40 — three of them above the craft ladder's 125 px display step, and the system is the same
dark-plus-cobalt-plus-mono look the last three flagships used. The opening beat is 3.5 s (210 frames) with a 4-frame-per-character type-on,
JSON lines 9 frames apart and a 19-frame frozen head. This is why the sample reads as "the same".

## The work

1. **A look, chosen before any keyframe.** A light ground with a soft gradient rather than flat
   ink: pale, airy, lit from one side. One accent hue that is not cobalt (a product blue is allowed
   only if it is clearly a different, lighter blue and carries a rim-light job), its job written
   down; a neutral ramp tinted to it; ground/surface/text/muted/accent as roles, not swatches;
   translucent rounded surfaces with one soft shadow; a display face that is not the mono (Lato
   Bold at 100–125 px with −0.02 em tracking is the closest bundled grotesk to the reference); four
   sizes. No terminal chrome, no code window, no hairline rules as decoration. Put it in
   `docs/FLAGSHIP-V4-LOOK.md` (accent, scheme, scale, pairing, the one signature move, and the
   contrast proof for every text pair) and derive the tokens from it. If you keep any part of the
   current look, say why in that file — "it was already there" is not a reason.
2. **Less per shot, and always moving.** "Too fast" here is density, not cut rate: the reference
   cuts every 1.93 s and never feels rushed, because each shot holds exactly one proposition and is
   already in motion when it starts. Our opening carries a command typing, four JSON lines, a plate,
   a timecode and a growing bar in 3.5 static seconds — that is the defect. Give each shot one idea,
   one continuous move from its first frame to its last (a hold is 100–250 frames on
   `cubic-bezier(0.333, -0.217, 0.667, 1)`, a move 30–60 frames on the bell), and let the cut do the
   rest. A 5-second sample should read as two or three clean ideas, not one crowded one.
3. **No dead head.** The 19 identical frames at the top of every bake are the clamp; let the camera
   and the elements extrapolate through the pre-roll instead of clamping at frame 0, so the first
   frame is already inside a move.
4. **Transitions you cannot spot.** Rebuild the six joins in `assemble.ts` with the reference's
   measured recipe, not with a preset: **carry an object across** (a pill, a phrase, a caret, a card,
   a circle) at the same screen position on both sides — within 2 % of x/y and 3 % of size — and
   change its scale or its medium rather than replacing it; **keep the exposure** (luminance may not
   jump more than 15 levels across the boundary); **cut into an accelerating shot**, so the incoming
   side is already moving faster than the outgoing side; and use **one** act break through black in
   the whole film, at the act change, not between shots of the same idea. Use a different mechanic per
   join from the six in `docs/REFERENCE-GOOGLE-VIDS.md` — typographic match, container morph,
   carry-over scroll, text swap in a live field, act break, speed-blur wipe — so the six joins do not
   share a signature. If you can name the transition while watching, it failed. The check's
   `TRANS-*` detectors are the numeric half of this.
5. **Inside the safe box.** Nothing within 5 % of any edge, nothing overlapping, no line longer than
   its box. The current 44 `LAYOUT-SAFE` are the bar to clear, not a style.
6. **Sound follows picture.** Re-cue after the picture is final (`kin audio cue --motion …`), so
   `CUE-ALIGN` and `CUE-SILENT` are empty.

## How to work, and how to see it

Per beat, not per film:

```
# edit packages/compose/examples/flagship-v3/beat1.tsx (or a shared component)
kin compose bake --project target/film-v3/film v3-beat1 --handles 18 --force   # ~40-60 s per beat, GPU
kin check --project target/film-v3/film --comp v3-beat1
kin render --project target/film-v3/film --frames 0-299 --audio mix -o target/film-v3/sample-5s.mp4
kin render --project target/film-v3/film --frame 150 --scale 0.5 -o target/film-v3/sample/f150.png
```

- A 5-second render is ~2 minutes; a full 28-second picture is ~20 minutes. Sample first, always.
- Watch the sample by serving its folder on loopback (`python -m http.server 8123 --bind 127.0.0.1
  --directory target/film-v3/sample`) and opening `http://127.0.0.1:8123/`, or in the studio:
  `kin studio --project target/film-v3/film --port 7331` (it renders frame-exact stills, shows
  `kin check` findings on the timeline and lets you edit a layer with version-checked ops).
- A bake records its directory and manifest digest in `doc.json`, so every re-bake changes the
  document hash. That is expected; do not hand-edit those fields.
- Full rebuild (only when the beats and joins are final):
  `./packages/compose/examples/flagship-v3/build.sh` — it deletes and recreates `comp main`,
  re-bakes, re-cues the audio and renders `target/film-v3/flagship-v3.mp4` plus `credits`.

## Done when

- `kin check --project target/film-v3/film` reports **zero** `CAMERA-FROZEN`, `CAMERA-LINEAR`,
  `LAYOUT-SAFE`, `LAYOUT-CLIP`, `LAYOUT-OVERLAP`, `LAYOUT-CROWD`, `PALETTE`, `CUE-ALIGN`,
  `CUE-SILENT`, and **zero** `SKILL-BRIEF` / `SKILL-GAP` (the brief exists, the eight required
  skills are recorded in it).
- A 5-second sample of the new opening shows: a pale gradient ground rather than flat ink,
  translucent rounded surfaces, a display face that is not the mono, at most two propositions, and
  one move already in flight on frame 0 — no frozen head, no terminal chrome, no cobalt.
- A seam test on the six joins, against the measured reference: for each, report (a) the carried
  object's screen position and size on both sides, within 2 % of position and 3 % of size; (b) the
  luminance before and after, within 15 levels; (c) the motion on each side, with the incoming side
  faster than the outgoing; (d) which of the six mechanics it uses, all six distinct; (e) a still
  from each side of the boundary. `kin check` must report zero `TRANS-*` errors and at most one
  whole-film fade.
- `cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`,
  and in `packages/compose` `bun test` and `bunx tsc --noEmit` all exit 0.
- The window proof at `target/film-v3/studio-window-requests.log` still shows `/`, `/style.css`,
  `/app.js` and `/api/state` with 200s — do not remove the studio's request logging.
- `docs/HANDOFF-2026-11-16-skills-and-studio.md` (or a newer handoff) records what changed, with the
  before/after check tables and the sample path, and `docs/FLAGSHIP-V4-LOOK.md` states the look and
  its contrast proofs.
- `git status --porcelain` contains only source, docs and `packages/studio` paths; no captured
  scratch, no caches, no `flagship-v3.mp4`-sized binaries in the tree.
- Nothing committed: `git log -1` is still `075934d`.

## Report back

What you changed, in one paragraph; the look you chose and why it is not the last one; the
before/after check counts by code; the path to the 5-second sample; what you could not fix and why.
