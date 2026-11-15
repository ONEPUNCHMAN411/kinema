# Kinema: session handoff, 2026-11-15 (session 4)

Continues `HANDOFF-2026-11-14.md` (contracts, gotchas) and `HANDOFF-2026-11-13-session2.md`. Read this file for what changed, then
`PLAN-QUALITY-AND-STUDIO.md` (the plan, sections 0, 0b and 4) and `FLAGSHIP-V3.md` (the film brief). `PLAN-ORIGINAL.md` wins and is
never edited.

## TL;DR

- `main` is at `27c43cf` plus this handoff commit. About 167 commits ahead of `origin/main`. **Nothing is pushed.** Clean tree.
- Verified on main at `27c43cf`: `cargo test --no-fail-fast` 760 passed, 0 failed; `cargo clippy --all-targets -- -D warnings` clean;
  `cargo build --release` OK. In `packages/compose` (checked at `ef505f4`, before the story merge, which changed no TS): `bun test` 136 pass,
  `bunx tsc --noEmit` clean.
- The user reviewed the v2 film: liked most of it; complaints were (1) 3D beat feels off (bland assets, camera not smooth), (2) sound
  sounds AI-made, (3) motion graphics tell little except the code-to-cards beat, (4) transitions must be smooth, (5) mixed black
  sans plus blue serif italic headlines look AI-made. They asked for fixes **in the pipeline, not by correcting an agent**.
- This session: finished and published v2 (with sound), diagnosed the causes, wrote a plan, and implemented waves 1 to 3 of it plus the
  story layer. The **film has not been rebuilt** with the new pipeline, so none of the visual fixes has been seen in a full render.
- The public copy on the server still shows the **old v2 film** (sound take 2, old headlines, old joins).
- One agent is unfinished: the glTF/HDRI/depth-of-field agent hit the Claude 5-hour limit (resets 1:30 pm, Etc/GMT+5). Its work is on
  `track/gltf-render` (see Unfinished).

## Decisions the user made (2026-11-15)

- **Engine stays headless.** The studio editor in the plan (W5) is deferred. (It conflicts with PLAN-ORIGINAL "No human UI".)
- **Audio is parked** until visuals and transitions are good. Sound take 2 exists (`sound.py`) but is not the priority; ears/calibration are
  designed in the plan and not built.
- **Visuals and smooth transitions first.**
- **No stronger model.** Haiku subagents only, at most two at a time (the 5-hour limit has killed agents repeatedly).
- **Skill = LottieFiles motion-design-skill** (MIT): ported.
- **3D models and Blender on the server: allowed.** **Strata was stopped** on the server (see Server).
- **Music: undecided.** Research is in the plan (section 0.2). The user wants to see options first.

## What landed on main this session

| Area | What | Where |
|---|---|---|
| v2 film | All 7 beats merged, `build.sh` builds the film; sound take 2 (`sound.py`: picture-aligned cues, pentatonic ticks, chord pad, stereo, look-ahead limiter, -14 LUFS, true peak -2.29 dBTP) | `packages/compose/examples/flagship-v2/` |
| Skills | `motion-direction` (LottieFiles port, film units), `transitions`, `story-first` skill packs (now 28 skills) | `crates/kinema-taste/assets/skills/` |
| `kin brief --for "<task>"` | Emits a context pack of the relevant skills, corpus slice and banned list (20 KB budget; always-skills ride compact so matched skills fit) | `crates/kinema-cli/src/brief.rs` |
| Transitions | `kin transitions list/show/apply`: a velocity-matched pair (exit on A, entrance on B, same bell-shaped speed at the join, both on screen, shutter set). Recipes use a biased in-out ease so EASE-FLAT stays quiet | `crates/kinema-moves/assets/transitions.json`, `crates/kinema-cli/src/transitions.rs` |
| Motion and join detectors | MOTION-KINK, MOTION-ABRUPT, TRANS-ONESIDED, TRANS-VELMATCH, TRANS-DEAD, TRANS-STROBE (kink limit scales with move length: max(0.35, 8 / moving frames)) | `crates/kinema-checks/src/motion.rs` |
| `kin strip --around <s>` | Contact strip of frames around a join plus flash and dead-frame flags (use `--step 1`) | `crates/kinema-cli/src/strip.rs` |
| Text manifest | `kin compose bake` records every text run; `kin check` reads it. TYPE-MIXED-RUN, TYPE-ITALIC-EMPHASIS, TYPE-FAKE and TYPE-SCALE on baked text (closes G-07 for fonts). Compares only runs on screen at the same frame; mono code may carry syntax colours | `crates/kinema-checks/src/text.rs`, `packages/compose/src/render/textManifest.ts` |
| Headlines | B1, B4, B5, B7 rewritten: one block, one family (Lato), one colour, emphasis by drawn bar, no italic or serif | `flagship-v2/beat*.tsx` |
| Handles | `kin compose bake --handles N` renders N frames of pre-roll and post-roll (frame clamped), so joins overlap live shots; `assemble.ts` overlaps beats with six joins (push-left, push-left, whip-left, push-up, whip-left, cross-dolly) | `assemble.ts`, `build.sh` |
| 3D camera rig | `packages/compose/src/three/rig.ts` (arc-length spline, bell profile, damped look-at, no roll, `validateRig`) and `shutter.ts` (sub-frame motion blur on the 3D layer). Beat 4 rebuilt on it (headline contrast 5.08:1 worst case) | `packages/compose/src/three/` |
| Story layer | `Story`/`Beat` in the document, ops `set-beat`/`remove-beat`/`move-beat`, detectors STORY-PROOF/CLAIM/ARC/REAL/TIME, `kin story show/check/set/remove/move`, `kin animatic` (contact sheet of beat midpoints) | `crates/kinema-doc/src/story.rs`, `crates/kinema-checks/src/story.rs`, `crates/kinema-cli/src/story_cmd.rs` |
| Docs | `PLAN-QUALITY-AND-STUDIO.md` (diagnosis, dataset survey, plan, revisions 2 and 3), `FLAGSHIP-V3.md` (story-first remake brief), gaps G25 to G34 in `FLAGSHIP-V2-GAPS.md` | `docs/` |
| Assets | CC0 Poly Haven `Camera_01` (glTF 2k) and `studio_small_09_2k.hdr`, fetched into `flagship-v3/assets/` (12 files, 12.5 MB; **not committed**, `fetch.py` and `CREDITS.json` are) | `packages/compose/examples/flagship-v3/assets/` |

