# Plan: flagship v8 and the engine work behind it (2026-11-24)

Status: **draft for the owner's approval.** Nothing below has been built yet.

v8 is a new film started from an empty folder (`packages/compose/examples/flagship-v8/`). v7 is not
edited. Every problem the owner found in v7 is fixed first in Kinema itself (verbs, compose
primitives, checks, skills). The film is then built through those tools, so the next film gets the
fixes for free.

Reference stills from the owner: `docs/ref-v8/` (1-3 neon city, 4-6 Earth explosion).

---

## 1. What the owner said about v7, and the cause of each problem

Each cause comes from a read-only audit of the v7 source and the engine, cited by file:line.

| # | Owner's note | Cause found | Where it gets fixed |
| --- | --- | --- | --- |
| 1 | The feature words on the Moon ("light", "motion", "cut", "frame") are just text; show the feature instead | The story layer accepted a word as the "proof" of a claim. Nothing checks that a beat shows the thing it names | E5 feature showcases, plus a stricter STORY-PROOF check |
| 2 | Rings plus "Liaht" feels off | The "g" in "light" hangs 0.22 m below its baseline, and the baseline sits 1 cm below the top of a solid plinth (`flagship-v7/sets.ts:223-226`). The tail is hidden, so "g" reads as "a". `typeface.py` stores no vertical ink bounds, and no check sees buried glyphs. The "rings" are a chrome torus knot with no meaning in the story (`sets.ts:205`) | E1 type placement; the knot is dropped |
| 3 | Harsh sound joins everywhere, worst at the Earth break | Every join is a 1.2 s linear or sin/cos gain ramp in `score.py`, placed with no regard to bars. Cue B ends 30 ms before the title cut and cue A's chord starts on it, with no tail, riser or reverb bridge. The engine has no beat grid, no bar-aligned crossfade, no key matching and no music ducking under effects. `kin audio master` ran without `--sheet`, so the per-role gates were skipped | E2 audio joins |
| 4 | The assets look low quality | Ships were Quaternius low-poly (about 2-5k triangles). Clouds were 2048 px and Earth 5400 px. The engine can only search for audio; there is no image, model or HDRI provider | E8 asset providers and better sources |
| 5 | The cut at the end is very sharp | A hard camera switch inside one baked 3D asset (`film.tsx:313`). `kin transitions` only works between two 2D layers, so it could not be used | E4 transitions inside one 3D world |
| 6 | Remove the 2D parts | — | Plane lock is dropped (v7 files listed in the audit) |
| 7 | Some moves too fast, some too slow; generic curves | Moves use named bezier presets. The EASE-FLAT auto-fix writes one fixed bezier everywhere. No check relates a move's duration to how fast it looks on screen, and nothing draws a speed graph to review | E3 curve craft |
| 8 | VFX is weak | The renderer has no fog, instancing, particles, volumes or distortion (`three/CineCanvas.tsx`). The explosion was flat Voronoi chunks and a pale disc | E6 VFX stack |
| 9 | Make it 3-4 minutes longer and add a city flythrough | — | Story in section 3; E7 city generator |
| 10 | Sound effects are out of place, some too loud, some harsh and not smooth (added 2026-11-24) | Effects were placed by hand in `score.py` with their own gain, no fades on their heads and tails, and no check of how each one sits against the music. `mix.rs` never ducks for effects. `master` ran without `--sheet`, so no per-role loudness limits applied. Nothing measures harshness (2-5 kHz energy, transient sharpness) or whether an effect fits the picture event it is under | E2 audio, extended to effects (see E2) |

### Which Kinema skills v7 used (owner asked)

From the saved v7 brief (`target/film-v7/film/.kinema/brief.json`), the film loaded **10 of Kinema's 30
skills**: craft-contract, agent-tells, drone-flight 1.0.0, kinetic-type, sound-design 1.1.0,
beat-sync, asset-legal, typography, motion-curves, motion-direction.

