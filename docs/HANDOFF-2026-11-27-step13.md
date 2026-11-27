# Handoff 2026-11-27: tune-ups A5-A9 and C7, step 13, dev scripts

Branch `track/flagship-v8`, nothing pushed. Work order (owner, 2026-11-26): the dance scene's needs
first. Done: tune-ups A7 and C7, then step 13. **Next: step 14** (J and L3 figures: rigging, skinned
playback; see docs/UPGRADE-PLAN.md, M1 route 4 for UniRig), then 11, 10, the other tune-ups, then
steps 8, 9, 12, 15, 16, 17. M1 (Nataraja) itself stays on hold.

## Done this session

| Item | Commit | What |
| --- | --- | --- |
| Dev scripts | 78bb003 | `tools/dev/check.sh` (rebuild kin, tests, clippy, vet, `--ts`), `kr` (remote kin, summarised), `ks` (server shell/copy), `tools/teardown/teardown.sh`, `tools/dev/sheet.py`. Use them: one call per routine. |
| A9 | 906896d | DAMAGE-CONTINUITY follows trims, retimes, loops and handles. |
| A5, A6 | 79a64f1 | Scan prep bakes roughness/metallic into a glTF ORM map; six-side silhouette IoU per tier, `--far-iou`. |
| A7 | 457af84 | `applySculpture` (bronze, gold, sandstone, granite) from scan-prep masks; `rakingLight`; curvature normalised in scan prep. |
| C7 | bf551cd | `kin vfx pyro-sim` (Blender gas, ring emitter with radial push); bridge `flame_floor`, `flame_gamma`, `density_floor`. |
| Step 13 F + L4 | cd954b1 | `drape.ts`: XPBD cloth, strands, inflate; `refineMesh`, `balloonGeometry`; SIM-STRAIN/POP/SCALE; skill `cloth-that-reads-real`. |
| P12 | 605f503 | `Lightning`, `EnergyPath`, `glyphOutlines`, `ringPath`. |
| P13, P22 | 00879a6 | `Plexus`; finishing-stage glitch, `glitchBurst`, GLITCH-OVERUSE. |
| P20 | e2193be | `applyToon`, `addOutlines`, finishing-stage `ink` and `halftone`. |
| P18 | 71cccaa | `kin pass relight|defocus|deflicker|matte` on frames + AOV passes. |
| P16 | fe09223 | `kin vfx liquid-sim` (FLIP dam/pour/drop) to Alembic; bridge `alembic` items as water. |

Labs (render with `bun bin/kc.ts still <entry> --comp <id> --frame <n>`): `sculpture-lab`, `drape-lab`
(sash, locks, inflate), `energy-lab` (lightning, energy), `tech-lab` (plexus + glitch), `style-lab`.
Server examples: `packages/compose/examples/vfx-lab/blender-ring-fire.json`, `blender-dam-break.json`.

## Open (not done)

- **Hero water**: the dam test reads as water in mid/far shots; close-ups need res 256+, surface
  upres and whitewater (foam, spray, bubbles). Compose cannot play liquids yet (Alembic is Blender-only).
- **Tune-ups left**: A1-A4 (greebles, portholes, texel density), A8 (tier share from an ID pass),
  A10 (scorch decals, debris shapes), C1 (particle grain), C2 (VAT lab still, GPU path), C6 (heat haze),
  C8 (ocean mask). C3-C5 need the owner. Glossy check material and array/boolean steps for `kin model`.
- `kin pass defocus` needs the camera's near/far (`--near`, `--far`; CineCanvas uses 0.05 and 400);
  the depth pass does not record them.
- Energy-line glows show faint beading at segment joints (additive overlap); bloom mostly hides it.

## Lessons (also in memory)

- **The PC's commit limit**: page file fixed at 8 GB, about 35 of 40 GB committed by other programs.
  Heavy probes (50k-point solves, many headless renders at once) froze the machine. Keep tests small,
  render one frame at a time, bake heavy things on the server.
- Rebuild `kin` after editing any embedded script (`check.sh` does); `cargo test` does not.
- Mantaflow: building a domain on an existing cache frees the bake (`--report-only` never builds one);
  VDB voxels start at the domain corner (pyro-sim corrects the placement); noise grids are `*_noise`.
- Alembic in the bridge: the cache modifier replaces the mesh every frame, so set materials and
  smoothing with a geometry-nodes modifier after it, not on the mesh.
- JS solvers: `Math.hypot` is slow in hot loops; long pinned cloth needs iterations or tethers, not
  only substeps; global damping makes cloth floaty (damp only between neighbours).
- three.js `TessellateModifier` leaves T-junctions (open meshes); `refineMesh` splits per edge.
