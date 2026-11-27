# Kinema upgrade plan (for the next agent), 2026-11-25

**Read this whole file before touching anything.** It is the single plan for upgrading Kinema's
engine. It was written by the agent that did the work so far, for an agent that will continue it
while the owner's main agent is unavailable.

## 0. Hard rules (do not break these)

1. **Do not make the v8 film.** Not a single shot of it. You upgrade the engine only. The owner
   will make v8 later with another agent. Look tests (short lab scenes in `packages/compose/examples/`)
   are allowed and expected.
2. **Never push.** Commit on branch `track/flagship-v8` (or a `track/<name>` branch you merge back).
   Every commit message ends with exactly these two lines:
   ```
   🤖 Generated with Codebuff
   Co-Authored-By: Codebuff <noreply@codebuff.com>
   ```
   No backticks in commit messages.
3. **Licences.** Kinema's code is MIT OR Apache-2.0. You may copy code only from projects under
   MIT, BSD, Apache-2.0, Zlib or CC0, and you must read the LICENSE file first and name it in the
   commit. **GPL/AGPL code must never be copied in.** GPL tools (Blender) may only be run as
   separate programs. From closed-source software (Cinema 4D, EmberGen, CLO3D, Daz, Octane, After
   Effects, Houdini, Unreal, Substance, Nuke, Resolve, iZotope, Krotos and the rest) you take
   **ideas only**, re-implemented from public docs and papers. Never use their names as Kinema
   feature, file or CLI names.
4. **Assets:** only CC0, CC-BY (record attribution), public domain (NASA: no logos). Every
   third-party file is recorded with `kin asset add` or a `*.source.json` next to it. Large or
   third-party files never go into git (`assets/library/` and `examples/*/assets/` are git-ignored).
   **Personal scope (owner decision, 2026-11-25):** non-commercial and research-only material
   (CC BY-NC, CC BY-NC-ND, CC BY-NC-SA, the Bandai Namco and Motion-X motion data, SMPL-based
   tools) may be used **only in personal scenes the owner watches privately**. It must never reach
   the demo, v8, or anything published, uploaded or shared. Build this as a guard:
   - every asset record gets `scope: "public" | "personal"`
   - every project declares `purpose: "demo" | "personal"`
   - a new check, LICENCE-SCOPE, is an **error** when a demo project uses a personal-scope asset,
     and `kin render` refuses to encode it
   - personal renders get `-personal` in the file name
   - for ND (no-derivatives) material, retargeted or edited results also stay private
5. **Ask the owner before:** downloading anything new from the internet, installing anything,
   adding an npm or cargo dependency, spending money (never), touching the server's Inkling
   service (it is stopped on purpose; never restart it), or deleting anything you did not create.
6. **Secrets:** the Sketchfab token lives in `C:\Users\user\.kinema\sketchfab-token.txt`. Never
   open, print, log or commit it; Kinema's code reads it itself.
7. **Verify before you claim.** After each change: run the tests below, look at rendered stills
   yourself (use your image reading), and write what you could not verify. Never report "done"
   without evidence.
8. **Commands:** keep foreground commands under about 3 minutes; run long renders and bakes with
   background execution and say what is running. Do not `rm -rf` workspace folders; render into new
   folders instead.
9. **Do not use subagents to write code.** Agents may read and research only.

### Test commands (run after every change)

```
cd C:\Users\user\Downloads\projects\kinema
cargo test --release --workspace --no-fail-fast
cargo clippy --release --workspace -- -D warnings
cargo build --release -p kinema-cli
cd packages\compose
bunx tsc --noEmit -p .
bun test
```

If `cargo build` fails with "failed to remove kin.exe", a running `kin preview` holds it: stop the
preview (Terminal tab "kinema preview") and restart it with bun:
`bun packages\compose\bin\kc.ts preview packages\compose\examples\flagship-v7\film.tsx --comp v7 --project target\film-v7\film --asset v7-film --port 7340 --kin target\release\kin.exe --audio target\film-v7\master.wav`

### How to render a look test

- Still: `bun packages/compose/bin/kc.ts still <entry.tsx> --comp <id> --frame <n> --out <file.png>`
- Range: `bun packages/compose/bin/kc.ts render <entry.tsx> --comp <id> --frames a-b --out <new dir>`
- Path-traced frames take minutes (about 0.4 s per sample at 1080p on the laptop): run them in the
  background.
- Blender on the server: `target/release/kin.exe blender render --scene <spec.json> --out <dir>
  --frames a:b --samples 128 --remote user@server --key %USERPROFILE%\.ssh\id_ed25519
  --remote-blender ~/blender_work/blender-5.2.3-linux-x64/blender`

## 1. Where things stand (read these files)

| Thing | Where | State |
| --- | --- | --- |
| The v8 plan (engine section) | `docs/PLAN-V8.md` | E0, E1, E2, E4, E7 done; E3, E5, E6, ER partly |
| Overnight handoff | `docs/HANDOFF-2026-11-25-engine.md` | what landed and was measured |
| Motion systems plan (Cinema 4D ideas) | `docs/PLAN-MOTION-SYSTEMS.md` | approved direction, nothing built |
| Asset quality plan | `docs/PLAN-ASSET-QUALITY.md` | nothing built |
| Pro tools plan (EmberGen, CLO3D, Daz, Octane, After Effects) | `docs/PLAN-PRO-TOOLS.md` | nothing built |
| Live preview | `packages/compose/src/preview/` (server.ts, player.ts), `crates/kinema-cli/src/preview.rs` | works; warm-up unverified (`?warm=1`) |
| Raster renderer | `packages/compose/src/three/CineCanvas.tsx` | works |
| Path-traced renderer | `packages/compose/src/three/PathCanvas.tsx` | works (sub-frame motion blur, denoise, bloom) |
| Neon city | `src/three/city.ts` (raster), `src/three/cityPath.ts` (path-traced), `examples/city-lab/` | works; looks "like a game" up close (see §3) |
| Native VFX | `src/three/vfx.ts`, `examples/vfx-lab/blast.tsx` | first pass; fireball not film-grade |
| Blender bridge | `crates/kinema-cli/src/blender.rs`, `crates/kinema-cli/assets/blender_render.py` | `--remote`, `--camera-from`, VDB volumes; **the far-clip fix is unverified** |
| Audio | `crates/kinema-audio/src/{master.rs,shape.rs,hear.rs}` | music cues, effect levelling, ducking, de-harsh, checks |
| Checks | `crates/kinema-checks/src/` (camera.rs, type3d.rs, cuts3d.rs, ...) | TYPE-INK-HIDDEN, HARD-CUT, audio checks |
| Skills | `crates/kinema-taste/assets/skills/*.json`, detector list `crates/kinema-taste/src/lib.rs` (`DETECTORS`) | new check codes must be added to DETECTORS |
| Asset providers | `crates/kinema-cli/src/asset_providers.rs` | Poly Haven, Sketchfab, NASA |
| Server assets | `~/blender_work/assets/vdb/AerialExplosion/` (CC0, 120 VDB frames), Blender 5.2.3 at `~/blender_work/blender-5.2.3-linux-x64/` | ready |
| Local library | `assets/library/earth/` (NASA 21600 px Earth) | ready; >16384 px textures need downsizing (task A1) |

Hardware: RTX 4060 laptop 8 GB (crashes under long sustained Blender renders: keep heavy work on
the server), server 2x Tesla P100 16 GB (Pascal: no OptiX denoise, CUDA works), Xeon 12c/24t,
125 GB RAM, 112 GB free disk.

## 2. Workstreams, in order

Each task lists: goal, files, steps, and **acceptance** (what must be true before you commit).
Do them in this order unless the owner says otherwise. One commit (or a few) per task.

**Master build order (2026-11-25; the workstreams below were written over one day, so follow
this order rather than the order of the letters):**

**Reordered 2026-11-26 (owner):** steps 1-7 are done. The dance scene's needs come next: tune-ups A7 and C7, then step 13 (cloth and strands for the hair and sash, energy), 14 (rigging and skinned playback), 11 (path tracer for bronze close-ups) and 10 (real sound), then the other tune-ups and steps 8, 9, 12, 15, 16 and 17. Step numbers are kept so older notes still match; the rows below are in the new order. M1 itself stays on hold: these are general tools that the dance scene will use.

| Step | Work | Why here |
| --- | --- | --- |
| 1 | A: finish and verify what exists | small, and makes everything after it trustworthy |
| 2 | R1-R3: extension API, package format, `kin ext` tooling | new features get built as extensions from the start |
| 3 | Q1 and Q4: learned library, learning from the owner's feedback | helps immediately and keeps growing |
| 4 | B finishing compositor, with P10 film emulation, P11 lens flares, P3 real camera shake | the biggest visible gain for the least work |
| 5 | L5 review loop, then C assets and L1-L2 hero quality (with P5 booleans) | stops the "game asset" look |
| 6 | O professional keyframes | most motion work builds on it |
| 7 | E VFX (explosions as fast simulations), P9 and P2 particles, P7 vertex animation textures | the attack scenes |
| T | Tune-ups A7 (bronze, patina and worn-gold materials, raking light) and C7 (fire sharp enough for hero shots: GPU solver at 96^3+ or Blender/VDB fire), from docs/TUNEUP-STEP5.md | the dance scene's statue and ring of fire |
| 13 | DONE 2026-11-27 (cd954b1 cloth/strands/inflate + SIM checks, 605f503 P12, 00879a6 P13+P22, e2193be P20, 71cccaa P18, P16 liquids pipeline): F cloth and inflate, L4 simulation rules, P16 liquids, P12 energy and lightning, P13, P18, P20, P22. Open: hero-quality water (res 256+, surface upres, whitewater particles); compose playback of liquids (Alembic is Blender-only for now) | richer simulations and looks |
| 14 | J and L3 figures, P23-P26 2D rigging, physics and lip sync, M5 crowds | characters and life |
| 11 | G path tracer, N1 tier matching, P6 and P8 raster realism | intercut shots look the same |
| 10 | I sound | real, layered, well-placed sound |
| T2 | The other tune-ups in docs/TUNEUP-STEP5.md (A1-A4, A8, A10, C1, C2, C6, C8) | ship and VFX polish, not needed by the dance scene |
| 8 | D motion systems, with P14 MoGraph pieces, P15 procedural animators, P19 motion presets | motion-design power |
| 9 | K world building, M4 nature and water, P17 growth and cables, P21 sun position | worlds with detail |
| 12 | N3-N8 and M2, M3, M6: lens, screen direction, `kin qc`, alternative angles, platform versions, HDR, render queue, delivery quality, previs | professional finishing and delivery |
| 15 | Q2, Q7, Q3, Q5, Q6 style kits and effect learning; R4-R6 recreate-a-feature, safety, sharing | learning and extending at full strength |
| 16 | P1 Gaussian splats (after a three.js upgrade check), N9-N10 (only if the owner asks) | needs the base in place |
| 17 | **N2 ship flight** (owner: after the other upgrades) | |
| hold | **M1 Nataraja / Tandava**: do nothing until the owner says | |

**Workstream S** (the gap audit) has no step of its own: each S item is built with the workstream
it joins, as listed in S. Its top items go first within their step: S20, S35, S42, S16, S17, S1,
S2, S28, S46, S47 and S14.

**Owner priorities (2026-11-25, these override the order below):**
1. **Ship flight (N2) comes after the other upgrades.** The owner changed this on 2026-11-25:
   finish the other workstreams first, then build ship flight. When you get there:
   - write `src/three/flight.ts` on Workstream O's keyframe tracks and the drone rig's approach:
     arc-length path, banking from lateral acceleration, damping
   - limits scaled by ship size, overshoot that settles, a slight bob while cruising, formation
     offsets with a delay per ship
   - the FLIGHT-TOY check and the `ship-flight` skill

   *Acceptance:* `examples/flight-lab/`: a fighter and a capital ship flying the same S-curve,
   plus a 5-ship formation turn. Stills and a short clip go to `Downloads/kinema-review/` with
   speed and bank graphs, and FLIGHT-TOY is clean.
2. **Nataraja / Tandava is on hold.** Do not build any part of M1 (no dance tools, no scan
   downloads) until the owner says so.

### Workstream A: finish and verify what exists (do first, small)

**A5 (from the gap audit, S20): complex-script type.** `tools/typeface.py` maps one character to one glyph,
so Devanagari, Tamil and Arabic titles break. Shape text with rustybuzz before extrusion (S20).
*Acceptance:* "ॐ नमः शिवाय" renders with correct conjuncts and matras in a look test.