## What is true about quality (honest)

- Join strips (agent-run, I viewed joins 1 and 3 of 6): continuous pushes and whips, motion blur on whips, live incoming shots, no flash or
  dead frames. Four strips unviewed. Motion gate on that film: PASS, mean energy 0.052 (v1 was 0.0047).
- Beat 4 (3D) is better (smooth rig, headline legible) but **still bland**: grey instanced slabs, no depth of field, empty top band. The
  real fix is the glTF/HDRI work below.
- `kin ref motion` measures mean luma change on a 160x90 thumbnail, so it under-reads thin outlines and small text (G27). Do not treat the
  number as the story.
- Three MOTION-KINK warnings were reported at the two whip cuts; the threshold was loosened after that run and **the film has not been
  re-checked**.
- All sound judgements are unverified by ear. Sound take 2 is measured only (-14.0 LUFS, -2.29 dBTP, mono loss 0.36 dB).
- Everything below "Unfinished" is unbuilt: ears, eyes (flow-continuity measurement), calibration, Blender bridge, `kin assets`, music.

## Unfinished work

1. **glTF/HDRI/DOF agent** (id `a8219ce4ee0a387cc`, worktree `kinema-wt/glb`, branch `track/gltf-render`): died at the usage limit mid-way.
   - Committed `4b6d4c1`: `studio.ts` (glTF and HDR loaders gated by delayRender, studio lighting, shadow catcher, model normalise) and a
     read-only entry-folder asset server for bakes. Plus the asset fetch commit.
   - **Uncommitted** edits in `ThreeCanvas.tsx`, `three/index.ts`, `shutter.ts` (depth-of-field accumulation, partly written). `tsc` passed at
     the point it stopped.
   - Not done: aperture/focus DOF with joint sample jitter, the demo beat `flagship-v3/beat6.tsx` (Camera_01 hero shot), tests, G34.
   - Resume with `SendMessage` to that agent id after 1:30 pm, or finish it by hand. The assets are copied into that worktree (untracked).
2. Rebuild the flagship (`build.sh`) with everything merged and look at stills and strips; re-run `kin check` (expect only the earlier
   STAGGER warnings) and `kin ref motion --fps-sample 10`.
3. v3 build per `FLAGSHIP-V3.md`: `capture.sh` to capture real Kinema output as data, enter the seven beats with `kin story set`,
   `kin animatic`, **get the user's approval of the story**, then build beats (two agents, haiku, each starting with `kin brief`).
4. Type-check improvements: unmarked multi-line headlines are still judged line by line (the old B1 would have escaped without
   `data-block`); `MaskText` has no weight-emphasis option; the dim tagline is about 3:1 contrast.
