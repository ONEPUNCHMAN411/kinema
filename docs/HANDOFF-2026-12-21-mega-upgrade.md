# Handoff 2026-12-21: mega upgrade, wave 1 and the sky

Plan: `docs/PLAN-MEGA-UPGRADE-2026-12-21.md` (118 upgrades, status marked there). Branch `track/flagship-v8`, not pushed.
Owner's direction: build professional features natively, on consumer hardware; engine work, not films.

## Built this session

| # | What | Where | Checked against |
| --- | --- | --- | --- |
| - | GPU rendering on Linux and macOS (was Windows only) | `render/renderer.ts` `gpuAngleBackend` | hardware WebGL2 on the P100s |
| 7 | Sound in MP4 on every platform, 1-8 channels, lossless | `kinema-encode/src/flac.rs`, `mp4.rs` | bit-exact in FFmpeg, 6 cases |
| 1, 40 | 22 colour spaces, camera logs, CDL, `.cube` | `kinema-color`, `kin color` | OpenColorIO, 1e-5 or better |
| 3, 4 | One float EXR per frame: light passes, light groups, Cryptomatte, depth, motion... | `three/passes.ts`, `render/exr.ts`, `kc render --exr` | official OpenEXR library; passes sum to the picture |
| 21-23 | Node compositor: 26 operations, keyers, roto, crypto picks | `kinema-comp`, `kin comp` | unit tests with exact expected values |
| 5, 8 | 8/10-bit, HDR10, HLG masters from frames plus a mix | `kin master` | levels decoded by FFmpeg: 203, 37, 1000 cd/m2 |
| 20 | `--resume`, dead-browser recovery, `--workers N` | `renderAll` in `renderer.ts` | byte-identical after kill, heal, parallel |
| 117 | Picture benchmark | `bun tools/dev/bench.ts` (`--accept` after looking) | second run identical |
| 73, 74 | Physical atmosphere, volumetric clouds, ground to orbit | `three/sky.ts`, `<CineCanvas sky>`, `skyLight()` | standard optical depths; cloud reflectance 0.74 |
| 118 | 8 skills in `skills/compositing.json` | `kinema-taste` | vet |

## Know this before going on
- Tests: `tools/dev/ptest.sh [-p crate]` runs all Rust test binaries at once. Compose: one `bun test <file>` per file, 5 at a time.
- On the server set `KINEMA_CHROME=~/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome`.
- Reference checkers (OpenColorIO, OpenEXR for Python) live in `~/models/kinema-workspace/refcheck`; they are for checking only, never dependencies.
- `THREE.ShaderChunk.opaque_fragment` is patched by `passes.ts` to split light by kind. Custom ShaderMaterials count as emission.

## Known limits
- Overcast ground is somewhat too dark. Clouds are not seen by Cryptomatte (an object behind cloud keeps its full matte).
- Additive glow over the sky is added to it; semi-transparent objects over open sky do not dim the sky behind them.
- HDR files were checked by numbers, not on an HDR screen. FLAC in MP4 plays in Chrome, Firefox, VLC and FFmpeg; QuickTime and some TVs need AAC, which only the Windows backend writes.
- `particles-lab` takes seconds to tens of seconds per frame: a performance problem the benchmark found.
- `--workers` was 1.7x faster with 4 at 1080p on one P100.

## Next
2 (ACES 2.0 view; compare with the OCIO 2.6 built-in config), 80 (gas giants, rings, nebulae, asteroid fields: pairs with the sky),
75-77 (weather, plants, scattering), 16 (real-time bounce light), then wave 3 physics starting with 64 (3D destruction).

## Second session, 2026-12-21: worlds

Done and committed: ACES 2.0 (2), space kit (80), plants and scattering (76, 77), destruction (64), ocean (68).
Code: `packages/compose/src/three/{space,plants,destruct,ocean}.ts`; labs `examples/{space,plants,destruct,ocean}-lab`;
skills in `crates/kinema-taste/assets/skills/worlds.json`; pictures in `bench/`.
Fixed on the way: the ACES 2.0 live view ignored exposure; a sky was added over smoke instead of behind it.

Known limits: storm spray is too soft and sparse; open water in overcast light is dark; the sea gets no cast shadows and
does not reflect objects; plants and destruction in slow frames cost 8 to 16 s per 960x540 still, setup included.
Full suites run after it: Rust 1057 passed; all 62 compose files pass.

Third session: weather (75) in `weather.ts`, lab `examples/weather-lab`; the sky state gained `fog` and `flash`.

Bounce light and traced reflections (part of 16) in `bounce.ts`, lab `examples/bounce-lab`. In a box room it gives 1.02 of the
light of an independent CPU path tracer, mean error 3.2%; without it the raster canvas shows 0.49 of the light.
PathCanvas loses its context on the default Linux backend and used to save a white picture; it now fails with a message.
Run it with KINEMA_ANGLE=vulkan on the server.
Limits: the ocean neither gives nor receives bounce; instanced meshes with many hidden copies are left out; rect area lights do not light the probes.


Shadows (rest of 16): `sun.ts` (four zones, replaces a DirectionalLight outdoors) and `bounceLight({ shadows: true })`; lab `examples/shadow-lab`.
Characters and broken pieces take part in bounce light: pass them in `gi.update({ moved })`.
Pilot with three Haiku agents (owner approved 2026-12-21), each in its own worktree with specs and tests written first:
path tools (41) `src/path/ops.ts`, captions (51) `src/captions/`, edit lists (98) `src/edit/`. Hidden checks found four small flaws, fixed in review.
Next: light kit (17), lenses (18), Rust simulation core (119).
