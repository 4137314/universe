"""A whole-body pose from a few intentions: where the pelvis is, where each
foot and hand should be, and free rotations for everything else.

Every clip family describes its motion as a `Body` per frame; this module
turns it into bone matrices with IK, so feet and hands land exactly where
they are meant to.
"""

from dataclasses import dataclass, field

from mathutils import Matrix, Quaternion, Vector

from . import kit


@dataclass
class Body:
    pelvis_offset: Vector = field(default_factory=Vector)
    pelvis_rot: Quaternion = field(default_factory=Quaternion)
    # side -> (heel target or None for rest, ankle direction or None, toe droop rad)
    feet: dict = field(default_factory=dict)
    # side -> (wrist target, elbow pole) for arms placed by IK
    hands: dict = field(default_factory=dict)
    # bone -> Quaternion about armature axes, for everything else
    local: dict = field(default_factory=dict)
    # Turn of the whole body (flips, rolls): rotates the legs' default
    # ankle, foot and knee directions with it.
    turn: Quaternion = field(default_factory=Quaternion)


FORWARD = Vector((0, 1, 0))


def leg(rig, to_pelvis, side, heel=None, tip=None, droop=0.0, turn=None) -> dict:
    """Thigh to toe for a heel target: a digitigrade ankle along `tip`,
    two-bone IK above it, foot and toe pitched down by `droop`."""
    turn = Quaternion() if turn is None else turn
    rest_heel = rig.tail(f"ankle_{side}")
    heel = rest_heel if heel is None else heel
    if tip is None:
        tip = turn @ (rest_heel - rig.head(f"ankle_{side}"))
    tip = tip.normalized()
    ankle_len = rig.length[f"ankle_{side}"]
    hip = to_pelvis @ rig.head(f"thigh_{side}")
    knee, top = kit.two_bone_ik(hip, heel - tip * ankle_len, rig.length[f"thigh_{side}"],
                                rig.length[f"shin_{side}"], hip + turn @ Vector((0, 1, -0.4)))
    out = {
        f"thigh_{side}": rig.aim(f"thigh_{side}", knee - hip, hip),
        f"shin_{side}": rig.aim(f"shin_{side}", top - knee, knee),
        f"ankle_{side}": rig.aim(f"ankle_{side}", tip, top),
    }
    at = top + tip * ankle_len
    fdir = turn @ kit.about((1, 0, 0), droop) @ (rig.tail(f"foot_{side}") - rig.head(f"foot_{side}"))
    out[f"foot_{side}"] = rig.aim(f"foot_{side}", fdir, at)
    toe_at = at + fdir.normalized() * rig.length[f"foot_{side}"]
    out[f"toe_{side}"] = rig.aim(f"toe_{side}", turn @ kit.about((1, 0, 0), droop * 0.5) @ FORWARD, toe_at)
    return out


def solve(rig, body: Body) -> dict:
    """Pose bases for `body`."""
    world, local = {}, dict(body.local)
    rest_p = rig.rest["pelvis"]
    m = body.pelvis_rot.to_matrix().to_4x4() @ rest_p.to_3x3().to_4x4()
    m.translation = rest_p.translation + body.pelvis_offset
    world["pelvis"] = m
    to_pelvis = m @ rest_p.inverted()
    for side in ("l", "r"):
        heel, tip, droop = body.feet.get(side, (None, None, 0.0))
        world.update(leg(rig, to_pelvis, side, heel, tip, droop, body.turn))
    if body.hands:
        posed = rig.posed(world, local)
        for side, (wrist, pole) in body.hands.items():
            shoulder = posed[f"upperarm_{side}"].translation
            up, fore = rig.length[f"upperarm_{side}"], rig.length[f"forearm_{side}"]
            elbow, reach = kit.two_bone_ik(shoulder, wrist, up, fore, pole)
            world[f"upperarm_{side}"] = rig.aim(f"upperarm_{side}", elbow - shoulder, shoulder)
            world[f"forearm_{side}"] = rig.aim(f"forearm_{side}", reach - elbow, elbow)
            world[f"hand_{side}"] = rig.aim(f"hand_{side}", reach - elbow, reach)
            for k in ("upperarm", "forearm", "hand"):
                local.pop(f"{k}_{side}", None)
    return rig.solve(world, local)