**Not loaded, although the brief's own words called for them:**
- **transitions**: the brief says "joined by camera transitions"
- **camera-language** and **3d-stage**: "one continuous 3D drone flight"
- **3d-asset-craft** and **asset-direction**: "licensed free 3D models"
- **story-first** and **taste-calibration**: never loaded
- **colour-pipeline**, **motion-moves**, **motion-principles**, **shot-composition**, **critique** and **polish-pass**: never loaded

The brief also pinned **old versions**. It was saved before v7 bumped drone-flight to 1.1.0,
sound-design to 1.2.0 and transitions to 1.1.0, so the film was built without those updates.

The global Claude skills on this PC (sound-design, video-3d-camera-moves, video-lighting-contrast,
video-3d-text-animation) left no record in the brief, so there is no proof they were used.

The skill selector is weak, and that gets fixed first (E0).

---

## 2. Research summary (what professionals do)

Full notes are kept with this plan in section 7. The points that shape the plan:

**VFX.** Film studios simulate fire as fields (temperature, fuel, density, velocity), shatter
objects with Voronoi rigid bodies, and render volumes with temperature-driven blackbody emission and
multiple scattering. They then composite 5-10 layers per explosion: core, smoke, embers, debris,
dust, sparks, haze, shockwave and heat distortion. The fire also lights everything near it. That
interactive light, the layering and slow large-scale billowing are what separate "real" from
"CG". Games get about 80% of that look cheaply:
- flipbooks blended along motion vectors
- six-way lit smoke
- soft particles
- distortion passes
- emissive embers with motion blur

The only free path to the film look is a **hybrid**:
- Blender headless (Mantaflow pyro and cell fracture) baked on the server CPU, rendered by Cycles
  as passes, for the hero volumes
- native three.js for everything procedural: fog, light shafts, embers, data rain, holograms,
  shockwave, distortion and lens flare

Houdini Apprentice watermarks its renders and is not for commercial use, so it is out. Shadertoy
code defaults to CC BY-NC-SA, so none is copied. JangaFX's free VDB smoke and fire sims are CC0.

**City.** The standard approach is instanced towers whose windows are drawn by a shader from a
per-building seed (no window geometry), emissive road lanes with moving light, height fog, bloom,
and hologram shaders (Fresnel edge, scanlines, additive). Hero towers come from a CC0 sci-fi kit
(Quaternius Modular Sci-Fi MegaKit, licence to be checked on its page).

**Sound.** Trailer editors land a riser's peak exactly on the downbeat of the hit. They join cues on
a bar line with an equal-power crossfade of 1-2 bars, or let a reverb tail fall into a short
silence before the next cue's hit. They pick cue pairs in related keys and duck the music 6-10 dB
for 150-300 ms under big effects.

**Curves.** Use After Effects-style speed graphs with independent in and out influence per key,
asymmetric eases (a camera starts slowly and settles softly), and critically damped springs for
re-aims. Fixed-time eased curves are for moves that must land on a beat.

**Assets.** NASA Blue Marble comes at 21600 px, Black Marble night lights at 13500 px, and Solar
System Scope cloud and specular maps at 8k (CC BY 4.0, credit). Poly Haven HDRIs and textures are
CC0 with an open API and no login. NASA 3D Resources offers real spacecraft models. Sketchfab CC-BY
ships need the owner's login to download.

---

## 3. The v8 film (about 4:30)

One continuous camera with **no hard cuts**. Every change of place is a motivated move through
something both places share. Everything is 3D or 2.5D, and there are no 2D panels. All timings are
first estimates; the animatic fixes them.

