"""Every move clip the game plays: present, timed like the game, in place."""

import _path
import bpy

from forge import checks, motion, skeleton, spec

bpy.ops.wm.read_factory_settings(use_empty=True)
s = spec.load(_path.SPEC)
assert checks.coverage(s) == [], checks.coverage(s)
rig = skeleton.build(s)
names = tuple(checks.moves())
clips = {c.name: c for c in s.clips if c.name in names}
acts = {a.name: a for a in motion.build_all(s, rig, only=names)}
assert set(acts) == set(names), set(names) - set(acts)
problems = {n: checks.clip(rig, acts[n], clips[n]) for n in names}
problems = {n: p for n, p in problems.items() if p}
assert not problems, problems


def pelvis_turn(name):
    """Total pelvis pitch and roll swept over a clip, turns."""
    import math

    act = acts[name]
    rig.animation_data.action = act
    start, end = (int(f) for f in act.frame_range)
    pitch = roll = 0.0
    prev = None
    for f in range(start, end + 1):
        bpy.context.scene.frame_set(f)
        q = rig.pose.bones["pelvis"].matrix.to_quaternion()
        if prev is not None:
            d = q @ prev.inverted()  # the turn about armature axes
            if d.w < 0:  # the same turn the short way round
                d = d.__class__((-d.w, -d.x, -d.y, -d.z))
            axis, angle = d.axis, d.angle
            pitch += axis.x * angle
            roll += axis.y * angle
        prev = q
    return pitch / (2 * math.pi), roll / (2 * math.pi)


# Flips and rolls turn the body all the way round, the way the camera does.
for name in ("roll", "flip_front", "land_roll"):
    assert abs(pelvis_turn(name)[0] + 1) < 0.1, (name, pelvis_turn(name))
assert abs(pelvis_turn("flip_back")[0] - 1) < 0.1, pelvis_turn("flip_back")
assert abs(abs(pelvis_turn("flip_left")[1]) - 1) < 0.1, pelvis_turn("flip_left")
assert abs(abs(pelvis_turn("flip_right")[1]) - 1) < 0.1, pelvis_turn("flip_right")
print("PASS test_moves")
