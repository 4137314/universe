"""Combat: aim, fire, melee, hits and death."""

import math

from mathutils import Vector

from . import kit, posture
from .posture import Body, curve

DURATION = {"aim_rifle": 2.0, "fire": 0.15, "melee": 0.6, "hit_front": 0.3,
            "hit_back": 0.3, "die": 1.2, "melee_1": 0.35, "melee_2": 0.38, "melee_3": 0.55,
            "heavy_charge": 1.0, "heavy_release": 0.6}
# Guard: fists up in front of the chin.
GUARD = {"l": Vector((0.14, 0.3, 1.45)), "r": Vector((-0.12, 0.24, 1.42))}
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
    b.feet["l"] = (_step(rig, "l", t, 0.05, 0.45, 0.25), None, 0.0)
    rest = posture.wrist(rig, "r")
    path = [(0, rest), (0.35, Vector((-0.3, -0.1, 1.6))), (0.55, Vector((0.1, 0.75, 1.05))), (1, rest)]
    at = curve(t, path)
    b.hands["r"] = (at, at + Vector((-0.6, -0.3, 0.0)))
    posture.arms(b.local, curve(t, [(0, 0.0), (0.35, 0.6), (0.55, -0.3), (1, 0.0)]), 0.0, abduct=0.3, elbow=1.0)
    posture.look(b.local, spine=0.15, yaw=-0.6 * twist, head=-0.1)
    posture.tail(b.local, lift=0.2, yaw=-twist)
    return b


def _step(rig, side, t, start, mid, reach, lift=0.07):
    """A foot stepping `reach` metres forward by `mid` and back by the end,
    lifted over each half so it never skates."""
    rest = posture.heel(rig, side)
    ahead = rest + Vector((0, reach, 0))
    if t < mid:
        return kit.arc(rest, ahead, lift, (t - start) / (mid - start))
    return kit.arc(ahead, rest, lift, (t - mid - 0.1) / max(1 - mid - 0.2, 1e-3))


def _strike(rig, t, hand, target, windup, twist_to, step_reach, lift_knee=False):
    """One blow: wind up, drive `hand` through `target`, recover to guard.

    `windup` is where the hand cocks back; the hips turn by `twist_to`
    (anticipated the other way), the lead foot steps `step_reach`.
    """
    sx = 1 if hand == "l" else -1
    shape = kit.anticipate(lambda u: curve(u, [(0, 0.0), (0.25, 0.0), (0.5, twist_to), (1, 0.0)]),
                           -0.4 * twist_to, 0.25)
    twist = kit.overshoot(shape, -0.15 * twist_to, 0.3)(t)
    drop = curve(t, [(0, 0.0), (0.3, 0.06), (0.5, 0.12), (1, 0.0)])
    b = Body(pelvis_rot=posture.pelvis(pitch=curve(t, [(0, 0.05), (0.5, 0.25), (1, 0.05)]), yaw=0.5 * twist),
             pelvis_offset=Vector((0, 0, -drop)))
    lead = "l" if hand == "r" else "r"
    b.feet[lead] = (_step(rig, lead, t, 0.05, 0.45, step_reach), None, 0.0)
    guard = Vector(GUARD[hand])
    path = [(0, guard), (0.25, Vector(windup)), (0.5, Vector(target)), (0.62, Vector(target)), (1, guard)]
    at = curve(t, path)
    b.hands[hand] = (at, at + Vector((sx * 0.6, -0.4, -0.4)))
    other = "l" if hand == "r" else "r"
    og = Vector(GUARD[other])
    b.hands[other] = (og, og + Vector((-sx * 0.6, -0.3, -0.5)))
    posture.look(b.local, spine=0.12, yaw=-0.7 * twist, head=-0.1)
    posture.tail(b.local, lift=0.25, yaw=-twist)
    return b


def _kick(rig, t):
    """The third blow: a turning kick at hip height, arms thrown wide."""
    twist = kit.anticipate(lambda u: curve(u, [(0, 0.0), (0.2, 0.0), (0.5, -0.9), (1, 0.0)]), 0.35, 0.2)(t)
    lean = curve(t, [(0, 0.0), (0.45, -0.35), (0.65, -0.3), (1, 0.0)])
    b = Body(pelvis_rot=posture.pelvis(pitch=lean, yaw=twist, roll=0.25 * lean),
             pelvis_offset=Vector((0, 0, -curve(t, [(0, 0.0), (0.15, 0.1), (0.4, 0.02), (1, 0.0)]))))
    rest = posture.heel(rig, "r")
    knee_up = Vector((-0.1, 0.35, 0.55))
    strike = Vector((0.25, 0.75, 0.95))
    at = curve(t, [(0, rest), (0.15, rest), (0.35, knee_up), (0.5, strike), (0.62, strike), (0.8, knee_up), (1, rest)])
    b.feet["r"] = (at, Vector((0, 0.8, -0.3)) if t > 0.3 and t < 0.85 else None, -0.5 if 0.3 < t < 0.85 else 0.0)
    b.feet["l"] = (None, None, 0.0)
    spread = curve(t, [(0, 0.0), (0.4, 1.0), (0.8, 0.6), (1, 0.0)])
    posture.arms(b.local, 0.3 * spread, -0.2 * spread, abduct=0.2 + 0.9 * spread, elbow=0.8 - 0.4 * spread)
    posture.look(b.local, spine=-0.1 * spread, yaw=-0.5 * twist, head=0.15 * spread)
    posture.tail(b.local, lift=0.5 * spread, yaw=0.8 * twist)
    return b


