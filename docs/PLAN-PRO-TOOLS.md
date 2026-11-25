# Plan: what Kinema takes from a professional 3D-edit stack (2026-11-25)

Status: **draft for the owner's approval.** Nothing below is built yet.

The owner loved a devotional 3D edit of Shiva whose creator listed Cinema 4D, EmberGen, CLO3D, Daz
Studio, OctaneRender and After Effects. All six are closed source. Owner's rule (2026-11-25): as
with Cinema 4D (`PLAN-MOTION-SYSTEMS.md`), Kinema takes **features**, rewritten for its own
purposes from public documentation, published papers and observed behaviour. None of their code,
UI, presets, assets or names go into Kinema. Code is reused only from open-source projects whose
licences fit Kinema's own (MIT, BSD, Apache-2.0, Zlib); GPL tools such as Blender run only as
separate programs.

## What each tool is in that edit

Each tool owns one layer of the picture:

| Tool | Its job in the edit |
| --- | --- |
| Cinema 4D | layout, copies and motion (already planned in `PLAN-MOTION-SYSTEMS.md`) |
| EmberGen | fire, smoke and incense: real-time volumetric fluids |
| CLO3D | cloth: sashes, scarves and garments draped and flowing in wind |
| Daz Studio | the figure: a posed human body |
| OctaneRender | the final render: spectral path tracing, which gives glowing gems and gold, soft light and a film camera response |
| After Effects | finishing: glow, colour grade, light wrap, speed ramps, beat-synced shake and flashes, motion blur |

## Exactly what Kinema takes

### From EmberGen → Kinema `pyro`
1. **Temperature drives colour only at shading time.** The simulation keeps fuel, smoke,
   temperature and velocity as separate values per voxel. The colour comes from a blackbody ramp
   when the volume is drawn, so fire reads as heat, not orange paint. Kinema's fireball already
   leans this way; it becomes the rule for every fire and ember.
2. **A real-time smoke and fire solver** in the renderer: Stam's "Stable Fluids" (1999) on 3D
   textures (the GPU Gems 3, chapter 30 method), around 64x128x64 voxels. This covers incense,
   torch fire and drifting smoke, and the live preview can play it.
3. **Force masks and colliders.** Wind and turbulence act per channel, and a moving object can push
   or absorb the smoke (a hand through incense).
4. **Hero volumes offline**, already working: Blender's simulator on the server, rendered through
   the bridge (the JangaFX CC0 pack is on the server for testing).

**Why it helps:** smoke and fire are the atmosphere of that kind of edit. Kinema's current fire is
a one-off shader with no simulation. **Improves:** volumes, light and depth.

### From CLO3D → Kinema `drape`
1. **Cloth that hangs, flows and flutters.** XPBD (Macklin et al. 2016) on a triangle mesh, with
   stretch and bend constraints, pins (where a sash is tied), gravity, damping, and wind with gusts
   that can change partway through a shot.
2. **Fabric presets as numbers:** silk, cotton, chiffon, heavy brocade and leather as tables of
   stiffness, bending, damping and weight, tuned against reference footage. No published numbers
   exist, so Kinema measures its own.
3. **Collision with the body** through simple capsule and sphere proxies at first. Full
   self-collision of layered cloth comes later; even the professional tools find it unstable.
4. Baked to a cache, so every frame is reproducible.

**Why it helps:** flowing cloth (sashes, scarves, banners, capes in wind) is a signature of that
kind of edit, and Kinema has no cloth at all. **Improves:** motion and the sense of life.

### From Daz Studio → Kinema `figure`
1. **A posable human figure pipeline**: a CC0 body generated with MakeHuman's Blender plugin
   (MPFB2, a GPL tool run separately; its generated bodies are reported CC0, to confirm), a
   skeleton, poses, motion-capture retargeting from BVH, and hair as cards.
2. **Kept out of the repo:** Daz figures and textures (their licence allows rendering them into
   videos, but not shipping or exporting the meshes), Mixamo clips, and SMPL bodies (research-only
   licence).

**Why it helps:** the figure is the subject of that edit, and Kinema has none. **Improves:** the
subject itself.

**Honest effort:** a convincing figure takes weeks. Kinema starts with silhouettes, stylised or
statue-like figures, and figures in shadow and smoke, which also suits a devotional framing, while
the pipeline matures.

