# Plan: procedural motion systems (clean-room, inspired by what motion designers use daily)

Status: **draft for the owner's approval** (2026-11-25). Nothing below is built yet.

The owner saw 3D edits made with a commercial motion-design package and asked whether Kinema can
have the same capabilities. It can, as long as Kinema builds the **general techniques** itself:
instancing with per-copy offsets, falloff fields, Voronoi fracture, signed-distance modelling,
position-based cloth and inflation, and mesh deformers. These are standard techniques, published
in papers and also present in Houdini and Blender's Geometry Nodes. Kinema does **not** copy that
package's code, UI, presets, documentation text or assets, and does not use its trademarks as
names. Kinema's names are its own (below).

Research notes, with sources, are summarised in section 6.

## 1. What that package is loved for, and what Kinema lacks today

Ranked by how much it shows up in the 3D edits the owner means (abstract loops, kinetic 3D type,
product and logo shots, "satisfying" simulations, inflate text, glass and chrome):

| Rank | Capability | What it looks like in an edit | Kinema today |
| --- | --- | --- | --- |
| 1 | Copy an object hundreds of times in a grid, ring, line or over a surface, and offset each copy by effects through falloff fields | a wave rippling through 500 cubes, letters cascading in with a stagger | single objects only |
| 2 | Per-copy time offset (stagger, delay, step) and loopable timing | everything moves "designed", seamless loops | easing exists, no stagger system |
| 3 | Mesh deformers: bend, twist, taper, bulge, noise displace | rubbery 3D type, twisted columns | none |
| 4 | Studio look: soft studio HDRI, glossy plastic, chrome, glass, soft shadows, gentle bloom | product and logo renders | partly (CineCanvas grade, path tier) |
| 5 | Signed-distance modelling: blobby unions, smooth blends, melting shapes | organic morphs between letters and primitives | none |
| 6 | Sound-driven copies: audio bands move or scale copies | visualisers, beat-synced loops | audio analysis exists, no mapping |
| 7 | Voronoi fracture: shatter a mesh into cells that the copy system can drive | glass and concrete shatters | the v7 Earth had a one-off version |
| 8 | Inflate and cloth: a closed mesh inflates like a balloon and wrinkles | inflate text, mylar letters (the most shared effect in the sources) | none |
| 9 | Rigid bodies on copies | things falling, stacking, colliding | none |
| 10 | A node graph for procedural building | everything above, reusable | none (code only) |

It is faster than Blender for this kind of work because those parts are one interactive,
non-destructive stack, not a node graph built from scratch. Kinema's advantage is different: an
agent builds the stack in code and the checks measure the result, so Kinema needs the parts as
clean, composable functions with skills that say how to use them well.

## 2. Kinema's versions (names are Kinema's own)

All live in `packages/compose/src/three/` and are pure functions of (index, position, time,
seed), so a bake stays deterministic and the live preview plays them.

1. **`clone`**: distributions (grid, radial, linear, spiral, honeycomb, on a mesh surface, along a
   spline, at text glyphs) produce base matrices; rendered with `InstancedMesh` (raster tier) or
   merged geometry (path tier).
2. **`effect`**: functions `f(copy, t) -> {position, rotation, scale, colour, visibility, time
   offset}` (plain, random, step, delay, target/look-at, push-apart, spline-follow, audio),
   blended by a field value and applied in a fixed order.
3. **`field`**: scalar fields in [0,1]: linear, spherical, box, radial, noise (seeded simplex),
   SDF shape, time ramp and a small formula language; layered with blend modes (multiply, add,
   min, max, screen) and remap curves.
4. **`stagger`**: per-copy time offsets from index, field or seed, plus loop helpers (period that
   divides the loop, no overshoot across the seam).
5. **`deform`**: bend, twist, taper, bulge, wave and noise displace, applied to geometry in order
   (raster and path tiers), with a subdivision helper so bends stay smooth.
6. **`studio`**: a procedural studio environment (soft strips and a dome, cached as an HDR),
   material presets (glossy plastic, satin, chrome, brushed metal, glass, frosted glass), a
   seamless backdrop and contact shadow; works in CineCanvas and PathCanvas.
