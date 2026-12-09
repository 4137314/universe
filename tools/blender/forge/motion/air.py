"""Leaving and meeting the ground: jump, fall, soft and hard landings.

In place: the game moves the body through the air; these clips shape it.
"""

from mathutils import Vector

from . import kit, posture
from .posture import Body, curve

DURATION = {"jump": 0.4, "fall": 0.9, "land_soft": 0.3, "land_hard": 0.6}


def _jump(rig, t):
    drop = curve(t, [(0, 0.0), (0.35, 0.16), (0.6, -0.04), (1, 0.02)])
    lean = curve(t, [(0, 0.0), (0.35, 0.3), (0.6, 0.1), (1, 0.05)])
    b = Body(pelvis_offset=Vector((0, 0, -drop)), pelvis_rot=posture.pelvis(pitch=lean))
    tuck = curve(t, [(0, 0.0), (0.5, 0.0), (0.75, 0.12), (1, 0.22)])
    reach = curve(t, [(0, 0.0), (0.6, 0.0), (1, 0.08)])
    droop = curve(t, [(0, 0.0), (0.45, 0.0), (0.6, -0.6), (1, -0.3)])
    for side, lag in (("l", 0.0), ("r", 0.04)):
        b.feet[side] = (posture.heel(rig, side) + Vector((0, reach - lag, tuck - lag)), None, droop)
    swing = curve(t, [(0, 0.0), (0.35, -0.7), (0.65, 0.9), (1, 0.5)])
    posture.arms(b.local, swing, swing, abduct=0.2, elbow=0.4)
    posture.look(b.local, spine=0.1 * lean, head=-0.5 * lean)
    posture.tail(b.local, lift=curve(t, [(0, 0.0), (0.5, -0.2), (1, 0.3)]))
    return b


def _fall(rig, u):
    b = Body(pelvis_rot=posture.pelvis(pitch=-0.05))
    for side, ph in (("l", 0.0), ("r", 0.5)):
        lift = 0.15 + 0.05 * kit.wave(u, 1, ph)
        b.feet[side] = (posture.heel(rig, side) + Vector((0, 0.08 * kit.wave(u, 1, ph + 0.25), lift)), None, -0.4)
    posture.arms(b.local, 0.3 * kit.wave(u), 0.3 * kit.wave(u, 1, 0.5),
                 abduct=0.6 + 0.15 * kit.wave(u, 2), elbow=0.5)
    posture.look(b.local, spine=-0.05, head=0.1)
    posture.tail(b.local, lift=0.4, yaw=0.15 * kit.wave(u))
    return b


def _land(rig, t, hard):
    # The weight comes up a touch past standing and settles: overshoot.
    if hard:
        drop = kit.overshoot(lambda u: curve(u, [(0, 0.0), (0.25, 0.42), (0.6, 0.38), (1, 0.0)]), -0.025, 0.3)(t)
        lean = kit.overshoot(lambda u: curve(u, [(0, 0.0), (0.25, 0.6), (0.6, 0.5), (1, 0.0)]), -0.06, 0.3)(t)
    else:
        drop = kit.overshoot(lambda u: curve(u, [(0, 0.0), (0.35, 0.13), (1, 0.0)]), -0.015, 0.35)(t)
        lean = kit.overshoot(lambda u: curve(u, [(0, 0.0), (0.35, 0.18), (1, 0.0)]), -0.03, 0.35)(t)
    b = Body(pelvis_offset=Vector((0, -0.4 * lean * 0.3, -drop)), pelvis_rot=posture.pelvis(pitch=lean))
    for side in ("l", "r"):
        b.feet[side] = (None, None, 0.0)
    posture.arms(b.local, curve(t, [(0, 0.3), (0.35, -0.2), (1, 0.0)]),
                 curve(t, [(0, 0.3), (0.35, -0.2), (1, 0.0)]), abduct=0.3, elbow=0.5)
    if hard:
        # One hand catches the ground.
        rest = posture.wrist(rig, "r")
        ground = Vector((-0.25, 0.45, 0.06))
        at = curve(t, [(0, rest), (0.25, ground), (0.6, ground), (1, rest)])
        b.hands["r"] = (at, at + Vector((-0.6, -0.3, 0.3)))
    posture.look(b.local, spine=0.2 * lean, head=-0.6 * lean)
    posture.tail(b.local, lift=curve(t, [(0, 0.3), (0.35, 0.1), (1, 0.0)]))
    return b


def build(rig, clip_spec):
    name = clip_spec.name
    n = kit.frames(clip_spec.params.get("duration", DURATION[name]))
    if name == "fall":
        return posture.keyed(rig, name, n, lambda t: _fall(rig, t % 1.0), {"loop": True})
    if name == "jump":
        return posture.keyed(rig, name, n, lambda t: _jump(rig, t))
    return posture.keyed(rig, name, n, lambda t: _land(rig, t, name == "land_hard"))
