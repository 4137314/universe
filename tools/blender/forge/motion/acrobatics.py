"""Acrobatics: the roll, dodges, flips and the landing roll.

In place, like every clip: the game carries the body across the ground and
through the air (`assets/moves.toml` gives each move's distance and
height); these clips turn and fold it. Flips and rolls turn the whole body
one full turn about the pelvis, matching the camera's turn in first person.
"""

import math

from mathutils import Vector

from . import kit, posture
from .posture import Body, curve

DURATION = {"roll": 0.7, "dodge_left": 0.45, "dodge_right": 0.45, "dodge_back": 0.4,
            "flip_front": 0.75, "flip_back": 0.8, "flip_left": 0.6, "flip_right": 0.6,
            "land_roll": 0.6}
TAU = 2 * math.pi
# Heel relative to the pelvis with the knees drawn to the chest, m.
TUCK = Vector((0.13, 0.12, -0.42))


def _heel(rig, side, tuck, splay=0.0):
    """A heel relative to the pelvis: standing (tuck 0) to tucked (1),
    legs opened sideways by `splay` metres."""
    sx = 1 if side == "l" else -1
    rest = rig.tail(f"ankle_{side}") - rig.head("pelvis")
    tucked = Vector((sx * TUCK.x, TUCK.y, TUCK.z))
    return rest.lerp(tucked, tuck) + Vector((sx * splay, 0, 0))


def _spin(rig, turn, lift, tuck, planted=0.0, splay=0.0, droop=0.0):
    """The body turned by `turn` about its pelvis and moved by `lift`, the
    knees drawn in by `tuck`; `planted` (0..1) pins the heels to their
    standing marks instead, for take-off and landing."""
    b = Body(pelvis_offset=lift, pelvis_rot=turn, turn=turn)
    pelvis = rig.head("pelvis") + lift
    for side in ("l", "r"):
        free = pelvis + turn @ _heel(rig, side, tuck, splay)
        heel = free.lerp(posture.heel(rig, side), planted)
        b.feet[side] = (heel, None, droop * (1 - planted))
    return b


def _turned(axis, angle):
    return kit.about(axis, angle)


def _roll(rig, t, lift, start=0.05, end=0.85):
    """Forward roll over the shoulders, `lift(t)` the pelvis height change
    asked for (the floor stops it)."""
    k = kit.ease("inout")((t - start) / (end - start))
    turn = _turned((1, 0, 0), -TAU * k)
    tuck = curve(t, [(0, 0.0), (start + 0.1, 0.7), (start + 0.25, 1.0), (end - 0.1, 1.0), (end + 0.05, 0.4), (1, 0.0)])
    planted = curve(t, [(0, 1.0), (start + 0.05, 0.0), (end, 0.0), (1, 1.0)])

    def make(extra):
        b = _spin(rig, turn, Vector((0, 0, lift(t) + extra)), tuck, planted, droop=-0.4)
        posture.look(b.local, spine=1.1 * tuck, head=0.9 * tuck)
        swing = curve(t, [(0, 0.0), (start + 0.1, 1.3), (start + 0.3, 1.7), (end - 0.1, 1.1), (1, 0.0)])
        posture.arms(b.local, swing, swing, abduct=0.25, elbow=0.4 + 0.8 * tuck)
        posture.tail(b.local, lift=-0.6 * tuck)
        return b

    return posture.on_floor(rig, make)


def _dodge(rig, t, side):
    """A sideways (`side` +1 left, -1 right) or backward (0) hop: crouch,
    both feet off the ground, land wide and absorb."""
    drop = kit.overshoot(lambda u: curve(u, [(0, 0.0), (0.15, 0.14), (0.45, 0.04), (0.8, 0.16), (1, 0.0)]),
                         0.03, 0.2)(t)
    lean = curve(t, [(0, 0.0), (0.2, 0.35), (0.75, 0.25), (1, 0.0)])
    if side:
        rot = posture.pelvis(roll=side * lean, pitch=0.1 * lean)
    else:
        rot = posture.pelvis(pitch=0.35 * lean)
    b = Body(pelvis_offset=Vector((0, 0, -drop)), pelvis_rot=rot)
    for foot, sx in (("l", 1), ("r", -1)):
        lead = (side == sx) if side else foot == "l"
        delay = 0.0 if lead else 0.06
        u = min(max((t - 0.12 - delay) / 0.62, 0.0), 1.0)
        reach = Vector((0.18 * side, -0.16 if not side else 0.0, 0)) if lead else Vector((0.08 * side, -0.08 if not side else 0.0, 0))
        rest = posture.heel(rig, foot)
        out = rest + reach * math.sin(math.pi * u)
        at = kit.arc(rest, rest, 0.2 if lead else 0.26, u)
        at.x, at.y = out.x, out.y
        b.feet[foot] = (at, None, -0.4 * math.sin(math.pi * u))
    counter = curve(t, [(0, 0.0), (0.2, 0.6), (0.75, 0.4), (1, 0.0)])
    if side:
        posture.arms(b.local, 0.3 * counter, 0.3 * counter, abduct=0.2 + 0.8 * counter, elbow=0.6)
    else:
        posture.arms(b.local, 0.9 * counter, 0.9 * counter, abduct=0.3, elbow=0.9)
    posture.look(b.local, spine=0.25 * lean, head=-0.3 * lean, yaw=-0.2 * side * lean)
    posture.tail(b.local, lift=0.3 * lean, yaw=0.4 * side * lean)
    return b


