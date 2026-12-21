# Kinema vs. the professional toolchain: what is missing, and why it matters

2026-12-21. Compared against the live repo on the P100 server (`~/kinema/repo`, `track/flagship-v8`:
19 crates, about 70 `kin` verbs, 60+ `compose/three` modules, about 109 craft checks) and against the
software film, VFX and motion studios use today. Earlier research (UPGRADE-PLAN section 5 "ranked
ideas", workstreams N and S) is not repeated here. This list is what is still missing.

## Bottom line

Kinema is already ahead of the professional tools in one way none of them have: it is built for
agents. It is headless and deterministic, every element is a typed document with content-addressed
caches, and about 109 craft checks catch problems a human supervisor would.

The professionals are still ahead on the foundations that make an image **film grade**, and on the
interchange that lets a tool join a real pipeline:

1. a scene-linear colour pipeline (OCIO/ACES) with multichannel EXR all the way through;
2. a production renderer (light groups, deep output, hair, heavy volumes);
3. a node compositor with roto, keying and tracking;
4. serious simulation (destruction, MPM, high-resolution sparse pyro, FFT oceans, hair dynamics);
5. character performance (face capture, grooming);
6. the standard file formats (USD, OTIO, MaterialX, Alembic, EXR, ProRes);
7. delivery formats (surround/Atmos mixes, DCP/IMF);
8. **direct manipulation**: a human can grab something and move it. Every DCC has this; Kinema does not.

## What professionals use, by stage

| Stage | Industry tools | Kinema today |
| --- | --- | --- |
| Story, boards, previs | Storyboard Pro, Unreal, Maya | `kin story`, `kin animatic`, `kin brief` |
| Production tracking, review | ShotGrid/Flow, ftrack, Frame.io, RV | preview notes (N box), content-addressed versions |
| Modelling, sculpting | Maya, Houdini, ZBrush, Blender | `kin model` (Blender bridge), booleans, greeble, hero ship, gen-AI meshes |
| Look-dev, textures | Substance Painter/Designer, Mari, MaterialX | surface masks (AO/curvature/edge wear), PBR fetch, decals, sculpture looks |
| Rigging, animation | Maya, MotionBuilder, Cascadeur | pro keyframes (O), figures, IK, crowds, video mocap (new) |
| Simulation | Houdini (Pyro, FLIP, Vellum, RBD, MPM), EmberGen | pyro/liquids via Blender Mantaflow, drape cloth, particles, VAT, VDB library |
| Environments | Gaea, SpeedTree, Houdini/Unreal PCG, Megascans, RealityScan | terrain + erosion + craters, Gerstner water, splats, city builder |
| Lighting, rendering | RenderMan, Arnold, Karma, V-Ray, Redshift, Octane | three.js raster tier, three-gpu-pathtracer tier, Blender Cycles bridge |
| Compositing | Nuke, After Effects, Fusion | `finish` compositor, `kin pass` relight/defocus/deflicker/matte, AOVs |
| Editorial, colour | Avid, Premiere, Resolve | cinema editorial, scopes, look-match, colour script |
| Sound | Pro Tools, Fairlight, Reaper, iZotope RX, Wwise | kinema-audio: spatial, FDN reverb, unmasking, SFX library, music fitting, stems |
| Delivery, QC | Resolve, Clipster, DCP-o-matic, Netflix Photon | `kin qc`, flash safety, loudness, platform versions, HDR master (N8) |
| Pipeline | OpenUSD, OCIO, OpenEXR, OTIO, Alembic, Deadline | own document model, content-addressed caches, `kin package` |

## The gaps, ranked by how much they block "film grade"

Each entry: what professionals have, what Kinema has, why it matters, and a rough effort.
S is days, M is about a week, L is weeks.

### Tier 1: foundations (without these it cannot be called film grade)

**1. Scene-linear colour management: OCIO 2.5 + ACES 2.0** (Resolve, Nuke, every renderer)
- Kinema: AgX/ACES-style tone curves inside `finish`; no OCIO (0 references in code), no defined
  working space, no input transforms for footage or HDRIs, no CDL/LUT exchange.
- Why: every pro tool agrees on what a pixel value means. Without it, renders, plates, HDRIs and
  grades drift between tiers. You cannot hand a shot to a colourist or bring in a camera plate and
  have it match. OCIO 2.5 now ships built-in ACES 2.0 configs.
- How: OpenColorIO is BSD-3. One working space (ACEScg), view transforms (ACES 2.0 + AgX), input
  transforms per asset, CDL/LUT export. A `COLOR-SPACE` check for untagged assets (S6 was the start).
- Effort: M.

**2. Multichannel float EXR through the whole pipeline**
- Kinema: 8-bit frames into the encoder; EXR only for Blender's depth pass and HDRI downloads.
- Why: compositing, grading and relighting all need float data and separate passes (beauty, diffuse,
  specular, emission, volume, IDs, depth, normals, motion vectors). It is the difference between
  "fix it in comp" and "re-render it".
- How: OpenEXR (BSD-3) writer for all three tiers; an AOV set per tier; Cryptomatte IDs everywhere.
- Effort: M.

**3. A production-grade render tier** (Karma/RenderMan/Arnold, or Cycles promoted to first class)
- Kinema: the path tier is three-gpu-pathtracer, a WebGL path tracer: no volumes, no hair curves,
  limited memory and displacement. Heavy shots already go to Cycles through the Blender bridge.
- Why: film frames need hair, heavy volumes (fire, clouds, nebulae), true displacement, motion-blurred
  deformation, light-path expression (LPE) light groups for relighting in comp, deep output for
  volumes, and out-of-core scenes.
- How: make the Blender/Cycles bridge a full tier rather than an escape hatch. Kinema scene → USD or
  direct bpy → Cycles with light groups, Cryptomatte, AOVs and EXR; it already renders on the P100s
  (OptiX) and could run on Kaggle T4s. Keep three.js for preview and graphics.
- Effort: L.

**4. Standard interchange: OpenUSD, OTIO, MaterialX, Alembic, ProRes/DNxHR**
- Kinema: GLB/glTF in, MP4/AV1 out, Alembic and VDB only through Blender, no USD, no OTIO, no
  ProRes/DNx (0 references).
- Why: pros will only use a tool that reads and writes their scenes, cuts and masters. USD also gives
  layers, references, variants and non-destructive overrides, which suit agents well (each agent owns
  a layer). OpenUSD 26.03 even has a Gaussian-splat schema now.
- How: OTIO (Apache-2.0) and MaterialX (Apache-2.0) are straightforward. OpenUSD's licence modifies
  Apache-2.0, so the plan says ask first. ProRes 4444 / DNxHR masters through ffmpeg.
- Effort: M (OTIO, MaterialX, ProRes); L (USD).

**5. Direct manipulation: human and agent working on the same shot**
- Kinema: headless by design; `kin preview` plays back and takes boxed notes; "studio" was deferred.
- Why: every DCC lets an artist grab an object, drag a camera, scrub a curve and see the result in
  under a second. Directors think by pointing. An agent-only tool tops out where words run out ("a
  bit more to the left, no, back"). Best-ever means the agent does the heavy work *and* a human can
  nudge anything, with every nudge written back into the document as a normal edit the agent can
  read, check and repeat.
- How: in `kin preview`, transform gizmos for objects, lights and cameras, a camera you can fly, a
  curve editor and a timeline, all writing the same typed edits `kin apply` makes. Then a virtual
  camera: a phone's AR tracking as a handheld camera.
- Effort: L.

### Tier 2: image-quality leaps (what makes audiences say "real")

**6. Physical sky, atmosphere and volumetric clouds** (Unreal sky atmosphere and volumetric clouds, Houdini, Vue)
- Kinema: sun position, planet atmosphere limb, screen-space god rays (S9); no physically based sky
  model, no cloud volumes you can fly through.
- Why: every exterior and every space-to-ground shot depends on it: aerial perspective, sunsets,
  flying through cloud layers, atmospheric entry.
- Effort: M.

**7. Simulation breadth and resolution** (Houdini Pyro/FLIP/Vellum/RBD/MPM, EmberGen)
- Kinema: Mantaflow through Blender, GPU pyro in compose, drape cloth, 2D shatter, VAT import.
- Missing:
  - 3D rigid-body **destruction** (fracture, constraints, debris);
  - **MPM** (snow, mud, sand, soft bodies);
  - high-resolution **sparse** pyro with up-res, so fire looks like fire;
  - **FFT ocean** (Tessendorf spectrum) with whitewater;
  - **hair and strand dynamics**;
  - sim **wedging** (variants) and caching on a farm.
- Why: action, spectacle and nature shots are built from these. Fire, the thing that looked fake in
  the Tandava, is the clearest example.
- Effort: L overall. Each piece is an M.

**8. Character performance** (MetaHuman, Faceware, ARKit capture, XGen/Ornatrix grooms)
- Kinema: body mocap from video (new), figures and rigs; no facial rig standard (FACS blendshapes, 0
  references), no face capture, hair is static curves.
- Why: any character close-up lives or dies on the face and the hair.
- Effort: L. Gated on licences (MetaHuman's licence, SMPL/MANO registration).

**9. Vegetation and rule-based scattering** (SpeedTree, Houdini/Unreal PCG, Gaea biomes)
- Kinema: terrain is excellent; no tree or plant generator, no biome scatter rules beyond MoGraph cloners.
- Why: almost every outdoor shot needs plants and natural layering of rocks, debris and grass.
- Effort: M.

**10. Real lenses, matchmove and plate integration** (3DEqualizer/SynthEyes, Nuke lens tools)
- Kinema: physical camera, focus pulls with breathing, grain and halation; no measured lens profiles
  (distortion ST-maps, anamorphic squeeze and bokeh, chromatic aberration per lens), no camera
  tracking of real footage (N10 is optional, not built).
- Why: putting CG into real footage is most of what VFX studios do, and measured lens character is
  what makes pure CG feel photographed.
- Effort: M (lenses), L (matchmove; COLMAP is BSD, Blender's tracker is GPL as a separate program).

### Tier 3: post-production, sound and delivery

**11. A node compositor with roto, keying and tracking** (Nuke, Fusion, After Effects)
- Kinema: `finish` is a fixed chain; `kin pass` does relight, defocus, deflicker and matte. No graph,
  no roto, paint, keyer or planar tracker (0 references).
- Why: comp is where shots get finished: hiding seams, integrating elements, fixing renders without
  re-rendering. ML roto (SAM-class models) now makes roto cheap.
- Effort: L.

**12. A colourist's grade** (Resolve)
- Kinema: node grading in linear is planned (section 5 #13), plus scopes, look-match and colour script.
- Still missing: power windows that track an object, qualifier keys, shot-to-shot matching across a
  whole edit, CDL/LUT export (follows from #1).
- Effort: M.

**13. Surround and Atmos mixing** (Pro Tools, Fairlight, Dolby Atmos Renderer)
- Kinema: stereo plus a 4-channel reverb network; surround appears only in loudness measurement.
- Missing: 5.1/7.1 and object-based (Atmos-style) panning and deliverables; dialogue editing.
- Why: cinema and streaming masters are surround. Placing sound where the ship actually is in 3D is
  a natural fit for Kinema's scene data.
- Effort: M.

**14. Automatic Foley from the scene**
- Kinema: an SFX library and levelling.
- Missing: footsteps, cloth, impacts and contacts generated from the motion manifest (foot contacts,
  collisions, cloth speed).
- Why: Foley is a whole department in film. Kinema already knows every contact frame.
- Effort: M.

**15. Delivery packages** (DCP-o-matic, Clipster, Netflix IMF)
- Kinema: MP4/AV1, platform reframes, HDR master planned (N8), `kin qc`.
- Missing: DCP for cinemas (JPEG 2000, XYZ), IMF for streamers, ProRes/DNx masters, caption files
  (S44), Harding-style flash test reports.
- Effort: M.

### Tier 4: production at scale

**16. Shot and asset tracking with frame-accurate review** (ShotGrid/Flow, ftrack, Frame.io, RV)
- Missing: per-shot status, versions, a reviewer drawing on a frame, notes that turn into requests.
- Why: real projects have hundreds of shots and several reviewers.
- Effort: M.

**17. A render and simulation farm scheduler** (Deadline, Tractor)
- Kinema: a render queue and `kin blender --remote`.
- Missing: one scheduler across the P100s, Kaggle T4s and the laptop, with retries, budgets and
  priorities.
- Effort: M.

**18. Large-scene performance** (Nanite-style virtual geometry, texture streaming, instancing at film scale)
- Why: film environments are billions of triangles. The current tiers cap out much sooner.
- Effort: L.

## What Kinema already matches or beats

- **Motion design:** typography, curves, MoGraph cloners, fields, effectors, procedural animators.
  This is Cinema 4D and After Effects territory, and Kinema is strong here.
- **Camera craft:** physical camera, focus pulls, recorded shake, screen-direction and camera-jerk checks.
- **Finishing look:** AgX, grain, halation, bloom, local exposure, white balance, look-match between tiers.
- **Audio intelligence:** unmasking, music fitting to picture, spatial Doppler, loudness and true-peak QC.
- **Checks:** about 109 automated craft checks. No professional tool has an automated supervisor like this.
- **Determinism and caching:** content-addressed frames, exact re-renders, cheap variants.

## Beyond the professionals (what would make it the best ever)

These are not gaps. Nothing on the market does them, and Kinema's design makes them possible:
1. **The agent as the whole crew.** A brief goes in; layout, animation, lighting, sound and checks
   come out; a human directs by pointing (gap #5).
2. **Checks as supervisors.** Every department's knowledge becomes a measurable check with a remedy,
   so quality does not depend on one person's eye.
3. **Physics-aware sound.** Foley, Doppler and surround placement come straight from the scene (#13, #14).
4. **Learning taste.** The owner's ratings become rules and skills (workstream Q) that carry into
   every future film.

## Suggested order

1. Colour management + EXR + ProRes (#1, #2, part of #4): the foundation everything else stands on.
2. Cycles as a full render tier with light groups and AOVs (#3).
3. Direct manipulation in `kin preview` (#5).
4. Sky, atmosphere and clouds (#6), then the high-resolution fire rebuild (part of #7).
5. OTIO + MaterialX, then USD after the licence question (#4).
6. Compositor graph with ML roto (#11), and surround sound + automatic Foley (#13, #14).
7. Then destruction/MPM/ocean/hair (#7), vegetation (#9), lenses/matchmove (#10), characters (#8),
   delivery (#15) and production tools (#16-18).

A space short is a good forcing function for 1-4 and 6: colour, the render tier, atmosphere and
clouds, fire and engine plumes, and surround sound for ship flybys.

## Native roadmap (owner decision 2026-12-21: build the features into Kinema, not bridges to other software)

The goal: every feature above implemented inside Kinema, agent-native, running on consumer hardware.
Blender, Nuke, OCIO-the-library and the rest are not dependencies. They are references for testing
that Kinema's own output matches.

### Design rules
1. **One native GPU core:** Rust on wgpu (`kinema-gpu` already uses wgpu 30), so it runs on Vulkan,
   Metal and DX12 (NVIDIA, AMD, Intel, Apple) and in the browser through WebGPU. Hardware ray tracing
   where the GPU has it; a compute-shader fallback where it doesn't (the P100s exercise that path).
2. **Consumer budget first:** the target is an 8 GB GPU laptop (RTX 4060 class, Apple M-series, RX 7600)
   with 16-32 GB RAM. Tiled and progressive rendering, out-of-core geometry and volumes, texture
   streaming. Every long job is chunked and resumable, so a crash or a thermal stop loses minutes,
   not hours. Previews stay interactive; film frames may take minutes each, and that is fine.
3. **Float film tier:** a new scene-linear float path alongside the existing 8-bit "strict" graphics tier.
4. **Same result on every machine** (S12): fixed-order reductions, Kinema's own RNG, golden-image tests
   with stated tolerances per vendor.
5. **Agent-native:** every feature is a typed document op with a check and a skill. The human editor's
   gizmos write exactly the same ops.
6. **Formats natively:** our own readers and writers for EXR, OCIO configs, OTIO, MaterialX and USD.
   These are formats, not programs. Clean-room from public specs and papers. Any outside code only
   under MIT/BSD/Apache/Zlib, as the project rules already say.
7. **Parity before retirement:** the Blender bridge stays as the test reference until each native
   feature matches it on test scenes. Only then does the native path become the default.

### New and extended crates

| Crate | Replaces | Contents |
| --- | --- | --- |
| `kinema-color` | OCIO + Resolve colour management | ACEScg working space, ACES 2.0 and AgX output transforms (published math), input transforms, CDL and 3D-LUT read/write, an OCIO config reader for interop |
| `kinema-gpu` film tier | (extends) | float framebuffers, an AOV model (beauty, diffuse, specular, emission, volume, IDs, depth, normals, motion vectors), Cryptomatte, a multilayer EXR writer (deep later) |
| `kinema-trace` (new) | Cycles / Karma / RenderMan | GPU BVH (SAH), MIS, light-tree many-light sampling, LPE light groups, PBR materials (MaterialX subset), physical camera, deformation motion blur, then sparse volumes, hair curves, displacement, its own denoiser |
| `kinema-sim` (new) | Houdini / EmberGen / Mantaflow | GPU sparse pyro with up-res, FLIP liquids + whitewater, MPM, XPBD cloth/hair/soft bodies, rigid bodies with Voronoi fracture, FFT ocean; caches and wedging |
| `kinema-world` (new, from `world.ts`) | Gaea / SpeedTree / PCG / Unreal sky | terrain (exists), physical sky and atmosphere, fly-through volumetric clouds, vegetation (space colonisation + L-systems), biome scatter rules |
| `kinema-comp` (new) | Nuke / Fusion | a GPU node graph, roto splines, keyer, point and planar trackers, lens distortion ST-maps, grain matching, ML mattes through a native wgpu inference path |
| `kinema-grade` | Resolve colour page | node grading in linear, tracked windows, qualifiers, shot matching (scopes exist) |
| `kinema-audio` | Pro Tools / Atmos | 5.1/7.1 and object panning from scene positions, ADM BWF export, automatic Foley from contact events |
| `kinema-interop` (new) | USD / OTIO / MaterialX / Alembic libraries | read/write USD (usda first, then usdc), OTIO, MaterialX, Alembic read |
| `kinema-deliver` (new) | DCP-o-matic / Clipster | DNxHR (public SMPTE VC-3 spec), DCP and IMF packaging; ProRes is Apple's codec, so check its licensing first |
| editor in `kin preview` | Maya/Blender viewport | gizmos, a flyable camera, curve editor and timeline writing doc ops; a phone as a virtual camera through WebXR |
| `kinema-farm` | Deadline | chunked jobs across your own machines (laptop, P100s, Kaggle) with retries, budgets and priorities |

### Phases (each ends with parity tests and a demo shot)
- **P0 Foundations (about 2-3 weeks):** `kinema-color`, the float film tier, AOVs + EXR writer, the chunked
  resumable job runner, cross-vendor determinism tests. Parity against official ACES/OCIO test images.
- **P1 Native renderer v1 (about 6-8 weeks):** `kinema-trace` surfaces first (BVH, materials, MIS, light
  tree, light groups, AOVs, motion blur, depth of field, denoiser), then volumes, then hair curves.
  Parity against Cycles on test scenes.
- **P2 Direct-manipulation editor (about 3-4 weeks, can run alongside P1).**
- **P3 Sky, atmosphere, clouds + sparse pyro v2 (about 4-6 weeks).**
- **P4 Interop: OTIO, MaterialX, USD subset (about 3-4 weeks).**
- **P5 Compositor graph, grade, surround sound + Foley (about 6 weeks).**
- **P6 Simulation breadth, vegetation, characters, delivery, farm, virtual geometry (ongoing).**

Estimates are working time, not calendar time, and assume the usual usage limits. A full production
renderer plus GPU solvers took Blender and SideFX years. Kinema can be faster by scoping each feature
to what films actually need and letting the checks catch regressions, but this is a months-long programme.

### Test hardware
- **RTX 4060 laptop:** the reference consumer device. Short, chunked runs only, per the laptop rule.
- **P100s through Vulkan:** long runs and the no-RT-cores fallback path.
- **CPU `kinema-raster`:** the strict reference tier.
- **Later:** an AMD or Apple machine for cross-vendor golden tests, if one is available.

## Sources (2026 facts)

- [OCIO 2.5 release: built-in ACES 2.0 configs](https://opencolorio.readthedocs.io/en/main/releases/ocio_2_5.html)
- [VFX Reference Platform](https://www.vfxplatform.com/)
- [ACES 2.0 released](https://acescentral.com/?p=5016)
- [OCIO TAC update, March 2026 (OpenUSD/MaterialX colour work)](https://tac.aswf.io/meetings/2026-03-18/OCIO_TAC_Update-March_026.pdf)
- [DaVinci Resolve 21 final release](https://www.newsshooter.com/2026/06/02/davinci-resolve-21-final-release/)
- [DaVinci Resolve 21 new features guide](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_21_New_Features_Guide.pdf?_v=1776322810000)
- [Houdini 21 sneak peek](https://www.cgchannel.com/2025/08/sneak-peek-houdini-21-see-300-features-listed-in-the-video/)
