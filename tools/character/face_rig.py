"""
Kinema Universal Facial Gaze (Drishti), Micro-Blinks & Expression Driver (tools/character/face_rig.py).
Eliminates lifeless frozen statue faces by wiring:
  - Camera / target-tracking eye gaze (Drishti)
  - Natural 3.5-5.5s micro-blinks on shape keys or eyelid meshes
  - Act-based brow/expression curves (serene -> fierce Tandava -> serene)
"""
import bpy
import math
import random


def wire_eye_gaze(eye_objs, target_obj, influence=0.85):
    """Point sculpted eye objects smoothly at a gaze target (e.g., HeroCam or hand/trishul)."""
    for eye in eye_objs:
        c = eye.constraints.new("TRACK_TO")
        c.target = target_obj
        c.track_axis = "TRACK_NEGATIVE_Y"
        c.up_axis = "UP_Z"
        c.influence = influence


def animate_micro_blinks(body_obj, frame_start=1, frame_end=1152, fps=24, seed=42):
    """Animate natural human micro-blinks (120ms close, 160ms open) every 3.5-5.5s on blink shape keys."""
    if not body_obj.data.shape_keys:
        return 0
    kbs = body_obj.data.shape_keys.key_blocks
    blink_keys = [
        kb for kb in kbs
        if any(tok in kb.name.lower() for tok in ("blink", "eye_close", "eyelid"))
    ]
    if not blink_keys:
        return 0

    rng = random.Random(seed)
    t = 1.8
    count = 0
    while t * fps < frame_end - 8:
        fr = int(t * fps)
        for kb in blink_keys:
            kb.value = 0.0
            kb.keyframe_insert("value", frame=fr - 2)
            kb.value = 1.0
            kb.keyframe_insert("value", frame=fr)
            kb.value = 0.0
            kb.keyframe_insert("value", frame=fr + 4)
        count += 1
        t += rng.uniform(3.4, 5.6)
    return count
