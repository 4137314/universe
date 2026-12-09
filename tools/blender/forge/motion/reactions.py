"""Reactions to blows: stagger, knockdown, getting up, dying face down.

`die_back` is the death from a blow in the back: the body pitches forward
onto its face (`die`, from the front, falls on its back).
"""

from mathutils import Vector

from . import kit, posture
from .posture import Body, curve

DURATION = {"stagger": 0.7, "knockdown": 1.0, "get_up": 0.9, "die_back": 1.2}
# Tail curl (rad over four bones) that keeps it above the floor on the back.
TAIL_UP = 3.5


def _lift(b, lift):
    b.pelvis_offset = b.pelvis_offset + Vector((0, 0, lift))
    return b


def _stagger(rig, t):
    """Knocked back two steps, arms thrown out, caught and recovered."""
    push = kit.overshoot(lambda u: curve(u, [(0, 0.0), (0.15, 1.0), (0.55, 0.6), (1, 0.0)]), -0.08, 0.25)(t)
    b = Body(pelvis_rot=posture.pelvis(pitch=-0.35 * push, roll=0.1 * push),
             pelvis_offset=Vector((0, -0.12 * push, -0.1 * push)))
    for side, start, mid, reach in (("r", 0.08, 0.3, -0.3), ("l", 0.25, 0.48, -0.22)):
        rest = posture.heel(rig, side)
        back = rest + Vector((0, reach, 0))
        if t < mid:
            at = kit.arc(rest, back, 0.08, (t - start) / (mid - start))
        else:
            at = kit.arc(back, rest, 0.06, (t - mid - 0.15) / 0.3)
        b.feet[side] = (at, None, 0.0)
    flail = curve(t, [(0, 0.0), (0.15, 1.0), (0.6, 0.5), (1, 0.0)])
    posture.arms(b.local, -0.6 * flail, 0.4 * flail, abduct=0.2 + 0.9 * flail, elbow=0.3 + 0.5 * flail)
    posture.look(b.local, spine=-0.4 * push, head=0.5 * push, yaw=0.2 * push)
    posture.tail(b.local, lift=0.6 * push, yaw=0.3 * flail)
    return b


def _lying(rig, k, face_down=False):
    """Falling onto the back (or the face) by `k` (0 standing, 1 down)."""
    sign = 1 if face_down else -1
    fall = k * k
    b = Body(pelvis_rot=posture.pelvis(pitch=sign * 1.45 * fall),
             pelvis_offset=Vector((0, sign * 0.3 * k, -0.9 * k)))
    for side, sx in (("l", 1), ("r", -1)):
        # The feet leave the ground before they slide out from under.
        out = posture.heel(rig, side) + Vector((sx * 0.14 * k * k, -sign * 0.45 * k * k, 0.06 * k))
        b.feet[side] = (out, Vector((0, -sign * 0.8 * k, -1 + 0.6 * k)), 0.3 * k)
    if face_down:
        # The hands reach out and take the fall flat on the floor.
        for side, sx in (("l", 1), ("r", -1)):
            floor = Vector((sx * 0.32, 0.85, 0.05))
            at = (posture.wrist(rig, side) + Vector((0, 0.25, 0.2))).lerp(floor, kit.smooth(k))
            b.hands[side] = (at, at + Vector((sx * 0.6, -0.2, 0.4)))
        posture.look(b.local, spine=0.15 * k, head=-0.6 * k, yaw=0.3 * k)
        posture.tail(b.local, lift=0.5 * k, yaw=0.2 * k)
    else:
        posture.arms(b.local, -0.3 * k, -0.5 * k, abduct=0.3 + 0.9 * k, elbow=0.4)
        posture.look(b.local, spine=-0.2 * k, head=0.5 * k)
        # On the back the tail curls up off the floor instead of through it.
        posture.tail(b.local, lift=TAIL_UP * k, yaw=0.2 * k)
    return b


def _knockdown(rig, t):
    k = kit.ease("in")(min(t / 0.55, 1.0))
    bounce = curve(t, [(0.55, 0.0), (0.65, 0.05), (0.8, 0.0)])
    return posture.on_floor(rig, lambda lift: _lift(_lying(rig, k), lift + bounce))


SIT = 0.55  # how far down (0..1 of the fall) sitting up on the elbows ends


def _get_up(rig, t):
    """From flat on the back: sit up on one hand, feet under, stand.

    The second half starts exactly where the first ends (the pose at
    `_lying(SIT)`), so nothing pops at the hand-over.
    """
    hand = Vector((-0.3, -0.35, 0.05))
    if t < 0.35:
        k = 1 - kit.ease("inout")(t / 0.35) * (1 - SIT)

        def lying(lift):
            b = _lift(_lying(rig, k), lift)
            b.hands["r"] = (hand, hand + Vector((-0.5, 0.3, 0.4)))
            return b

        return posture.on_floor(rig, lying)
    u = kit.ease("inout")((t - 0.35) / 0.65)
    sat = _lying(rig, SIT)
    fall = SIT * SIT

    def make(lift):
        b = Body(pelvis_rot=posture.pelvis(pitch=curve(u, [(0, -1.45 * fall), (0.45, 0.5), (1, 0.0)])),
                 pelvis_offset=sat.pelvis_offset.lerp(Vector(), kit.smooth(u)) + Vector((0, 0, lift * (1 - u))))
        for side in ("l", "r"):
            start = sat.feet[side][0]
            at = kit.arc(start, posture.heel(rig, side), 0.08, (u - 0.1) / 0.5)
            b.feet[side] = (at, None, 0.3 * SIT * (1 - min(u / 0.4, 1.0)))
        reach = hand.lerp(posture.wrist(rig, "r"), kit.smooth(min(u * 1.6, 1.0)))
        b.hands["r"] = (reach, reach + Vector((-0.5, 0.3, 0.4)))
        posture.arms(b.local, -0.3 * SIT * (1 - u), 0.0, abduct=(0.3 + 0.9 * SIT) * (1 - u) + 0.14 * u,
                     elbow=0.4 - 0.1 * u)
        lean = curve(u, [(0, -0.2 * SIT), (0.45, 0.35), (1, 0.0)])
        posture.look(b.local, spine=lean, head=curve(u, [(0, 0.5 * SIT), (0.45, -0.2), (1, 0.0)]))
        posture.tail(b.local, lift=TAIL_UP * SIT * (1 - u), yaw=0.2 * SIT * (1 - u))
        return b

    return posture.on_floor(rig, make)


def _die_back(rig, t):
    k = curve(t, [(0, 0.0), (0.2, 0.2), (0.7, 1.0), (1, 1.0)])
    return posture.on_floor(rig, lambda lift: _lift(_lying(rig, k, face_down=True), lift))


def build(rig, clip_spec):
    name = clip_spec.name
    n = kit.frames(clip_spec.params.get("duration", DURATION[name]))
    make = {"stagger": _stagger, "knockdown": _knockdown, "get_up": _get_up, "die_back": _die_back}[name]
    return posture.keyed(rig, name, n, lambda t: make(rig, t))
