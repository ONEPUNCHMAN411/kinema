# Flagship v3: tooling gaps and honest limits (wave 1: capture, story, animatic)

Each entry: what was tried, the exact command, what happened, severity, suggested fix. Severity:
high = blocks the film or a gate, or makes a gate pass wrongly; medium = costs quality or time or
misleads; low = cosmetic or convenience.

## Story and animatic

### G-V3-01. `kin story` takes seconds, the brief gives frames (low)
- Tried: enter the seven beats from the FLAGSHIP-V3 table, which is in frames at 60 fps (1680 total).
- Command: `kin story set b1-hook --role hook ... --start 0.0 --duration 3.5 --project story -o op.json`
- Result: `--start` and `--duration` are seconds (`Beat.start` is "Start time in seconds"). The table was
  converted by hand (0, 3.5, 8.5, 13.0, 17.0, 21.5, 25.0 s; durations 3.5, 5, 4.5, 4, 4.5, 3.5, 3).
- Suggested fix: say seconds in the brief, or accept `--start-frame` and `--duration-frame` at a given fps.

### G-V3-02. `kin new` cannot set the frame rate (medium)
- Tried: `kin new film` to get a 60 fps film.
- Command: `kin new film` then `kin apply --ops ops/fps60.json` (`set-prop path=fps value=[60,1]`).
- Result: the starter is 30 fps. Every project in the capture needs the extra op. The check thresholds
  depend on fps, so the same join gives different findings at 30 and 60 fps (see G-V3-09).
- Suggested fix: `kin new <dir> --fps 60` (and a `--duration` option).

### G-V3-03. Story check passes a story whose comp is shorter than the story (high)
- Tried: first `story.sh` run, with the starter `main` comp still at 5.0 s and seven beats totalling 28.0 s.
- Command: `kin story check --project story`
- Result: `ok: true`, 0 errors, 0 warnings, while the beats run to 28.0 s on a 5.0 s comp. STORY-TIME
  compares beats with comps only when a beat names a `comp`, and none did, so the mismatch was invisible.
- Suggested fix: when a story is present, STORY-TIME compares the last beat's end with the main comp's
  duration (error when the story runs past the comp, warning when the comp runs past the story).

### G-V3-04. Animatic clamps beats past the end of the comp, silently (medium)
- Tried: `kin animatic --project story --comp main -o animatic.png` with the 5.0 s comp.
- Command: as above; result in `data/animatic.json` of that run.
- Result: beats 2 to 7 all sampled frame 299 (the last frame of the 5 s comp) with no warning. Their
  `frame` values were clamped to `frames_total - 1` (`story_cmd.rs`, `min(frames_total - 1)`).
  The contact sheet would look like six copies of one frame, which is what happened in this run.
- Suggested fix: report `clamped: true` per beat and a top-level warning; error when a beat's midpoint is
  past the comp's end.

### G-V3-05. STORY-REAL passes on the proof kind alone (medium)
- Tried: `kin story check` on the seven beats, none of which has a comp or a built frame.
- Command: `kin story check --project story` (output in `data/story-check.json`).
- Result: 0 defects. STORY-REAL counts `artifact`, `cause-effect` and `number` as real output. Nothing checks
  that `proof.ref` exists, or that a comp shows it. The beat 6 conflict below passes this gate.
- Suggested fix: STORY-REAL should require either a comp that renders the proof or a `proof.ref` that
  resolves to a file in the project.

### G-V3-06. Beat 6 is not what the approved story says (story finding, high)
- Tried: read `flagship-v3/beat6.tsx` against the approved beat 6 row.
- Result: the approved row is a skyline of matte slabs with an inset speed plot and no headline. The merged
  file is a 4.0 s Camera_01 hero shot with the headline "Sharp where it counts." It also runs 0.5 s longer
  than the 3.5 s slot. Not rewritten here; the proposed edit is in the wave report.

## Engine

### G-V3-07. A stale ops file silently removes an earlier join (high)
- Tried: generate the whip-left ops, then apply the push-left ops, then apply the whip ops.
- Command: `kin transitions apply whip-left --project join --comp main --out shot-b --in shot-c --at 3.0 -o whip.json`
  (generated before the push was applied), then `kin apply --project join --ops whip.json`.
- Result: `set-prop` on `transform.position` replaces the whole property, so the push's shot-b entrance
  keys were gone. `kin check` then reported TRANS-ONESIDED with `still: shot-b` at 1.0 to 1.4 s. Nothing
  warned at apply time. `kin apply --expect-version` exists; whether it would have refused this file was not tested.
  The transition ops file does not record the version it was planned against.
- Suggested fix: generated transition ops carry the `doc_hash`/`version` they were planned against, and
  `apply` refuses a mismatch; or the apply of a keyframed property merges with the keys already there.

