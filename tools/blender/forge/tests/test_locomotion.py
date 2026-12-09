"""Locomotion cycles: loops close, feet stay planted, strides rank by speed."""

import _path
import bpy

from forge import checks, motion, skeleton, spec

bpy.ops.wm.read_factory_settings(use_empty=True)
s = spec.load(_path.SPEC)
rig = skeleton.build(s)
wanted = ("idle", "walk", "run", "sprint", "crouch_walk")
clips = {c.name: c for c in s.clips if c.name in wanted}
actions = {a.name: a for a in motion.build_all(s, rig, only=wanted)}
assert set(actions) == set(wanted), set(actions)

for name in wanted:
    problems = checks.clip(rig, actions[name], clips[name])
    assert problems == [], f"{name}: {problems}"

stride = {n: actions[n]["stride_m"] for n in ("walk", "run", "sprint")}
assert stride["walk"] < stride["run"] < stride["sprint"], stride


def pelvis_track(action):
    rig.animation_data.action = action
    start, end = (int(f) for f in action.frame_range)
    out = []
    for f in range(start, end + 1):
        bpy.context.scene.frame_set(f)
        out.append(rig.pose.bones["pelvis"].head.copy())
    return out


idle = pelvis_track(actions["idle"])
drift = max((p - idle[0]).length for p in idle)
assert drift < 0.02, f"idle pelvis moves {drift:.3f} m (breathing only)"
assert (idle[-1] - idle[0]).length < 0.001, "idle returns to start"

walk = pelvis_track(actions["walk"])
walk_z = sum(p.z for p in walk) / len(walk)
crouch = pelvis_track(actions["crouch_walk"])
crouch_z = sum(p.z for p in crouch) / len(crouch)
assert crouch_z <= 0.85 * walk_z, f"crouch pelvis {crouch_z:.3f} vs walk {walk_z:.3f}"
print("PASS test_locomotion", {n: round(v, 3) for n, v in stride.items()})