### From OctaneRender → Kinema's path-traced tier
1. **Spectral dispersion:** sampling by wavelength, so glass, gems and crystal split light into
   colour fringes, following pbrt-v4's published spectral approach (clean room). Gold, jewels and
   ornaments are central to that look.
2. **Light linking:** per-light include and exclude lists, so a rim light touches the figure but not
   the smoke behind it.
3. **Film response:** selectable tone curves (ACES today, plus AgX-style filmic, after a licence
   check) and camera imperfections: halation, lens breathing, gentle vignetting.
4. **Denoising:** the trained AI denoiser is not copied. Kinema uses its edge-aware denoise pass and
   temporal accumulation, plus Open Image Denoise (Apache-2.0) on the server.

**Why it helps:** the Octane look is soft, physically correct light with jewel-like highlights.
**Improves:** materials, light and the whole image's finish.

### From After Effects → Kinema `finish` (a layer compositor after the render)
1. **A glow stack:** a mip-chain bloom in linear light with inverse-square falloff (the idea behind
   the popular Deep Glow plugin), using pmndrs/postprocessing (Zlib, already approved) where it
   fits. This is the divine glow.
2. **Light wrap:** the background's light bleeds over the edges of the figure, so it sits in the
   scene instead of looking pasted on.
3. **A colour grade with LUTs** through OpenColorIO (BSD-3; code can be used), and the classic
   blue-and-orange devotional grade as a preset.
4. **Speed ramps:** time remapping with eased speed curves, for slow motion on the beat. Kinema's
   timeline-as-code makes this exact.
5. **Beat-synced shake and flashes** driven by the music's onsets, which Kinema's audio analysis
   already measures.
6. **True vector motion blur:** Kinema knows every pixel's real 3D motion, so it can blur exactly,
   better than plugins that guess motion from neighbouring frames.
7. **Optical flares and god rays** from the scene's real light positions.

**Why it helps:** most of an edit's polish happens in finishing; Kinema has a grade and bloom but
no compositor. **Improves:** glow, rhythm, cohesion and motion.

## Build order (cheapest visible win first)

| Step | What | Effort |
| --- | --- | --- |
| 1 | `finish`: glow stack, light wrap, LUT grade, speed ramps, beat-synced shake and flashes, god rays | M |
| 2 | blackbody shading on every fire and ember | S |
| 3 | vector motion blur | M |
| 4 | `pyro`: real-time smoke and fire solver | M |
| 5 | `drape`: sashes, scarves and banners in wind | M |
| 6 | spectral dispersion and light linking in the path-traced tier | M |
| 7 | `figure`: CC0 bodies, poses and mocap, after licence checks | L |

Together with `PLAN-MOTION-SYSTEMS.md` (copies, effects, fields, deformers, studio look, SDF,
inflate, fracture) and `PLAN-ASSET-QUALITY.md` (tiers, set dressing, greebles, decals, effect
stacks), this covers every layer of the professional stack.

## To verify before building (from the research)

- Licences: Mantaflow, GarmentCode, Mitsuba 3, pbrt-v4 (sources conflict), the AgX configuration,
  the MPFB CC0 claim, and the CMU motion-capture terms.
- Mixamo's live terms.
- Every fabric preset (tuned by Kinema, none published).
- The devotional look's numbers are design judgement, not sourced, and are tuned by eye:
  - god rays at 0.2-0.4 of the key light
  - slow motion at 0.25x for 0.5-1 s on the beat
  - shake of 1-3 px on downbeats

## Sources (snippets from the research)

- EmberGen docs: docs.jangafx.com/embergen; CG Channel, EmberGen 2.0 coverage (Jan 2025)
- Stam, Stable Fluids (SIGGRAPH 1999); GPU Gems 3, chapter 30 (NVIDIA)
- XPBD: matthias-research.github.io/pages/publications/XPBD.pdf
- Marvelous Designer user spotlight on the short film "Mirage" (scarf in wind)
- Daz licences: daz3d.com/interactive-license-info, daz3d.com/eula
- MakeHuman licence: static.makehumancommunity.org/about/license.html
- SMPL-X model licence: smpl-x.is.tue.mpg.de/modellicense.html
- Octane: docs.otoy.com (Spectral AI Denoiser, light linking)
- pbrt-v4: github.com/mmp/pbrt-v4
- Deep Glow technique: toolfarm.com tutorial; After Effects time remapping: helpx.adobe.com
- OpenColorIO licence: opencolorio.readthedocs.io; pmndrs/postprocessing (Zlib)