### G-V3-08. A later exit on a layer with an earlier entrance uses one ease for both (medium)
- Tried: push-left at 1.0 s (entrance and exit of shot-b), then whip-left at 3.0 s exiting shot-b.
- Command: `kin transitions apply whip-left ... -o whip.json`, then `grep ease whip.json`.
- Result: the merged `kf` track has one `ease` (the whip's `bezier(0.7,0,0.25,1)`), so the push's entrance
  segment no longer uses the push ease. That is one cause of the MOTION-KINK finding below.
- Suggested fix: keep an ease per keyframe segment, which `kf` already allows, and let the planner write the
  ease of each new segment rather than overwriting the track's one ease.

### G-V3-09. MOTION-KINK on a push-then-whip chain at 30 fps, clean at 60 fps (medium)
- Tried: the canonical chain (push-left full, then whip-left full), at the `kin new` default of 30 fps and then at 60 fps.
- Command: `kin check --project join --comp main`
- Result at 30 fps: MOTION-KINK on shot-b at frame 94 (speed 280 to 715 px per frame, `kinks: 1`).
  Result at 60 fps: zero defects. The beat 3 "after" state in `data/03-check-after.json` is the 60 fps run.
  The handoff reported three MOTION-KINK warnings on the v2 whip cuts, so this may be the same issue.
- Suggested fix: find why a 30 fps whip on a four-keyframe track shows a one-frame speed doubling
  (`crates/kinema-checks/src/motion.rs`, `speeds_at`), and whether the motion sampler or the detector is at fault.

### G-V3-10. `kin <verb> --help` does not print help (medium)
- Tried: `kin apply --help`, `kin story --help`, `kin animatic --help`, `kin new --help`.
- Result: `apply`, `story` and `animatic` returned `no-project` errors. `kin new --help` returned `ok: true`
  and a doc path in the current directory, so `--help` was read as a project name. (The agent ran it from a
  temp directory and did not confirm where that doc was written.) `kin --help` printed the verb list;
  `kin transitions --help` printed the transition list, not its usage.
- Suggested fix: each verb answers `--help` with its usage and its args (the `capabilities` verb already has them),
  and `kin new --help` never creates anything.

### G-V3-11. Two hashes for one frame, and the `sha256` field is not the file hash (medium)
- Tried: render frame 120 twice, then `sha256sum` on the two PNG files.
- Command: `kin render --project beat2 --frame 120 -o frame-a.png`, then `sha256sum frame-a.png frame-b.png`.
- Result: the two renders agree on `sha256` (`c22c2c49...`) and `frame_hash` (`9b27afe9...`). The PNG file
  hash is `e4c1fc67...`. The output does not say what `sha256` hashes (pixels, or the buffer before encoding),
  so "same pixels" has no stated definition.
- Suggested fix: name the field (`pixels_sha256`), and document what it hashes next to `frame_hash`.

### G-V3-12. Render and check output carry wall-clock keys (low)
- Tried: `kin render` twice on the same frame.
- Result: `ms` and `time` change between runs. `capture.sh` removes them with `ops.ts scrub`, so the saved files
  are reproducible, but the tool output is not.
- Suggested fix: put timings behind `--timing`, so default output is reproducible.

### G-V3-13. `set-prop` on a stroke-only ellipse needs no `color` key, which the schema does not say (low)
- Tried: a ring as `shape.kind: ellipse` with `stroke` and no `color`.
- Result: it worked (`02-apply-4-ring.json`), and the inverse keeps `stroke` and omits `color`. The schema does not
  show this example.
- Suggested fix: add the ring example to `kin schema` or the docs.

## Capture and rig

### G-V3-14. The rig config is not exported from beat6.tsx, so the capture copies it (low)
- Tried: call `validateRig` and `kinematics` on the beat 6 rig from a script.
- Result: `RIG` in `flagship-v3/beat6.tsx` is a module-private constant. `rig-kinematics.ts` copies its values, with
  a comment to keep them in step. A change to beat 6 will not reach the data without a manual edit.
- Suggested fix: move `RIG` and `PATH` into a small `flagship-v3/rig-config.ts` that both the beat and the script import.

### G-V3-15. The animatic's contact sheet has an empty eighth cell (low)
- Tried: `kin animatic` for seven beats.
- Result: the sheet is a 4 by 2 grid with the eighth cell left dark. It is only cosmetic.
- Suggested fix: size the grid to the beat count.

## Not verified

- The beat 2 play tile is the same cobalt as the square, so it reads as a notch in the frame, not as a play
  symbol. That is a design decision for the beat, not checked against the storyboard.
- No beat has been built, so the animatic has no real frames. Every tile is a grey placeholder by design.
