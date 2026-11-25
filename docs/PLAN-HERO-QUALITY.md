# Plan: hero quality (ships in close-up, figures, sculpture, simulations), 2026-11-25

Status: **research done, nothing built.** This is Workstream L of `docs/UPGRADE-PLAN.md`.

The owner asked how to stop four areas from looking weaker than the rest of the film:
- hero ships in close-up
- people and faces
- ornate (devotional) sculpture
- new simulations: cloth, inflate, fracture, pyro and beams

This plan says what professionals do and how Kinema does the same with **free tools only**.

Every claim is tagged:
- **[S]** the research found a source (URL in §7)
- **[P]** standard practice or our own judgement, with no source; tune these by eye and by the checks

All rules in `UPGRADE-PLAN.md` §0 still apply:
- no v8
- no pushing
- licences: code only MIT/BSD/Apache/Zlib/CC0; GPL tools only as separate programs
- ask before downloads, installs and new dependencies

## 0. The one idea behind all four

Studios don't get quality from one perfect model or simulation. They get it from:
1. **Layers of detail at decreasing scales.**
2. **Shots designed around what holds up.**
3. **Reference images in every review.**

Kinema already has the third idea in its checks. L1-L4 add the first two, and L5 adds the review loop.

---

## L1. Hero ships that hold up in close-up

### What studios do
- **Scale comes from detail at decreasing scales.** ILM covered ship hulls in kit parts, then smaller parts on those, then smaller again. Viewers judge size from fine detail, which matters most in space, where nothing else gives scale. [S]
- **Small human-scale cues:** portholes, hatches and fine lines. On the physical models, fibre-optic light in the portholes sold the scale. [S]
- **A kit library applied everywhere.** For Rogue One, ILM built a digital library of over 300 scanned kit parts. Parts are placed in mirrored left/right pairs so the design stays symmetrical. [S]
- **The surface varies.** On the physical models, foil was dulled and scuffed so highlights spread and the sheen varied. In CG this becomes:
  - edge wear driven by curvature
  - dirt in crevices driven by ambient occlusion
  - per-panel tone and roughness variation
  - decals, used sparingly [S]
