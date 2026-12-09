"""Combat and work clips."""

import _path
import bpy

from forge import checks, motion, skeleton, spec
from forge.motion.kit import FPS

bpy.ops.wm.read_factory_settings(use_empty=True)
s = spec.load(_path.SPEC)
rig = skeleton.build(s)
names = ("aim_rifle", "fire", "melee", "hit_front", "hit_back", "die", "interact", "dig", "craft")
clips = {c.name: c for c in s.clips if c.name in names}
acts = {a.name: a for a in motion.build_all(s, rig, only=names)}
assert set(acts) == set(names), set(acts)
for n in names:
    assert checks.clip(rig, acts[n], clips[n]) == [], (n, checks.clip(rig, acts[n], clips[n]))
assert clips["dig"].loop and clips["aim_rifle"].loop


def frames(a):
    start, end = (int(f) for f in a.frame_range)
    return start, end


def pose_at(action, frame):
    rig.animation_data.action = action
    bpy.context.scene.frame_set(frame)
    return {pb.name: pb.matrix.to_quaternion() for pb in rig.pose.bones}


start, end = frames(acts["fire"])
assert (end - start) / FPS <= 0.2, (end - start) / FPS
after = pose_at(acts["fire"], end)
aim = pose_at(acts["aim_rifle"], frames(acts["aim_rifle"])[0])
worst = max(after[b].rotation_difference(aim[b]).angle for b in aim)
assert worst < 0.0175, f"fire ends {worst:.3f} rad from the aim pose"


def head_shift(action):
    a, b = frames(action)
    rig.animation_data.action = action
    bpy.context.scene.frame_set(a)
    y0 = rig.pose.bones["head"].head.y
    bpy.context.scene.frame_set((a + b) // 3)
    return rig.pose.bones["head"].head.y - y0


front, back = head_shift(acts["hit_front"]), head_shift(acts["hit_back"])
assert front < -0.03 and back > 0.03, (front, back)

a, b = frames(acts["die"])
rig.animation_data.action = acts["die"]
tail = []
for f in range(b - max(1, (b - a) // 10), b + 1):
    bpy.context.scene.frame_set(f)
    tail.append(rig.pose.bones["pelvis"].head.copy())
assert tail[-1].z < 0.4, f"pelvis at {tail[-1].z:.2f} m after dying"
assert max((p - tail[-1]).length for p in tail) < 0.005, "the dead lie still"
print("PASS test_combat_work")
