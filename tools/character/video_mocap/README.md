# Video mocap: real dance from a video, as a clean BVH

Built 2026-12-21 for the Shiv Tandav scene: the hand-keyed pose list in `build_tandava_master.py` did not
look like a Tandava, so the motion now comes from a real performance on video.

```
setup.sh                                  # once
run.sh <video or url> <work_dir>          # 2D + 3D for every shot, check render; pick the dance segments
run.sh <video or url> <work_dir> 7 8 9    # gate, repair, BVH, stitch, check renders
```

Pipeline (all Apache/MIT/BSD code, runs on the P100 box):

| Stage | File | What |
| --- | --- | --- |
| 2D pose | `pose2d.py` | RTMW whole-body (133 points: body, feet, hands, face) on every frame, all people (rtmlib, CPU ~0.28 s/frame on Pascal). |
| Track + 3D | `lift3d.py` | IoU tracking, split at cuts, keep runs with the whole body visible, convert to H36M-17, lift with MotionBERT (in-the-wild lite checkpoint, flip-averaged). |
| Gate + repair | `qc_clips.py` | Repairs a limb bone that collapses for <=8 frames (bone pointing at the camera); drops frames with long bone failures, joint JUMPs, COLLAPSE, legs OUT-OF-FRAME, close-ups (SCALE-JUMP vs clip median), FAST-CAMERA (whip pans / rushes), LOW-2D. No knee-axis test: classical turnout (aramandi) is real. |
| BVH | `j3d_to_bvh.py` | 17-joint humanoid (Hips, Spine, Chest, Neck, Head, arms, legs), Y up, metres; knee/elbow hinge poles for stable twist; feet on the floor; FK self-check (direction error per bone, expect ~0.01 deg). |
| Stitch | `stitch_bvh.py` | One skeleton (median offsets); keeps every captured frame and inserts eased transitions sized so no limb exceeds `--vmax` (3 m/s). |
| Check | `render_check.py`, `render_bvh.py` | Source shot + 2D points beside the skeleton rebuilt *from the BVH file*; limb speed at joins vs inside clips. |

First run (Ramayana "Ravana Tandav", T-Series, personal use only): 29 tracked runs -> 11 picked by eye -> 9
clean clips after the gate = 10.5 s of captured dance, 14.0 s with transitions; joins 3.3-6.5 m/s vs the
dance's own 95th percentile 5.0 m/s; imports in Blender 5.2 (`import_anim.bvh`, 17 bones).

Not done yet: fingers/mudras (RTMW gives 2D hand points, not yet turned into finger rotations), foot
pitch/toes (H36M has no toes; leg IK in `mocap_retarget.py` handles contact), four-arm layering, and
retargeting onto a new Shiva body (the current Hunyuan mesh has the legs fused by the dhoti).
Licence note: MotionBERT/RTMW are fine for any use; the motion inherits the source video's rights.
