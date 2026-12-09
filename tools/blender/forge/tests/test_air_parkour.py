"""Jumps, falls, landings and parkour."""

import _path
import bpy
from mathutils import Vector

from forge import checks, motion, skeleton, spec
from forge.motion.kit import FPS

bpy.ops.wm.read_factory_settings(use_empty=True)
s = spec.load(_path.SPEC)
rig = skeleton.build(s)
names = ("jump", "fall", "land_soft", "land_hard", "climb", "mantle", "slide", "vault")
clips = {c.name: c for c in s.clips if c.name in names}
acts = {a.name: a for a in motion.build_all(s, rig, only=names)}
assert set(acts) == set(names), set(acts)
for n in names:
    assert checks.clip(rig, acts[n], clips[n]) == [], (n, checks.clip(rig, acts[n], clips[n]))


def seconds(a):
    start, end = a.frame_range
    return (end - start) / FPS


assert abs(seconds(acts["mantle"]) - 0.45) <= 0.02, seconds(acts["mantle"])
assert abs(seconds(acts["slide"]) - 0.8) <= 0.02, seconds(acts["slide"])


def track(action, bone, end=False):
    rig.animation_data.action = action
    start, stop = (int(f) for f in action.frame_range)
    out = []
    for f in range(start, stop + 1):
        bpy.context.scene.frame_set(f)
        pb = rig.pose.bones[bone]
        out.append((pb.tail if end else pb.head).copy())
    return out


def dip(action):
    zs = [p.z for p in track(action, "pelvis")]
    return zs[0] - min(zs)


assert dip(acts["land_hard"]) > dip(acts["land_soft"]) + 0.05, (dip(acts["land_hard"]), dip(acts["land_soft"]))

m = acts["mantle"]
ledge = Vector(m["ledge"])
rise = m["rise_m"]
hands = track(m, "hand_l")  # the wrist: where the grip is placed
n = len(hands) - 1
for i, h in enumerate(hands[: int(0.4 * n) + 1]):
    t = i / n
    k = min(t / 0.6, 1.0)
    want = ledge - Vector((0, 0, rise * k * k * (3 - 2 * k)))
    assert (h - want).length <= 0.05, f"mantle frame {i}: hand {h} vs ledge {want}"
print("PASS test_air_parkour")