| Act | Time | What the viewer sees | The proof (not the word) |
| --- | --- | --- | --- |
| I. The prompt | 0:00-0:25 | v6's corridor, rebuilt: the prompt types in, and the document becomes a world | — |
| II. The features | 0:25-2:00 | Six Moon set pieces, about 14 s each, flown through in one drone line | see below |
| III. The attack | 2:00-2:55 | Signal, Earthrise, a hero mothership, a fighter stream, the charge, the beam, Earth breaks, debris rushes the lens, a ship flies through the burning debris | the VFX stack |
| IV. The bridge | 2:55-3:10 | The camera dives at a glowing fragment. Its molten crack network becomes a glowing street grid, the circuit-ring city of ref 2, as the camera pushes in | a shape match, no cut |
| V. The city | 3:10-4:15 | Down into the neon megacity: data rain, a canyon run between towers (ref 3), holographic globes, a rise above the skyline (ref 1) | the city generator |
| VI. Title | 4:15-4:30 | "kinema" forms as 3D type above the skyline, then the tagline and credits as 3D type in the scene; ring-out | — |

**Act II, each feature shown working, in 3D:**
1. **cut**: a 3D timeline of glass clip slabs on the Moon floor. A playhead runs, and a blade
   splits a clip so the halves slide apart. A screen in the set cuts on the same frame.
2. **motion**: a 3D speed graph ribbon with keyframe handles. A probe rides the curve, and when a
   handle is dragged the probe's motion visibly changes.
3. **light**: a key light orbits a sculpture. The render passes (diffuse, specular, shadow,
   emission) peel apart in depth as layers, then recombine.
4. **frame**: a camera frustum in the set, with composition guides and safe area. The film's own
   frame snaps to it.
5. **sound**: a waveform terrain the camera skims. Beat markers rise as pylons, and a sound hit
   lands on each.
6. **check**: a kinked curve is scanned by detector beams, the kink is smoothed, and the ticks
   land.

**Music.** About three free recorded cues (CC0 or CC BY), one per act group, picked by measuring
key, tempo and shape. Joins are made by the new join tool (E2): bar-aligned crossfades, a riser
into the beam, reverb-tail silence before the Earth break, and a swell through the bridge. The
final chord lands on the title.

**Render budget.** 16,200 frames. v7 baked at 0.44 s per frame (5400 frames in 39 min). With
volumes and particles, expect 1-4 s per frame, so a full bake takes about 5-18 hours. Acts are baked
and cached separately so a fix re-renders only its own act. Blender plates are rendered once on the
server.

---

## 4. Engine work (fix it in Kinema), in build order

Each package lands with tests, a check or detector where one can measure it, and a skill update.

**EP. Live preview, Premiere-style** (owner request 2026-11-24; built first, because every later
review uses it)

Today the only way to see a film in motion is the full bake and render (v7: 39 min bake plus
9 min encode). The studio (`packages/studio`, `kin studio`) only steps through single rendered
frames, with no playback and no sound. A Kinema film is already a three.js scene that is a pure
function of time, so it can play live the way Premiere plays a timeline before export.
- **Live playback**: `kin preview` opens the film in the studio window (or a browser tab), playing
  in real time on the GPU with the mastered audio in sync through WebAudio. Like Premiere it drops
  frames rather than slowing down, so timing and sound are always true. Controls: space, J/K/L
  shuttle, frame step, in/out loop, scrub, and full screen.
- **Playback resolution and quality**, like Premiere's Full/1/2/1/4 menu:
  - Draft: 1 sample, half resolution, a cheap single-pass velocity motion blur.
  - Full look: the same grade, bloom, ACES and lens as the final, with fewer accumulation
    samples.
  - The look matches the final; only the anti-aliasing and blur smoothness differ.