- **Separate light passes:** key/fill, running lights, cockpit and engines, each graded on its own. [S]
- **Shot design:**
  - Model shots were filmed with deep focus (f/16 to f/22 on The Mandalorian's miniatures).
  - The CG camera was limited to what a real motion-control rig could do.
  - Foreground and background motion were unrelated.
  - Miniatures were lit hard, some surfaces 3 stops over. [S]

### What Kinema builds
Run in Blender on the server (a separate program; the scripts are Kinema's own). Output a GLB with baked textures for the raster and path tiers, or render the hero shot in Blender directly.

| # | Feature | Detail | Effort |
| --- | --- | --- | --- |
| L1.1 | **`tools/blender/hero_ship.py`: panelling** | Split the hull into panels by face groups, then inset and extrude each by a small seeded amount. Bevel the panel edges (small fixed width) with a weighted-normal modifier so the highlights catch [P]. | M |
| L1.2 | **Greebles at three scales** | Boxes, pipes, vents, antennas and hatches placed on panels in mirrored pairs. Each level is about 1/4 the size of the previous one [P: tune]. Density rises towards edges and engine areas. **Do not copy** panzi/SpaceshipGenerator (MIT): it only shows the idea, so write Kinema's own. | M |
| L1.3 | **Baked masks and a wear material** | Bake curvature and AO maps. Use them to drive edge wear (paint chipped to metal), crevice dirt, per-panel tone (±5-10% value) and roughness breakup [P]. Bake the masks rather than computing them live: live bevel and AO nodes cannot tell convex from concave edges and break on bevelled geometry [S]. | M |
| L1.4 | **Decals and trim** | No CC0 sci-fi decal pack was found, so Kinema generates its own decal atlas in code: panel lines, warning stripes, hull numbers in Kinema's fonts, vents, scorch marks. Project them onto the hull from the seed and keep them sparse [P]. | M |
| L1.5 | **Running and scale lights** | Red on the left, green on the right, white at the tail [S, aviation rule]. Anti-collision strobes at 40-100 flashes per minute [S]. Rows of tiny emissive portholes and hangar lights act as human-scale cues. These lights go in their own pass. | S |
| L1.6 | **Texel density and UDIMs** | Large hulls need several texture tiles (UDIMs), because one 4K or 8K map is too thin in close-up. Uneven texel density is the top cause of a patchy look [S]. Target and check: at most 1 screen pixel per texel in the hero shot (Workstream C's TEXTURE-RES check). | S |
| L1.7 | **Look test** | `examples/hero-ship-lab/`: turntable plus three shots (wide, mid, close-up of the hull) from both Quaternius and Sketchfab base models, before and after. Save stills to `Downloads/kinema-review/`. | S |
| L1.8 | **Skill `hero-ship-shots`** | Slow and heavy camera on 1-2 axes. Deep focus, no shallow-focus blur on the ship. Hard key, cool fill, rim light, haze between ship parts. Foreground and background moving independently. Scale lights always visible. | S |

Optional tools the owner can install (free, under the licence rules): Material Maker (MIT, procedural materials) and ArmorPaint (zlib source; build it yourself for free) for hand painting.

**What still needs a person:** the ship's silhouette and design, which base model to start from, and judging whether the scale reads. The owner picks the base models, and Claude reviews them before v8.

---

## L2. Ornate and devotional sculpture: start from real scans

### The key finding
Museums publish CC0 3D scans of real Hindu sculpture, so the agent doesn't need to sculpt deities. [S]
- **Minneapolis Institute of Art (Mia), on Sketchfab, CC0:**
  - **Shiva** (late 10th century, red sandstone, 64k triangles, confirmed CC0)
  - Uma-Maheshvara, Somaskanda and Ganesha (CC0 according to search results; check each page)
- The Cleveland Museum of Art and the Met (100+ models released in February 2026, mostly CC0) have CC0 collections. Look through their South Asian sections.
- **Avoid until checked:** Smithsonian Asian art ("Usage Conditions Apply") and Scan the World (the licence varies per object; many are non-commercial).

**Owner manual download (approved category, but ask first):** the Mia models above. Kinema's Sketchfab provider can do it once the owner approves each model. Record each licence in the asset library.

### What Kinema builds
| # | Feature | Detail | Effort |
| --- | --- | --- | --- |
| L2.1 | **`kin asset scan-prep`** (Blender on the server) | 1. Clean the mesh (holes, floaters). 2. Make tiers: hero (full), mid (25%) and far (5%). 3. Bake detail from the full mesh into normal and displacement maps for the lower tiers. 4. Bake curvature and cavity maps. [P] | M |
| L2.2 | **Sculpture materials** | Sandstone, granite, bronze with green patina in crevices, polished gold with worn high points, marble with subsurface glow. All driven by the cavity and curvature masks: dark dirt in recesses, polish on raised areas. Tune by eye against museum photographs. [P] | M |
| L2.3 | **Light for relief** | A low raking key (15-30° above the surface), a warm rim from behind, haze or incense smoke between the camera and the statue, and god rays. Carving needs a low light angle to show [P]. Use with Workstream B (glow, light wrap) and the volumes in E. | S |
| L2.4 | **Repair and set dressing** | Old scans have chips and missing hands. Either treat that as part of the look (devotional ruins) or hide it in light and smoke. Mirror-fill only where a missing part is symmetrical. Use temple context from the world-building work (K): stone floor, pillars, oil lamps with real flame light, flower garlands as simple instanced props. | M |
| L2.5 | **Photogrammetry route** | Owner photographs → COLMAP (BSD) or Meshroom (MPL-2.0) on the server → scan-prep. 50-150 overlapping photos in even, overcast light [P]. Lets the owner scan real temple pieces, a family murti or carvings. | M |
| L2.6 | **Procedural ornament (later)** | Border and filigree patterns as height maps that Kinema generates (repeat, radial, scroll), applied as displacement to pillars, frames and halos (prabhavali). Good for backgrounds; the hero deity stays a real scan. | M |

**Respect rule (skill `devotional-imagery`):** keep deities upright and intact, never shattered or fractured as an effect. Never parody. Composition is centred and symmetrical, and the camera moves slowly and reverently. **[P] The owner confirms these rules.**

---

## L3. People and faces: what to do, and what to avoid

### How low-budget productions avoid uncanny faces [P, no source found]
- Use statues or idol-like figures, not realistic humans, for the subject. The scans in L2 cover this.
- Faces in silhouette, backlight, smoke or distance. No lip sync, no close-up eye contact.
- Slow motion and stillness. Realistic human movement is where cheap CG fails first.

### What Kinema builds
| # | Feature | Detail | Effort |
| --- | --- | --- | --- |
| L3.1 | **Base body** | MPFB2 (a GPL Blender add-on, run as a separate program; its assets are CC0 [S]; **confirm that exported bodies are CC0**) or Blender Studio's Human Base Meshes (reported CC0 [S]; **confirm the licence text in the bundle**). | M |
| L3.2 | **Skin in Cycles** | The Random Walk (Skin) subsurface method in Blender 5.2, anisotropy about 0.8 [S]. Roughness variation and pore normal detail [P]. It needs closed meshes. | S |
| L3.3 | **Hair** | Blender curves rendered as 3D curves for close-ups, ribbons at distance [S]. The Huang hair model renders too dark (bug report) [S], so use Chiang. | S-M |
| L3.4 | **Motion** | <ul><li>CMU mocap as BVH from cgspeed (free for research and commercial use [S]; **check CMU's own terms first**).</li><li>Recorded performances: FreeMoCap (AGPL, run as a separate program, likely needs several cameras [S]). The owner can act out the moves.</li><li>Retarget in Blender.</li><li>**Not allowed:** SMPL-based tools (GVHMR, WHAM), Bandai Namco data (non-commercial) and Daz/Mixamo assets.</li></ul> | M-L |
| L3.5 | **"Living statue" treatment** | A figure that is stone, bronze or gold, with an inner glow, light wrap and smoke. It reuses L2's materials and avoids skin and eyes entirely, which suits a devotional edit. Use it for the first figures. | S |
| L3.6 | **Gate** | No realistic face in close-up ships until a turntable passes the owner's review. Until then, figures appear only as statues or silhouettes. | — |

---

## L4. Simulations that don't look stiff, floaty or "CG"

### Cloth (`drape`, Workstream F)
- **Use substeps rather than iterations.** Many small substeps with one iteration each beat one big step with many iterations [S]. Start at 5 or more substeps per frame for clothing [S]. Raise iterations first only for stretch problems. Use at least as many iterations as the cloth is wide in edges [S].
- **Starting points from Blender's built-in cloth presets** [S]. Blender's units are not XPBD compliance, so match Kinema's presets to these by behaviour in a side-by-side drop test, not by copying numbers.

  | Preset | Mass | Tension/compression/shear | Bending | Damping | Air damping |
  | --- | --- | --- | --- | --- | --- |
  | Silk | 0.15 | 5 | 0.05 | 0 | 1 |
  | Cotton | 0.30 | 15 | 0.5 | 5 | 1 |
  | Denim | 1.0 | 40 | 10 | 25 | 1 |
  | Leather | 0.4 | 80 | 150 | 25 | 1 |
  | Rubber | 3 | 15 | 25 | 25 | 1 |

- **Floaty cloth comes from:**
  - mass or bending that is too low
  - too few substeps
  - too much air damping
  - the wrong scale or gravity, since scale changes timing [S]
- **Collisions:** collision thickness smaller than the edge length; too thick makes cloth "crawl to a stop" [S]. Keep simulations near the origin.
- **Wind:** vary gust strength over time and add turbulence [S]. With no airflow, cloth falls flat.
- **Pins:** give attachments some stiffness against sliding so garments don't drop on the first frame [S].
- **Detail after the sim:** subdivide the result and add wrinkle normal maps. Lower bending gives more wrinkles [S].

### Inflate
- **The balloon recipe:** cloth with low stretch stiffness plus a pressure constraint [S].
- **Gradual inflation:** animate the pressure scale and rest volume over time [S].
- **Mylar look [P]:** a mirror-like metallic material, plus wrinkle normals at the seams.

### Fracture and destruction (planet breaking, glass, concrete)
ILM's approach for Rogue One's Jedha destruction, adapted [S]:
1. **Break it in a hierarchy:** plate → cluster → piece. Big pieces break first; interior pieces fall away when their parent cluster breaks. Edge pieces "erode" off over time.
2. **Art-directed switch.** Pieces stay animated (following the story) until a chosen moment, then become simulated.
3. **Pre-simulated debris library** instanced on particles. A collision test promotes a piece to a full rigid body.
4. **Dust and sand go last.** Particles inherit colour from the rock material and are emitted on impacts.
5. **Glue thresholds** that can be animated, so the break follows the story (Houdini's constraint idea) [S].
6. **Pre-fracture detail [P]:** Voronoi cells denser near the impact point, noise on the cut edges, and an inner-surface material (hot glowing interior for a planet).

**Scale and time [P, physics].** A free fall of height h takes t = √(2h/g), so large objects look slow. A planet break plays over many seconds, not one. Check SIM-SCALE (below) enforces this unless a shot declares stylised time.

**Respect rule:** never fracture a deity (L2).

### Explosions and pyro (Workstream E)
- **Layers [S]:**
  - flash (a few frames)
  - fireball
  - fast radial shockwave
  - debris
  - smoke, which hides the joins between elements
  - secondary dust kicked up where debris lands
- **Common mistakes [S]:**
  - a fireball that is too round: early frames should have spiky smoke at the edges, which billows later
  - fire, debris and smoke at mismatched scales
  - ignoring the ground: a blast reflects off it and goes up in a cone
- **Blender's smoke simulator (Mantaflow) [S]:**
  - Domain size and resolution are linked: double the size, double the resolution.
  - Resolution changes the look and the perceived scale.
  - Low resolution plus a high upres factor reads small.
  - Higher reaction speed gives smaller flames.
- **Real-time fire references:** mattatz/THREE.Fire (MIT) and neungkl/fire-simulation (MIT) for torches and lamps. Read them for ideas and check the licence before using any code.

### Beams and lasers
- The core is a **lighter tint of the beam colour, not pure white**. The glow is more saturated than the core [S].
- Use a separate flare at the impact, and noise breakup along the beam [S].
- Add light spill on nearby surfaces, haze scattering and sparks (Workstream E2) [P].

### Physics libraries (licences checked by the research)
- **Rapier** (Apache-2.0): only its `-deterministic` builds are deterministic across machines [S], so use those.
- **cannon-es** (MIT) and **Jolt** (MIT) as alternatives.
- NVIDIA Warp and Taichi (Apache-2.0) are candidates for GPU fluids on the server. **Check whether they run on Pascal.**

### New checks (Rust, `kinema-checks`; calibrate on reference footage before making them blocking)
- **SIM-SCALE:** fall time against √(2h/g) at the scene's declared real-world scale (manifest `world_scale_m`), unless the shot declares stylised time.
- **SIM-STRAIN:** cloth edge strain above 10% on any frame [P].
- **SIM-POP:** a velocity spike frame to frame, which means a solver explosion.
- **VFX-LAYERS:** already planned in E6; extend it to beams (core, glow, impact flare, spill light).

---

## L5. The review loop that makes it "best ever"

Professionals iterate with these, every day. Kinema makes them part of the workflow:
1. **A reference board per hero shot:** 3-6 frames the owner approves (film stills or reference videos), stored with the shot. Every look-dev review puts the render next to the board.
2. **Turntables for every hero asset** (ship, statue, figure) in a neutral studio and in the shot's own lighting, before the asset enters a scene.
3. **Before/after stills** for every change in `Downloads/kinema-review/`, named by asset and version.
4. **Quality gate before the full render:** no hero shot is rendered at full quality until its stills pass the checks and the owner has seen them.
5. **Shot design that plays to strengths** (skill `shot-strengths`):
   - Wide and medium shots show off worlds, light and scale.
   - Close-ups go only to assets that have passed their turntable.

## Build order
1. L5.1-L5.3: the review loop (S; makes every other step measurable).
2. L1.1-L1.5: hero ship pipeline (M; v7's weakest area).
3. L2.1-L2.3: scan-prep, sculpture materials and relief lighting (M; needs the Mia download).
4. L4 cloth and fracture rules, then the SIM checks (with Workstream F and E).
5. L3.5: the living-statue look (S).
6. L1.6-L1.8 and L2.4-L2.6.
7. L3.1-L3.4: realistic bodies, last, after licence checks.

## Unverified (confirm before relying on it)
- Whether MPFB2 exports are CC0. The licence text of Blender Studio's Human Base Meshes. CMU's own mocap terms.
- Whether Mia's Uma-Maheshvara, Somaskanda and Ganesha are CC0 (only the Shiva page was opened). Which of the Met's models are South Asian.
- Whether FreeMoCap works with a single camera. Whether Warp, Taichi, TRELLIS and Hunyuan3D run on Pascal (and Hunyuan3D's licence excludes the EU, UK and South Korea).
- Close-up texel density targets, greeble scale ratios and bevel sizes (no published numbers, so tune them).
- Mantaflow's default limits (the docs page was blocked). Pyro voxel sizes. Gust amplitudes.
- Uncanny-valley practice and the conventions of the devotional genre (no sources). The owner's taste decides.
- No free CC0 sci-fi trim or decal pack was found, and no CC0 hero capital ship.

## 7. Sources
- Detail at decreasing scales:
  - denofgeek.com/movies/greebles-how-tiny-details-make-a-huge-star-wars-universe
  - 99percentinvisible.org/article/interstellar-illusions-greebles-lend-large-sci-fi-structures-a-sense-of-scale
  - theasc.com/article/john-knoll-on-rogue-ones-visual-effects-part-2
  - beforesandafters.com/2021/03/19/miniature-ships-big-impact
  - theasc.com/articles/star-wars-miniature-effects-dykstra
- Wear masks: blendernation.com/2022/02/10/baking-bevel-and-occlusion-maps; developer.blender.org/T88292
- Aviation lights: law.cornell.edu/cfr/text/14/25.1401; law.cornell.edu/cfr/text/14/29.1401; faa.gov AC 43-217
- Asset and tool licences:
  - help.kitbash3d.com (free kits: only inside a larger work, no AI training, no spaceship kit)
  - blenderkit.com/docs/licenses
  - github.com/panzi/SpaceshipGenerator (MIT)
  - Material Maker (MIT); ArmorPaint (zlib)
- Sculpture and figures:
  - sketchfab.com/3d-models/shiva-late-10th-c-ce-010fea0fb44442bc8d0c6888b9d03f18 (Mia, CC0)
  - Sketchfab's public-domain programme blog
  - metmuseum.org 2026 3D models press release
  - static.makehumancommunity.org/about/license.html
  - cgchannel.com 2023/06 Blender Studio human base meshes
  - docs.blender.org 5.2 subsurface scattering manual page; projects.blender.org PR 110989 and issue 123451
  - github.com/freemocap/freemocap
  - Bandai Namco motion dataset README (non-commercial)
  - smpl.is.tue.mpg.de/license.html
  - Meshroom and COLMAP licence pages
- Simulation:
  - github.com/blender/blender scripts/presets/cloth
  - sidefx.com/docs/houdini/vellum/clothsimulation.html, vellumtips.html, pressure.html, shelf/vellumballoon.html
  - sidefx.com/docs/houdini/dyno/fracturing.html
  - SIGGRAPH 2017 talk "Rogue One: Jedha Destruction" (Moloney)
  - realtimevfx.com explosion feedback thread
  - Blender 2.83 fluid domain manual
  - rapier.rs determinism guide
  - theforce.net animaster lasers part 1