**A1. Oversized textures.** WebGL rejects textures over 16384 px (the 21600 px Earth rendered
black). In `packages/compose/src/three/studio.ts` (texture loaders) and any `TextureLoader` use,
downscale images over `renderer.capabilities.maxTextureSize` before upload (draw into an
OffscreenCanvas at the max size). Also add `assetUrl()` everywhere textures load (relative paths
otherwise resolve against the renderer's temp page). *Acceptance:* `examples/asset-lineup/lineup.tsx`
renders the Earth from `earth21600.jpg` directly (not the 16k copy), and a test covers the downscale
decision.

**A2. Verify the Blender far-clip fix.** Render frame 45 of `examples/vfx-lab/blender-explosion.json`
remotely (command in §0). *Acceptance:* the JangaFX explosion is visible with fire emission; if it
is not, debug (camera framing, temperature range 0-9000 to 800-3200 K, flame multiplier) and fix.
Save a still to `Downloads/kinema-review/`.

**A3. Preview warm-up.** Verify `?warm=1` in the preview on v7 with a 10-second scope (frames
0-600). *Acceptance:* the profiler (`packages/compose/tools/preview-profile.ts --warm 1 --to 600`)
shows no hitch over 50 ms after warm-up; then make warm-up default on. If it hangs, find out why
first.

**A4. PREVIEW-DRIFT check.** Render 3 frames in preview quality "full" and through the bake
path; fail if they differ beyond sample noise (mean absolute difference > 2/255).

### Workstream B: the finishing compositor (`finish`), biggest visible win

**Gap-audit items to build here (Workstream S):** S1 physical camera, S3 exposure adaptation, S4 white
balance, S9 volumetric light, S11 shadows.

Ideas from After Effects, Nuke, Resolve and Unreal's movie render (all clean-room). Build
`packages/compose/src/three/finish.ts` as a post stack usable by CineCanvas and PathCanvas (both
already end in a post step; factor it so both share it).

1. **Render passes (AOVs):** beauty, emission, albedo, normal, depth, motion vectors, object ID,
   written per frame when asked (`--aovs`). Output as 16-bit PNG per pass first; EXR later
   (OpenEXR is BSD-3, ask before adding).
2. **Glow stack:** multi-radius bloom in linear light (sum of 4-6 Gaussian mips with falloff close to
   inverse-square, the "deep glow" idea) plus optional lens-dirt texture. Replace the single bloom.
3. **Light wrap:** blur the background luminance and add it over foreground edges (mask from object
   ID or alpha).
4. **Grade:** lift, gamma and gain in linear plus saturation, and LUT support (a `.cube` 3D LUT
   loader written by you, so no dependency). Presets: neutral, blue-orange devotional, night neon.
5. **Local exposure:** split log luminance into base (bilateral blur) and detail; compress the base
   only (Unreal's local exposure idea).
6. **Film finish:** grain with luminance response, halation (red-tinted glow around highlights),
   gentle chromatic aberration at the edges, vignette.
7. **Speed ramps:** a time-remap curve per composition (eased), so a shot can run at 0.25x for 0.5-1 s on a
   beat. Implement in the runtime: `useFrame()` returns remapped time when a remap is declared.
8. **Beat-synced shake and flash:** read onsets from `kin audio hear` output; shake 1-3 px and flash
   (exposure +0.3 EV for 2-3 frames) on chosen beats.
9. **God rays:** screen-space radial blur from the projected positions of bright lights.

*Acceptance per item:* unit test where testable; a look test `examples/finish-lab/` with before and
after stills of the city and the blast; the owner sees the stills in `Downloads/kinema-review/`.
Add skill `finishing` (JSON in `crates/kinema-taste/assets/skills/`) with the rules and numbers you
used.

### Workstream C: assets that do not look "like a game"

**Gap-audit items to build here (Workstream S):** S6 texture colour spaces, S7 texture compression and
memory budget, S13 asset intake checks, S14 PBR ranges, S15 levels of detail, S16 interior-mapped
windows, S17 wet weather, S18 damage states, S19 neon signs.

Read `docs/PLAN-ASSET-QUALITY.md` and §3 of this file first.

1. **Asset tiers and budgets** (hero, mid, background) as data in the asset record, with a check
   ASSET-TIER that warns when a background-tier asset fills more than 15% of the frame.
2. **Procedural material layer (Substance ideas):** for any mesh, compute curvature (angle deficit
   or mean curvature), ambient occlusion (hemisphere ray casts with three-mesh-bvh, MIT, already
   installed as a dependency of the path tracer) and thickness; bake them to vertex colours or
   textures; then build **edge wear** (curvature × noise, masked by AO), **cavity grime** (AO ×
   noise), **roughness variation**, and **triplanar** noise (weights |n|^k). Module:
   `packages/compose/src/three/surface.ts`. *Acceptance:* the lineup ships re-rendered with wear and
   grime look clearly less "plastic" (before and after stills).
3. **Decals:** projected decals (panel lines, numbers, warning stripes, grime streaks) from a CC0
   decal sheet (ambientCG has some) or drawn procedurally to a canvas.
4. **Greeble generator:** recursive surface detail on a mesh (panels, vents, pipes, antennas, small
   lights) with a scale gradient from big plates to tiny parts; seeded; merged geometry.
   `packages/compose/src/three/greeble.ts`.
5. **City set dressing** in `city.ts` and `cityPath.ts`:
   - street lamps every 25-35 m on both sides
   - traffic lights at intersections
   - signs and hologram billboards on facades
   - cables between nearby roofs
   - rooftop units and water tanks
   - red aircraft warning lights on towers over 90 m, flashing 30 times a minute
   - varied tower silhouettes: setbacks, crowns, spires
   - parked and moving vehicle lights
   - steam vents

   Each element has a rule and a seed. *Acceptance:* path-traced canyon and top-down stills compared
   with `docs/ref-v8/` show the extra layers; DETAIL-DENSITY (C7) improves.
6. **Library ingest:** a `kin assets library` index over `assets/library/` (tags, licence, tier,
   preview thumbnail rendered by the lineup scene).
7. **Check DETAIL-DENSITY:** per 64x64 tile, Laplacian variance (fine detail) and bright-point count
   (light points), compared with reference frames the owner approves. Report, don't fail, until
   calibrated.

### Workstream D: motion systems (Cinema 4D ideas, `docs/PLAN-MOTION-SYSTEMS.md`)

**Gap-audit items to build here (Workstream S):** none of its own; use S24 (Z-FIGHT) and S49 (profiler)
on every copy-heavy scene.

Build in this order, each as a module in `packages/compose/src/three/` with tests and a look test:
`clone` (grid, radial, linear, spiral, honeycomb, surface, spline, text glyphs; InstancedMesh),
`effect` (plain, random, step, delay, target, push-apart, spline, audio), `field` (linear,
spherical, box, noise, SDF, formula; blend modes), `stagger` (time offsets, loop helpers),
`deform` (bend, twist, taper, bulge, wave, noise), `studio` (procedural studio HDRI, material
presets), `sdf` (smooth unions, marching cubes from three.js examples, MIT), `audioDrive`.
Checks: CLONE-BUDGET, DETERMINISM (render frame N twice, same hash), LOOP-SEAM.

### Workstream E: VFX that reads as film

**Gap-audit items to build here (Workstream S):** S28 integration checklist, S29 space vs atmosphere
physics, S30 sci-fi staples, S31 fire lighting its own smoke.

1. **Blackbody everywhere:** fire colour from temperature at shading time (embers, fireball, beams).
2. **Beam stack:** hot white core, coloured glow, flares at the emitter and impact, sparks, a point
   light moving with the beam to light nearby surfaces, and heat distortion (screen-space
   refraction from a noise normal map).
3. **Planet stack:** an 8k+ cloud shell plus a second higher cloud shell with parallax, an
   atmosphere rim (Rayleigh-like scattering along the view ray), night lights masked by cloud,
   ocean specular glint, and a soft terminator.
4. **Pyro solver** (`pyro`): Stable Fluids (Stam 1999) on 3D textures in WebGL2 fragment shaders
   (GPU Gems 3, chapter 30 method), with density, temperature, fuel and velocity, vorticity
   confinement, colliders, and the blackbody shading above.
5. **Hero volumes through Blender:** `examples/vfx-lab/blender-explosion.json` route; then a
   compositing step that places Blender PNG sequences into a Kinema shot (depth-aware: render a
   depth pass from Blender too).
6. **Checks:** VFX-LAYERS (an explosion needs at least 5 layers: core, smoke, embers, debris,
   shockwave or flash) and VFX-NOLIGHT (a fire with no light source near it).
7. **Explosions are simulations, and they must be fast (owner, 2026-11-25).** Shader-only
   fireballs are not enough. Simulated explosions also usually *look* too slow and floaty, and take
   a long time to bake. Both are fixed like this:
   - **Look:**
     - The flash and the first expansion happen within a few frames, then the motion slows into
       billowing smoke [S: realtimevfx thread, see PLAN-HERO-QUALITY].
     - Speed the sim up with more energy, not just by retiming: a hotter source, slower cooling,
       a higher fuel speed, a bigger source and more buoyancy [S: SideFX pyro look-dev docs].
     - Keyframe the solver's time scale fast at the start and slow at the end (Blender's fluid
       domain has a Time Scale setting).
     - Retiming a finished cache can flicker and change the look [S], so prefer simulating at
       the final speed. For slow motion, simulate at a higher frame rate.
     - New check VFX-EXPANSION: the fireball's projected radius must reach at least 70% of its
       peak within the first 6-8 frames at 24-30 fps [P: calibrate on real reference].
   - **Speed of the sim itself:**
     1. **Pre-simulated CC0 volumes first.** The JangaFX VDB pack (6.6 GB, CC0) is already on
        the server. Kinema gets a library browser for it (`kin vfx library`), retimes and layers
        those volumes, and only simulates when no volume fits.
     2. **Low resolution plus noise upres.** Simulate the motion at 64-128 and add detail in a
        second pass. Measured: res 128 = 0.36 s per frame, res 256 = 4.0 s per frame (11x
        slower). The resolution scales with the domain's size [S].
     3. **A tight, adaptive domain** that only covers the active smoke.
     4. **Both P100s and caching:** shots bake in parallel on the server, and every bake is
        cached by its settings hash, so a re-render never re-simulates.
     5. **Real-time preview:** the WebGL pyro solver (item 4) for blocking timing in `kin
        preview`, then the Blender bake for the final.
     6. **To research:** GPU solvers on Pascal (NVIDIA Warp, Taichi; both Apache-2.0).
        Blender's own fluid solver runs on the CPU.

### Workstream F: cloth (`drape`) and inflate (CLO3D and Cinema 4D ideas)

XPBD (Macklin et al. 2016) on triangle meshes: stretch and bend constraints, pins, gravity, wind
with gusts, capsule and sphere colliders, fixed timestep and iteration count, baked to a cache.
Fabric presets as numbers you tune: silk, chiffon, cotton, brocade, leather. Then inflate (a
pressure term). *Acceptance:* a sash tied to a pole flowing in wind, and inflating 3D text, both
deterministic (same hash twice).

### Workstream G: path tracer quality (Octane, Blender and Unreal ideas)

**Gap-audit items to build here (Workstream S):** S2 physical light units, S5 specular anti-aliasing,
S8 firefly clamp, S10 reflections, S12 cross-machine determinism.

1. Light linking (per-light include and exclude masks).
2. Many-light importance sampling (Unreal's MegaLights idea) for the city's thousands of emitters.
3. Spectral dispersion for glass and gems (pbrt-v4 approach; Apache-2.0 but re-implement).
4. Open Image Denoise (Apache-2.0) on the server for Blender renders (Pascal: CPU device).
5. Tone curve options: ACES and an AgX-like curve (write your own; licence of the AgX config is
   unverified).

### Workstream H: curves and feature showcases (from `docs/PLAN-V8.md` E3 and E5)

**Gap-audit items to build here (Workstream S):** S23 CAMERA-CLIP, S24 Z-FIGHT, S25 composition
measurement, S26 camera rigs, S39 editing devices, S40 hook and pacing.

`kin curve graph` (speed and angular-speed graphs from the motion manifest, as PNG), checks
MOVE-RUSHED and MOVE-DRAGGING (calibrate from reference footage), and the 3D showcase primitives
(`timeline3d`, `curveGraph3d`, `passStack`, `frustum`, `waveTerrain`, `checkScan`).

### Workstream I: sound (see §4; research to be added below)

**Gap-audit items to build here (Workstream S):** S35 music editing to picture (the biggest audio gap,
do it right after I1-I2), S36 Foley, S37 mix automation and stereo checks, S38 sound for graphics.

### Workstream J: figures (last, after licence checks)

**Gap-audit items to build here (Workstream S):** S36 Foley for figure motion.

MakeHuman/MPFB2 base bodies (run the GPL tool separately in Blender; confirm the CC0 status of
generated bodies), a skeleton, BVH motion retargeting, hair cards, and skin subsurface (separable
diffusion blur, Unreal's subsurface-profile idea). Until this is proven, figures stay silhouettes,
statues or half-hidden in smoke.

### Workstream K: world building (terrain, moons, planets, skies), added 2026-11-25

**Gap-audit items to build here (Workstream S):** S32 space set pieces, S33 city light pollution,
S34 weather variety with one shared wind field.

The owner found v7's worlds (the Moon sets, space, Earth) lacking "a good bit" of detail. Today's
Moon is plain fbm noise. Ideas come from Gaea, World Creator, World Machine, Houdini heightfields,
Unreal Landscape and procedural tools, Terragen (film skies and planets) and the Nuke 2.5D
projection workflow, all clean-room.

**Hard licence note:** Gaea Community, World Machine Basic and Terragen Free are **non-commercial**.
Do not use their output. Use Kinema's own terrain graph, Blender's bundled ANT Landscape (GPL, run as
a separate tool), and public-domain elevation data.

Build in this order (module folder `packages/compose/src/three/world/`, each with tests and a look
test in `examples/world-lab/`):

| # | Feature | Technique (papers) | Why | Effort |
| --- | --- | --- | --- | --- |
| K1 | **Terrain graph**: noise, warp, erosion and named mask layers | fbm and ridged multifractal (Musgrave); domain warping (Quilez, iquilezles.org/articles/warp); each stage writes a named mask (as in Houdini heightfields) | detail at large, medium and small scales in one graph | M |
| K2 | **Hydraulic and thermal erosion** | pipe-model grid erosion (Mei, Decaudin, Hu, PG 2007, DOI 10.1109/PG.2007.15; Stava et al. SCA 2008); thermal relaxation to the angle of repose | valleys, gullies and debris fans make terrain read as real | M |
| K3 | **Moon crater generator** | crater diameters from a power law near the equilibrium slope of -2 (Minton et al. 2019, arXiv 1902.07746); bowl and raised rim (rim height by volume conservation); ejecta thickness falling as (distance/radius)^-3; older craters softened by erosion | craters are the Moon's main detail; v7's Moon had none | M |
| K4 | **Real elevation import**: lunar LOLA/LROC DEMs (public domain, cite), Earth USGS SRTM (public domain) | resample, then add procedural detail above the data's resolution | real ground gives real scale | S-M |
| K5 | **Material layering by slope, height, curvature and flow** | masks from heightfield derivatives and erosion flow; height-based blending (Unreal Landscape Layer Blend, World Creator distributions) | rock on cliffs, dust in hollows, flow lines | M |
| K6 | **Stochastic texture tiling** | Heitz and Neyret 2018 (DOI 10.1145/3233304), histogram-preserving blend with 3 fetches; Deliot and Heitz, GPU Zen 2 | removes visible texture repetition over large ground | S-M |
| K7 | **Micro detail**: displacement and detail normals that fade with distance | high-frequency noise or CC0 scan normal maps (Poly Haven) | close-up ground needs small relief | S |
| K8 | **Rock and debris scatter** with power-law sizes (exponent near -3), placed by slope and curvature masks, instanced | planetary boulder size-distribution papers; Houdini heightfield scatter idea | scale references and real clutter | S-M |
| K9 | **Physically based sky and aerial perspective** | Bruneton and Neyret 2008 (reference GLSL at ebruneton.github.io, check its licence before copying); Hillaire EGSR 2020 lookup tables | the depth cue in every shot; the horizon | M |
| K10 | **Planet atmosphere limb** from the same scattering | Terragen-style spherical atmosphere | a visible limb sells "planet" | S |
| K11 | **Volumetric clouds** | Schneider, Nubis (SIGGRAPH Advances 2015 and 2017): a coverage map, shape and detail 3D noise, raymarch with light samples | depth and scale on Earth and in skies | L |
| K12 | **Planet surface stack**: city-lights mask under clouds, ocean specular mask, polar cloud gradient (merge with Workstream E3) | Gaia Sky procedural planets; Pixar planet-and-clouds paper | Earth looks real at night and in glints | S-M |
| K13 | **Stars and nebulae**: real NASA/ESA imagery as a sphere, plus procedural stars with a magnitude distribution | — | a credible sky | S |
| K14 | **2.5D backdrop layer**: painted or rendered images projected onto cards with a low-detail proxy for parallax | the Nuke projection workflow | far backgrounds beyond the terrain | M |
| K15 | **Check WORLD-DETAIL**: on each frame, energy in coarse, mid and fine spatial bands, and contrast falling with depth (foreground, midground, background from the depth pass) | Kinema's own; no published numbers exist, so calibrate on reference frames the owner approves | turns "lacks detail" into numbers | S |

**Composition rules** for a skill named `world-composition`:
- Distant things are paler, bluer, softer-edged, lower in contrast and less detailed.
- Keep at least three depth planes with gradual transitions.
- Include a scale reference (a rock, a vehicle, a person) and one hero landmark per wide shot.
- No published numbers exist for these; K15 measures them instead.

### Workstream L: hero quality (ships in close-up, sculpture, figures, simulations), added 2026-11-25

**Gap-audit items to build here (Workstream S):** S46 scopes and S47 A/B compare (they are the tools of
the L5 review loop).

The owner wants nothing in the film to look weaker than the rest. The full plan, with sources, is in
`docs/PLAN-HERO-QUALITY.md`. In short:

- **L1 Hero ships:** `tools/blender/hero_ship.py` on the server: panelling, greebles at three
  scales in mirrored pairs, baked curvature/AO wear, Kinema's own decal atlas, running lights
  (red left, green right, white tail; strobes at 40-100 per minute), human-scale porthole lights,
  and the `hero-ship-shots` skill (deep focus, slow camera on 1-2 axes, hard key, haze).
- **L2 Sculpture:** start from CC0 museum scans (Minneapolis Institute of Art's Shiva is
  confirmed CC0; ask the owner before each download). `kin asset scan-prep` makes LOD tiers and
  bakes the maps, then sandstone/bronze/gold materials and raking light for relief. Respect rule:
  deities are never fractured or parodied.
- **L3 Figures:** statues and "living statue" figures first; realistic bodies (MPFB2 or Blender
  Studio base meshes, Random Walk skin, CMU or FreeMoCap motion) only after licence checks. No
  realistic face in close-up until a turntable passes the owner's review.
- **L4 Simulations:** cloth with substeps over iterations and calibrated presets; fracture in a
  plate → cluster → piece hierarchy with art-directed breaks, debris and dust; layered pyro; beams
  with tinted cores; new checks SIM-SCALE, SIM-STRAIN and SIM-POP.
- **L5 Review loop:** a reference board per hero shot, turntables for every hero asset,
  before/after stills, and no full-quality render of a hero shot until its stills pass.

Do L5 first (it is small), then L1, L2, L4, L3.5, and realistic figures last.

### Workstream M: the remaining gaps (dance, render queue, delivery, nature, crowds, previs), added 2026-11-25

**Gap-audit items to build here (Workstream S):** S45 `kin package` (with M3), S48 shot naming and
versions (with M6), S49 render-cost profiler (with M2).

Tags: **[S]** a source was found (2026-11-25 web search), **[P]** practice or judgement, so tune it.
The owner wants a Shiva Tandava (Nataraja) scene in a ring of fire. M1 builds the tools; **Claude
builds the scene itself** when the owner says start. Do not make the scene here.

#### M1. Dance and performance motion

**What the research found:**

| Source | Licence | Usable? |
| --- | --- | --- |
| IIT Kharagpur Bharatanatyam Kinect data (Adavu) | not stated [S] | no, until its terms are known |
| 2026 arXiv Adavu dataset (10 dancers, 15 adavus, 58 variants) | not stated [S] | no, until its terms are known |
| Bandai Namco Research motion data (BVH, includes dance) | CC BY-NC-ND [S] | **personal scope only** (rule 4) |
| Motion-X | CC BY-NC-SA [S] | **personal scope only** |
| AIOZ-GDANCE | non-commercial research only [S] | **personal scope only** (research-only terms: read them first) |
| AIST++ annotations | CC BY 4.0 [S] | street dance, not Indian classical; SMPL format (research-only), so **personal scope only** |
| FineDance | not found [S] | no, until its terms are known |

So there is **no Indian classical dance motion data** in any of them, and none of them is usable
in the demo. In personal scenes, any of them may be used for supporting moves (the owner's
decision, rule 4), and the IIT Kharagpur and Adavu sets can be requested from their authors.
The Tandava scene is personal scope.

**The subject:** CC0 scans of Nataraja bronzes exist, and the ring of fire (prabhamandala) is part
of the sculpture [S]:
- Minneapolis Institute of Art, Shiva Nataraja, c. 1100 CE: CC0 on Sketchfab, before and after its
  2020 conservation, mirrored on Zenodo.
- Cleveland Museum of Art 1930.331: listed CC0, but the uploader is an individual, so confirm it
  is the museum's own dedication.
- Avoid the Smithsonian F2003.2 ("Usage Conditions Apply") and the paid Cinquantenaire scan.
- **Ask the owner before each download.** He approved the standing Mia Shiva; the Nataraja scans
  are new requests.

**Three routes, cheapest first:**
1. **Living bronze (no body motion), S-M.** The scan stays still. Everything around it dances:
   - the ring's flame tongues as real fire (Workstream E pyro, blackbody)
   - the flying locks of hair (jata) and the sash as cloth or strands (Workstream F)
   - embers, smoke, and light pulsing on the tala beats from the audio analysis
   - camera moves cut to the rhythm, and slow motion on the big beats

   This is the first version.
2. **Motion from the owner's own video, M.**
   - The owner, or a dancer who consents, films the movement. Never use performance videos the
     owner does not own.
   - MediaPipe Pose Landmarker gives 3D world landmarks per frame [S]. It is reported Apache-2.0,
     so **confirm the licence first**.
   - Kinema's own IK solver maps the landmarks onto its skeleton.
   - Smooth with a one-euro filter, then fix by hand (route 3's tools).
   - Mocapy (MediaPipe to BVH) is a reference only; its licence is unverified.
   - FreeMoCap (AGPL) can be used as a separate program for multi-camera capture.
3. **Hand animation, M-L (`kin pose` and `packages/compose/src/three/anim/`).**
   - **Rig:** a four-armed rig on the CC0 base body (L3.1), built with Blender Rigify (GPL, run
     separately). Kinema writes the keyframes. Render as bronze or a living statue (L3.5), so there
     is no skin or face realism.
   - **Pose library from the iconography** (the owner confirms each pose):
     - Ananda Tandava: the right foot on the dwarf Apasmara; the left leg raised across the body.
     - Upper right hand holds the damaru drum; upper left holds fire.
     - Lower right in abhaya (fear not); lower left in gaja-hasta, pointing to the raised foot.
     - The locks of hair fly out sideways.
   - **Pose-to-pose tools:** key poses held on tala beats, eased in-betweens on arcs,
     anticipation, overshoot and overlapping action (the classic animation principles) [P]. IK for
     the planted foot, FK for the arms.
   - **Checks:**
     - ANIM-POP: a spike in joint angular speed between frames.
     - FOOT-SLIDE: a planted foot drifting more than about 1 cm [P].
     - JOINT-LIMIT: a joint past human range, except the extra arms.
     - POSE-HOLD: key poses held for at least 4 frames on the beat [P].
   - **Look test:** `examples/tandava-lab/` (still poses first, then a 4-beat loop).

**Respect rule (skill `devotional-imagery`):** follow the iconography, play nothing for comedy,
never fracture a deity, and the owner reviews every pose.

4. **Auto-rigging with UniRig, M (owner request, 2026-11-26).** UniRig (VAST-AI Research; code and
   weights MIT, so it fits rule 3) predicts a skeleton and skin weights for a static mesh. It is the
   missing step that lets routes 2 and 3 move the scan itself, and it is the core of the `kin rig`
   tool in `docs/SKILLS-VIDEO-TOOLING.md`. It runs on the P100 server (needs a CUDA GPU with at
   least 8 GB; the P100s have 16 GB).
   - **Pipeline:** scan (CC0 Nataraja bronze, once the owner approves the download) → `kin asset
     scan-prep` → **split the scan in Blender** into the dancer, the ring of fire (prabhavali), the
     pedestal and the dwarf Apasmara (only the dancer is rigged; the rest stay rigid and intact) →
     UniRig skeleton and skinning on the dancer → owner-reviewed fixes to the skeleton (four arms,
     flying locks of hair as their own chains) → retarget (route 2) or pose (route 3) → bake → GLB
     with clips → compose skinned playback.
   - **Four arms:** captured or keyed human motion drives one pair; the second pair follows with lag
     and overshoot (`springFollow`, O7) or is hand-keyed for the mudras. UniRig's own prediction for
     the extra arms is a starting point, not trusted until checked.
   - **Known risks, each with a gate:**
     - *Fused scan:* weights leak between arms, body, fire ring and base. Gate: segment first; a
       weight heat-map review (the `weight-heatmap-check` skill) shows no influence across parts.
     - *P100 compatibility:* the install expects `flash_attn` (not supported on Pascal) and bf16 (not
       on P100). Gate: it runs with standard attention (PyTorch SDPA) in fp16 or fp32; record the
       time per mesh.
     - *Checkpoints:* the model page still lists the full checkpoints as "coming soon", and the
       authors point to a successor (SkinTokens). Gate: confirm which weights are published and their
       licence before relying on them; re-check SkinTokens' licence as an alternative.
     - *Respect:* bending a temple bronze's limbs goes beyond "living bronze". The owner decides
       per scene; the respect rule above holds (upright, intact, never fractured or comic).
   - **First test (allowed now, not Nataraja work):** install UniRig on the server and rig a CC0
     human scan (not a deity). Report: runs on the P100 or not, seconds per mesh, skeleton quality,
     weight leaks at the armpits and between the legs, and a 4-beat test pose rendered as bronze.
   - **Checks to add with it:** WEIGHT-DEAD (vertices with no influence), WEIGHT-LEAK (influence
     across separate parts), plus FOOT-SLIDE and ANIM-POP from route 3.
   - **Not chosen:** image-to-3D generation (Hi3D and similar) for the deity itself. Real CC0 scans
     carry the true iconography; generated geometry guesses arms, mudras and attributes, and Hi3D's
     weights derive from Stable Video Diffusion (not MIT). At most it could make background props.
   - Sources: UniRig model card https://huggingface.co/VAST-AI/UniRig, repository
     https://github.com/VAST-AI-Research/UniRig, paper https://arxiv.org/abs/2504.12451.

#### M2. Render queue
`kin render queue <project>`:
- a tier for each shot (raster, path-traced or Blender), declared in the film
- frames split across GPU 0 and GPU 1 on the server (and the laptop for short raster jobs only)
- resume after a crash, using the existing frame caches
- retries and a progress JSON for the live preview's render bar
- hero shots first, so they can be reviewed early
- a time estimate per tier from measured numbers (path tier about 0.37 s per sample at 1080p;
  Blender 128 spp with denoising about 13 s per frame)

Always runs in the background, with no foreground waits over about 3 minutes.

#### M3. Delivery quality
1. Render and grade in float, at 16 bits per channel.
2. Before any 8-bit output, add blue-noise or triangular dither [P], because dark gradients
   (space, smoke, night sky) band.
3. Make a 10-bit master: HEVC Main10 or ProRes. Upload a 4K version to YouTube; 4K uploads get a
   better codec there [P].
4. Upscale 1080p to 4K with an option whose licence fits (to research: AMD FSR 1 and Real-ESRGAN
   licences, Pascal support).
5. New check BANDING: visible steps in smooth dark gradients of the final encode.

#### M4. Nature and water
- **Vegetation:**
  - CC0 plant models (Poly Haven).
  - Procedural trees in Kinema's own code from the Weber and Penn 1995 paper. Blender's bundled
    Sapling add-on is GPL, so use it only as a separate program.
  - Wind sway by branch hierarchy in the vertex shader.
  - Instanced grass with levels of detail.
- **Water:**
  - Gerstner waves for near water; Tessendorf's FFT ocean (2001) for open sea.
  - Foam where waves fold over (the Jacobian of the surface).
  - Flow maps for rivers, shoreline foam, and caustics.
- **Look test:** `examples/world-lab/` next to Workstream K.

#### M5. Crowds and city life
- **People:** CC0 low-poly figures with walk cycles (for example Quaternius characters; check the
  licence of each pack), as distant instances or impostors.
- **Movement:** they walk along a pavement graph, with collision avoidance using reciprocal
  velocity obstacles (van den Berg et al. 2008; the RVO2 library is reported Apache-2.0, confirm
  first).
- **Life in the windows:** silhouettes and flickering screens.
- **Rule:** no close-up crowd faces (same gate as L3.6).

#### M6. Previs and colour script
- **`kin previs`:** the whole film rendered fast at low quality with final timing from the music,
  watchable in `kin preview` before any expensive render.
- **Colour script:** one key frame per shot in a strip, with the dominant colours and brightness
  of each. Check COLOR-SCRIPT flags neighbouring sequences with no contrast between them, or a
  shot that breaks its sequence's palette without a declared reason.
- **Reference boards:** each shot links its reference board (L5.1) and has an approval state
  (draft, approved, final).

**Order inside M:** M2 and M3 first (they protect every render), then M6, M1 route 1, M4, M5,
M1 routes 2 and 3.

**Sources for M1** (snippets from the 2026-11-25 search):
- cse.iitkgp.ac.in/resgrp/hci (Adavu data); arxiv.org/pdf/2603.29570
- github.com/BandaiNamcoResearchInc/Bandai-Namco-Research-Motiondataset
- google.github.io/aistplusplus_dataset; github.com/THUSIGSICLAB/FineDance
- motion-x-dataset.github.io (licence PDF); huggingface.co/datasets/aiozai/AIOZ-GDANCE (licence)
- sketchfab.com/3d-models/1930331-nataraja-shiva-as-the-lord-of-dance-6862a3c673d4434a8dc39ced2a5b5720
- skfb.ly/6RMRZ and skfb.ly/6VIpT (Mia Nataraja); zenodo.org/records/10271563 and 10307106
- asia.si.edu/object/F2003.2
- developers.google.com/edge/mediapipe/solutions/vision/pose_landmarker; github.com/justinjohn0306/Mocapy

### Workstream N: professional finishing gaps (owner approved all ten, 2026-11-25)

**Gap-audit items to build here (Workstream S):** S21 safe areas (with N7), S22 font licences, S42
flash safety and S43 colour-blind check (both in `kin qc`, N5), S44 captions (with N7 and N9).

These are what's left after comparing the plans with a professional film pipeline (pre-production,
layout, lighting, FX, comp, editorial, sound, delivery). Most rules here are **[P]** (standard
practice, no measured source), so calibrate each check on frames the owner approves before making
it blocking.

| # | Feature | What to build | Effort |
| --- | --- | --- | --- |
| N1 | **Match the render tiers** | v8 mixes raster, path-traced and Blender shots. Write a per-tier look profile (exposure, white balance, contrast curve, black level, saturation, bloom, grain, motion-blur shutter) and have `finish` (Workstream B) apply it so all three end in the same look. New check **TIER-MATCH**: on each cut between different tiers, compare luminance histograms, mean colour, grain level and blur length on both sides; warn past a threshold calibrated on cuts the owner approves. | M |
| N2 | **Vehicle flight dynamics** (`packages/compose/src/three/flight.ts`) | Ships follow a path with physical behaviour: they bank into turns (bank angle from speed and turn radius, tan θ = v²/(r·g) for aircraft, a scaled "g" for spaceships), keep momentum (limits on acceleration and turn rate), overshoot slightly and settle (a critically or lightly underdamped spring), bob slightly and adjust their attitude, and big ships are slow and heavy (limits scale with size). Formation flying with small offsets per ship. New check **FLIGHT-TOY**: a ship whose bank doesn't match its turn, or whose acceleration jumps. Skill `ship-flight`. | M |
| N3 | **Real lens behaviour** | 1. Focus pulls: `focusPull({from, to, t, dur})` with an eased focus distance, and slight lens breathing (the image scales a little as focus changes). 2. Lens distortion (barrel, k1/k2) and chromatic aberration at the frame edges, both subtle, in `finish`. 3. An optional widescreen-lens look: oval bokeh, horizontal streak flares from bright sources, 2.39:1 framing. 4. Camera shake from recorded real motion: the owner records phone or drone footage, Kinema tracks it (Blender's tracker as a separate program, or COLMAP, BSD) and stores the camera motion as reusable shake clips, layered onto virtual cameras by amount. 5. A focal-length rule in the camera skill: long lenses (85-200 mm equivalent) for scale and compression, wide (18-28 mm) for immersion, recorded in the manifest. | M |
| N4 | **Screen direction** | The motion manifest records each subject's on-screen direction (left-to-right or right-to-left) and the side of the 180° line the camera is on. New check **SCREEN-DIRECTION**: a subject that reverses direction across a cut with no declared reason (a declared line cross, a neutral head-on or tail-on shot between, or a visible turn on screen). Skill rule: keep direction across a sequence; reverse only on purpose. | S-M |
| N5 | **`kin qc`: final technical checks** | Run on the delivered file, not the source, and report every problem with its timecode: black or near-black frames, frozen or duplicated frames, dropped frames (frame count vs duration), audio-video sync drift (the cue sheet's transients against the encode), clipping and true peak above -1 dBTP, loudness off target (-14 LUFS), phase problems (mono compatibility), colour levels (illegal values in limited-range video), wrong colour tags in the file, missing or mismatched credits. Run automatically after every final render. | M |
| N6 | **Alternative camera angles** | For each shot the preview can render two or three cheap alternative cameras (a wider, a tighter and a different side), scored by the composition and motion checks. The agent picks one and records why; the owner can switch in `kin preview`. Only the chosen angle gets a full render. | M |
| N7 | **Versions for other platforms** | `kin deliver --formats 16x9,9x16,1x1`: reframe rather than crop. For 3D shots, re-render with a re-aimed camera that keeps the subject (Kinema knows where every object is), with type re-laid out for the format. Plus: a chapters file and YouTube chapter lines from the story beats, a thumbnail frame candidate list (the highest-scoring frames from the composition checks), and SRT/WebVTT subtitles when there is narration. | M |
| N8 | **HDR master** | A Rec.2100 PQ (or HLG) 10-bit master from the float pipeline: an HDR tone curve that keeps neon, fire and glow above SDR white without clipping, the right metadata in the file, and the SDR version still made from the same grade. **Research first:** YouTube's HDR upload requirements, how ffmpeg writes the metadata, and whether the grade holds on an SDR screen. | M |
| N9 | **Narration (optional)** | Only if the owner wants a voice. The owner's own recorded voice is best (in round 1 he rated synthetic audio as AI-made). If a voice is generated, use only models with fitting licences (Piper and Kokoro are reported MIT and Apache-2.0; **confirm the voice weights' licences too**). Cut narration to picture with word timings, duck the music under it (Workstream I), and write the SRT from the same timings. | S-M |
| N10 | **3D in real footage (optional)** | Camera tracking of the owner's own video (Blender's tracker as a separate program, or COLMAP), solved camera and scale imported into Kinema, a shadow catcher and reflection catcher for the ground, light matched from a reference HDRI of the location (or from the footage), grain and lens matched (N3), and the CG composited over the plate in `finish`. Look test: a ship flying over the owner's own street. | L |

**Order inside N:** N1, N2, N5 first (they decide whether v8 looks professional), then N3, N4, N6,
then N7, N8, and N9 and N10 only if the owner asks.

### Workstream O: professional keyframes (owner request, 2026-11-25)

**Gap-audit items to build here (Workstream S):** S27 beat-grid snapping for keys and cuts.

**What Kinema has today** (`packages/compose/src/math/`, `src/three/`):
- easing presets (quad to expo, back, elastic, bounce)
- `cubicBezier` easing
- `interpolate` (range mapping)
- `spring`, `stagger`, `dampedTrack`
- the drone camera rig (`three/drone.ts`): centripetal Catmull-Rom path, arc-length progress as a monotone cubic of time, separately keyed aim, bank from lateral acceleration

That is good for cameras but has **no keyframe tracks**. Every animation is a hand-written function
of time with one easing per move.

Professional animation packages (Maya's graph editor, Blender's F-curves and NLA, After Effects'
graph and speed editor, Houdini's motion effects, Cascadeur) all share the toolset below.
Kinema re-implements it clean-room under its own names. Tags: **[S]** source in this section,
**[P]** standard practice.

| # | Feature | What it is | Effort |
| --- | --- | --- | --- |
| O1 | **Keyframe tracks** (`src/anim/track.ts`) | A track per property (scalar, vector, colour, rotation). Each key has a time, a value and its own interpolation. **Interpolation types:**<ul><li>constant/stepped (hold until the next key)</li><li>step-next (jump to the next value at once)</li><li>linear</li><li>bezier with in and out handles</li><li>auto</li><li>auto-clamped (no overshoot past neighbouring values)</li><li>plateau (flat between equal keys, first and last keys flat)</li><li>spline (Catmull-Rom)</li><li>TCB (tension, continuity, bias; Kochanek-Bartels 1984)</li><li>spring into the key</li></ul>All of these are in the professional tools [S: Maya tangents]. **Handles:** handles can be **weighted** (the handle length sets how much influence the key has [S]). Handles can be unified or broken (a sharp change at the key). Evaluating a bezier segment solves for the curve parameter at time t, as `cubicBezier` already does. | M |
| O2 | **Extrapolation** | Before the first key and after the last: constant, linear, cycle, cycle with offset (each repeat starts where the last ended), mirror (ping-pong) [S: Blender Cycles modifier modes]. | S |
| O3 | **Path and speed kept separate** | Professional tools separate *where* a thing goes (a spatial path with its own handles) from *how fast* it travels along it (the speed graph) [S: After Effects]. Generalise the drone rig to any object (`motionPath(object, keys)`): <ul><li>arc-length progress</li><li>**roving keys**: middle keys whose times are redistributed for even speed, which needs at least 3 keys [S]</li><li>auto-orient along the path</li><li>an option to key X, Y and Z separately</li></ul>**Fix the known problem:** an auto-bezier spatial path makes a "boomerang" back-and-forth between two keys with equal values [S]. Kinema keeps the path straight there. | M |
| O4 | **Rotation done right** | Quaternion keys interpolated with slerp, and with squad (Shoemake 1985) for smooth motion through several keys. Euler keys go through a continuity filter that unwraps 180° and 360° flips across the whole rotation, not per axis [S: Blender's 2020 filter rewrite]. A shortest-path option, and a warning near gimbal lock. Blending rotations uses quaternion maths, not adding numbers: Blender's NLA once added quaternion values directly, which is wrong [S]. | M |
| O5 | **Curve modifiers** (a non-destructive stack, evaluated in order, as in Blender [S]) | <ul><li>**cycles**</li><li>**noise:** seeded, with scale, strength, phase and depth, blended by add or multiply [S]</li><li>**stepped:** hold every N frames, to animate "on twos" for a stylised look [S]</li><li>**envelope**</li><li>**clamp**</li><li>**smooth:** Gaussian</li><li>**generator:** sine or polynomial</li><li>**time warp**</li></ul> | S-M |
| O6 | **Animation layers and clips** | Reusable clips (a named set of tracks) placed on a timeline with an offset, time scale, repeat count, blend-in/out and crossfades. Layers on top of a base layer: **override** or **additive**, each with a weight that can be animated and a mask of which properties it affects. Blend rotations in quaternion space and in a consistent space (Blender's NLA blends in local space, which caused bone drift [S]). | M |
| O7 | **Secondary motion** | Lag, overshoot, jiggle and spring layered on top of keyed motion for child parts: antennas, cables, hair, sashes, hanging lights, a camera on a rig. This is Houdini's Secondary Motion idea [S] and Cascadeur's secondary pass, which has a default of 10 simulation steps per frame [S]. Use a fixed timestep and bake it, so it stays deterministic. This is what makes keyed motion feel physical. | M |
| O8 | **Drivers, expressions and constraints** | <ul><li>Drive any property from another property, from time, from noise (a seeded wiggle), or from audio (`audioDrive`, Workstream D).</li><li>Loop helpers: cycle, ping-pong, offset.</li><li>A bounce that settles on arriving at a key (inertial bounce) [P].</li><li>Constraints: parent (with an offset, switchable over time), aim/look-at, follow path, copy transform, limit distance or rotation.</li></ul> | M |
| O9 | **Pose-to-pose tools** (for M1's hand animation, ships and cameras) | <ul><li>**Breakdown keys:** a new key between two poses at a ratio that favours one side, like the "tween machine" tools [S].</li><li>**Moving holds:** a hold that drifts 1-3% so it never looks dead [P].</li><li>**Retime:** stretch a range of keys and keep their spacing.</li><li>**Spacing charts:** see O11.</li><li>**Feel presets:** a named ease library (snappy, heavy, floaty, mechanical, organic, whip) stored as bezier handles with numbers, measured against reference motion (Workstream H).</li></ul> | M |
| O10 | **Cleaning up and fitting curves** | For mocap and baked simulations:<ul><li>Fit bezier keys to dense samples (Schneider, "An Algorithm for Automatically Fitting Digitized Curves", Graphics Gems 1990) within a stated error.</li><li>Reduce keys.</li><li>Filter noise with a Butterworth or one-euro filter.</li><li>Bake any procedural motion to keys, so it can be layered and edited.</li></ul> | M |
| O11 | **See the curves** | <ul><li>Extend `kin curve graph` (Workstream H) to every track: value, speed and acceleration plots with the keys marked.</li><li>`kin preview` gets a read-only graph panel, **motion trails** (the 3D path drawn in the viewport with frame ticks; the tick spacing shows ease) and **ghosting**: faded copies at nearby frames, the onion-skin view animators use [P].</li></ul> | M |
| O12 | **Checks** (calibrate on approved shots first) | <ul><li>**KEY-POP:** a jump in speed at a key that isn't declared stepped.</li><li>**OVERSHOOT-UNINTENDED:** a value or path that goes past both neighbouring keys without a declared overshoot (the boomerang case).</li><li>**EULER-FLIP:** a rotation jump over 90° in one frame.</li><li>**DEAD-HOLD:** a hero object frozen exactly for more than about 12 frames [P].</li><li>**LINEAR-ROBOTIC:** linear spatial motion on a hero move with instant start and stop.</li><li>**CURVE-NOISE:** jitter in speed from unfiltered mocap.</li></ul> | S-M |

**Interface for the agent:** keys are plain data (JSON or TypeScript objects) in the composition, so
the agent edits numbers, not code. Every track can be printed as a table and as a graph. The motion
manifest records each track's keys, so `kin requests` notes can point at "the key at 12.4 s on the
ship's position".

**Order:** O1, O2, O4 (the core), then O3, O11, O12 (see and check it), then O5, O7, O9, then O6,
O8, O10. This workstream comes **before** M1's hand-animation route and N2's flight dynamics, which
build on it.

**Sources:**
- help.autodesk.com Maya "Graph Editor Tangents menu" (2017, 2022, 2025) and "Graph Editor toolbar"
- docs.blender.org manual "F-Curve Modifiers" (4.2 to 5.1)
- helpx.adobe.com After Effects "Keyframe interpolation" and "speed"; community.adobe.com
  "rove across time"
- sidefx.com/docs/houdini/character/kinefx/secondarymotion.html
- cascadeur.com/help/category/195 (secondary motion) and /help/polishing (tween machine)
- projects.blender.org: Euler filter rewrite commit e4ca1fc4ea43 and issue #47035 (quaternion Add
  blending); developer.blender.org T35382 and T50433 (NLA); Shoemake, "Animating rotation with
  quaternion curves", SIGGRAPH 1985; Kochanek and Bartels, SIGGRAPH 1984; Schneider, Graphics
  Gems 1990

### Workstream P: what the plugin and community ecosystem adds (owner request, 2026-11-25)

The owner asked what else professional software and its plugin community have that would help
"a LOT". These are the most-used plugins for After Effects, Cinema 4D and Blender, plus the open
three.js community, checked against Workstreams A-O. Only items **not already planned** are
listed. Tags:
- **[S]** found in the 2026-11-25 search
- **[K]** background knowledge: verify it, and read the licence file before using any code

Three kinds of item:
1. **Code Kinema may actually use** (permissive licences; ask the owner before adding each
   dependency, rule 5).
2. **Free data** (CC0).
3. **Ideas from closed plugins**, rebuilt clean-room under Kinema's own names (rule 3; never use
   the plugin names in Kinema).

#### P-A. Usable open code and data (highest value per effort)

| # | What | Licence | Why it helps | Effort |
| --- | --- | --- | --- | --- |
| P1 | **Gaussian splats** (Spark, by World Labs, npm `@sparkjsdev/spark`, three.js r180+, reads PLY/SPZ/SPLAT/KSPLAT/SOG) | MIT [S] | Photoreal *captured* places and objects (a temple, a street, a statue) rendered inside Kinema scenes. The owner captures them with a phone; training runs on the server with an open trainer such as gsplat ([K]: Apache-2.0; Pascal support to check). The splat *data* needs its own rights: the original research code is non-commercial [S], so train with an open trainer and capture places you have the right to film. Kinema is on three 0.178, so this needs a three.js upgrade first: check what breaks (the path tracer is pinned to 0.178). | M-L |
| P2 | **Krakatoa source** (AWS Thinkbox, github.com/aws/thinkbox-krakatoa), with Frost (particle meshing) and Stoke | Apache-2.0 [S] | The film-standard way to render **millions of particles as a volume** with self-shadowing and density: dust, nebulae, galaxy arms, sand, magic dust. Read it and port the ideas to a WebGL/WebGPU point renderer; Apache code can be adapted with attribution. Frost turns particles into a surface (blobby liquids, molten metal). | M |
| P3 | **Camera Shakify shake data** | data CC0, code GPL [S] | **Real recorded camera shake** (handheld, vehicle, walking) by Ian Hubert. Use only the CC0 data, never the GPL code: convert the curves into Kinema shake clips. This delivers N3's "real recorded shake" with no capture work. Ask before downloading. | S |
| P4 | **Particle system** (three.quarks: emitters, behaviours, sub-emitters, trails, and its own editor) | MIT [S]; a code comment hints at a pro tier, so check the LICENCE | A full particle system instead of one-off effects. Or write Kinema's own deterministic one and borrow ideas only. Either way the result must be a pure function of time and seed. | M |
| P5 | **Booleans** (three-bvh-csg by the author of three-mesh-bvh, already installed) | MIT [S] (package.json; confirm the repo LICENSE) | Cut panel lines, hatches and windows into hulls: the hard-surface workflow behind L1. | S |
| P6 | **pmndrs/drei techniques**, ported to Kinema's own scenes (Kinema doesn't use react-three-fiber, so copy the shader code with attribution, don't add the dependency): <ul><li>transmission glass: thickness, chromatic aberration, roughness</li><li>blurred reflective floors</li><li>accumulated soft shadows</li><li>caustics</li><li>trails, sparkles, stars, volumetric-ish clouds</li></ul> | MIT [K] | Studio and product looks (glass, chrome on a floor) and cheap trails in the raster tier. | M |
| P7 | **Vertex animation textures (VAT)** | technique [K]; write Kinema's own Blender exporter | Bake Blender cloth, fracture, liquid and soft-body simulations into textures that three.js plays back on the GPU. The heavy simulations of F, L4 and E then play in the raster tier and the live preview. | M |
| P8 | **Ambient occlusion and screen-space effects** (N8AO, realism-effects: SSGI, TRAA) | [K]: verify the licences and whether they are maintained | Contact shadows and bounce light in the raster tier, so fast shots look closer to path-traced ones (helps N1 tier matching). | S-M |

#### P-B. Ideas from the most-used closed plugins (clean-room)

| # | Idea (where it comes from) | What Kinema builds | Effort |
| --- | --- | --- | --- |
| P9 | **Particles of the Particular and X-Particles kind** (both on every "essential plugins" list [S]) | <ul><li>Emitters from points, meshes, text, images and lights.</li><li>Physics: air resistance, turbulence fields, flocking, attractors, follow-a-spline, stick-to-surface.</li><li>Particle trails and sub-systems (sparks that leave smoke).</li><li>Sprites or instanced meshes.</li><li>Lit, self-shadowed particles (P2).</li><li>"Form"-style grids of particles moved by audio and noise fields.</li></ul> | L |
| P10 | **Film emulation** (Dehancer-type tools [S]) | In `finish` (B6), as Kinema's own presets with **no stock brand names**: <ul><li>negative and print response curves (contrast, colour crossover, toe and shoulder)</li><li>halation and bloom treated as one optical-plus-emulsion effect [S]</li><li>procedural grain per film gauge (8, 16, 35, 65 mm) and sensitivity [S]</li><li>**gate weave** (mechanical frame movement) and **film breath** (frame-to-frame emulsion change, stronger on small gauges) [S]</li><li>optional dust, hair and scratches [S]</li><li>overscan</li></ul> | M |
| P11 | **Lens flares from real lights** (optical-flare plugins) | Flares from the scene's actual light positions: ghosts along the optical axis, streaks, glints, iris shape from the aperture blades, and visibility tests so they fade behind objects. Restrained by default. | M |
| P12 | **Energy along paths and text** (Saber-type, Sapphire's lightning) | <ul><li>Glowing energy tracing any path, outline or text, with noise distortion and flicker (energy titles, shields, portals).</li><li>A **lightning and arc generator**: fractal midpoint subdivision, branches, flicker, and a light source that lights the scene.</li></ul> | M |
| P13 | **Network-of-points look** (Plexus-type) | Lines and triangles between nearby points, with distance falloff and audio reactivity. Useful for tech and data shots. | S |
| P14 | **Missing MoGraph pieces** (Maxon effector list [S]) | <ul><li>**Inheritance:** copies blend from one formation or animation to another.</li><li>**Delay:** smoothed lag per copy (with O7).</li><li>**Tracer:** trails and splines drawn by moving objects or copies.</li><li>**PolyFX:** a mesh splits into its own polygons as copies, for disintegrate and assemble effects.</li><li>**MoExtrude** and **MoSpline:** procedural growing splines.</li><li>**Spline wrap:** bend objects or text along a path.</li><li>**Motion stretch:** smear geometry along its motion [S]; cartoon-like smears on fast moves.</li><li>Group, volume and push-apart effectors.</li></ul>Extends Workstream D. | M |
| P15 | **Keyframe-free procedural animators** (Signal-type [S]) | Attach behaviours to any property: loop, ping-pong, noise, step, follow a spline, oscillate. Each has an offset per copy and a seed, and is bakeable to O1 tracks. | S-M |
| P16 | **Liquids** (RealFlow, X-Particles fluids) | Blender's FLIP liquid solver on the server (GPL, separate program), meshed and played back via VAT (P7). Whitewater layers: foam, spray, bubbles. Splashes, pours, a wave hitting a pillar. | M-L |
| P17 | **Scatter, growth and cables** (Forester and the Geometry Nodes community [S]) | <ul><li>Growth effects: vines and roots growing along surfaces, curves drawing on over time.</li><li>Hanging cables with a real catenary shape (adds to C5).</li><li>Animated tree growth (adds to M4).</li></ul> | M |
| P18 | **Compositing-stage tools** (Nuke, Resolve) | <ul><li>**Relight in comp** from normal and position passes: add a rim or key light without re-rendering.</li><li>**Depth defocus in comp** from the depth pass, a cheap alternative to rendered depth of field.</li><li>**Deflicker** for path-traced sequences.</li><li>**Matte by object ID** (B1) for grading single objects.</li></ul> | M |
| P19 | **Motion preset library** (Animation Composer-type presets, a freemium AE tool [S]) | Named, tested entrances, exits and emphasis moves for 3D type and objects: build-on, drop-in with settle, unfold, scatter-in. Built on O1 tracks and the feel presets (O9) so the agent picks presets rather than inventing motion each time. | S-M |
| P20 | **Stylised render modes** (toon and NPR in Octane, Redshift and Blender) | Outline, toon-shading, halftone and ink modes. These give variety between sequences and are a safe way to show figures (L3). | M |
| P21 | **Real sun position** (Blender's Sun Position add-on) | The sun's direction and colour from a place, date and time (public solar formulas), so day lighting and shadows are physically right. | S |
| P22 | **Glitch and transition effects** (Twitch-type and Sapphire) | RGB split, block displacement, datamosh-style smears, used sparingly for tech moments. Add a taste rule: at most one glitch moment per minute [P]. | S |

#### P-B2. 2D animation tools (owner, 2026-11-25)

The owner's "no 2D" rule is for **his** films only. Kinema serves other users who will want 2D, so
these are in scope.

| # | Idea (where it comes from) | What Kinema builds | Effort |
| --- | --- | --- | --- |
| P23 | **2D rigging** (Duik-type, After Effects' puppet tool) | Bones and two-bone IK for 2D layers; mesh deformation with puppet pins; controllers; automatic walk and run cycles with parameters (stride, bounce, arm swing); FK/IK switching. Built on Workstream O's tracks. | M-L |
| P24 | **Rubber-hose limbs** (RubberHose-type) | Bendy limbs as curves between two points, with a length rule that keeps them from stretching, adjustable bend and taper. | S-M |
| P25 | **2D physics** (Newton-type) | Rigid bodies, joints, springs and collisions for 2D layers, using Rapier 2D (Apache-2.0 [S]) in its deterministic build; baked to tracks. | M |
| P26 | **Lip sync for 2D characters** | Mouth shapes from audio. Rhubarb Lip Sync is a candidate (licence **not yet verified**; read its LICENSE first) or write our own phoneme timing. | S-M |

#### P-C. Not worth building now
- After Effects 3D-in-comp tools (Element 3D): Kinema is already full 3D.
- Optical-flow retiming plugins: Kinema can re-render at any time step, and it has true motion
  vectors.
- Paid plugins of any kind: the owner's free-only rule.

**Order inside P:** P3, P5, P10, P11 (small, very visible), then P14, P15, P19 (motion design
power), then P9 with P2 (particles), P7 (VAT, unlocks the simulations), P12, P18, P6, P1 (splats,
after the three.js upgrade is checked), then the rest.

**Sources:**
- creativebloq.com "10 essential After Effects plugins"; maxon.net "best after effects plugins
  2026"; schoolofmotion.com "best after effects plugins and effect packs you need in 2026"
- kitbash3d.com "8 best plugins for C4D in 2025"; creativebloq.com "13 essential Cinema 4D plugins";
  greyscalegorilla.com/plugins
- github.com/sparkjsdev/spark (MIT); github.com/mkkellogg/GaussianSplats3D
- cgchannel.com 2023/01 "Amazon open-sources Krakatoa, XMesh, Frost, Stoke" (Apache-2.0);
  github.com/aws/thinkbox-krakatoa
- github.com/EatTheFuture/camera_shakify (code GPL-3, data CC0)
- npmjs.com/package/three.quarks
- help.maxon.net MoGraph effectors reference (7443.html)
- dehancer.com/features; blog.dehancer.com "Halation and its simulation in Dehancer"

### Workstream Q: Kinema learns (styles, effects, feedback), owner request 2026-11-25

**The owner's point:** the agents that drive Kinema can't learn past their training. Kinema itself
must learn a user's style or a specific effect and keep it as something it can replicate.

**Principle:** Kinema doesn't change any model's weights. It learns by writing **verified,
versioned artefacts** (skills, presets, style profiles and effect recipes) that later agents load.
This is the pattern in the research:
- **Voyager (2023):** an agent stores code it has verified in a skill library, indexed for
  retrieval, and builds complex skills out of simpler ones. A skill is committed only after a
  verification step confirms it works [S].
- **EvoSkill (2026):** analyses failures, proposes new or edited skill files, and keeps only edits
  that improve results on held-out tasks; the evolved skills transferred to other tasks [S].
- **SkillOpt (2026):** accepted edits become the skill; rejected edits are kept as negative
  feedback [S].

Kinema already has skill packs (`crates/kinema-taste`, loadable from any path), checks that
skills assert, reference analysis (`kin ref probe`, `kin ref motion`) and owner notes
(`kin requests`). Q connects these into a learning loop.

| # | Feature | What it does | Effort |
| --- | --- | --- | --- |
| Q1 | **Learned library** | A project scope (`.kinema/learned/`) and a user scope (`~/.kinema/learned/`). Holds skills, presets, style profiles, effect recipes and taste records. Every item records: provenance (which references, notes or renders it came from), version, the evaluation scores, status (candidate → verified → approved), and scope. Plain JSON, diffable, exportable (`kin learn export/import`) so users can share what Kinema learned. | M |
| Q2 | **Learn a style** (`kin learn style --from <videos/images> --name <name>`) | <ol><li>**Measure the references** with the existing probes plus new ones: palette and colour distribution, contrast and black level, saturation, grain, bloom energy, haze and depth cues, cut rate and shot-length distribution, camera speed and acceleration profiles, motion energy, transition types, type use, loudness and tempo.</li><li>**Write a style profile:** numbers with tolerated ranges.</li><li>**Write a skill:** rules in words, generated from the profile.</li><li>**Write a check, STYLE-DRIFT:** compares a render with the profile.</li><li>**Fit Kinema's own settings to the profile** (grade, finish, lens, camera presets, pacing) by *analysis by synthesis*: render a small test, measure, adjust, repeat, using a black-box optimiser (CMA-ES or Bayesian). This is the same idea as the published material-matching work (MATch, SIGGRAPH 2020), which optimises procedural parameters until a render matches a reference [S].</li><li>**Done when** the measurements are within tolerance and the owner approves a side-by-side.</li></ol> | L |
| Q3 | **Learn an effect** (`kin learn effect --from <clip> --frames a-b --name <name>`) | <ol><li>The agent (with its vision) describes the effect's layers.</li><li>It maps them to Kinema's building blocks: particles, glow, pyro, beams, deformers, copies.</li><li>It builds a parameterised recipe.</li><li>It optimises the recipe's parameters against measurements of the clip over time: colour, brightness envelope, expansion speed, density, motion.</li><li>It renders a side-by-side look test.</li><li>It saves the recipe with a skill (when to use it, its parameters, its limits) and its own checks.</li></ol>Recipes can be built from other recipes, as in Voyager. | L |
| Q4 | **Learn from feedback** | Every preview note, rating, approval or rejection is logged with what it was about. **Recurring corrections become candidate rule changes**: for example, three "too loud" notes on effects propose a lower default level. Each is proposed to the owner as a skill diff; rejected proposals are stored as negative examples, so they are not proposed again. **A/B picks** in `kin preview` ("which is better?") fit a per-user preference model over parameters (Bradley-Terry pairwise model), which shifts the defaults. | M |
| Q5 | **Learn from its own results** | After each project, the check findings, the owner's verdict and the parameters used are logged. An EvoSkill-style loop analyses failures and proposes skill edits, then validates them by re-running the checks on earlier projects. An edit is kept only if it improves results without breaking older ones. | M |
| Q6 | **Guardrails** | <ul><li>Nothing learned changes the global skills without the owner's approval.</li><li>A regression set (golden stills, determinism hashes) must still pass.</li><li>Every learned rule cites its evidence.</li><li>Conflicting rules are flagged, not silently merged.</li><li>Learning from someone else's video extracts **measurements and techniques only**: no frames, music or assets from a reference are copied into an output.</li><li>A user's learned items stay in that user's scope unless exported.</li></ul> | S-M |

#### Q7. Learn the whole style, not just the look (owner, 2026-11-25)

**The problem the owner named:** style learning usually captures only global numbers (contrast,
grade, camera speed, motion energy). It misses the **specific things in the video**: the motion
graphics, 3D graphics, 2.5D shots, kinetic type and signature effects. Or it learns them but never
puts them into the new video. Q7 makes a style a **kit**, made of three parts:
1. **The look:** Q2's global profile.
2. **The vocabulary:** every recurring element, rebuilt as a reusable Kinema recipe.
3. **The grammar:** when, how often and where each element appears.

A coverage check then makes sure the new video actually uses the vocabulary.

**Steps of `kin learn style` (extends Q2):**

1. **Shots.** Find the cuts (kin ref already does), then make a contact sheet per shot at its key
   frames.
2. **Element inventory.** For every shot, catalogue each element:

   | Kind | What is recorded |
   | --- | --- |
   | kinetic type | font class, 2D or extruded 3D, how it reveals (per letter, per word, mask, scale), how long it holds, how it exits |
   | motion graphics | shapes, lines, callouts, counters, charts, UI panels, maps, icons, and how they build |
   | 3D | what is shown, the material class (chrome, glass, clay, realistic), the lighting setup, the camera move |
   | 2.5D | photos cut into parallax layers, and the camera move across them |
   | particles and VFX | type, density, colour, the trigger |
   | transitions | kind, duration, whether motion carries across the cut |
   | overlays | light leaks, frames, grain, glitches |

   For each instance: timestamp, screen region and size, duration, and the beat it lands on.

   **How it is measured:**
   - The agent's own vision describes the elements from the contact sheets.
   - Tracked bounding boxes give each element's position, scale, rotation and opacity over time.
   - Those curves are fitted to Workstream O's keys and ease presets, so the **exact motion is
     measured, not guessed**. The method follows published sprite decomposition, which recovers
     each element's texture and per-frame transform from a raster video by optimisation [S: Suzuki
     et al. 2024], and motion vectorisation, which turns a motion-graphics video into an editable
     motion program [S: 2023].
   - 2.5D shots are detected from layer parallax and a depth estimate. The depth model needs a
     fitting licence: Depth Anything V2's code and its Small checkpoint are Apache-2.0, while the
     Base, Large and Giant checkpoints are CC-BY-NC-4.0 [S], so those are personal scope only.
3. **Signature elements.** Cluster the instances into recurring techniques ("extruded chrome word
   that slams in on the downbeat", "parallax photo with a slow push", "white line callout that draws
   on"). Record for each one:
   - how often it appears (per minute)
   - its typical duration and screen placement
   - what it pairs with in the audio
   - where it sits in the structure (opening, section breaks, emphasis, ending)
4. **Rebuild each signature element as a recipe** (Q3), taking *new* content: a new word, new
   objects, a new photo. If Kinema lacks a building block, the agent writes it as an extension
   (Workstream R). Verify each recipe side by side: its measured motion curves within tolerance of
   the reference instances.
5. **The style kit** = the profile + the recipe set + the grammar (usage rules: rates, spacing,
   combinations, and what never happens), saved as a skill pack in the learned library (Q1).
6. **Use it in the new video.** When a project names a style kit, the story and brief step
   (`kin story`, `kin brief`) writes an **element plan**: which beats get which signature elements,
   at the kit's rates, adapted to the new content. The build follows the plan.

**Checks:**
- **STYLE-COVERAGE:** every signature element appears at a rate inside the kit's range, and the
  check names any that are missing or overused. This is the exact failure the owner described.
- **STYLE-ELEMENT-MATCH:** each instance's measured motion and look match its recipe.
- **STYLE-COPY:** frames, text, logos, characters and assets from the reference must not appear
  in the output, checked with a perceptual hash and OCR against the reference. Kinema learns
  *techniques*, never content, and never a creator's own branding or signature intro.

**Look test:** learn a kit from one of the owner's reference videos (`docs/REFERENCE-V8.md`), make a
30-second piece on a different subject with it, and show the reference and the result side by
side, with the STYLE-COVERAGE table.

**Sources:**
- arxiv.org/html/2408.03923v1 (Suzuki et al., sprite decomposition from animated graphics video)
- arxiv.org/pdf/2309.14642 (motion vectorisation: video to SVG motion program)
- arxiv.org/html/2504.02361v2 (MG-Gen: layer decomposition then animation code per layer)

### Workstream R: agents extend Kinema themselves, owner request 2026-11-25

**Gap-audit items to build here (Workstream S):** S50 every feature ships with a skill, enforced by
`kin ext test`.

**The owner's point:** Kinema shouldn't be limited to what's built in. An agent that needs a
feature Kinema lacks (for example a Blender add-on's tool) should be able to recreate it *as part
of Kinema*. The professional model:
- Blender add-ons
- Houdini digital assets (a node network packaged with exposed parameters)
- Nuke gizmos
- After Effects scripts and expressions
- Cinema 4D Python generators

All give users stable extension points plus a way to package and share new tools. Kinema adds
what the others lack: **every extension must prove itself** with tests, determinism and a look
test before it is trusted.

| # | Feature | What it does | Effort |
| --- | --- | --- | --- |
| R1 | **Extension points** (a versioned API, `@kinema/ext` v1) | **Compose side (TypeScript):** materials and shaders, geometry generators, deformers, copy effects and fields, particle behaviours, finish passes, camera rigs, animators and curve modifiers, transitions, audio generators and processors. **Rust side:** checks and detectors and new CLI verbs, through a plugin protocol (JSON over stdin/stdout, or WASM). **Blender side:** operators run on the server through the bridge. **Data:** skill, preset and recipe packs. Each point has a typed contract, and each must be a pure function of time and seed. | L |
| R2 | **Package format** | A `kinema-ext.json` manifest holding: id, version, the API range it needs, licence, provenance (either "clean-room from <docs and papers>" or "ported from <repo> under <permissive licence>"), entry points, a parameter schema, a determinism statement and dependencies. The package ships with tests, a look test and a skill that teaches agents to use it. | M |
| R3 | **Tooling** | <ul><li>`kin ext new <kind> <name>`: scaffold.</li><li>`kin ext test`: unit tests, the same frame rendered twice must hash the same, a performance budget, a look-test render, and a licence scan (GPL headers, suspicious copied code).</li><li>`kin ext add/list/enable/disable/remove`.</li><li>Hot reload in `kin preview`.</li></ul> | M |
| R4 | **Recreate-a-feature workflow** (skill `recreate-feature`) | <ol><li>Write a spec of *what the tool does* from public docs, papers and demo videos. Never decompile, never copy closed or GPL code; permissive code may be ported with attribution.</li><li>Collect reference renders of the target behaviour.</li><li>Scaffold the extension.</li><li>Implement it.</li><li>Compare against the references with Q's measurements.</li><li>Write tests and a skill.</li><li>Register it as a candidate; it becomes verified when `kin ext test` passes, and trusted when the owner approves.</li></ol>The feature gets Kinema's own name. | M |
| R5 | **Safety** | <ul><li>Extensions declare their capabilities: by default no network, file access limited to the project and cache, no external programs.</li><li>Anything more needs the owner's approval.</li><li>Trust levels: candidate, verified, trusted.</li><li>Content hashes pin a trusted version.</li><li>Extensions can't patch the core; they only use the API.</li><li>The API is versioned, with deprecation notices.</li></ul> | M |
| R6 | **Sharing and promotion** | A local registry first, then shared registries (git repositories) for extensions and learned packs, permissive licences only. When several extensions need the same thing, it is promoted into the core. | M |

**Order for Q and R:** do R1-R3 early, right after Workstream A. New features (B onward) can then
be built as extensions on a stable API, which keeps the core small and proves the API on real work.
Then do Q1 and Q4 (the library and learning from feedback, which help immediately), then R4-R5,
Q2 with Q7 (a style is learned as a whole kit, never as the look alone), Q3, Q5, Q6 and R6.

**Sources:**
- arxiv.org/abs/2305.16291 (Voyager)
- arxiv.org/html/2603.02766 (EvoSkill) and its dev.to write-up
- kenhuangus.substack.com "self-evolving agent skills: SkillOpt"
- zenn.dev/layerx (survey of 2026 skill-optimisation preprints, all unreviewed)
- cdfg.mit.edu/assets/files/match.pdf (MATch)
- arxiv.org/pdf/2207.07684 (node graph optimisation with differentiable proxies)

### Workstream S: gap audit, the small details professionals rely on (owner request, 2026-11-25)

Every workstream A-R was read and compared with how professional studios work, category by
category. Each workstream now opens with a pointer to its S items, and the licences and numbers were
checked on 2026-11-25 where marked [S]. The items below were **missing or only implied**. Each says which workstream it joins,
and the master build order places it with that workstream.

Tags:
- **[V]** verified in Kinema's code during this audit
- **[K]** standard practice or published technique from background knowledge (verify the numbers
  and licences before relying on them)

#### S-1. Camera and light units (joins B, G, N1)

| # | Gap | Fix |
| --- | --- | --- |
| S1 | **No single physical camera across the three tiers.** A 35 mm lens must mean the same framing in the raster, path-traced and Blender tiers. | `PhysicalCamera`: sensor size (default 36 × 24 mm), focal length, f-stop, focus distance, shutter angle, ISO and exposure value. Converted to three.js field of view and to Blender's camera from one source. Shutter angle 180° by default, the same in every tier [K]. |
| S2 | **Lights have no physical units.** Mixed tiers then disagree on brightness. | Lights in lumens or lux, colour in **Kelvin** (blackbody), emissive surfaces in nits, and exposure in EV, following Frostbite's physically based light units (Lagarde and de Rousiers 2014) [K]. Bloom thresholds then mean the same thing in every shot. |
| S3 | **No exposure adaptation.** A flash or explosion should briefly over-expose, then the "eye" adapts. | Exposure keys plus an optional eye-adaptation curve with separate up and down speeds [K]. |
| S4 | **No white balance.** | A white-balance control in Kelvin in `finish`, applied before the grade [K]. |

#### S-2. Image quality details (joins B, G)

| # | Gap | Fix |
| --- | --- | --- |
| S5 | **Specular sparkle** on thin bright edges (ship panels, wet streets) that accumulation doesn't remove | Geometric specular anti-aliasing: roughness widened by normal variance (Kaplanyan et al. 2016, Tokuyoshi) [K]. |
| S6 | **Texture colour-space mistakes.** A normal or roughness map tagged sRGB silently looks wrong. | Check TEXTURE-COLORSPACE at load time: colour maps sRGB, data maps linear [K]. |
| S7 | **No texture compression or memory budget.** Large scenes run out of GPU memory, especially on the laptop's 8 GB. | KTX2 with Basis Universal (Apache-2.0 [S]; some bundled helpers are MIT, BSD-3 or zlib), mip chains, and a VRAM budget report per shot. |
| S8 | **Fireflies in the path tier** | Clamp indirect sample brightness, and add a FIREFLY count to the render report [K]. |
| S9 | **Real volumetric light in the raster tier.** B9's god rays are screen-space only and vanish when the light is off-screen. | Froxel volumetric fog lit by shadowed lights (Wronski 2014) [K], so shafts through smoke and city haze are real. |
| S10 | **Reflections in the raster tier.** Wet neon streets need them. | Screen-space reflections with a fallback to box-projected reflection probes, and planar reflections for flat water and floors [K]. |
| S11 | **Shadow quality** | Cascaded shadow maps with stable cascades, contact shadows, and soft shadows that widen with distance from the occluder (PCSS) [K]. |
| S12 | **Rendering may differ between machines.** The laptop and the server have different GPUs. | DETERMINISM extended across machines: hash the same frame on both, and document any allowed difference [K]. |

#### S-3. Assets and materials (joins C, L)

| # | Gap | Fix |
| --- | --- | --- |
| S13 | **No asset intake checks** | `kin asset check`: real-world scale in metres, pivot placement, flipped normals, non-manifold edges, missing UVs, texel density, and glTF validation (Khronos glTF-Validator, Apache-2.0 per its npm listing [S]). |
| S14 | **No PBR value checks.** Albedo that is too dark or too bright is a main cause of the "CG look". | Check PBR-RANGE: non-metal albedo no darker than 30-50 sRGB and no brighter than 240 sRGB (Adobe's PBR guide, from measured data [S]); Unreal's measured examples: charcoal 0.02 linear (about 39 sRGB), fresh snow 0.81 linear (about 232 sRGB) [S]. Warn under 50, fail under 30 or over 240. Metalness close to 0 or 1. |
| S15 | **No automatic levels of detail** | Mesh simplification with meshoptimizer (MIT [S]; its licence asks for attribution in the credits) for mid and far tiers. Texture mips per tier. |
| S16 | **City windows are flat.** | **Interior mapping:** fake rooms behind each window with parallax, per-room lights, curtains, and occasional silhouettes (van Dongen, Computer Graphics International 2008 [S]). SimCity (2013) improved it with all room textures in one atlas and rooms of varying depth [S]; do the same. The standard trick that makes city windows read as real. |
| S17 | **No wet-weather shading.** The city has rain, but surfaces don't get wet. | Wetness darkens albedo and lowers roughness. Puddles from height masks reflect the city, rain ripples ring on puddles, streaks run down glass, splashes appear on hard surfaces [K]. |
| S18 | **No damage states** | Intact, damaged and destroyed variants of assets, plus **persistent** scorch marks and debris after explosions, so damage carries over to the next shot (continuity). |
| S19 | **Neon signs are thin.** | Real tube geometry along letter outlines, a glow that lights the wall, flicker, a dead letter now and then, a buzz in the sound. Text from an invented-name list, so no real brand appears by accident. |

#### S-4. Type (joins the type work, `text3d.ts`)

| # | Gap | Fix |
| --- | --- | --- |
| S20 | **No complex-script shaping [V].** `tools/typeface.py` maps one character to one glyph with pair kerning only, so **Devanagari (Hindi, Sanskrit), Arabic, Tamil and ligatures cannot render correctly**. A devotional title like "ॐ नमः शिवाय" breaks. | Shape text with rustybuzz (MIT [S], a Rust port that tracks HarfBuzz; HarfBuzz itself is "Old MIT" [S]) before extrusion. Write glyph runs, not characters. Add a test with Devanagari conjuncts. |
| S21 | **No title-safe and action-safe areas** (and they change with 9:16 reframes) | Check SAFE-AREA: key action inside action-safe (93% of width and height) and text inside title-safe (90%), centred, per SMPTE ST 2046-1 [S]. Checked again for each delivery format (9:16 and 1:1 reframes). |
| S22 | **Fonts have no licence records** | Record each font's licence (OFL from Google Fonts is fine) in the project credits. |

#### S-5. Camera and shot craft (joins H, N, O)

| # | Gap | Fix |
| --- | --- | --- |
| S23 | **No check for the camera inside geometry or near-plane clipping** | Check CAMERA-CLIP: the camera's near plane cutting into an object, or the camera passing through a mesh. |
| S24 | **No z-fighting check.** This already happened: the coplanar fog plane and streets in the city. | Check Z-FIGHT: coplanar overlapping surfaces found from geometry, plus frame-to-frame flicker in static regions. |
| S25 | **Composition is not measured** | Measured composition: rule of thirds or centred symmetry, headroom and lead room in the direction of motion, horizon level, a clear subject (saliency) [K]. Reported per shot, using the existing shot-composition skill. |
| S26 | **Camera rigs beyond the drone** | Dolly, crane or jib, a Steadicam-like float, and handheld built from real shake data (P3), each with its real-world limits on speed and acceleration. |
| S27 | **Keys don't snap to the music** | Beat-grid snapping for keys and cuts (from `kin audio hear`), with intentional off-beat offsets allowed (O1). |

#### S-6. VFX details (joins E, P)

| # | Gap | Fix |
| --- | --- | --- |
| S28 | **No integration checklist.** An effect looks pasted on unless it lights its surroundings, casts and receives shadows, shakes the camera, kicks up dust where it touches, appears in reflections, and has its sound. | Skill `vfx-integration` plus a check VFX-INTEGRATION that each declared effect has a light, a camera response and a sound. |
| S29 | **No physics of space vs atmosphere** | Skill `space-physics`. In vacuum: no buoyancy (explosions stay spherical, smoke does not rise), debris keeps flying straight, no air drag. In atmosphere: the opposite [K]. The scene declares its medium. |
| S30 | **Sci-fi staples are missing** | <ul><li>engine exhaust with heat haze and shock diamonds</li><li>holograms (scanlines, fresnel edge, flicker, slight misregistration)</li><li>shields with hit ripples</li><li>warp or hyperspace jump streaks</li><li>muzzle flashes</li><li>tracers</li><li>impact sparks with velocity-stretched streaks</li><li>a cloaking shimmer</li></ul> |
| S31 | **Fire doesn't light its own smoke** | The pyro shader lights smoke from the fire's own emission (self-illumination) [K]. |

#### S-7. Worlds and space (joins K, M4)

| # | Gap | Fix |
| --- | --- | --- |
| S32 | **Space set pieces** | Planetary rings with shadows on the planet, asteroid fields, the Sun with corona and limb darkening, eclipses, a galaxy band, and volumetric nebulae (with P2). |
| S33 | **Night skies over cities** | Light pollution: the city's glow lit from below on the cloud base and in the haze colour, plus moonlight [K]. |
| S34 | **Weather variety** | Fog banks, snow, dust storms, lightning storms (with P12), wind that drives rain, smoke and cloth together, from one shared wind field. |

#### S-8. Sound (joins I)

| # | Gap | Fix |
| --- | --- | --- |
| S35 | **Music can't be edited to the picture.** This is the biggest audio gap. | A tempo map and bar grid for each score. Cut, loop or extend music at bar lines to fit the edit, with crossfades on the beat. Pick a clean ending (a tail or a stinger) instead of a fade. Line up music accents with big visual moments. |
| S36 | **No Foley** | Cloth rustle, footsteps and handling sounds, driven by figure motion (J, P23), once figures exist. |
| S37 | **No mix automation or stereo checks** | Level automation per bus over time, stereo width control, a mono-compatibility check (with N5), a headphone/binaural render option, and section-level loudness (short-term LUFS) so quiet passes don't vanish. |
| S38 | **No sound for graphics** | Small clicks, ticks and swishes tied automatically to motion-graphics events (type reveals, counters, callouts), drawn from the real-recording library (I1), quiet and varied. |

#### S-9. Editing and story (joins H, M6, N)

| # | Gap | Fix |
| --- | --- | --- |
| S39 | **Editing devices are not tools** | <ul><li>A match-cut finder: shots with matching shape, motion direction or colour around a cut.</li><li>Cut-on-action helpers.</li><li>J and L cuts (sound leads or trails the picture).</li><li>Smash cuts and hard silence.</li><li>Montage pacing.</li></ul> |
| S40 | **No hook or pacing check** | Check HOOK: a strong first 3-5 seconds, with motion energy and a clear subject [K: online video practice]. A pacing curve (shot length and energy over time) compared with references, flagging long flat stretches. |
| S41 | **No title and end-card design** | Opening title, section cards and an end card as designed templates (built on O and P19), plus a credits layout fed by `kin credits`. |

#### S-10. Safety, accessibility and delivery (joins N5, M3)

| # | Gap | Fix |
| --- | --- | --- |
| S42 | **No flash-safety check.** Beat flashes, strobes, lightning and glitches can trigger photosensitive seizures. | Check FLASH-SAFETY (WCAG 2.3.1 [S]): fail when anything flashes more than 3 times in any 1-second window above the thresholds. A general flash is a pair of opposing changes in relative luminance of 10% or more where the darker state is below 0.80 [S]. Flashes only count when their combined area exceeds the reference area: 341 × 256 px on a 1024 × 768 screen (about 10° of vision, about 11% of the frame) [S]. Take the red-flash threshold from the official W3C text before implementing. Fails the final QC; fixed by lowering contrast or spreading the flashes. |
| S43 | **No colour-blind check** | Simulate protanopia and deuteranopia on frames where colour carries meaning (charts, UI, signals) and flag lost contrast [K]. |
| S44 | **No captions** | Burned-in or sidecar captions, styled to the project's type rules (with N7 and N9). |
| S45 | **No project packaging** | `kin package`: collect the project, its assets, licences and pinned tool versions into one folder that re-renders identically later. |

#### S-11. Review and workflow (joins EP preview, L5, Q, R)

| # | Gap | Fix |
| --- | --- | --- |
| S46 | **No scopes in the preview.** Professionals grade by measurement, not just by eye. | Waveform, vectorscope, histogram and false-colour exposure overlays in `kin preview` (the boxed-note panel already exists [V], but there are no scopes). |
| S47 | **No A/B compare** | A wipe or split-screen compare against the reference board, the previous render version, or another tier (with N1). Renders are kept as numbered versions. |
| S48 | **No shot naming and versioning** | Sequence and shot IDs (SQ010_SH020), version numbers per shot, and a status per shot (with M6 approvals). |
| S49 | **No profiler for render cost** | Per-frame GPU time split by pass, the draw-call count, and peak memory, so slow or crashing shots can be fixed before a long render. Important on the laptop, which crashes under sustained load. |
| S50 | **Some features ship without a skill** | A rule for every workstream, enforced by `kin ext test` (R3): a feature is not done until it has a skill that says when and how to use it, with its look test. Agents can only use what a skill teaches them. |

**Most valuable first:** S20 (Devanagari type), S35 (music editing), S42 (flash safety), S16 and
S17 (city windows and wet streets), S1 and S2 (one camera and light units, needed for N1), S28
(effect integration), S46 and S47 (scopes and A/B compare), S14 (PBR ranges).

## 3. 3D assets: what an agent can make, and where to get the rest

Research summary (2026-11-25):

**How professionals make an asset:**
1. reference board
2. blockout
3. high-poly modelling (hard surface) or sculpting (organic)
4. retopology
5. UVs
6. bakes (normal, AO, curvature, thickness)
7. PBR texturing with smart materials, wear, grime and decals
8. LODs
9. look-dev turntable

A hero prop takes days; a film hero character takes weeks to months. Most of what reads as
"made by a person" is silhouette, proportion, storytelling wear and lighting.

**What an agent can do well in code:** terrain and environments, procedural city massing, set
dressing and scatter, materials, wear and grime from curvature and AO, VFX from free VDBs,
lighting, camera, and assembling and re-texturing free base models. LLM-written Blender scripts
alone produce generic, "game-like" shapes; quality comes from starting with a good base model,
then adding procedural detail, materials and lighting.

**What an agent should NOT make itself:**
- faces, hands and expressive characters
- ornate deity and temple sculpture at hero scale
- hero spaceship silhouettes

Start these from high-quality free bases.

**AI 3D generators:** draft-quality blockouts only.
- TripoSR: MIT, about 6 GB VRAM.
- TRELLIS: licence unclear for commercial use, needs 16-24 GB.
- Hunyuan3D: excludes the EU, UK and South Korea.
- Stable Fast 3D: free under $1M revenue.

Not a priority.

**Free sources (no money; the owner will download manually when a login or click is needed):**

| Source | Licence | Best for |
| --- | --- | --- |
| Poly Haven (polyhaven.com) | CC0 | HDRIs, 8k materials, some models: all tiers |
| ambientCG (ambientcg.com) | CC0 | PBR materials, sci-fi panels, decals |
| Fab / Megascans (fab.com, Epic login) | reported free from Nov 2026; check the Fab EULA first | photoscanned rock, ground, ruins: close-up quality |
| Sketchfab (owner's account; `kin assets search/pull --provider sketchfab`) | CC0 / CC-BY | hero bases when a good one exists (filter Downloadable, staff picks) |
| NASA 3D Resources | public domain (no logos) | real spacecraft (ISS, Hubble, Cassini) |
| Smithsonian 3D (3d.si.edu/cc0) | CC0 | scanned sculpture and artefacts (search South Asian pieces) |
| Blender Studio open films (studio.blender.org) | CC-BY | film-quality characters and sets (e.g. the Sprite rig) |
| JangaFX free VDBs | CC0 | fire and smoke (Aerial Explosion already on the server) |
| Kitbash3D free kits (from kitbash3d.com, not Cargo) | commercial OK per their help centre; check each | high-quality sci-fi and city kit parts |
| Quaternius, Kenney | CC0 | stylised background filler only |
| Mixamo | free to use in renders, no redistribution | character animation |

Gaps found: no free high-quality Hindu temple, gold deity or cyberpunk city pack. Search Sketchfab
and Smithsonian CC0 for "temple", "gopuram", "bronze deity", "Nataraja".

**First downloads to ask the owner for:**
1. Poly Haven: 3-5 HDRIs (studio, night city, dusk) and 15-20 materials (concrete, sheet metal,
   rust, asphalt, rock, gold).
2. ambientCG: 10 sci-fi panel and metal materials, plus decal sheets.
3. Megascans via Fab: 5-10 ground, rock and ruin scans, after the owner confirms the EULA.
4. NASA 3D: ISS and Hubble.
5. Blender Studio: the Sprite character rig (CC-BY).
6. Kitbash3D free kits, if their licence is confirmed for this use.

## 4. Sound (Workstream I)

What Kinema already has is in §1 (Audio): music cues with crossfades, effects levelled against the
music, ducking, de-harsh, fades and pan, plus checks. The owner still hears effects as out of
place, too loud and harsh, and music joins as harsh.

**What professionals use (ideas only):**
- Pro Tools, Nuendo, Reaper and Fairlight: bus-based mixing.
- iZotope RX: spectral repair, ambience match.
- iZotope Neutron: masking meter and Unmask, which cuts only the clashing band of the music, not
  the whole music.
- Ozone and FabFilter Pro-Q: match EQ, dynamic EQ.
- Krotos Weaponiser: each hit as attack, body, thump and tail layers.
- Sound Particles: distance, air absorption, Doppler.
- Wwise and FMOD: randomised containers, distance curves for volume and filters.
- Dolby Atmos: beds plus objects.
- Soundly: UCS metadata search.

**Craft rules with numbers:**
- **Distance:** level falls 6 dB per doubling of distance. A far sound gets more reverb send and
  less dry signal (the direct-to-reverberant ratio is the main distance cue), plus high-frequency
  loss: air absorbs highs first. Take exact values from the ISO 9613-1 table, which is not yet
  retrieved.
- **Doppler:** f' = f0 * 343 / (343 - vs). A 30 m/s pass gives about +1.6 semitones approaching
  and -1.5 receding; the pitch swing peaks on the pass-by frame.
- **Sync:** hits land on the contact frame; keep audio ahead of picture by under about 20 ms. Layers
  offset by more than about 40 ms split into two events.
- **Music:** prefer dynamic EQ that cuts only the masked band over full ducking. Keep the current
  6 dB / 3 dB duck as the fallback, with a fast attack and slower release so it doesn't pump.
- **Variation:** never the identical sample twice in a short window. Use pitch +/-, a random start
  and round-robin.
- **Contrast:** a drop or silence before big moments.
- **Delivery:** -14 LUFS integrated, -1 dBTP (YouTube community guidance).

**Tasks, in order** (all in `crates/kinema-audio`, with checks registered in `DETECTORS`):

| # | Task | Why | Effort |
| --- | --- | --- | --- |
| I1 | **Real-recording sample library with a licence manifest**: index `assets/library/sfx/` with licence, source, attribution and UCS-style category; `kin audio library` search by tags and measured features | the owner rated synthesised sound as AI-made; real recordings are the base of everything else | S-M |
| I2 | **Frame-accurate sync from the motion manifest**: hits on contact frames (camera cuts, `declareCuts`, object events), whooshes sized by on-screen speed | effects drift off the picture | S |
| I3 | **Masking analyser + dynamic unmask**: per band (e.g. 24 bands), compare effect and music loudness; where the effect is masked or clashing, cut only that band of the music, with attack and release. New check SFX-MASKED | the "harsh" and "out of place" complaint | M |
| I4 | **Per-object distance model** from 3D positions: inverse-distance gain, one-pole low-pass with cutoff falling with distance, reverb send growing with distance, pre-delay | sounds sit at the wrong distance and feel pasted on | M |
| I5 | **Doppler** for moving sources (resample by the formula, peak on the pass-by frame) | passing ships feel static | S-M |
| I6 | **Attack / body / tail layering**: split a hit into layers by time and frequency, each with its own envelope and filters; build hits from 3-5 layers | single samples sound thin | M |
| I7 | **Randomised containers**: round-robin, no-repeat window, pitch +/-, random start | repeats sound mechanical | S |
| I8 | **One shared room per scene**: convolution (free impulse responses, licence per file) or a feedback-delay network, sends set by distance | every sound has its own fake room | M |
| I9 | **Stem buses** (dialogue, music, effects, ambience) each with its own chain; render stems too | professional mixes are built on buses | S-M |
| I10 | **Match EQ** of each effect category to a reference sound (smoothed spectrum difference) | samples don't share a tonal character | S-M |
| I11 | **Contrast rule**: the cue sheet can mark a big moment; the mixer dips everything before it (check SFX-NO-CONTRAST) | big moments land flat | S |
| I12 | **Sub layer for impacts** (low-pass below about 100 Hz) | hits lack weight | S |
| I13 | **Ambience beds and room tone** per scene | silence between effects sounds dead | M |
| I14 | **Key-aware tonal effects** (pitch to the music key), only when the key is measured reliably | tonal effects clash with the score | M |

**Free sound sources** (the owner downloads manually; check each licence; never commit sound files):

| Source | Licence | Use |
| --- | --- | --- |
| Sonniss GDC bundles | commercial use OK, no attribution; **no redistribution, no AI training** | the owner's films only; never in the repo |
| Freesound (CC0 filter; CC-BY with attribution) | per file | everything; quality varies, judge the full file |
| Pixabay sounds, Mixkit | free commercial use, no attribution (check each item) | general effects |
| ZapSplat | free tier needs attribution | general effects |
| BOOM Library free Cinematic Series, Fifty Sounds risers, Flame Sound risers | royalty-free per vendor (check) | trailer hits, risers, whooshes |
| OpenAIR and Voxengo impulse responses | per file (CC) / free use, no redistribution | reverb rooms |
| **BBC Sound Effects** | personal and educational only: **do not use** | — |

For devotional sounds (temple bells, singing bowls, conch), no clearly licensed source was found.
The best option is for the owner to record their own, with the temple's permission where needed.

## 5. Ranked ideas from professional software (research 2026-11-25)

Top 20 overall, all clean-room:

| # | Idea | From | Workstream | Effort |
| --- | --- | --- | --- | --- |
| 1 | Temporal and spatial jittered accumulation with warm-up frames | Unreal movie render | B | S |
| 2 | Linear HDR accumulation, one tone map at the end | ACES / Resolve | B | S |
| 3 | Render passes and relighting (raw × filter) | Nuke / Redshift | B | S |
| 4 | Mesh bakes: AO, curvature, thickness | Substance | C | S-M |
| 5 | Edge wear and grime from curvature × AO × noise | Substance | C | S |
| 6 | Triplanar projection | Substance | C | S |
| 7 | Skin subsurface profile | MetaHuman | J | S-M |
| 8 | Bloom by convolution with a lens kernel | Unreal | B | M |
| 9 | Local exposure | Unreal | B | S-M |
| 10 | Light and shadow linking | Blender / Octane | G | S |
| 11 | AgX-style highlight roll-off | Blender | G | M |
| 12 | Grain, halation, lens distortion | Nuke | B | S |
| 13 | Node grading in linear with secondaries | Resolve | B | S-M |
| 14 | Importance-sampled many-light shadows | Unreal MegaLights | G | M-L |
| 15 | Hydraulic and thermal erosion terrain | Gaea | C | M |
| 16 | Flow-based vegetation placement and wind | SpeedTree / Gaea | C | S-M |
| 17 | Pyro with collision coupling | Houdini / EmberGen | E | M-L |
| 18 | Position-based cloth and rope | Houdini Vellum / CLO3D | F | M |
| 19 | Parameter wedging (content-addressed variants) | Houdini | tooling | S |
| 20 | Curl-noise particles and connected-dot networks | Trapcode / Plexus | D | S |

Open-source code that may be used, after reading the LICENSE:
- OpenEXR (BSD-3)
- OpenColorIO (BSD-3)
- MaterialX (Apache-2.0)
- OpenVDB 12+ (Apache-2.0; older versions MPL-2.0)
- pmndrs/postprocessing (Zlib, installed)
- three-gpu-pathtracer, three-mesh-bvh (MIT, installed)

OpenUSD's licence modifies Apache-2.0, so ask first.

## 6. When you finish a workstream

1. Run all tests (§0), clippy and the release build.
2. Render look-test stills to `Downloads/kinema-review/` with clear names.
3. Update `docs/HANDOFF-2026-11-25-engine.md` (append a dated section) with what landed, what was
   measured and what is unverified.
4. Commit with the footer in §0.
5. Tell the owner in plain words what changed and show the stills.