5. Not built: eyes (flow continuity, luminance steps, rubric), calibration with the user's pairwise choices, Blender bridge on the server
   (Cycles on compute 6.0 is untested), `kin assets` search (P5), ears and music (parked), the studio (deferred).

## Server state (server, user `user`, SSH)

- **Strata stopped**: user service `strata-swift15-super` (the Ornith backend on :18081). `systemctl --user stop` was used, **not** disabled,
  so it starts again on reboot. Restart: `systemctl --user start strata-swift15-super`. Both P100s are free.
- Blender 5.2.3 at `~/blender_work/blender-5.2.3-linux-x64`. Disk 94% full (60 GB free).
- Public film at `https://server.example:8443/PATH/` (files in `~/kinema-flagship/site/`: `index.html`,
  `kinema-flagship-v2.mp4`, stills, `v1.html` keeps the old page; served by `serve.py` on 127.0.0.1:8812 under nohup, **does not survive
  a reboot**). It shows the film built before this session's pipeline work.

## Branches and worktrees (all under `projects/kinema-wt/`)

Merged and disposable: `skillport`, `transitions`, `motioncheck`, `typecheck`, `joins`, `camrig`, `story` and the older `track/*`. Remove
with `git worktree remove <path>` then delete the branch. **Keep `glb`** (unfinished). `v2b34` and `v2b567` are merged into
`track/flagship-v2` and disposable. `wip/shape-partial` and `worktree-agent-a51ae361e987eb0f8` are reference-only; do not merge.
Local output folders (not in the repo): `Downloads/kinema-flagship-v2/` (film-v3.mp4 is the sound-take-2 build, `joins/film.mp4` and its
`strips/` are the joins build, `seq/` is a 0.1x PNG sequence).

## How work was run (updated gotchas)

- Haiku agents only, two at a time, one git worktree per agent, never push, commit footer `🤖 Generated with Codebuff` and
  `Co-Authored-By: Codebuff <noreply@codebuff.com>`, no backticks in messages. Every agent should start with `kin brief --for "<task>"`.
- **Give each agent its own `CARGO_TARGET_DIR`** (`C:/Users/user/AppData/Local/Temp/kt-<name>`): a shared dir produced stale binaries twice.
- `KINEMA_COMPOSE_KC=<worktree>/packages/compose/bin/kc.ts` must be set when baking from a worktree, or `kin` loads the main checkout's renderer.
- Merge conflicts in `main.rs` and `FLAGSHIP-V2-GAPS.md` have been additive: keep both sides.
- A fresh worktree needs `bun install --frozen-lockfile` in `packages/compose`.
- Multi-line bash heredocs that contain backticks inside a quoted heredoc failed once; write scripts to a file with the Write tool instead.
- Detector design lessons: EASE-FLAT flags symmetric easing, so transitions use a biased bell (`bezier(0.65,0,0.25,1)`); short moves legitimately
  change speed by 6 to 8 percent of peak per frame divided by moving frames; style mixes must be compared only between co-visible runs.
- Full film build takes about 10 to 20 minutes (`build.sh`; env `FLAGSHIP_OUT`, `FLAGSHIP_MP4`; needs `KIN` or the main release binary).

## Open questions for the user

1. Is the 7-beat story in `FLAGSHIP-V3.md` right (hook, typed ops with undo, self-checking, determinism, velocity-matched transitions,
   smooth camera, call to action)?
2. Music: supplied or paid library, Openverse/FMA CC0 and CC-BY, commission, or draft-only generation? (Parked; research in the plan.)
3. Strata: keep it stopped until the 3D and audio-model work is finished, or restart on a schedule?
4. OK to download a roughly 16 GB audio model to the server (60 GB free) when audio resumes?
5. Willing to rate about 30 clips (audio) and about 20 to 30 visual A/B pairs for calibration, when those exist?

## Contracts that must not drift (unchanged)

Headless and agent-only; one typed document; stateless calls with CAS writes; errors `{code, message, hint, fix_op, doc}`, every op has an
inverse; determinism (integer frames, no wall clock, no ambient randomness); optimisations pixel-identical unless the old behaviour was a bug;
commit footer verbatim; never push; PLAN-ORIGINAL wins; Remotion stays out of the dependency tree. The story field is optional so old documents
and golden hashes are unchanged.

## Verification commands

```
export PATH="$USERPROFILE/.cargo/bin:$PATH"
cd projects/kinema
cargo test --no-fail-fast
cargo clippy --all-targets -- -D warnings
cargo build --release
cd packages/compose && bun install --frozen-lockfile && bun test && bunx tsc --noEmit
```

Baseline on main at `27c43cf`: 760 Rust tests passed, 0 failed; clippy clean; release OK.
