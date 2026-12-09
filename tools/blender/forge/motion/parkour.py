"""Parkour: climb, mantle, slide, vault.

Durations match the game: a pull-up lasts `MANTLE_TIME` (0.45 s) and a
slide `SLIDE_TIME` (0.8 s) in `client/src/movement.rs`.
"""

from mathutils import Vector

from . import kit, posture
from .posture import Body, curve

DURATION = {"climb": 0.6, "mantle": 0.45, "slide": 0.8, "vault": 0.5}
WALL = 0.36  # wall plane in front of the body while climbing, m
LEDGE = (0.22, 0.38, 1.32)  # hand on the ledge at the start of a pull-up
RISE = 0.45  # how far the arms push the body up before the legs take over, m


def _climb(rig, u):
    b = Body(pelvis_offset=Vector((0, 0.1, 0)), pelvis_rot=posture.pelvis(pitch=0.2))
    for side, sx, ph in (("l", 1, 0.0), ("r", -1, 0.5)):
        s = (u + ph) % 1.0
        if s < 0.5:  # gripping: the hand slides down as the body rises
            k = s / 0.5
            z, y = 1.85 - 0.45 * k, WALL
        else:  # reaching up, away from the wall
            k = (s - 0.5) / 0.5
            z, y = 1.4 + 0.45 * kit.smooth(k), WALL - 0.08 * kit.wave(k / 2)
        wrist = Vector((sx * 0.24, y, z))
        b.hands[side] = (wrist, wrist + Vector((sx * 0.6, -0.2, -0.6)))
        fs = (s + 0.5) % 1.0
        fz = 0.55 - 0.4 * (fs / 0.5) if fs < 0.5 else 0.15 + 0.4 * kit.smooth((fs - 0.5) / 0.5)
        b.feet[side] = (Vector((sx * 0.14, WALL - 0.08, fz)), Vector((0, 0.6, -1)), -0.3)
    posture.look(b.local, spine=-0.1, head=-0.3)
    posture.tail(b.local, lift=-0.1, yaw=0.12 * kit.wave(u))
    return b


def _mantle(rig, t):
    rise = RISE * kit.smooth(min(t / 0.6, 1.0))
    roll = 0.5 * kit.smooth((t - 0.4) / 0.6) if t > 0.4 else 0.0
    b = Body(pelvis_rot=posture.pelvis(pitch=curve(t, [(0, 0.3), (0.5, 0.6), (1, 0.0)])))
    for side, sx in (("l", 1), ("r", -1)):
        hand = Vector((sx * LEDGE[0], LEDGE[1] - roll, LEDGE[2] - rise))
        b.hands[side] = (hand, hand + Vector((sx * 0.5, -0.4, 0.2)))
        tuck = curve(t, [(0, 0.0), (0.3, 0.35), (0.6, 0.55), (1, 0.0)])
        b.feet[side] = (posture.heel(rig, side) + Vector((0, 0.1 * tuck, tuck)), None, -0.3 * tuck)
    posture.look(b.local, spine=0.2, head=-0.4)
    posture.tail(b.local, lift=curve(t, [(0, -0.1), (0.6, 0.4), (1, 0.0)]))
    return b


def _slide(rig, t):
    drop = curve(t, [(0, 0.0), (0.15, 0.6), (0.8, 0.6), (1, 0.2)])
    lean = curve(t, [(0, 0.0), (0.15, -0.45), (0.8, -0.4), (1, 0.0)])
    b = Body(pelvis_offset=Vector((0, 0, -drop)), pelvis_rot=posture.pelvis(pitch=lean))
    lead = curve(t, [(0, posture.heel(rig, "l")), (0.15, Vector((0.1, 0.75, 0.04))),
                     (0.8, Vector((0.1, 0.75, 0.04))), (1, posture.heel(rig, "l"))])
    fold = curve(t, [(0, posture.heel(rig, "r")), (0.15, Vector((-0.14, -0.05, 0.08))),
                     (0.8, Vector((-0.14, -0.05, 0.08))), (1, posture.heel(rig, "r"))])
    b.feet["l"] = (lead, Vector((0, 1, -0.4)), 0.2)
    b.feet["r"] = (fold, Vector((0, -0.6, -1)), -0.2)
    rest = posture.wrist(rig, "l")
    ground = Vector((0.35, -0.25, 0.13))
    at = curve(t, [(0, rest), (0.2, ground), (0.8, ground), (1, rest)])
    b.hands["l"] = (at, at + Vector((0.6, 0, 0.3)))
    posture.arms(b.local, 0.0, curve(t, [(0, 0.0), (0.2, 0.7), (1, 0.0)]), abduct=0.3, elbow=0.6)
    posture.look(b.local, spine=-0.3 * lean, head=-0.8 * lean)
    posture.tail(b.local, lift=-0.2)
    return b


def _vault(rig, t):
    rise = curve(t, [(0, 0.0), (0.45, 0.35), (1, 0.0)])
    b = Body(pelvis_offset=Vector((0, 0, rise)),
             pelvis_rot=posture.pelvis(pitch=0.3 * rise / 0.35, roll=curve(t, [(0, 0.0), (0.45, 0.35), (1, 0.0)])))
    # The hand reaches down onto the obstacle on an arc, pushes, lifts away.
    reach = curve(t, [(0, 0.45), (0.1, 0.4), (0.7, -0.3), (1, -0.3)])
    hand = kit.arc(Vector((0.15, 0.45, 1.05)), Vector((0.15, -0.3, 1.05)), -0.1, (0.45 - reach) / 0.75)
    b.hands["l"] = (hand, hand + Vector((0.5, -0.2, 0.3)))
    for side, sx in (("l", 1), ("r", -1)):
        side_kick = curve(t, [(0, 0.0), (0.45, -0.3), (1, 0.0)])
        tuck = curve(t, [(0, 0.0), (0.45, 0.5), (1, 0.0)])
        b.feet[side] = (posture.heel(rig, side) + Vector((side_kick, 0.1 * tuck, tuck)), None, -0.4 * tuck / 0.5)
    posture.arms(b.local, 0.0, curve(t, [(0, 0.0), (0.45, 0.8), (1, 0.2)]), abduct=0.5, elbow=0.4)
    posture.look(b.local, spine=0.2, head=-0.3)
    posture.tail(b.local, lift=0.3, yaw=curve(t, [(0, 0.0), (0.45, 0.4), (1, 0.0)]))
    return b


def _raised(b, lift):
    b.pelvis_offset = b.pelvis_offset + Vector((0, 0, lift))
    return b


def build(rig, clip_spec):
    name = clip_spec.name
    n = kit.frames(clip_spec.params.get("duration", DURATION[name]))
    if name == "climb":
        return posture.keyed(rig, name, n, lambda t: _climb(rig, t % 1.0), {"loop": True})
    if name == "mantle":
        props = {"ledge": list(LEDGE), "rise_m": RISE}
        return posture.keyed(rig, name, n, lambda t: _mantle(rig, t), props)
    if name == "slide":
        return posture.keyed(rig, name, n, lambda t: posture.on_floor(rig, lambda lift: _raised(_slide(rig, t), lift)))
    return posture.keyed(rig, name, n, lambda t: _vault(rig, t))
