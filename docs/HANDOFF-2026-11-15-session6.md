# Kinema: session handoff, 2026-11-15 (session 6, end of day)

Read in this order: HANDOFF-2026-11-15-session4.md (contracts, gotchas), session5 (decisions), this file (what changed since), then FLAGSHIP-V3.md and docs/calibration/ROUND1.md.

## Session 6b: what changed after the handoff above was written

Everything above is the state at the end of the session; this section is what happened next, in the same sitting.

1. **Beat 6 is merged** (`84fc63e`, merge of `track/v3-beat6-assets`). The in-flight agent's work was good except the
   horizon: past the model's last building the frame was a flat pale plain, because the district is finite (167 x 151 m,
   buildings only between z -41 and +44). `tileDistrict` in `beat6-scene.ts` now repeats the sanitised district into
   four copies (two mirrored along the avenue, one on each side), 3 m clear of each other so no facades are coplanar and
   the gaps read as cross streets, each 0.2 m higher than the last so the flat roads never z-fight. The fog closes over
   them by 220 m. Stills at frames 0, 60, 120, 180, 209 show city to the horizon on all five. 10 frames baked in 17 s on
   the GPU, about 1.5 s a frame (0.43 s before the copies). The city assets are gitignored; they are in the main
   checkout's `flagship-v3/assets/city/` too.
2. **GPU is now the default bake path** (next step 2, done). `KINEMA_GL` unset or `auto` probes the page's WebGL
   renderer and keeps the GPU only if it is real hardware (`isSoftwareRenderer`), otherwise relaunches on software; an
   explicit `software`/`gpu` never falls back. The bake's `manifest.json` now has `gl: {requested, mode, renderer}`
   (this run: `ANGLE (NVIDIA, NVIDIA GeForce RTX 4060 Laptop GPU ... D3D11)`), so a bake says which renderer made its
   pixels. Tests pin software through `bunfig.toml` + `test/pin-software-gl.ts`. Verified: 154 compose tests, tsc clean,
   `cargo test` 760 passed 0 failed with bakes on the GPU. **Not verified:** the auto -> software fallback itself (this
   machine has a GPU; only the predicate is unit-tested).
3. Left alone: v3 beats 1 to 5 and 7, `kin check`/`kin ref motion` on rebuild4, audio, worktree cleanup (`v3c` is now
   disposable, along with the rest of the list in next step 6).

## TL;DR
- main is at the commit that added this file (previous: 7ee9ae6 calibration docs). Nothing is pushed. main has: glTF/DOF merge, v3 wave 1 (capture data, story), a procedural beat 6 skyline (murky, to be replaced), the session 5 handoff, calibration round 1.
- No agent is running now. The last one (beat 6 on the real city model) finished: beat 6 on a real downloaded city model, worktree `kinema-wt/v3c`, branch `track/v3-beat6-assets` (agent id afdc3e1551644026d). The user said let it finish what it has and then stop. Its work is NOT merged. See "In flight".
- Plan usage was about 90 percent weekly (resets 2026-11-19 14:00 UTC). Launch no more agent waves until it resets or the user says go.
- Verified on main before the last merges: compose `bun test` 143 pass, `bunx tsc --noEmit` clean. v3c branch: 151 pass (adds KINEMA_PROTOCOL_TIMEOUT_MS and KINEMA_GL tests), tsc clean (per agent). Rust untouched this session (last baseline in session 4).

