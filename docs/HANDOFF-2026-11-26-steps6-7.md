# Handoff: upgrade steps 6 and 7 (Claude, 2026-11-26, after the step 5 handoff)

Branch `track/flagship-v8`, nothing pushed. Read `docs/HANDOFF-2026-11-26-step5.md` first, then
`docs/TUNEUP-STEP5.md` (owner: a second pass on step 5 later; sections A, B and C list it).

## Done

| Step | Item | Commit | Verified |
| --- | --- | --- | --- |
| 6 | O11 see the curves: `sampleCurve`, `curveGraphSvg`, `curveTable`, `kc curves <keys.json>` (with the O12 checks), `showCurves` + preview graph panel on V, `motionTrail`, `ghosts`, `removeGuides` | 1c2c780 | 7 bun tests; panel not opened in a browser |
| 7 | `kin vfx library` (VDB sets) and `kin vfx check` (VFX-EXPANSION) | 2aeedb4 | Server Ground Explosion: 0.42 s native (warns), 0.125 s retimed (passes) |
| 7 | Blender bridge: nested VDB folders, `retime` curve per volume | 2aeedb4 | renders above; spec `packages/compose/examples/vfx-lab/blender-ground-explosion.json` |
| 7 | P9/P2 particles: `ParticleSystem`, `particlePoints`, `volumeLight`, `curlNoise`, `pointsFromImage`, `formGrid`, `softSprite` | 2aeedb4 | 8 bun tests; still `Downloads/kinema-review/p9-particles-f75.png` (self-shadow reads; still grainy) |
| 7 | P7 vertex animation: `tools/blender/vat_export.py`, compose `vatFromBuffer`/`loadVat` | 2aeedb4 | Blender cloth drape exported on the server, played back in tests |

Totals at 2aeedb4: 1000 Rust tests, 283 bun tests, clippy and tsc clean.

## Server

- A Linux `kin` is built at `~/kinema-src/target/release/kin` (repo clone from a bundle at 1c2c780
  plus the step-7 vfx.rs and main.rs copied over; re-bundle to update).
- `~/kinema-assets/vdb` links to `~/blender_work/assets/vdb`; `kin asset library index --library
  ~/kinema-assets` and `kin vfx library` both run there.

## Notes for the next session

- **The Blender bridge script is compiled into `kin`** (`include_str!`): after editing
  `crates/kinema-cli/assets/blender_render.py`, rebuild `kin` before a remote render, or the old
  script runs (that cost one black test render today).
- From Git Bash, remote paths need `MSYS_NO_PATHCONV=1` (see TUNEUP B5).
- Blender 5 actions have no `action.fcurves`; set the new-keyframe interpolation preference instead.

## Next

Step 7 still has E2 beam stack, E3 planet stack, E4 WebGL pyro, E5 depth-aware compositing of
Blender sequences, and the VFX-LAYERS / VFX-NOLIGHT checks (TUNEUP C6). Then step 8 (D motion
systems). Ship flight (N2) last; Nataraja (M1) on hold. A DeepSeek skill-extraction prompt for
the owner's tutorial videos is at `Downloads/DEEPSEEK_SKILL_PROMPT.md`; vet its output with
`kin skills vet` and review before promoting any skill into the bundled set.

## Update: step 7 finished (same day, commit after 52141f3)

E2 `beam()`, E3 `planet()`, E4 `PyroSim`/`pyroVolume`, E5 `depthPlate`/`plateDepth` plus the bridge's
`"depth_pass": true`, E6 `tagVfx`/`vfxInventory` with checks VFX-LAYERS and VFX-NOLIGHT. Look tests:
`packages/compose/examples/vfx-lab/stacks.tsx`, `pyro.tsx`, `plate.tsx` (lab textures in the git-ignored
`examples/vfx-lab/assets/`). Stills in `Downloads/kinema-review/`. Remaining E items and look notes are in
`docs/TUNEUP-STEP5.md` C6-C8. Next in the master order: step 8 (D motion systems).

Gotcha: with `MSYS_NO_PATHCONV=1` set in Git Bash, `/c/...` paths reach Bun unconverted and it writes to
`C:\c\...`; use `C:/...` paths for Bun when that variable is set.
