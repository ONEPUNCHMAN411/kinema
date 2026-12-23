# Handoff: the mega upgrade (2026-12-21 to 2026-12-22), complete

Plan with a note per item: `docs/PLAN-MEGA-UPGRADE-2026-12-21.md`: 119 done, 5 dropped by the owner (111-113, 115, 116: things a model does itself).
Branch `track/flagship-v8`, never pushed. Owner's direction: features live inside Kinema, run on consumer machines, engine work before films;
no craft lessons, reading gates or taste formulas in skills, only short notes on Kinema's own tools.

## Where things are

| Area | Code | Try |
| --- | --- | --- |
| Film renderer (path tracer on the graphics card): caustics, smoke, clouds, skin, hair, layers, deep pictures, streamed textures | `packages/compose/src/three/film/`, native: `kinema-gpu/src/film.rs` | `examples/*-film`, `kc pack`, `kin film trace`, `kin film clean` |
| Simulations: water with air and spray, gas and fire, sand, snow, jelly, cloth | `kinema-sim`, `three/sim.ts` | `kin sim run / vary`, `examples/tank-film` |
| Breaking solids, sea | `kinema-bodies`, `three/destruct.ts`, `ocean.ts` | `examples/destruct-lab`, `ocean-lab` |
| Worlds: sky, clouds, weather, land, plants, towns, underwater, space | `three/{sky,cloud,weather,land,plants,town,ocean,space}.ts`, `kinema-land` | the labs of the same names |
| People and animals | `three/{human,figure,reach,ragdoll,talk,crowd,herd,fourlegs}.ts` | `examples/people-lab`; always render people dressed |
| Shapes and materials, exchange (USD, Alembic, MaterialX) | `three/{sculpture,geo,surface,usd,usdread}.ts` | |
| Colour, compositing, delivery (HDR, DCP, IMF, lossless) | `kinema-color`, `kinema-comp`, `kinema-encode` | `kin color`, `kin comp`, `kin master` |
| Sound, footage | `kinema-audio`, `kinema-footage` | `kin audio`, `kin footage` |
| Editor, takes, review, phone as camera | `src/edit/`, `src/preview/` | `kc preview [--phone]`, `kc review` |
| Agents: finding and calling tools, fitting a scene to a budget, several machines | `kinema-cli/src/{tools,farm}.rs`, `three/tune.ts` | `kin tools <words>`, `kin mcp`, `kc tune`, `kin farm` |

## Know this before going on
- Tests: `tools/dev/ptest.sh` for Rust; one `bun test <file>` per file for compose, four at a time. Server: `KINEMA_CHROME=~/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome`,
  and `KINEMA_ANGLE=vulkan` for anything in FilmCanvas.
- After a change to `kinema-sim`: `tools/dev/simcore.sh`, and raise `ROUND` in its `lib.rs` so old bakes are not reused. After `kinema-bodies`: `tools/dev/bodies.sh`.
  `sim.test.ts` compares the page with the native bake and takes `target/release/kin`: build that first, or set `KINEMA_KIN`.
- Maths functions of the standard library (powf, cbrt, sin) differ in the last digit between page and native: work them out by hand where both must agree.
- `crates/kinema-sim/tests/real_dam.rs` holds the water to a measured experiment. The film of it: SPHERIC test 2.
- Reference checkers live outside the repo in `~/models/kinema-workspace/{refcheck,check}`; never dependencies.

## Not tried for real
- The phone camera with a real phone (only a made-up one in a browser); `kin farm` with a second real machine or Kaggle (only a stand-in on one computer, and a dead one).
- HDR on an HDR screen, the DCP in a cinema server. Both packages pass the reference readers.

## Known limits
- Close-ups of people cost about 30 s a frame in the film renderer; a town at night is noisy below about 64 samples.
- Much white water makes a film frame about twice as slow: light wanders long among bubbles.
- 1,454 breaking pieces take 6 s for 3 s of film; the page uses one core.
- The splash of the filmed experiment still spreads a little wider than ours, and our returning wave is up to 0.2 s late.
- FLAC in MP4 plays in browsers, VLC and FFmpeg; QuickTime and some TVs want AAC, which only the Windows backend writes. ProRes is not written (licence).