- **Render bar** (Premiere's red/yellow/green line over the timeline): parts too heavy to play live
  (volumes, Blender VFX plates, the dense city) are pre-rendered in the background at full
  quality into the frame cache. Cached parts play back like a finished render. The final bake
  reuses those same cached frames, so the export only renders what changed since the last review.
- **Proxies**: Blender plates and 8k textures get light proxies for live play. Full resolution is
  used for the cache and the final.
- **Hot reload**: when a source file changes, the preview reloads at the same playhead, so a fix
  is seen seconds after it is made.
- **Review tools in the same window**:
  - pins and notes on a frame or range (the studio already has pins; they become my to-do list)
  - before/after compare (exists)
  - safe-area and frame guides
  - a speed-graph overlay for the move under the playhead (E3)
  - the audio waveform with cue joins and hits marked (E2)
- **Notes for the agent, drawn on the picture** (owner request 2026-11-24):
  - Press N (or the note button), drag a box over any part of the frame, type what to change,
    and save. The note covers the current frame, or the in/out range if one is set.
  - Each note is written through `kin requests new` (frame or range, `--box x,y,w,h` in film
    pixels, `--crop` with a PNG of the boxed area taken from the canvas, and `--note`). It lands
    in `.kinema/requests/rq-NNNN.json`, the store the studio's pins already use, so I read every
    note with `kin requests list --status open` and can look at the crop.
  - Notes show as markers on the timeline and as outlined boxes over the picture while the
    playhead is inside their range, coloured by status: open, claimed, fix proposed, resolved.
  - When I fix one, I claim it and resolve it with a reason (the commit that fixed it). The
    preview then shows "fixed, check it", and you accept or reopen it from the same box. Code-built
    films resolve with a commit reference instead of doc ops, which `kin requests resolve` gains.
- **For me**: `kin preview still --t <s>` and `kin preview sheet` grab draft frames and contact
  sheets in seconds without a bake, so my own reviews stop needing a render.
- Check: PREVIEW-DRIFT renders a few frames in preview and in the final path and fails if they
  differ beyond the sample-noise budget, so "looks right in preview" stays true.
- Per the house rule, the owner launches the preview themself; I prepare it and give the command.

**E0. Skill selection and reporting** (first, because v7's skill gaps came from here)
- The brief selector matches the brief's words against skill tags and synonyms, so "transitions",
  "3D", "camera", "model", "explosion" and "city" each pull their skills.
- `kin brief` lists every skill (not truncated) and refuses a stale brief when a skill's version
  has moved.
- New `kin skills report --project`: the skills read and applied, each with its version and the
  check results that prove it. This goes in every handoff, so the owner always gets that answer.

**E1. Type placement**
- `typeface.py` emits `y_min`/`y_max`, and `layoutText` returns vertical ink bounds.
- New check TYPE-BURIED: any glyph ink below a solid surface or hidden by depth. Measured by an
  ID-pass render of the type against the scene.

**E2. Audio joins** (`kin audio join`, `kin audio hear` extended)
- Measure tempo, downbeats, bars and key for recorded cues (`hear` currently says "not measured").
- Join modes: bar-aligned equal-power crossfade, riser-to-downbeat, reverb tail into silence then
  hit, stinger, and swell. Cue pairs are scored for key and tempo relationship.
- Music ducks under named effects (6-10 dB, 150-300 ms). Today only dialogue ducks.
- `master` always runs with `--sheet`. New check AUDIO-JOIN: a loudness or spectral jump at a
  join beyond its limit, or a join that misses the bar grid.
- Each join renders as a short preview clip for listening.
- **Effects get the same care.** Each effect is placed on a picture event with a role (impact,
  pass-by, texture, UI tick), and each role has:
  - a loudness range relative to the music (LUFS over its loudest 0.5 s)
  - head and tail fades so nothing clicks or chops
  - a pan that follows the object on screen
  - a short shared room reverb, so all effects sit in one space
  - a de-harsh stage (a dynamic EQ dip at 2-5 kHz, and a transient softener for big hits)
- New checks:
  - SFX-LOUD: an effect above its role's range against the bed
  - SFX-HARSH: too much 2-5 kHz energy or too sharp a transient against the reference
  - SFX-CHOP: a start or end without a fade
  - SFX-ORPHAN: an effect with no picture event within 2 frames of it
  - SFX-PILEUP: more than three effects overlapping at full level
- The `sound-design` skill moves to 2.0 with these rules.

**E3. Curve craft** (`kin curve`)
- Per-key, per-side speed and influence handles (After Effects model) for camera and objects.
  Springs for re-aims.
- Speed is measured as it looks on screen: angular speed and screen-space speed against the
  distance to the subject. New checks MOVE-RUSHED and MOVE-DRAGGING, with limits from measured
  references (`kin ref motion`).
- `kin curve graph` renders the speed and value graphs of every move as a PNG for review.
- The EASE-FLAT auto-fix stops writing one fixed bezier; it proposes a curve shaped for the move
  type. The motion-curves skill moves to 2.0.

**E4. Transitions inside one 3D world**
- Recipes for a continuous camera: fly-through an object, shape match (crack network to street
  grid), whip with motion blur, and push through a fog wall. Each comes with its velocity-match
  rule.
- New check HARD-CUT: any camera teleport inside a 3D asset without a declared transition. v7's
  title cut would fail it.
- The audio join is placed on the same frame automatically.

**E5. Feature showcases** (compose primitives)
- `timeline3d` (clip slabs, playhead, blade split), `curveGraph3d` (speed ribbon, handles, a
  probe), `passStack` (render passes as depth layers), `frustum` (frame guides), `waveTerrain`
  (audio to terrain plus beat pylons), and `checkScan`.
- STORY-PROOF gets stricter: a beat whose claim is a feature must show a proof object for that
  feature. A word alone fails.

**E6. VFX stack (hybrid)**
- Native in compose, all deterministic and seeded:
  - instancing helper, exponential height fog, light shafts (god rays)
  - GPU particles for embers, sparks and data rain, with motion blur through the existing
    accumulation
  - soft particles
  - flipbooks blended along motion vectors, with six-way lighting
  - raymarched volumes from baked 3D textures (VDB to 3D texture converter)
  - shockwave and heat-distortion pass, CC0 lens flare, and interactive light rigs (animated
    lights and emissive flashes that light the scene)
- `kin vfx` Blender bridge: `bake` (Mantaflow pyro and cell fracture, fixed seed, CPU, OpenVDB
  cache), `render` (Cycles passes: beauty premultiplied, emission, alpha, depth, motion; split per
  pass), and `plate` (depth-aware composite into CineCanvas, with light wrap).
- Checks:
  - VFX-LAYERS: fewer than N layers in an explosion
  - VFX-NOLIGHT: a fire that lights nothing near it
  - VFX-BLUR: embers or debris without motion blur
  - a premultiplied-alpha check
  - a reproducibility hash
- New skills: vfx-explosion (layers, timing, scale cues, lighting) and vfx-environment (fog,
  shafts, rain, holograms).

**E7. City generator** (compose `city`)
- Seeded layout: a ring-and-grid plan matching ref 2, instanced towers with shader windows, hero
  towers from a CC0 kit, emissive road lanes with light traffic, holographic globes and
  billboards, a data-rain field and height fog.
- A drone route through the street canyons with a clearance check against the towers.

**ER. Render tiers: path tracing, denoising and film lighting** (owner request 2026-11-24)

Why: the v3 city (beat 6, around Nov 15) used Poly Haven facades, a Sketchfab NYC avenue and a
daytime Shanghai HDRI photo as the backdrop, under plain raster light. That meant no bounce light,
no haze, no real reflections, and a photo sky that did not light the 3D buildings. The owner felt
the lighting and environment were off. Big studios and engines get their look from:
- light that bounces (global illumination)
- every neon sign and window actually lighting the scene
- haze that carries that light
- reflections of real geometry
- a denoiser that makes all of this affordable

What the big names do, and what Kinema can use (research 2026-11-24):
- **Path tracing** (Cyberpunk "RT Overdrive", Cycles, film renderers) traces every light,
  including thousands of emissive windows and signs, with real bounces and reflections. Kinema
  gets it two ways:
  - *three-gpu-pathtracer* (MIT, on three-mesh-bvh) inside the existing three.js renderer. It
    has PBR materials, area and emissive lights, depth of field, HDRI and volumetric fog, so
    the same scene code renders raster or path traced.
  - *Blender Cycles* through the existing `kin blender` verb on the two P100s. Blender 5.0
    still supports compute capability 5.0+, so Pascal should work; this is checked first. It
    adds volumes (null scattering by default in 5.0) and a light tree for many lights.
- **Denoising**, the offline counterpart of NVIDIA's ray reconstruction, makes path tracing
  affordable: render far fewer samples and denoise. Intel Open Image Denoise (Apache 2.0) runs on
  the server CPU; its CUDA path needs Turing or newer, so not the P100s. It uses albedo and
  normal passes. Temporal flicker is caught by a new check, and OIDN 3 adds temporal denoising
  in late 2026.
- **DLSS and frame generation are not used.** DLSS's licence ties it to game-engine integration,
  and it exists to hit real-time frame rates. An offline film gets more from spending that time
  on samples. AI upscalers (Real-ESRGAN) and interpolators (RIFE) flicker or smear, so final
  frames are rendered, not invented. AMD FSR (MIT) can speed up the live preview only, fed with
  Kinema's exact depth and motion vectors.
- **Upgraded raster** for the preview and for cheap shots:
  - GTAO and SSGI (three.js built-ins)
  - a physical sky and atmosphere (Hillaire / Bruneton)
  - exponential height fog and froxel volumetric fog (as in The Last of Us Part II)
  - physically scaled bloom and auto exposure
  - a clustered light list so thousands of windows and lamps can light nearby surfaces

The tiers, chosen per shot by a new `tier` field that `kin check` reads:

| Tier | Renderer | Ceiling | Cost per 1080p frame (estimate, measured in P2) | Use |
| --- | --- | --- | --- | --- |
| 0 | live preview raster | blocking only | real time | review, timing |
| 1 | upgraded raster | good | 1-3 s | transitions, distant or fast shots, most Moon sets |
| 2 | three.js path tracing + OIDN | high | to be measured (64-256 spp) | Moon close-ups, the title, mid-size city shots |
| 3 | Cycles on 2x P100 + OIDN | film | about 20-60 s | the city hero passes, the Earth explosion volumes, debris |

Budget honesty: all 16,200 frames at Tier 3 would take about 90-270 hours on one P100, so Tier 3
is kept to the hero shots and split across both cards. The plan is to measure first (P2) and then
fix the tier map.

City lighting rules (a new `city-lighting` skill, checked against test renders):
- one dominant key colour per shot, with a neon-to-ambient contrast of 2:1 to 3:1
- two or three colour temperatures: sodium about 2000 K, LED about 4000 K, neon as accents
  under about 20% of the frame
- 20-30% of windows lit, with random brightness
- wet streets: roughness 0.05-0.15 with a clear coat, reflecting the neon
- low haze (0.01-0.03 per metre) tinted by the city
- exposure set from scene luminance, with clipping checked every frame

New checks:
- RENDER-FLICKER: temporal difference in static regions after denoising
- RENDER-NOISE: residual noise variance
- EXPOSURE: luminance percentiles and clipped percentage
- LIGHT-COUNT: emitters in frame and how they are sampled
- TIER: a shot marked hero but rendered below Tier 2

**Measured 2026-11-25 (owner-approved installs):**
- three-gpu-pathtracer 0.0.23 (the last release that accepts three 0.178) inside a composition,
  `examples/pt-lab`: about 0.37 s per sample at 1080p on the RTX 4060 laptop (64 samples in 23 s)
  for a small neon street. The signs light the walls and reflect in the wet street; 64 samples are
  grainy, so the OIDN pass is required.
- Blender 5.2.3 (already on the server): Cycles sees both P100s through CUDA and OptiX. A Mantaflow
  fire and smoke burst at resolution 128 baked 60 frames in 21.6 s on the CPU (0.36 s a frame,
  28 MB OpenVDB cache). A 1080p frame at 128 samples with OIDN rendered in 12.5 s on 2x P100.
  At resolution 256 the bake took 483 s for 120 frames (4.0 s a frame, 11x the per-frame cost of
  128) with a 704 MB cache, and the 1080p render still took 12.9 s. So a 10 s hero explosion at
  60 fps and resolution 256 is about 40 min of CPU bake and 2 h of render on the two cards, with
  about 3.5 GB of cache: affordable for the hero shots, not for the whole film.
  Script: `tools/blender/vfx_bench.py`. Its first render was dim and framed too wide (fixed since).

Order: P100 Cycles test and a three-gpu-pathtracer test on one city frame and one Moon frame,
with timing and stills, before anything else is built on them. Those two tests join the P2 look
tests.

**E8. Assets**
- Provider adapters: Poly Haven (HDRI, textures, models; CC0; open API), NASA image and 3D
  resources, and direct CC0 URLs (JangaFX VDBs).
- Sketchfab adapter (owner has an account): search through the Data API with no token; download
  glTF/GLB with the owner's token, which Kinema reads itself from `SKETCHFAB_TOKEN` or else
  `C:\Users\user\.kinema\sketchfab-token.txt`. The value is never printed, logged or committed.
  Only CC BY and CC0 are accepted; NC, ND and NoAI-tagged models are refused. Licence, author and
  source URL are recorded automatically.
- `public-domain` is added to `ACCEPTED_SPDX` (today `licence_flags` accepts it and the asset
  table refuses it).
- `build.sh` loses its `|| true`, which hid asset failures.
- Reference analysis fixes (from `docs/REFERENCE-V8.md`):
  - `kin ref probe` decodes YouTube's fragmented MP4 and DASH m4a, or `ref acquire` fetches a
    muxed file
  - letterbox bars are cropped before shots are classified
  - reference audio is measured
- The 3d-asset-craft skill gains a minimum-detail rule for hero assets (triangle count, texel
  density) and a lineup still before use.

---

## 5. Phases and owner checkpoints

Reporting is one report per phase gate, no per-step updates.

| Phase | Work | Gate |
| --- | --- | --- |
| P0 | Commit v7 as it is on `track/flagship-v7`. Branch `track/flagship-v8` from it. Bring `main` up to date with v4-v7 only if the owner wants (separate decision) | — |
| P1 | EP live preview (opened first on v7's scene, so it is proven on a real film), then E0, E1, E8 and build hygiene | tests, clippy, release build green; **owner plays v7 in the preview** and says whether it feels like Premiere |
| P2 | ER render-tier tests (Cycles on a P100, three-gpu-pathtracer, OIDN; timed, with stills), E6 native VFX plus E7 city, then two **look tests**: a 6 s Earth-break test and a 6 s city canyon test, reviewed in the live preview (no full render). The `kin vfx` server benchmark happens here | **owner looks at the two tests in the preview** |
| P3 | E2 audio joins, E3 curves, E4 transitions, E5 showcases | tests green; join previews to the owner |
| P4 | v8 brief (skills from its own words), taste calibration from the refs, storyboard stills, an animatic with temp music | **owner signs off the animatic** |
| P5 | Build v8 act by act in the new folder | stills audit per act |
| P6 | Score and mix through E2 | listening previews |
| P7 | Critique and polish pass, `kin check`, bake and render, a phone cut, deliver to Downloads, skills report, handoff, commit | owner watches |

Work method: engine packages go to at most two haiku agents at a time, each in its own worktree
under `projects/kinema-wt/`. After each merge I re-run the tests, clippy and release build myself.
The visual and design work (set pieces, VFX look, city, curves, story) I do directly, since haiku
is weak at visual taste. Commits use the project's own footer, and nothing is pushed.

---

## 6. Decisions for the owner

1. **Server for Blender (DECIDED 2026-11-24).** Mantaflow sims run on the server CPU (Xeon
   E5-2678 v3, 12 cores / 24 threads, 125 GB RAM). Cycles plate renders run on both P100s. The
   owner had the Inkling service (`strata-inkling.service`) stopped and disabled until this work is
   done; it is restarted only when the owner asks. Constraints found: the server disk has 125 GB
   free (86% used), so VDB caches need a budget or another disk, and Blender is not on the PATH
   (there is `~/blender_work`). Both are checked in P2.
2. **The bridge from the explosion to the city**: the crack-network-to-street-grid shape match
   (recommended), or something else you have in mind.
3. **Length**: about 4:30 total (recommended), or a different target.
4. **Sketchfab**: higher-detail CC-BY ships need your login to download. Recommended: start with
   NASA, Poly Haven and CC0 kits, and ask you only if the lineup still looks weak.
5. **Reference video**: if you have one, I can measure it with `kin ref motion` (cuts, motion
   energy, camera speed) and pull stills from it. Drop the file in `docs/ref-v8/` and say so.

---

## 7. Research notes and sources

- VFX pipeline:
  - SideFX Pyro docs https://www.sidefx.com/docs/houdini/pyro/pyro.html
  - SIGGRAPH 2017 "Production Volume Rendering" https://graphics.pixar.com/library/ProductionVolumeRendering
  - Blender Principled Volume (blackbody) https://docs.blender.org/manual/en/dev/render/shader_nodes/shader/volume_principled.html
  - Frostbite unified volumetrics https://advances.realtimerendering.com/s2015/
- Game VFX:
  - motion-vector flipbooks https://forums.unrealengine.com/t/community-tutorial-level-up-your-flipbooks-with-motion-vectors-and-subuv-blending-unreal-5-tutorial/2694470
  - six-way lighting https://unity.com/blog/engine-platform/realistic-smoke-with-6-way-lighting-in-vfx-graph
- Tools:
  - Blender FluidDomainSettings (Mantaflow, OpenVDB cache) https://docs.blender.org/api/5.1/bpy.types.FluidDomainSettings.html
  - Blender CLI https://docs.blender.org/manual/en/4.4/advanced/command_line/arguments.html
  - multilayer EXR save bug https://projects.blender.org/blender/blender/issues/71087
  - Houdini Apprentice limits https://www.sidefx.com/faq/question/500/
- Free VDBs (CC0): https://jangafx.com/software/embergen/download/free-vdb-animations
- three.js:
  - GPUComputationRenderer https://threejs.org/docs/pages/GPUComputationRenderer.html
  - pmndrs/postprocessing (zlib) https://github.com/pmndrs/postprocessing
  - volume raymarching https://davidpeicho.github.io/blog/cloud-raymarching-walkthrough-part1
  - CC0 lens flare https://github.com/ektogamat/lensflare-threejs-vanilla
- City:
  - three.js SkyscraperGenerator (MIT) https://app.unpkg.com/three@0.186.1/files/examples/jsm/generators/city/SkyscraperGenerator.js
  - procedural skyscraper shaders (MIT) https://uithub.com/Rototu/procedural-skyscraper-city-generator-and-shader
  - Quaternius Modular Sci-Fi MegaKit https://quaternius.com/packs/modularscifimegakit.html
- Assets:
  - NASA Blue Marble NG https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation/
  - Black Marble https://www.earthobservatory.nasa.gov/Features/NightLights
  - Solar System Scope (CC BY 4.0, confirm on site) https://doc.qt.io/qt-6/qt3d-attribution-solar-system-scope.html
  - NASA 3D Resources https://science.nasa.gov/3d-resources/
  - Poly Haven https://polyhaven.com
- Sound:
  - riser-to-hit https://www.krotosaudio.com/trailer-sound-design-tips-tricks/
  - reverb tails and silence https://www.ujam.com/tutorials/secrets-of-trailer-soundtracks/
- Curves:
  - AE speed graph https://helpx.adobe.com/after-effects/using/speed.html
  - damped springs https://www.ryanjuckett.com/damped-springs/

**Unverified until tested:** Mantaflow per-frame cost on the server, the VDB to 3D texture path,
Cycles pass names, and the Quaternius and Solar System Scope licences, which must be read on their
own pages before use.
