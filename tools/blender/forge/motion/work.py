"""Work: interact or pick up, dig or mine, craft at a bench."""

import math

from mathutils import Vector

from . import kit, posture
from .posture import Body, curve

DURATION = {"interact": 0.8, "dig": 1.0, "craft": 1.2}


def _interact(rig, t):
    k = curve(t, [(0, 0.0), (0.45, 1.0), (1, 0.0)])
    b = Body(pelvis_rot=posture.pelvis(pitch=0.5 * k), pelvis_offset=Vector((0, -0.05 * k, -0.15 * k)))
    for side in ("l", "r"):
        b.feet[side] = (None, None, 0.0)
    rest = posture.wrist(rig, "r")
    at = rest.lerp(Vector((-0.1, 0.55, 0.6)), k)
    b.hands["r"] = (at, at + Vector((-0.5, -0.2, 0.2)))
    posture.arms(b.local, 0.0, 0.0, abduct=0.2, elbow=0.4)
    posture.look(b.local, spine=0.3 * k, head=0.2 * k)
    posture.tail(b.local, lift=0.3 * k)
    return b


def _dig(rig, u):
    # Two hands on a tool handle, swung on an arc from over the shoulder
    # down into the ground in front; periodic, so the loop closes.
    a = math.pi * (0.5 + 0.5 * math.cos(2 * math.pi * u))  # 0 = down, pi = up
    centre = Vector((-0.05, 0.2, 1.15))
    grip = centre + Vector((0, 0.5 * math.cos(a - 0.3), 0.55 * math.sin(a - 0.3) - 0.05))
    along = Vector((0, -math.sin(a), math.cos(a))) * 0.14
    bend = 0.25 + 0.2 * math.cos(2 * math.pi * u)
    b = Body(pelvis_rot=posture.pelvis(pitch=bend * 0.6), pelvis_offset=Vector((0, -0.03, -0.1)))
    b.feet["l"] = (posture.heel(rig, "l") + Vector((0.04, 0.12, 0)), None, 0.0)
    b.feet["r"] = (posture.heel(rig, "r") + Vector((-0.04, -0.1, 0)), None, 0.0)
    b.hands["r"] = (grip, grip + Vector((-0.6, -0.2, -0.3)))
    b.hands["l"] = (grip + along, grip + along + Vector((0.6, -0.2, -0.3)))
    posture.look(b.local, spine=bend, head=-0.3 * bend)
    posture.tail(b.local, lift=0.25, yaw=0.08 * kit.wave(u))
    return b


def _craft(rig, u):
    b = Body(pelvis_rot=posture.pelvis(pitch=0.12), pelvis_offset=Vector((0, 0, -0.03)))
    for side in ("l", "r"):
        b.feet[side] = (None, None, 0.0)
    hammer = Vector((-0.12, 0.46, 1.02 + 0.12 * max(0.0, kit.wave(u, 2))))
    hold = Vector((0.12, 0.48, 0.98 + 0.01 * kit.wave(u)))
    b.hands["r"] = (hammer, hammer + Vector((-0.6, -0.2, -0.2)))
    b.hands["l"] = (hold, hold + Vector((0.6, -0.2, -0.2)))
    posture.look(b.local, spine=0.15, head=0.35, yaw=0.03 * kit.wave(u))
    posture.tail(b.local, lift=0.05, yaw=0.06 * kit.wave(u, 1, 0.2))
    return b


def build(rig, clip_spec):
    name = clip_spec.name
    n = kit.frames(clip_spec.params.get("duration", DURATION[name]))
    if name == "dig":
        return posture.keyed(rig, name, n, lambda t: _dig(rig, t % 1.0), {"loop": True})
    if name == "craft":
        return posture.keyed(rig, name, n, lambda t: _craft(rig, t % 1.0), {"loop": True})
    return posture.keyed(rig, name, n, lambda t: _interact(rig, t))