def _flip(rig, t, axis, sign, start, end, tucked=True):
    """One full turn in the air about `axis` (`sign` its direction), from a
    crouched take-off to a crouched landing."""
    k = kit.ease("inout")((t - start) / (end - start))
    turn = _turned(axis, sign * TAU * k)
    drop = curve(t, [(0, 0.0), (start * 0.6, 0.16), (start + 0.08, -0.04), (end, 0.0),
                     (end + 0.06, 0.2), (1, 0.0)])
    tuck = curve(t, [(0, 0.0), (start + 0.1, 0.5), (start + 0.25, 1.0), (end - 0.2, 1.0), (end - 0.05, 0.2), (1, 0.0)])
    if not tucked:
        tuck *= 0.45
    planted = curve(t, [(0, 1.0), (start * 0.8, 1.0), (start + 0.06, 0.0), (end - 0.02, 0.0), (end + 0.04, 1.0)])
    b = _spin(rig, turn, Vector((0, 0, -drop)), tuck, planted, splay=0.0 if tucked else 0.25 * tuck, droop=-0.6)
    return b, tuck, drop


def _flip_front(rig, t):
    b, tuck, _ = _flip(rig, t, (1, 0, 0), -1, 0.12, 0.85)
    swing = curve(t, [(0, 0.0), (0.08, -0.9), (0.2, 2.6), (0.35, 1.4), (0.75, 1.2), (0.9, 0.5), (1, 0.0)])
    posture.arms(b.local, swing, swing, abduct=0.3, elbow=0.4 + 1.0 * tuck)
    posture.look(b.local, spine=1.0 * tuck, head=0.8 * tuck)
    posture.tail(b.local, lift=-0.5 * tuck)
    return b


def _flip_back(rig, t):
    b, tuck, _ = _flip(rig, t, (1, 0, 0), 1, 0.15, 0.85)
    swing = curve(t, [(0, 0.0), (0.1, -0.7), (0.25, 2.9), (0.4, 1.6), (0.75, 1.2), (0.9, 0.4), (1, 0.0)])
    arch = curve(t, [(0, 0.0), (0.2, -0.35), (0.35, 0.0)])
    posture.arms(b.local, swing, swing, abduct=0.35, elbow=0.3 + 0.9 * tuck)
    posture.look(b.local, spine=arch + 0.9 * tuck, head=-0.6 * arch + 0.6 * tuck)
    posture.tail(b.local, lift=0.6 * tuck)
    return b


def _flip_side(rig, t, side):
    """Side flip toward `side` (+1 left, -1 right): an open aerial, legs
    split, arms out."""
    b, tuck, _ = _flip(rig, t, (0, 1, 0), side, 0.12, 0.85, tucked=False)
    spread = curve(t, [(0, 0.0), (0.1, -0.3), (0.25, 1.2), (0.75, 1.2), (1, 0.0)])
    posture.arms(b.local, 0.2 * spread, 0.2 * spread, abduct=0.15 + 1.1 * spread, elbow=0.3)
    posture.look(b.local, spine=0.3 * tuck, head=0.2 * tuck, yaw=0.0)
    posture.tail(b.local, lift=0.2, yaw=-0.6 * side * tuck)
    return b


def build(rig, clip_spec):
    name = clip_spec.name
    n = kit.frames(clip_spec.params.get("duration", DURATION[name]))
    roll_dip = lambda t: -curve(t, [(0, 0.0), (0.15, 0.55), (0.5, 0.95), (0.8, 0.7), (1, 0.0)])  # noqa: E731
    if name == "roll":
        return posture.keyed(rig, name, n, lambda t: _roll(rig, t, roll_dip))
    if name == "land_roll":
        dip = lambda t: -curve(t, [(0, 0.1), (0.1, 0.45), (0.5, 0.95), (0.85, 0.6), (1, 0.0)])  # noqa: E731
        return posture.keyed(rig, name, n, lambda t: _roll(rig, t, dip, start=0.08, end=0.88))
    if name.startswith("dodge_"):
        side = {"dodge_left": 1, "dodge_right": -1, "dodge_back": 0}[name]
        return posture.keyed(rig, name, n, lambda t: _dodge(rig, t, side))
    if name == "flip_front":
        return posture.keyed(rig, name, n, lambda t: _flip_front(rig, t))
    if name == "flip_back":
        return posture.keyed(rig, name, n, lambda t: _flip_back(rig, t))
    side = 1 if name == "flip_left" else -1
    return posture.keyed(rig, name, n, lambda t: _flip_side(rig, t, side))