7. **`sdf`**: primitives and text as SDFs; union, subtract, intersect and smooth-min blends;
   sampled on a grid and meshed with marching cubes (three.js's own example code, MIT) or surface
   nets; animated SDFs re-meshed per frame.
8. **`audioDrive`**: per-frame band energies from the existing audio analysis, mapped to effects.
9. **`fracture`**: seeded 3D Voronoi cells clipped against a mesh; the fragments become copies,
   so effects, fields and the existing VFX layers drive the shatter.
10. **`inflate`** and **`cloth`**: XPBD (Macklin et al. 2016) on a triangle mesh: edge and bend
    constraints, a pressure term for inflation, seams from vertex weights, a fixed timestep and
    iteration count, baked to a cache so every frame is reproducible.
11. **`rigid`**: a baked rigid-body cache (a permissively licensed engine such as cannon-es (MIT)
    or Rapier (Apache-2.0), after checking licences and determinism), feeding copies.
12. **A procedural graph** (later): a small node evaluator over the parts above, with hashed
    caching, so an agent can describe a setup as data.

## 3. Build order (visual payoff per effort)

| Step | What | Effort | Payoff |
| --- | --- | --- | --- |
| A | clone + effect + field + stagger | M | very high: almost every abstract loop and kinetic-type shot |
| B | deform | S | medium-high: rubbery type, twisted forms |
| C | studio look presets | S | high for product and logo shots |
| D | audioDrive | S | high for music-driven pieces |
| E | sdf | M | medium-high: blobby morphs |
| F | inflate / cloth (XPBD) | M-L | high: inflate text |
| G | fracture | L | high: shatters (needs A) |
| H | rigid | L | medium |
| I | procedural graph | L | long-term |

Each step ships with a look test in `examples/` (rendered stills for the owner, playable in
`kin preview`), tests for determinism, and a skill.

## 4. Checks and skills

- Skill **stagger-and-loops**: offset direction, a period that divides the loop length, no
  overshoot across the seam.
- Skill **fields**: values in [0,1], a stated blend mode, falloff ranges relative to copy spacing.
- Skill **studio-look**: the lighting and material recipes, measured against renders (the
  research found no published numbers, so Kinema measures its own).
- Check **CLONE-BUDGET**: copy count, triangles and draw calls per frame against a budget.
- Check **DETERMINISM**: frame N rendered twice from the same seed must hash the same.
- Check **LOOP-SEAM**: the first and last frames of a loop must match within a threshold.
- Check **TRADEMARK-NAMES**: no third-party product names as Kinema feature, file or CLI names.

## 5. Boundaries

- Re-implement techniques from public documentation, papers and observed behaviour only.
- Never decompile or inspect that package's binaries or file formats; never import its presets,
  materials, assets or sample files.
- Kinema's own names only. Factual comparison in prose is fine.
- Libraries only under MIT, BSD, Apache-2.0 or Zlib, each licence read before it is added.
- Not legal advice; a qualified review is sensible before a public release.

## 6. Research summary (2026-11-25)

- The copy system plus effects and fields is the core of that package's motion-design reputation;
  2026 releases keep extending its distributions. Sources: help.maxon.net cloner and effector
  pages; CG Channel's 2026.1 coverage.
- Its unified simulation (cloth, balloon, soft body, rigid body, pyro) runs in the same stack as
  the copies, which is what makes "inflate text" quick. Source: help.maxon.net Simulation pages.
- Voronoi fracture fragments behave as copies, driven by fields for art-directed breaks.
- SDF modelling builds blobby unions with soft blends, meshed at a voxel size.
- Its bundled GPU renderer gives fast previews; the look comes from studio lighting, glossy
  materials, soft shadows and restrained bloom (no published numeric recipes were found).
- Blender's Geometry Nodes and Houdini implement the same concepts independently, and a Blender
  add-on reproduces the copy and effect stack commercially: re-implementing techniques is normal
  practice; copying code, assets or names is not.
- Unverified: exact library licences and determinism of the physics engines; checked before use.
