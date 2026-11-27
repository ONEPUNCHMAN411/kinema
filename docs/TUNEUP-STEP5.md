# Step 5 second pass (owner, 2026-11-26: "note the needed tune up for step 5 for a 2nd pass later on")

Do this after steps 6 and 7, before any v8 hero shot uses these tools. Reordered 2026-11-26 (owner): A7 and C7 go first (the dance scene); the rest follow steps 13, 14, 11 and 10 (docs/UPGRADE-PLAN.md). Each item: what is wrong,
where, and what done looks like.

## A. Look tune-ups

| # | Problem | Where | Done when |
| --- | --- | --- | --- |
| A1 | Level-1 greebles read as plain grey slabs on Bob (flat boxes with one flat colour) | `tools/blender/hero_ship.py` `greebles()`, `add_part()` | Level-1 parts have bevelled edges, a panel inset or vent pattern, and take the hull's paint (not a separate flat grey); Bob and Striker close-ups reviewed |
| A2 | Portholes land on cockpit canopies and other dark glass | `lights()` | Faces are rejected when the baked base colour is dark or glossy (sample the source texture at the face), or when the face belongs to the canopy material; no windows on canopies in the Striker close-up |
| A3 | Treated paint is slightly softer than the original texture | `treat()` bake | Texel density check: at least the source texture's density on the hull (UDIMs or a larger map for long hulls, L1.6); side-by-side crop matches the original sharpness |
| A4 | Greeble density and size are one setting for every ship | `--greeble`, `levels` | Density scales with hull area and silhouette (no crowding on small fighters); two more base ships reviewed (a Sketchfab CC0 hull and a Quaternius capital ship) |
| A5 | DONE 2026-11-26: roughness and metallic baked from the hero (textured) or copied (constant) into one glTF metallic-roughness map; bust: surface roughness 0.311 source, 0.311 mid, 0.303 far. Was: scan prep gives lower tiers a flat roughness 0.7 | `tools/blender/scan_prep.py` `baked_material()` | Roughness (and metallic when present) is baked from the full scan like colour and normal |
| A6 | DONE 2026-11-26: every tier scored by six-side silhouette IoU against the hero; `--far-iou 0.98` raises the far ratio until it holds (bust: 0.02 gave 0.970, raised to 0.032 = 558 triangles, 0.981). Was: far tier facets the silhouette | scan prep `--far` | Optional silhouette-preserving decimation (planar plus boundary weighting), or a documented minimum ratio per use |
| A7 | DONE 2026-11-26: `applySculpture` (bronze with patina, worn gold over bronze, sandstone, granite) from scan-prep cavity and curvature maps (curvature now normalised 0-1 in scan-prep), and `rakingLight`; look test examples/sculpture-lab on the CC0 bust. Was: sculpture materials (L2.2) and relief lighting (L2.3) are not built yet | new | Sandstone, bronze patina and worn gold driven by the curvature and cavity maps; raking-light look test on the bust |
| A8 | ASSET-TIER share is a projected bounding box (an upper bound) | `packages/compose/src/three/tier.ts` | Calibrated on real shots, or replaced by an ID-pass pixel count on sample frames |
| A9 | DONE 2026-11-26 (906896d): samples follow the layer's trim, offset/speed or time curve, loop and handles, as the renderer plays them. Was: DAMAGE-CONTINUITY ignores layer trims and retimes | `crates/kinema-checks/src/damage.rs` | Bake frames are mapped through the layer's trim and time remap |
| A10 | Damage looks: scorch is vertex colour only (soft on low-poly meshes); debris is one rock shape | `packages/compose/src/three/damage.ts` | Scorch as a decal or texture layer on large faces; two or three debris shapes; a review still of damaged and destroyed states |

## B. Agent-friendliness gaps (found 2026-11-26). B1-B6 DONE 2026-11-26 (capabilities + coverage test, VERB_CODES, six skills, README API table, remote_path, server kin)

| # | Gap | Done when |
| --- | --- | --- |
| B1 | None of the new verbs are in `kin capabilities`: asset tier/library/damage/hero-ship/scan-prep, qc flash/frames, look-cvd/match/banding, audio fit-music, render queue, package, ext export/import; also older detail, shape-text, asset check, learn | Every dispatched verb is listed with summary and args, and a test fails when one is missing |
| B2 | Codes from standalone verbs are not in `DETECTORS` (FLASH-SAFETY, QC-*, CVD-CONTRAST, TIER-MATCH, SFX-NO-CONTRAST, ASSET-BUDGET), so skills cannot assert them | Registered (or a second list for verb codes that skills may assert) |
| B3 | Only `hero-ship-shots` teaches the new tools | Skills (or skill sections) for damage continuity, asset tiers and the library, scan prep, delivery QC (`kin qc` before export), music fitting; selection words route briefs to them ("destroyed", "aftermath", "wreck", "deliver", "export", "statue", "scan") |
| B4 | Compose `setTier`, `measureCoverage`, `applyDamage`, `damageAt` are documented only in code comments | In the compose README API list with one example each |
| B5 | Git Bash rewrites `/home/...` arguments into Windows paths before `kin` sees them (broke the first remote run) | `kin` detects the rewritten form (a Git install prefix before a POSIX path) for `--remote-input`, `--keep-remote` and remote exe paths and undoes it, with a test |
| B6 | Server libraries cannot be indexed (`kin asset library` needs a Linux `kin`) | `kin` built on the server (cargo is installed) and the VDB and scan folders indexed there |

## C. Found in steps 6 and 7 (2026-11-26), same second pass

| # | Item | Done when |
| --- | --- | --- |
| C1 | Particle volumes still read grainy (sprites draw small; a stray streak crosses the dust in `examples/vfx-lab/particles.tsx`) | Point size in pixels checked against the render scale; dust reads as smoke in `Downloads/kinema-review/p9-particles-f75.png`'s successor |
| C2 | VAT playback is CPU (fine to about 100k vertices); no lab render of the cloth yet | A lab still of `test/fixtures/vat/cloth.vat.*` draped over a ball; GPU texture path for dense bakes |
| C3 | The preview graph panel (V) was not opened in a browser | Opened by the owner or with the preview smoke tool; curves and playhead drawn |
| C4 | VFX-EXPANSION threshold (0.3 s) and the coverage mask are first-pass | Calibrated on real explosion reference footage |
| C5 | Eight JangaFX sets blocked by MediaFire's bot check | Owner downloads them in a browser onto the server (links in tools/assets/fetch_jangafx.py) |
| C6 | Done 2026-11-26 (second step-7 pass): VFX-LAYERS/VFX-NOLIGHT, beam, planet, pyro, depth plates. Left from E: beam heat distortion (screen-space refraction in the finishing stage); per-pixel depth-map plates are verified by maths and a decoded EXR but not yet composited in a lab | A lab composite of a mesh render with its depth map; heat distortion in finish.ts |
| C7 | DONE 2026-11-26: `kin vfx pyro-sim` (Blender gas solver on the server: ring, sphere, plane or mesh emitter, radial push, wavelet noise; res 160 x2 noise), bridge flame_floor / flame_gamma / density_floor; ring of fire test in examples/vfx-lab/blender-ring-fire.json. Was: pyro looks soft at 36^3 (fine for blocking, not for hero shots) | A GPU solver (3D textures in fragment shaders) at 96^3+, or hero fire through Blender/VDB as planned |
| C8 | The beam's brightness needed bloom-aware defaults (fixed); the planet's ocean mask is estimated from the day map | A real ocean mask (NASA land/water) and a planet close-up review |