## Done since session 5
1. Calibration round 1: the user rated all 56 items. Results and analysis in docs/calibration/round1-results.json and ROUND1.md (also memory file feedback_kinema_taste_round1). Headlines: 23 of 26 audio clips "AI-made", 0 "fine", both synth takes equally bad (too sharp, ticks/hits too short, risers too long, whoosh like a wave, bed a flat hum); visuals old vs new about tied (new 6, old 7, both good 8, both bad 3), complaints are about unclear meaning ("cubes with no real meaning"), repeated same transition ("use varied joins"), and the old 3D "feels like I'm in the frame". The rating site is `Downloads/kinema-rate/index.html` (open in Chrome or Edge, NOT the Claude preview pane, which does not run scripts).
2. Audio sourcing: Downloads/kinema-audio-sources.md (Openverse, Freesound, Jamendo etc.). Decision: bring-your-own-key, any licence fine for the user's own films, record licence per item, zero-setup defaults (own synth, anonymous Openverse), `kin assets doctor` / `set-key` design (not built). No 16 GB audio model. Audio is still parked, but the ratings say stop tuning the procedural synth and use recorded library sounds.
3. Beat 6 history (the 3D beat is the user's top visual complaint):
   - Camera_01 hero shot kept as flagship-v3/beat6-hero.tsx (not in the story).
   - Procedural slab skyline (merged to main, murky and dark far end, bland). To be replaced.
   - Poly Haven "modular urban apartments / factory facade" assets turned out to be KITS of 147 and 192 separate pieces (doors, windows, cornices), not buildings; abandoned. Poly Haven has no finished buildings and no ground pieces.
   - Sketchfab has no realistic CC0 city set; since the user only watches the films themselves, any downloadable licence is fine. Two realistic scenes were downloaded with the user's API token to `Downloads/kinema-city-assets/` (about 331 MB, outside the repo): uid 5fad2351e34f4c069a2eec45cce0824c "Full Gameready City Buildings [retextured]" (CC-BY-4.0, 763k tris, bbox about 167 x 70 x 151 m, NYC-style avenue; chosen) and 03a5255bb9624d4e82cb8e15e0070b70 "Full Gameready City Buildings III [HongKong]" (CC-BY-4.0, about 100 m frontage, real brand signs, the backup). Shortlist and previews: Downloads/kinema-flagship-v3/sketchfab-candidates/SHORTLIST.md. Attribution: the agent found author mortalityrexotable in the glTF metadata and license.txt, search metadata said golukumar: check the Sketchfab viewer page before crediting anywhere public.
4. KEY ENGINE FINDING: the bake timeouts were software GL (SwiftShader). On the user's laptop GPU (RTX 4060) a full 2k-texture frame of the city renders in under 3 s via `KINEMA_GL=gpu`. The user explicitly wants the laptop GPU used for baking. The switch exists on branch track/v3-beat6-assets (`KINEMA_GL=software|gpu|auto`, default and auto currently resolve to software so the golden tests stay unchanged; the bake manifest does NOT yet record the renderer; auto does not probe). Also `KINEMA_PROTOCOL_TIMEOUT_MS` (default 120 s). TODO: make 3D beats default to the GPU with a software fallback, record the renderer in the manifest, keep the golden-hash tests pinned to software.
5. The user's Sketchfab API token is in `C:\Users\user\.kinema\sketchfab_token.txt` (the user pasted it in chat; offer to regenerate it if they care). Never print or commit it. `flagship-v3/assets/fetch_sketchfab.py` (on the v3c branch) reads it from that file or SKETCHFAB_TOKEN.

## In flight (do not duplicate; check before touching)
Agent afdc3e1551644026d in worktree `projects/kinema-wt/v3c`, branch `track/v3-beat6-assets`. Commits so far: 2c4f2f1 (fetch script, credits, gitignore), 34bd5aa (beat 6 flies down the real avenue: single glTF object, matte asphalt, HDRI sky, fog), ee44131 (rig pushes 50 m, limits maxSpeed 36 / maxAccel 40, kinematics regenerated, peak 34.54 m/s, 0 problems), plus the KINEMA_GL and timeout commits earlier on the branch. It was last asked to: (a) fix a hard flat white/grey horizon band (world edge plus the 1200 m ground plane vs a blue HDRI horizon: use the HDRI's horizon colour as the fog colour and an unlit ground plane of that colour), (b) move the camera onto the avenue centreline or over the rooftops at 30 to 40 m (frames 120 to 209 graze a tower facade), then render five stills (saved to Downloads/kinema-flagship-v3/beat6e-*.png), run tsc and bun test, commit, and do one full GPU bake (`KINEMA_GL=gpu`, `--handles 18`, `KINEMA_COMPOSE_KC` set) and report per-frame time.
First stills (before those fixes): frame 0 looks genuinely like a real city skyline with real textures; the speed inset is legible; the far field is not black.
Update after the agent's interim report (commits 40b4039 horizon/fog, b24ce1c camera path over the roofs at about 40 m, x = 8): the horizon grey band is gone but frame 120 of the new path looks to the edge of the model, so most of the frame is a flat pale haze plain with a hard horizon line against the HDRI sky: the city's finite extent (about 167 m) shows. NOT merge-worthy yet. Fix idea: keep the camera over the dense part and aim down the long axis of the avenue into the city (never toward the model edge), lower pitch so less sky/plain is in frame, or tile extra copies of the district at the far end (or a distant-skyline HDRI/billboard) so the horizon is filled; the HDRI's own horizon is a hard edge, so blur or fade it. Check frames 120 and 209 (the output folder's frame 209 is from the old path). FINAL: the agent finished and stopped cleanly; the v3c worktree is clean (HEAD b24ce1c). Its full GPU bake succeeded: 246 frames (210 plus 18 handles each side) in 107 s, about 0.43 s per frame (an average, not a per-frame measurement), output in the scratch project cache (not copied to Downloads, bake frames not viewed). Nothing running any more.

When it reports: view its five stills yourself before merging; if good, merge track/v3-beat6-assets into main (`git merge --no-ff`), run compose tests and tsc, and re-run `cargo test --no-fail-fast` since compose changes could touch bake paths used by Rust tests (golden hashes must be unchanged: default stays software).

## Next steps, in order
1. Check the in-flight agent's result (above), merge if good.
2. Make GPU the default 3D bake path (auto probe plus fallback, manifest records renderer), keep goldens pinned.
3. v3 beats 1 to 5 and 7: two Haiku agents, each starting with `kin brief --for "<task>"`, own worktree and CARGO_TARGET_DIR, KINEMA_COMPOSE_KC set, split beats 1 to 4 and beats 5 to 7, beats import flagship-v3/data/*.json. Apply the ratings: every beat shows a recognisable real thing with a claim; vary the join types (not push-left twice); test a restrained glow on the verified element and have the user rate it. Then assemble with six joins, `kin animatic` with real frames, `kin check`, `kin ref motion --fps-sample 10`, join strips, user review. Beat 6 in the story row stays a skyline fly-through with the speed inset (now with the real avenue model).
4. Not yet done: `kin check` and `kin ref motion` on Downloads/kinema-flagship-v2/rebuild4/film.mp4.
5. Audio (after visuals): `kin assets` verbs with BYO keys, real recorded library sounds; round 2 ratings must include real library clips as the positive class so measured metrics can be fitted (sharpness/HF noise, duration, tail/depth).
6. Disposable worktrees once merged: v3, v3b, glb, story, skillport, transitions, motioncheck, typecheck, joins, camrig and older track/*. Keep v3c until its work is merged.

## Gotchas learned this session
- Haiku agents often end with "waiting on background work" and a partial report; that is an interim notification, wait for the final one. If an agent stops without writing anything, resume it with SendMessage and a concrete order.
- The built-in preview pane shows file:// pages as static snapshots (no scripts). Test sites with headless Chrome: `chrome.exe --headless=new --disable-gpu --virtual-time-budget=4000 --screenshot=<path in Downloads>` (it cannot write into the Claude Temp folder).
- `kc still <entry.tsx> --comp <id> --frame N --out <png>` is the cheap single-frame check; use it instead of a bake while iterating.
- ffmpeg is at C:\Users\user\video-tools\tools\ffmpeg\bin\ffmpeg.exe (not on PATH).
- Commit footer for this repo is the Codebuff two-liner (see session 4 handoff); agents sometimes use the wrong one: check with `git log --format=%b` and fix unpushed commits with filter-branch msg-filter.
