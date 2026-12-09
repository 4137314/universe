"""Combat: aim, fire, melee, hits and death."""

import math

from mathutils import Vector

from . import kit, posture
from .posture import Body, curve

DURATION = {"aim_rifle": 2.0, "fire": 0.15, "melee": 0.6, "hit_front": 0.35,
            "hit_back": 0.35, "die": 1.0}
# Rifle grip: trigger hand under the cheek, support hand along the barrel.
TRIGGER = Vector((-0.06, 0.42, 1.36))
SUPPORT = Vector((0.04, 0.72, 1.3))


def aim(rig, u, kick=0.0):
    """Shouldered rifle, bladed stance, a breath of sway; `kick` (0..1)
    drives the recoil."""
    breath = 0.004 * kit.wave(u)
    back = Vector((0, -0.06 * kick, 0.035 * kick + breath))
    b = Body(pelvis_rot=posture.pelvis(pitch=0.06, yaw=0.2), pelvis_offset=Vector((0, 0, -0.04)))
    b.feet["l"] = (posture.heel(rig, "l") + Vector((0.02, 0.14, 0)), None, 0.0)
    b.feet["r"] = (posture.heel(rig, "r") + Vector((-0.04, -0.12, 0)), None, 0.0)
    b.hands["r"] = (TRIGGER + back, TRIGGER + Vector((-0.6, -0.2, -0.4)))
    b.hands["l"] = (SUPPORT + back, SUPPORT + Vector((0.5, 0, -0.5)))
    posture.look(b.local, spine=0.04 - 0.1 * kick, head=-0.06, yaw=-0.2)
    posture.tail(b.local, lift=0.1, yaw=0.05 * kit.wave(u, 1, 0.3))
    return b


def _melee(rig, t):
    twist = curve(t, [(0, 0.0), (0.35, 0.5), (0.55, -0.55), (1, 0.0)])
    b = Body(pelvis_rot=posture.pelvis(pitch=curve(t, [(0, 0.0), (0.55, 0.3), (1, 0.0)]), yaw=0.4 * twist),
             pelvis_offset=Vector((0, 0, -curve(t, [(0, 0.0), (0.55, 0.12), (1, 0.0)]))))
    step = curve(t, [(0, 0.0), (0.45, 0.25), (1, 0.0)])
    b.feet["l"] = (posture.heel(rig, "l") + Vector((0, step, 0)), None, 0.0)
    rest = posture.wrist(rig, "r")
    path = [(0, rest), (0.35, Vector((-0.3, -0.1, 1.6))), (0.55, Vector((0.1, 0.75, 1.05))), (1, rest)]
    at = curve(t, path)
    b.hands["r"] = (at, at + Vector((-0.6, -0.3, 0.0)))
    posture.arms(b.local, curve(t, [(0, 0.0), (0.35, 0.6), (0.55, -0.3), (1, 0.0)]), 0.0, abduct=0.3, elbow=1.0)
    posture.look(b.local, spine=0.15, yaw=-0.6 * twist, head=-0.1)
    posture.tail(b.local, lift=0.2, yaw=-twist)
    return b


def _hit(rig, t, front):
    push = curve(t, [(0, 0.0), (0.3, 1.0), (1, 0.0)]) * (-1 if front else 1)
    b = Body(pelvis_rot=posture.pelvis(pitch=0.15 * push), pelvis_offset=Vector((0, 0.05 * push, -0.03 * abs(push))))
    for side in ("l", "r"):
        b.feet[side] = (None, None, 0.0)
    posture.arms(b.local, -0.5 * push, -0.5 * push, abduct=0.3 + 0.2 * abs(push), elbow=0.5)
    posture.look(b.local, spine=0.35 * push, head=0.3 * push)
    posture.tail(b.local, lift=0.3 * abs(push), yaw=0.2 * push)
    return b


def _die(rig, t):
    k = curve(t, [(0, 0.0), (0.25, 0.25), (0.75, 1.0), (1, 1.0)])
    b = Body(pelvis_rot=posture.pelvis(pitch=-1.45 * k * k),
             pelvis_offset=Vector((0, -0.35 * k, -0.86 * k)))
    for side, sx in (("l", 1), ("r", -1)):
        out = posture.heel(rig, side) + Vector((sx * 0.12 * k, 0.55 * k, 0.03 * k))
        b.feet[side] = (out, Vector((0, 0.8 * k, -1 + 0.6 * k)), 0.3 * k)
    posture.arms(b.local, -0.4 * k, -0.6 * k, abduct=0.3 + 0.9 * k, elbow=0.3 + 0.4 * (1 - k))
    posture.look(b.local, spine=-0.2 * k, head=0.5 * k)
    posture.tail(b.local, lift=0.5 * k, yaw=0.2 * k)
    return b


def build(rig, clip_spec):
    name = clip_spec.name
    n = kit.frames(clip_spec.params.get("duration", DURATION[name]))
    if name == "aim_rifle":
        return posture.keyed(rig, name, n, lambda t: aim(rig, t % 1.0), {"loop": True})
    if name == "fire":
        kick = lambda t: math.sin(math.pi * min(t / 0.25, 1.0) / 2) if t < 0.25 else 1 - kit.smooth((t - 0.25) / 0.75)  # noqa: E731
        return posture.keyed(rig, name, n, lambda t: aim(rig, 0.0, kick(t)))
    if name == "melee":
        return posture.keyed(rig, name, n, lambda t: _melee(rig, t))
    if name == "die":
        return posture.keyed(rig, name, n, lambda t: _die(rig, t))
    return posture.keyed(rig, name, n, lambda t: _hit(rig, t, name == "hit_front"))
