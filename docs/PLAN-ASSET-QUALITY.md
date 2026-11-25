# Plan: studio-grade assets and small detail (2026-11-25)

Status: **draft for the owner's approval.** Built so far: the asset lineup only.

The owner's note: AI-made 3D looks "bare bones, like a Roblox city". v7's attack scene lacked small
details on the ships, the beam and the VFX, and the procedural city lacked street lamps, signs and
rooftop clutter. This plan says how studios get their quality and how Kinema can get there with an
agent doing the work.

## 1. What Kinema has today (seen, not guessed)

`Downloads/kinema-review/asset-lineup.png` (examples/asset-lineup, one frame per asset):

| Asset | Licence | Verdict |
| --- | --- | --- |
| 11 Quaternius "Ultimate Spaceships" (v7's fleet, the mothership was "Pancake") | CC0 | clean but low-poly and stylised: flat paint, few panels, no greebles, no running lights, no decals. Fine as a distant swarm; reads as a game asset in close-up. |
| Sketchfab "Spaceship EAV 2 Crab" (pulled this morning) | CC BY 4.0 | 75k triangles with worn PBR paint: much closer to film quality, but an industrial pod, not a warship |
| NASA Blue Marble 21600 px | public domain | holds up in close-up (coastlines, terrain relief); needs a 16384 px GPU copy (WebGL's limit; Kinema should do that automatically) |
| Cloud layer 2048 px | public domain | too soft in close-up: needs 8k+ |
| Moon 4k, star map 4k, 2 studio HDRIs | public domain / CC0 | good for what they are |

## 2. How studios actually do it (research summary, sources in section 6)

1. **Asset tiers.** Hero assets (close-ups) are built at full quality with 4K-8K maps; background
   assets are derived from them by decimation, baking and instancing.
2. **Kitbashing and greebling.** Big ships and cities are assembled from libraries of parts, then
   covered with recursive small detail at decreasing scales. Rogue One's Star Destroyers were built
   from a library of more than 300 scanned model-kit parts.
3. **Trim sheets and decals.** Panel lines, warning stripes, numbers and grime are layered on top of
   the base material. Most of a ship's "detail" is in this layer, not in the geometry.
4. **PBR texturing with variation.** Roughness variation, edge wear driven by curvature, dirt in
   crevices. Uniform materials are the main tell of cheap CG.
5. **Scanned materials.** Megascans and Poly Haven give real-world surfaces.
6. **Set dressing and density.** A city reads as real through street lamps, traffic, signs, cables,
   rooftop units, water tanks, antennas and aircraft warning lights. Those lights follow a real
   rule: red, about 30 flashes a minute (FAA L-864). Buildings need varied silhouettes and setbacks.
7. **A ship reads as huge** through detail that grades from large plates to tiny parts, tiny running
   lights, and haze on distant parts.
8. **Effects are stacked elements, never one effect.**
   - Beam: a hot core, a coloured glow, flares at the emitter and impact, sparks, light spilled
     on nearby surfaces, heat distortion.
   - Explosion: fireball, smoke, debris, trails.
   - Planet: stacked cloud shells, an atmosphere rim, city lights masked by clouds, the terminator.
9. **Light gives detail.** Every light has a source: windows, neon, holograms. Haze is layered.

How people online get such high-quality assets: mostly **paid kits** (Kitbash3D, TurboSquid and
CGTrader), **scanned libraries** (Megascans, reported free again from Nov 2026, EULA to verify),
**skilled modelling and texturing**, and above all **lighting and rendering** (path tracing, haze,
bloom). Free CC0/CC-BY sources get close for environments and materials, but rarely for hero
sci-fi ships.

## 3. Where AI generation fits (honestly)

Local 3D generators are good for **props and greeble parts**, not hero ships. Their meshes need
cleanup (retopology and UVs) before a close-up.
- TRELLIS.2 needs 24 GB of VRAM, so it is too big for the P100s and the laptop.
- Hunyuan3D 2.1 needs about 10 GB for shape and 29 GB with texturing, and its licence excludes the
  EU, UK and South Korea.
- TripoSR (MIT) runs anywhere but is draft quality.
- Stable Fast 3D / SPAR3D are free under $1M annual revenue.
- Pascal (P100) support is unverified for all of them.

So Kinema's agent gets quality not by sculpting from scratch but the way studios do: **source good
parts, assemble them, add procedural detail, dress the set, light it properly, and check the
result**.

## 4. The pipeline Kinema should get (in order)

| Step | What | Effort | Payoff |
| --- | --- | --- | --- |
| 1 | **Asset tiers and budgets**: hero, mid, background, each with triangle, texture and instance limits by camera distance; GPU-size textures made automatically (the 21600 px case) | S | removes blurry and black assets |
| 2 | **Library ingest**: CC0 sets (Poly Haven models, textures and HDRIs, ambientCG materials and decals, NASA 3D, Smithsonian) into a tagged local library with licence records; Megascans once its EULA is confirmed | M | real materials everywhere |
| 3 | **Greeble generator**: recursive surface detail (panels, pipes, vents, antennas, lights) at graded scales on any mesh, run in Blender on the server or natively in compose | M-L | ships and megastructures read as huge |
| 4 | **Decal and trim system**: panel lines, warning stripes, numbers, grime, projected onto models | M | the detail layer studios rely on |
| 5 | **Kitbash verb**: assemble a ship or building from parts on a silhouette with snapping, mirroring, scale grading and a seed | L | hero-class ships from parts |
| 6 | **Set dressing for the city**: street lamps on a spacing rule, signs and holograms, cables between roofs, rooftop units and water tanks, aircraft warning lights (FAA flash), traffic, varied tower silhouettes with setbacks, and real tower models near the camera | M | fixes "Roblox city" directly |
| 7 | **Effect recipes as stacks**: beam (core, glow, flares, sparks, light spill, distortion), explosion (Blender VDB volumes plus debris and trails), planet (8k clouds, atmosphere scattering, night lights, ocean glint, terminator) | L | fixes v7's thin attack scene |
| 8 | **Quality checks**: a turntable and lineup render per asset (built today), DETAIL-DENSITY (high-frequency detail and light points per screen tile against reference frames the owner approves), TEXTURE-RES (texels per screen pixel), LIGHT-SOURCE (every bright area has an emitter) | M | the agent can see bare-bones before the owner does |
| 9 | **AI props** on the server, optional, for background props only | M | filler variety |

**Still needs a human or money:**
- Hero ships at film quality: either a paid kit (Kitbash3D's free kits first, then paid ones if the
  owner wants), or the best CC-BY models from Sketchfab, upgraded with greebles and decals.
- Taste calls on the final look.
- A licence check before anything AI-generated is sold.

## 5. Decisions for the owner

1. Start with steps 1, 6 and 7 (tiers, city set dressing, effect stacks: the biggest visible
   fixes), then 3 and 4 (greebles and decals)?
2. Buying assets: stay free (CC0/CC-BY only), or allow a paid kit for hero ships later?
3. Megascans: worth signing in to Fab to verify the new free licence?

## 6. Sources (from the research, snippets only)

- Avatar asset package: beforesandafters.com, 2023-03-31 (ILM, Avatar: The Way of Water)
- Rogue One digital kitbashing: popsci.com, "visual effects death star rogue one"
- Trim sheets: polycount.com tagged trim-sheet
- Texel density: help.poliigon.com technical FAQ
- Aircraft warning lights: FAA AC 70/7460-1M; eCFR 47 CFR Part 17
- Blade Runner 2049 haze: awn.com, Framestore creative journey
- Planet clouds: graphics.pixar.com/library/PlanetAndClouds
- Explosions as layers: sidefx.com/docs/houdini/pyro/explode.html
- Licences: polyhaven.com/license; docs.ambientcg.com/license; 3d.si.edu/cc0;
  science.nasa.gov/3d-resources; blenderkit.com/docs/licenses; help.kitbash3d.com; cgchannel.com
  (Megascans free again, Nov 2026)
- AI 3D: huggingface.co/microsoft/TRELLIS.2-4B; Hunyuan3D-2.1 README; Stability community licence
