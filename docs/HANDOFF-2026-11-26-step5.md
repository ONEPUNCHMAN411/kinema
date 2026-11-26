# Handoff: DeepSeek review and upgrade step 5 (Claude, 2026-11-26)

Branch `track/flagship-v8`, nothing pushed. Commit footer is Codebuff (see the 2026-11-25 handoffs).
Owner rules added today: **download anything, but onto the X99 server, never this PC** (low disk);
tell the owner before starting new build work.

## Done today

| Item | Commit | Notes |
| --- | --- | --- |
| DeepSeek's 11 plumbing tasks reviewed, merged (fast-forward) | d81e964 | 4 bugs fixed: flash count doubled, fit-music +3 dB at untouched bar lines, queue ran unmarked shots before heroes, `kin package` refused every real project. Review notes at the end of `docs/DEEPSEEK-REPORT-2026-11-26.md` |
| C1 asset tiers, budgets, ASSET-TIER | 603c825 | `kin asset tier`, `kin asset check --tier`, compose `setTier`/`measureCoverage`, motion manifest `coverage` |
| C6 library index | 603c825 | `kin asset library index/search/tier`; `image_size` (no decode limit), HDR/EXR sizes |
| S18 damage states | 603c825 | compose `applyDamage`, `damageAt`; `kin asset damage`; check DAMAGE-CONTINUITY |
| L1 hero ships | 603c825 | `tools/blender/hero_ship.py`, `kin asset hero-ship`, skill `hero-ship-shots` |
| L2 scan prep | 603c825 | `tools/blender/scan_prep.py`, `kin asset scan-prep` (`--remote-input`, `--keep-remote`) |
| VDB downloads | 6d4aede | `tools/assets/fetch_jangafx.py` |

Verified: 997 Rust + 266 bun tests, clippy, tsc; hero ship and scan prep run on the P100s (Striker
about 60 s at 4096 maps; marble bust 30 s). Stills: `Downloads/kinema-review/l1-hero-ship/` (Striker,
`bob/`), `Downloads/kinema-review/cmp-hero.png` and `cmp-far.png` (far tier at 4%).

## Server state (X99, key auth)

- Blender 5.2.3 LTS at `~/blender_work/blender-5.2.3-linux-x64/blender`; OptiX sees both P100s.
- VDBs (CC0) in `~/blender_work/assets/vdb/`: AerialExplosion, CloudPack, SmallCampfire,
  GroundExplosion, GasolineExplosion, SimpleFire, DustDevil, each with `<Name>.source.json`.
  **Blocked:** TornadoLooping, FirePlume, GrenadeDustImpact, DustShockwave, IndustrialChimneySmoke,
  BuildingImplosion, SmokePlumeHiRes, MidairExplosion (MediaFire answers 403 to their pages: a bot
  check; not worked around). Links in `tools/assets/fetch_jangafx.py`.
- `~/apps/rar/unrar` (RARLAB freeware) for RAR5 archives.
- `~/kinema-assets/scans/marble_bust_01` (Poly Haven CC0 photoscan) and its prepped tiers in
  `~/kinema-assets/prepped/bust/`.
- Disk: about 108 GB free on `/`.

Remote tools from Git Bash need `MSYS_NO_PATHCONV=1` (Git Bash rewrites `/home/...` arguments);
PowerShell does not. Env: `KINEMA_BLENDER_REMOTE=user@server`,
`KINEMA_BLENDER_KEY=~/.ssh/id_ed25519`, `KINEMA_BLENDER_REMOTE_EXE=<blender path above>`.

## Open problems

- Hero ship: level-1 greebles read as plain grey slabs on Bob; portholes can land on canopies (dark
  glass); the treated paint is slightly softer than the original texture. Tune before v8 hero shots.
- Scan prep: lower tiers get a flat roughness 0.7 (bake roughness too); far tiers facet the
  silhouette, as expected.
- ASSET-TIER's share is a projected bounding box (an upper bound); calibrate on real shots.
- DAMAGE-CONTINUITY places bake frames at layer start + frame / fps and ignores trims and retimes.
- `kin asset library` on the server needs a Linux `kin` (cargo is installed there; not built yet).
- Pre-existing: `cargo clippy --all-targets` fails on `kinema-audio/src/hear.rs` (items after the
  test module); the project's standard clippy command passes.

## Next in the master order

Step 6, Workstream O: only O11 (see the curves) is left. Then step 7 (E VFX with the server VDBs,
particles P9/P2, VAT P7). Ship flight (N2) last; Nataraja (M1) on hold.
