"""Weapon handling: reload, holster, draw.

Upper-body clips: in game they play over running legs (the arms-and-chest
mask in `rig.rs`), standing they take the whole body.
"""

from mathutils import Vector

from . import combat, kit, posture
from .posture import curve

DURATION = {"reload": 1.2, "holster": 0.25, "draw": 0.3}
# Under the rifle, where the magazine seats; the belt pouch; the charging
# handle by the cheek; the pistol holster on the right hip.
WELL = Vector((-0.02, 0.52, 1.2))
POUCH = Vector((0.2, 0.08, 0.98))
HANDLE = Vector((-0.1, 0.36, 1.42))
HOLSTER = Vector((-0.24, -0.02, 1.0))


def _reload(rig, t):
    tilt = curve(t, [(0, 0.0), (0.12, 1.0), (0.85, 1.0), (1, 0.0)])
    b = combat.aim(rig, 0.0)
    trigger = combat.TRIGGER + Vector((0.04 * tilt, -0.08 * tilt, -0.1 * tilt))
    b.hands["r"] = (trigger, b.hands["r"][1])
    slap = kit.overshoot(lambda u: 0.0, 0.03, 0.15)
    keys = [(0, combat.SUPPORT), (0.12, WELL), (0.3, POUCH), (0.42, POUCH), (0.58, WELL),
            (0.66, WELL + Vector((0, 0, 0.04))), (0.76, HANDLE), (0.84, HANDLE + Vector((0, -0.08, 0))),
            (1, combat.SUPPORT)]
    at = curve(t, keys) + Vector((0, 0, slap(t)))
    b.hands["l"] = (at, at + Vector((0.5, 0, -0.5)))
    posture.look(b.local, spine=0.1 * tilt, head=0.35 * tilt, yaw=-0.2)
    return b


def _carry(rig, t, out):
    """From the shouldered rifle to the hands down, the pistol on the hip
    (`out` False), or back (`out` True). The feet keep the aiming stance:
    a swap happens between two weapons."""
    k = kit.ease("inout")(t if out else 1 - t)
    b = combat.aim(rig, 0.0)
    trigger = curve(k, [(0, HOLSTER), (0.5, HOLSTER + Vector((0.05, 0.15, 0.25))), (1, combat.TRIGGER)])
    support = posture.wrist(rig, "l").lerp(combat.SUPPORT, k)
    b.hands["r"] = (trigger, trigger + Vector((-0.6, -0.2, -0.4)))
    b.hands["l"] = (support, support + Vector((0.5, 0, -0.5)))
    posture.look(b.local, spine=0.04 * k, head=-0.06 * k + 0.15 * (1 - k) * k, yaw=-0.2 * k)
    return b


def build(rig, clip_spec):
    name = clip_spec.name
    n = kit.frames(clip_spec.params.get("duration", DURATION[name]))
    if name == "reload":
        return posture.keyed(rig, name, n, lambda t: _reload(rig, t))
    return posture.keyed(rig, name, n, lambda t: _carry(rig, t, name == "draw"))
