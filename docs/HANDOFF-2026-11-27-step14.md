# Handoff 2026-11-27: step 14 (figures, rigging, crowds)

Branch `track/flagship-v8`, nothing pushed. Order (owner, 2026-11-26): dance-scene needs first.
After step 14 comes step 11 (path tracer), then 10 (sound), the other tune-ups, then 8, 9, 12, 15-17.
M1 (Nataraja) itself stays on hold.

## Done

| Item | Commit | What |
| --- | --- | --- |
| Figures | ff6a3a3 | `Figure` (action strips with crossfades, root motion keep or in-place), `twoBoneIK`, `jointFolds`; checks FOOT-SLIDE, ROOT-DOUBLE, JOINT-LIMIT; lab `examples/figure-lab` (CC0 RobotExpressive, bronze living statue). |
| Manifest fix | ff6a3a3 | The renderer dropped every coverage field except `objects` and `vfx`, so SIM-*, GLITCH-OVERUSE and the figure checks had no data in real bakes. Fixed and verified with real bakes. |
| Lab state fix | ff6a3a3 | Labs kept state in an object made per render; a sequence render's re-render lost it (useRef now). |
| `kin rig` | 285ff70 | `kin rig mannequin` (CC0 19-bone skinned mannequin), `kin rig retarget` (GLB/BVH/FBX to a rig by normalised names; rest-relative world rotation; hips travel from the clip's first frame; foot-slide estimate). |
| Render errors | 285ff70 | Errors thrown in effects (setup/update) were dropped and left a blank white frame; `seek` now throws them (RENDER_FAILED with the message); stills report `page_errors`. |
| Crowds (M5) | cc5622d | `bakeCrowd` (path graph, lanes, time-to-collision avoidance), `walkSpeedOf` (walk speed measured from the clip), `CrowdView`; lab `examples/crowd-lab`. |
| UniRig setup | cc5622d | `tools/rig/unirig_setup.sh`: Python 3.11 venv in `~/unirig/.venv`, PyTorch 2.4.1 cu118 (P100 sm_60 works), spconv 2.3.8, bpy 4.2; no FlashAttention (its sdp call falls back to the math kernel). |

Retarget note: the robot's head tilt does carry over (26.2 degrees in both, measured in Blender); the
mannequin's sphere head hides it on screen.

## Not done / decided

- **P23-P26 (2D rigging, rubber-hose limbs, 2D physics, 2D lip sync) skipped**: the owner dropped 2D
  after the v7 review, and P25 needs a new npm dependency (Rapier), which needs approval. Ask before
  building any of them.
- Realistic bodies (L3.1-L3.4, MakeHuman/MPFB2, skin, hair) stay gated (licence checks, L3.6 face gate).
- A BVH source test (CMU mocap: check its terms first) has not been run; the retargeter was tested
  GLB to GLB.
- `kin rig retarget --remote` needs the target already on the server (only the source is copied).

## UniRig first test

Kinema's CC0 mannequin with its rig and weights removed (`tools/rig/unirig_test.sh`), on one P100:

| Stage | Time | Result |
| --- | --- | --- |
| skeleton (350M autoregressive model) | 141 s, first run includes the model download | 28 bones, one root: 6-bone spine to the head, clavicle, upper arm, forearm, hand and 3 finger bones per side, thigh, shin, foot, toe per side. Joints land where the real ones are (knees at 0.48 m, ankles 0.11 m, shoulders 1.41 m on a 1.5 m figure). |
| skin (PTv3) | 37 s | at most 4 influences per vertex; 42 of 2914 vertices (1.4%) unweighted. |
| merge | 4 s | `~/unirig/out/mannequin_rigged.glb` (168 KB). |

Posed check (`tools/rig/unirig_inspect.py`, Workbench): knees bend at the knee and the shins follow as
rigid parts; arms swing from the shoulder. Bone names are `bone_0..27`, so `kin rig retarget` needs a
name map for UniRig rigs (its auto-map works on canonical names only).

Getting it to run on Pascal: FlashAttention cannot build for sm_60. `tools/rig/flash_attn_shim/` is a
stand-in package: `modules/mha.py` (the MHA class with the same parameter names, on PyTorch SDPA) and
`varlen.py` (`flash_attn_varlen_qkvpacked_func`, batched by sequence length, checked against
reference attention). The skin model's PTv3 calls the varlen function directly even with
`flash: False` in its config, so the shim needs both. `tools/rig/unirig_patch.sh` installs it and
switches the skeleton model to SDPA; it is idempotent.

Open: the 1.4% unweighted vertices (assign them to the nearest bone in the merge, or a smoothing
pass); try a sculpted figure (M1 scans) once Nataraja is unblocked; a canonical-name map so
retarget auto-maps UniRig bones.
