# Flagship v3 data

Real kin output for the seven beats in `docs/FLAGSHIP-V3.md`. Nothing here is typed by hand. Regenerate
with:

    bash packages/compose/examples/flagship-v3/capture.sh   (beats 1 to 6)
    bash packages/compose/examples/flagship-v3/story.sh      (story and animatic)

Both run in a fresh temp directory at 60 fps, print scrubbed JSON (`ms`, `time`, `runtime` removed; temp
paths replaced by `<work>`), and write only into this folder. `KIN=<path>` overrides the binary.
Op inputs are in `../ops/`, and `../ops.ts` is the JSON helper. The 06 file is written by `../rig-kinematics.ts`.

| File | Beat | What it is | Produced by |
|---|---|---|---|
| 01-kin-new.json | 1 | `kin new film`: `ok: true`, `version: 0`, doc hash `dd7f99f4...` | `kin new film` |
| 01-render-frame0.json | 1 | Frame 0 of the film project: timecode `00:00:00:00`, size 1920x1080, `sha256` `4ea01b52...` | `kin render --project film --frame 0` |
| 02-apply-1-stage.json ... 02-apply-5-tile.json | 2 | One `kin apply` per code line: stage card, square, circle, ring, play tile. Each result has `applied[0].inverse` (a delete-layer op) and `version` 3 to 7 | `kin apply --ops ../ops/beat2-*.json` |
| 02-undo-ring-inverse-op.json | 2 | The inverse op kin returned for the ring: `delete-layer` on `ring` | `ops.ts inverse` on the ring apply result |
| 02-undo-apply.json | 2 | Applying that inverse: `version` 8, the ring is gone | `kin apply` with the inverse op |
| 03-check-before.json | 3 | `kin check` on a broken join at 60 fps: TRANS-ONESIDED (error, shot-a moves, shot-b still at 1.0 to 1.4 s) and TRANS-STROBE x3 (warn, 267 to 360 px per frame at shutter 0), plus SHUTTER x3 | `kin check --project join` |
| 03-fix-1-push-entrance-op.json | 3 | The fix op: restores shot-b's push entrance (merged with its whip keys) | `kin transitions apply push-left`, keep shot-b |
| 03-fix-2-whip-shutter-op.json | 3 | The fix op: `comp:main/shutter` to 360 | `kin transitions apply whip-left`, keep the shutter |
| 03-check-after.json | 3 | `kin check` after both fixes: `ok: true`, zero defects | `kin check --project join` |
| 04-render-a.json | 4 | Frame 120 of the beat 2 project, `sha256` `c22c2c49...`, `frame_hash` `9b27afe9...` | `kin render --project beat2 --frame 120` |
| 04-render-b.json | 4 | The same frame rendered from a copy of the project: same `sha256` and `frame_hash` | `kin render --project beat2-copy --frame 120` |
| 04-frame-a.png, 04-frame-b.png | 4 | The two renders of frame 120 | as above |
| 04-sha256sum.txt | 4 | `sha256sum` of the two PNG files: both `e4c1fc67...`. These are file hashes; kin's `sha256` field is a different value (see the gaps log) | `sha256sum` |
| 05-transitions-show-push-left.json | 5 | The push-left recipe: entrance and exit keyframes, ease `bezier(0.65,0,0.25,1)`, 0.4 s, 6 overlap frames | `kin transitions show push-left` |
| 05-transitions-apply-push-left.json | 5 | The apply result for a push at 1.0 s on two shots: `continuity` with `speed_match_error` 0, `opacity_match_error` 0, `peak_px_s` 16087.9; shutter 180 | `kin transitions apply push-left --project push` |
| 06-rig-kinematics.json | 6 | Skyline beat 6 camera rig (`beat6-rig.ts`) at 60 fps over 210 frames (180 move, 30 hold): `ok: true`, no problems, peak speed 4.464 world units per second, peak acceleration 4.847, `speed` per frame (209 values) | `bun rig-kinematics.ts` (calls `kinematics` and `validateRig` in `src/three/rig.ts` on `BEAT6_RIG`) |
| story.json | story | The seven beats as `kin story show` returns them (times in seconds) | `story.sh` |
| story-check.json | story | `kin story check`: 7 beats, 0 errors, 0 warnings | `story.sh` |
| animatic.json, animatic.png | story | `kin animatic` on the story project (28.0 s comp, no content): seven grey placeholder tiles | `story.sh` |

Notes on the captures:

- Every project is set to 60 fps with `set-prop fps` (kin new defaults to 30). The 30 fps runs gave different
  check results (a MOTION-KINK warning on the whip after the push), so the data is the 60 fps run.
- The beat 2 ring is stroke only (no fill), and the play tile is cobalt on the cobalt square, so it reads as a notch.
  That is a design question for the beat, not a capture error.
