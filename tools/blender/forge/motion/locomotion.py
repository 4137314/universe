"""Locomotion cycles: idle, walk, run, sprint, crouch walk.

In place: the body stays over the origin and planted feet slide backwards at
exactly the clip's ground speed, so the game moving the character at that
speed leaves the feet still on the ground. Every curve is a periodic
function of the cycle position, so the last frame equals the first.
"""

import math

from mathutils import Vector

from . import kit, posture

# Ground speed m/s, cycle seconds, stance fraction, foot lift m, pelvis bob m
# (+ highest at mid-stance like a walk, - lowest like a run), pelvis drop m,
# forward lean rad, arm swing rad, elbow bend rad, tail lift rad.
DEFAULTS = {
    "idle": dict(speed=0.0, period=4.0, duty=1.0, lift=0.0, bob=0.0, drop=0.0, lean=0.0,
                 arm=0.0, elbow=0.25, tail=0.0),
    "walk": dict(speed=1.6, period=0.85, duty=0.6, lift=0.09, bob=0.022, drop=0.03, lean=0.05,
                 arm=0.32, elbow=0.35, tail=0.1),
    "run": dict(speed=4.5, period=0.62, duty=0.36, lift=0.2, bob=-0.035, drop=0.11, lean=0.16,
                arm=0.6, elbow=1.3, tail=0.3),
    "sprint": dict(speed=7.5, period=0.5, duty=0.28, lift=0.26, bob=-0.04, drop=0.1, lean=0.3,
                   arm=0.85, elbow=1.45, tail=0.45),
    "crouch_walk": dict(speed=1.2, period=1.1, duty=0.65, lift=0.08, bob=0.012, drop=0.3,
                        lean=0.35, arm=0.15, elbow=0.9, tail=0.2),
}
def params(clip_spec) -> dict:
    """Clip parameters, with the period rounded to whole frames so the
    stance speed is exactly the ground speed."""
    p = dict(DEFAULTS[clip_spec.name])
    p.update(clip_spec.params)
    p["period"] = kit.frames(p["period"]) / kit.FPS
    return p


def _foot(rig, side, u, p):
    """Where the foot (ankle tail) is at cycle position u, and how far
    behind its rest spot it is (-1 front .. 1 back)."""
    rest = rig.tail(f"ankle_{side}")
    if p["speed"] <= 0:
        return rest, 0.0
    off = 0.0 if side == "l" else 0.5
    s = (u + off) % 1.0
    stance = p["speed"] * p["duty"] * p["period"]
    duty = p["duty"]
    if s < duty:
        k = s / duty
        y, z = stance / 2 - stance * k, 0.0
    else:
        k = (s - duty) / (1 - duty)
        y = -stance / 2 + stance * kit.smooth(k)
        z = p["lift"] * math.sin(math.pi * k)
    behind = -y / (stance / 2) if stance else 0.0
    return rest + Vector((0, y, z)), max(-1.0, min(1.0, behind))


def pose(rig, u, p) -> posture.Body:
    """The body at cycle position u in [0, 1)."""
    duty = p["duty"]
    moving = p["speed"] > 0
    # Pelvis: bob twice per cycle, sway once, lean and twist.
    bob = p["bob"] * math.cos(2 * math.pi * 2 * (u - duty / 2)) if moving else 0.0
    breath = 0.0 if moving else 0.006 * kit.wave(u)
    sway = (0.025 if moving else 0.008) * kit.wave(u, 1, 0.25)
    twist = 0.08 * kit.wave(u, 1, 0.25) * min(1.0, p["speed"] / 2)
    body = posture.Body(
        pelvis_offset=Vector((sway, 0, bob - p["drop"] + breath)),
        pelvis_rot=posture.pelvis(pitch=p["lean"], yaw=twist),
    )
    # Feet: planted or swinging; the digitigrade ankle tips with the stride.
    for side in ("l", "r"):
        foot, behind = _foot(rig, side, u, p)
        if not moving:
            body.feet[side] = (foot, None, 0.0)
            continue
        tip = Vector((0, 0.12 - 0.55 * behind, -1))
        lift = foot.z - rig.tail(f"ankle_{side}").z
        droop = -0.5 * min(1.0, lift / max(p["lift"], 1e-6))
        body.feet[side] = (foot, tip, droop)
    loc = body.local
    # Spine counter-twists the pelvis; the head stays level.
    for name in ("spine_01", "spine_02", "spine_03"):
        loc[name] = kit.about((0, 0, 1), -twist * 0.6) @ kit.about(
            (1, 0, 0), 0.0 if moving else 0.01 * kit.wave(u))
    loc["neck"] = kit.about((1, 0, 0), p["lean"] * 0.45)
    loc["head"] = kit.about((1, 0, 0), p["lean"] * 0.45 - (0.0 if moving else 0.02 * kit.wave(u, 1, 0.1)))
    # Arms swing against the legs; elbows bend with speed.
    for side, sx in (("l", 1), ("r", -1)):
        swing = p["arm"] * math.cos(2 * math.pi * u) * (-1 if side == "l" else 1)
        loc[f"clavicle_{side}"] = kit.about((0, 1, 0), sx * 0.02 * kit.wave(u, 2))
        loc[f"upperarm_{side}"] = kit.about((1, 0, 0), swing) @ kit.about((0, 1, 0), -sx * 0.14)
        loc[f"forearm_{side}"] = kit.about((1, 0, 0), p["elbow"] + 0.3 * max(0.0, swing))
        loc[f"hand_{side}"] = kit.about((1, 0, 0), 0.15)
    # The tail lifts with speed and whips a little behind the hips.
    for i in range(1, 5):
        yaw = (0.05 + 0.04 * i) * kit.wave(u, 1, 0.25 - 0.08 * i) * (1 if moving else 0.6)
        loc[f"tail_0{i}"] = kit.about((0, 0, 1), yaw) @ kit.about((1, 0, 0), -p["tail"] / 4)
    for side in ("l", "r"):
        loc[f"crest_{side}"] = kit.about((1, 0, 0), -2.0 * bob)
    return body


def build(rig, clip_spec):
    p = params(clip_spec)
    act = kit.new_action(rig, clip_spec.name)
    n = kit.frames(p["period"])
    for f in range(n + 1):
        rig.key(f, posture.solve(rig, pose(rig, (f % n) / n, p)))
    act["stride_m"] = p["speed"] * p["period"]
    act["speed"] = p["speed"]
    act["loop"] = True
    return act