def pelvis(pitch=0.0, yaw=0.0, roll=0.0) -> Quaternion:
    """Pelvis rotation; positive pitch leans forward (toward +Y)."""
    return kit.about((0, 0, 1), yaw) @ kit.about((1, 0, 0), -pitch) @ kit.about((0, 1, 0), roll)


def lowest(rig, body: Body) -> float:
    """Height of the lowest bone joint of `body` (the root aside), m."""
    basis = solve(rig, body)
    posed = {}
    for name in rig.order:
        parent = rig.parent[name]
        rel = rig.rest[name] if parent is None else rig.rest[parent].inverted() @ rig.rest[name]
        above = Matrix.Identity(4) if parent is None else posed[parent]
        posed[name] = above @ rel @ basis[name]
    # The root sits on the floor by definition; it is not flesh.
    return min(m.translation.z for name, m in posed.items() if name != "root")


def on_floor(rig, make, floor: float = 0.02) -> Body:
    """`make(lift)` (a body raised by `lift` metres) with the smallest lift
    that keeps every joint above the floor: a roll's shoulders, a fallen
    body's back. Bodies already clear of it are left where they are."""
    lift = 0.0
    for _ in range(3):
        low = lowest(rig, make(lift))
        if low >= floor - 1e-4:
            break
        lift += floor - low
    return make(lift)


def keyed(rig, name, n, body_at, props=None):
    """Keys frames 0..n with `body_at(t)` for t in [0, 1]."""
    act = kit.new_action(rig, name)
    for f in range(n + 1):
        rig.key(f, solve(rig, body_at(f / n)))
    for k, v in (props or {}).items():
        act[k] = v
    return act


def curve(t, keys):
    """Smooth piecewise curve through (time, value) keys, values float or
    Vector; holds the ends."""
    if t <= keys[0][0]:
        return keys[0][1]
    for (t0, v0), (t1, v1) in zip(keys, keys[1:]):
        if t <= t1:
            k = kit.smooth((t - t0) / (t1 - t0)) if t1 > t0 else 1.0
            return v0 + (v1 - v0) * k
    return keys[-1][1]


__all__ = ["Body", "Matrix", "curve", "keyed", "leg", "pelvis", "solve"]


def arms(loc, swing_l=0.0, swing_r=0.0, abduct=0.14, elbow=0.3, hand=0.15):
    """Free (non-IK) arms: forward swing about the shoulder, out to the
    side, elbow bend, wrist pitch."""
    for side, sx, swing in (("l", 1, swing_l), ("r", -1, swing_r)):
        loc[f"upperarm_{side}"] = kit.about((1, 0, 0), swing) @ kit.about((0, 1, 0), -sx * abduct)
        loc[f"forearm_{side}"] = kit.about((1, 0, 0), elbow)
        loc[f"hand_{side}"] = kit.about((1, 0, 0), hand)


def tail(loc, lift=0.0, yaw=0.0):
    """Tail raised by `lift` (rad, spread over the four bones) and swung by `yaw`."""
    for i in range(1, 5):
        loc[f"tail_0{i}"] = kit.about((0, 0, 1), yaw * (0.6 + 0.2 * i)) @ kit.about((1, 0, 0), -lift / 4)


def look(loc, spine=0.0, head=0.0, yaw=0.0):
    """Bend the spine forward by `spine` (rad over three bones) and pitch
    neck and head by `head`; `yaw` turns the chest."""
    for name in ("spine_01", "spine_02", "spine_03"):
        loc[name] = kit.about((0, 0, 1), yaw / 3) @ kit.about((1, 0, 0), -spine / 3)
    loc["neck"] = kit.about((1, 0, 0), head / 2)
    loc["head"] = kit.about((1, 0, 0), head / 2)


def wrist(rig, side) -> Vector:
    """Rest position of a wrist (forearm tail)."""
    return rig.tail(f"forearm_{side}")


def heel(rig, side) -> Vector:
    """Rest position of a heel (ankle tail)."""
    return rig.tail(f"ankle_{side}")