def _charge(rig, u):
    """The heavy blow held back: coiled low, fist by the ear, trembling."""
    tremble = 0.012 * kit.wave(u, 7)
    b = Body(pelvis_rot=posture.pelvis(pitch=0.15, yaw=0.45), pelvis_offset=Vector((0, -0.05, -0.16)))
    b.feet["l"] = (posture.heel(rig, "l") + Vector((0.03, 0.22, 0)), None, 0.0)
    b.feet["r"] = (posture.heel(rig, "r") + Vector((-0.05, -0.18, 0)), None, 0.0)
    cocked = Vector((-0.28, -0.12, 1.55 + tremble))
    b.hands["r"] = (cocked, cocked + Vector((-0.6, -0.2, -0.5)))
    lg = Vector((0.2, 0.42, 1.35))
    b.hands["l"] = (lg, lg + Vector((0.6, -0.3, -0.5)))
    posture.look(b.local, spine=0.2, yaw=-0.6, head=-0.2)
    posture.tail(b.local, lift=0.4, yaw=0.3 + 0.05 * kit.wave(u, 2))
    return b


def _release(rig, t):
    """The held blow let go: a lunging straight right from the coil."""
    k = kit.ease("out")(t / 0.3)
    back = curve(t, [(0.3, 0.0), (1, 1.0)])
    coil = _charge(rig, 0.0)
    b = Body(pelvis_rot=posture.pelvis(pitch=0.15 + 0.2 * k * (1 - back), yaw=0.45 - 0.95 * k * (1 - back)),
             pelvis_offset=Vector((0, (-0.05 + 0.15 * k) * (1 - back), -0.16 * (1 - back))))
    b.feet["l"] = (_step(rig, "l", t, 0.0, 0.3, 0.35, lift=0.06), None, 0.0)
    b.feet["r"] = (kit.arc(posture.heel(rig, "r") + Vector((-0.05, -0.18, 0)), posture.heel(rig, "r"), 0.06,
                           (t - 0.5) / 0.35), None, 0.0)
    cocked = coil.hands["r"][0]
    hit = Vector((-0.05, 0.85, 1.35))
    at = curve(t, [(0, cocked), (0.3, hit), (0.45, hit), (1, posture.wrist(rig, "r"))])
    b.hands["r"] = (at, at + Vector((-0.6, -0.3, -0.4)))
    lg = curve(t, [(0, coil.hands["l"][0]), (0.3, Vector((0.25, 0.05, 1.2))), (1, posture.wrist(rig, "l"))])
    b.hands["l"] = (lg, lg + Vector((0.6, -0.3, -0.5)))
    posture.look(b.local, spine=0.2 * (1 - back), yaw=(-0.6 + 1.0 * k) * (1 - back), head=-0.1)
    posture.tail(b.local, lift=0.4 * (1 - back), yaw=-0.5 * k * (1 - back))
    return b


def _hit(rig, t, front):
    # Snapped by the blow, then a settle past upright and back.
    push = kit.overshoot(lambda u: curve(u, [(0, 0.0), (0.2, 1.0), (1, 0.0)]), -0.15, 0.35)(t) * (-1 if front else 1)
    b = Body(pelvis_rot=posture.pelvis(pitch=0.15 * push), pelvis_offset=Vector((0, 0.05 * push, -0.03 * abs(push))))
    for side in ("l", "r"):
        b.feet[side] = (None, None, 0.0)
    posture.arms(b.local, -0.5 * push, -0.5 * push, abduct=0.3 + 0.2 * abs(push), elbow=0.5)
    posture.look(b.local, spine=0.35 * push, head=0.3 * push)
    posture.tail(b.local, lift=0.3 * abs(push), yaw=0.2 * push)
    return b


def _die(rig, t):
    # Knees give first, then the body drops faster and faster.
    k = kit.ease("in")(min(t / 0.7, 1.0))
    b = Body(pelvis_rot=posture.pelvis(pitch=-1.45 * k * k),
             pelvis_offset=Vector((0, -0.35 * k, -0.86 * k)))
    for side, sx in (("l", 1), ("r", -1)):
        # The feet leave the ground before they slide out from under.
        out = posture.heel(rig, side) + Vector((sx * 0.12 * k * k, 0.55 * k * k, 0.06 * k))
        b.feet[side] = (out, Vector((0, 0.8 * k, -1 + 0.6 * k)), 0.3 * k)
    posture.arms(b.local, -0.4 * k, -0.6 * k, abduct=0.3 + 0.9 * k, elbow=0.3 + 0.4 * (1 - k))
    posture.look(b.local, spine=-0.2 * k, head=0.5 * k)
    # On the back the tail curls up off the floor instead of through it.
    posture.tail(b.local, lift=3.5 * k, yaw=0.2 * k)
    return b


def _lifted(b, lift):
    b.pelvis_offset = b.pelvis_offset + Vector((0, 0, lift))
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
        return posture.keyed(rig, name, n, lambda t: posture.on_floor(rig, lambda lift: _lifted(_die(rig, t), lift)))
    if name == "melee_1":
        return posture.keyed(rig, name, n, lambda t: _strike(rig, t, "r", (-0.02, 0.8, 1.45), (-0.2, 0.05, 1.45), -0.5, 0.2))
    if name == "melee_2":
        return posture.keyed(rig, name, n, lambda t: _strike(rig, t, "l", (-0.25, 0.6, 1.45), (0.45, 0.15, 1.4), 0.7, 0.15))
    if name == "melee_3":
        return posture.keyed(rig, name, n, lambda t: _kick(rig, t))
    if name == "heavy_charge":
        return posture.keyed(rig, name, n, lambda t: _charge(rig, t % 1.0), {"loop": True})
    if name == "heavy_release":
        return posture.keyed(rig, name, n, lambda t: _release(rig, t))
    return posture.keyed(rig, name, n, lambda t: _hit(rig, t, name == "hit_front"))
