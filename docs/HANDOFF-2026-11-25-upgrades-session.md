# Handoff: engine upgrade run (Claude, 2026-11-25), read this first

The owner said: "get to the upgrades. Only stop when you need me. Don't start any video production until I
say so." Then: "continue. write a session handoff if about to hit usage limit or context limit."

Branch `track/flagship-v8`, nothing pushed. Commit footer for this project is **Codebuff**:
```
🤖 Generated with Codebuff
Co-Authored-By: Codebuff <noreply@codebuff.com>
```
Plan: `docs/UPGRADE-PLAN.md` (Workstreams A-S, **master build order** at the top of §2). Older progress
notes are appended to `docs/HANDOFF-2026-11-25-engine.md`. Review stills are in `C:\Users\user\Downloads\kinema-review\`.

## Done (all committed, tested, stills checked by eye)

| Step | Item | Commit |
| --- | --- | --- |
| A1 | `useTexture`/`loadTexture`: oversized textures downsized (16384 cap), colour vs data maps | 52a084a |
| A2 | Blender far clip verified (explosion visible); bridge speed controls added. **Look still wrong** (see Open) | 7646bcd |
| A3 | Preview warm-up on by default (7 s on v7; no frame over budget after) | 0078dea |
| A4 | PREVIEW-DRIFT check `tools/preview-drift.ts` (diff 0 on the lineup) | f599165 |
| R1-R3 | Extensions: `src/ext` API v1, `kin ext new/validate/test/add/list/info/enable/disable/remove/trust/run`, sample `examples/ext-twist` | 1ef59c7 |
| Q1, Q4 | `kin learn` library, propose/approve/reject, export/import, rate/pick/feedback/prefs | 1ef59c7 |
| B core | `src/three/finish.ts` shared by CineCanvas and PathCanvas, presets, TimeRemap speed ramps, beat helpers, `kc render --aovs depth,normal,id,albedo`, `finishing` skill | 90007e4 |
| B3 | Light wrap (`userData.kinemaSubject`) | 17bd16d |
| S1 | Physical camera (`src/three/physicalCamera.ts`) | d716616 |
| L5 | Preview review tools: S scopes, G grab reference, C compare wipe | 0c0ae5c |
| L5.2 | `kc turntable <model> --out dir` | 8022b5b |
| C2 | Procedural wear (`src/three/surface.ts`); **fix: audio pass now mounts canvases with the render props** | e93e43a |
| C5, S16, S17 | City set dressing, interior-mapped windows, wet streets (`src/three/city.ts`) | 4f26295 |
| C4 | Greebles (`src/three/greeble.ts`) | dd80f91 |
| C3, L1.5 | Decals (`decals.ts`), nav lights (`navLights.ts`); lineup `--props '{"hero":true}'` | 66ca7c8 |

## Done after the first handoff

`kin asset check <glb>` (S13, S14) and `kin detail <frames> [--ref]` (C7) committed; flags Quaternius metalness 0.6; dressed city 1.23x detail vs before.

## (was) In progress

`crates/kinema-cli/src/asset_check.rs` + wiring in `main.rs`: `kin asset check <glb>` (S13 intake, S14
PBR-RANGE) and `kin detail <frames> [--ref f]` (C7 DETAIL-DENSITY). The last build fix (img.rgba) was applied;
**next: build (`cargo build --release -p kinema-cli --target-dir target/ext-build`), run its 3 unit tests
(`cargo test --release -p kinema-cli --target-dir target/ext-build -- asset_check::`), try it on
`packages/compose/examples/asset-lineup/assets/*.glb`, then commit.**

## Approvals (owner APPROVED all on 2026-11-25: rustybuzz, three-bvh-csg, meshoptimizer, Camera Shakify CC0 data, Basis/KTX2 tools)

1. A new cargo dependency `rustybuzz` (MIT) or npm `harfbuzzjs` for A5/S20 Devanagari text shaping.
2. npm `three-bvh-csg` (MIT) for P5 booleans.
3. npm `meshoptimizer` (MIT) for S15 LODs.
4. Download of the Camera Shakify CC0 shake data (P3; code is GPL, use data only).
5. Basis Universal / KTX2 tooling (S7).

## Open problems

- A2 explosion look: white speckle = saturated emission; blackbody strength (0.02-200) and the sun make no
  difference, so the temperature-to-Kelvin mapping or the flames grid range is wrong. Grids are
  density/flames/temperature, domain about 460 units. Quick test settings: `resolution_percent: 25`,
  `volume_step_rate: 4`, 16 spp, about 38 s per frame. Full 1080p/128 spp took 2133 s.
- Wear looks speckled on large white hulls (tune `edgeWear`, `noiseScale`); light-wrap test scene is overexposed.
- The `postprocessing` npm dependency is no longer imported by anything (PathCanvas uses finish.ts now).

## Next in the master order

Finish step 5 (C1 tiers + ASSET-TIER check, C6 library index, S18 damage states, L1 Blender hero-ship
script, L2 scan-prep), then step 6 (Workstream O keyframes), 7 (E VFX incl. the A2 explosion look,
particles P9/P2, VAT P7), 8 (D motion systems), and so on. Ship flight (N2) is last; Nataraja (M1) on hold.
No video production until the owner says so.

## How to verify quickly

```
cd packages/compose && bun test && bunx tsc --noEmit -p .
cargo test --release --workspace --no-fail-fast --target-dir target/ext-build
```
(`target/release/kin.exe` may be locked by a running preview; the side target dir avoids that.)

## Done after the approvals (2026-11-25, late)

| Item | Commit | Evidence |
| --- | --- | --- |
| `kin asset check` (S13, S14), `kin detail` (C7) | 2cd6df5 | flags Quaternius metalness 0.6; dressed city 1.23x detail |
| S15 LOD (meshoptimizer 1.3.0), P5 booleans (three-bvh-csg 0.0.17: newest that accepts three 0.178) | c35cfaa | unit tests |
| P3 recorded camera shake (Camera Shakify CC0 data, 9 recordings; `tools/shake2json.py`) | 79de462 | unit tests |
| A5/S20 `kin shape-text` (rustybuzz) + `font.shaped.text` | 890dc71 | `kinema-review/a5-devanagari.png` (tested with Windows Nirmala UI; ship with an OFL font such as Noto Sans Devanagari, which needs a download) |

Still to do from the approvals: **S7 KTX2/Basis** (three ships the Basis transcoder; encoding needs the basisu
CLI or an encoder package; not started).

Next in the master order: rest of step 5 (C1 tiers + ASSET-TIER, C6 library index, S18 damage states, L1 Blender
hero-ship script, L2 scan-prep), then step 6 Workstream O keyframes.

### Step 6 (Workstream O) started

| Item | Commit |
| --- | --- |
| O1/O2 keyframe tracks (`src/anim/track.ts`: all interpolation types, extrapolation) | 756ea44 |
| O4 rotation (`src/anim/rotation.ts`: QuatTrack squad, unwrapEuler, maxEulerStep) | 9f0cc2f |
| O5/O7/O9 (`src/anim/modifiers.ts`: modifiers, springFollow, breakdown, movingHold, retime) | see git log |

Also done: O10 reduceKeys and O12 checkMotion (`src/anim/analyze.ts`), O3 motionPath and O6 layers/clips (`src/anim/path.ts`).
Not yet: O8 drivers and constraints, O11 graphs and motion trails in the preview, wiring O12 into `kin check` via the motion manifest, a keyframes skill.

### A2 explosion fixed (2026-11-26)

Grid ranges read with Blender's bundled `openvdb` module: density 0-0.5, flames 0-5.8, temperature 7-6960.
The volume material is now explicit nodes (absorption + scatter + Blackbody emission); `a2-explosion-fixed.png`
shows fireball, fire and smoke stages. O8 constraints and the keyframes skill also committed (c7c1e1b).
Next: Workstream E (beam stack E2, planet stack E3, WebGL pyro E4, compositing Blender frames into shots E5,
VFX-LAYERS/VFX-NOLIGHT/VFX-EXPANSION checks), plus S28-S31.
