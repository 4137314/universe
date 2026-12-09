"""Tools shared by every motion module.

Poses are written in armature space (Z-up, facing +Y) and converted to the
pose-bone rotations Blender keys, with our own forward kinematics, so no
per-bone scene updates are needed while authoring.
"""

import math

import bpy
from mathutils import Matrix, Quaternion, Vector

FPS = 30


def smooth(t: float) -> float:
    """Smoothstep on [0, 1]."""
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


def ease(kind: str):
    """An easing curve on [0, 1]: "in", "out", "inout" (cubic) or "back"
    (pulls back a little before going, the way a throw winds up)."""
    def clamp(t):
        return min(max(t, 0.0), 1.0)

    curves = {
        "in": lambda t: clamp(t) ** 3,
        "out": lambda t: 1 - (1 - clamp(t)) ** 3,
        "inout": lambda t: 4 * clamp(t) ** 3 if t < 0.5 else 1 - (-2 * clamp(t) + 2) ** 3 / 2,
        "back": lambda t: clamp(t) ** 2 * (2.70158 * clamp(t) - 1.70158),
    }
    return curves[kind]


def anticipate(f, amount: float, span: float = 3 / 30):
    """`f(t)` with a dip of `amount` against its motion during the first
    `span` (fraction of the clip): the wind-up before an action."""
    def g(t):
        if 0.0 <= t < span:
            return f(t) - amount * math.sin(math.pi * t / span)
        return f(t)

    return g


def overshoot(f, amount: float, settle: float = 0.25):
    """`f(t)` that carries past its end by `amount` and settles back over
    the last `settle` of the clip: weight arriving and stopping."""
    def g(t):
        t0 = 1.0 - settle
        if t0 < t <= 1.0:
            k = (t - t0) / settle
            return f(t) + amount * math.sin(math.pi * k) * (1 - k)
        return f(t)

    return g


def arc(start: Vector, end: Vector, lift: float, t: float) -> Vector:
    """A point travelling from `start` to `end` over a raised arc (a foot
    stepping, a hand swinging): `lift` metres up at the middle."""
    t = min(max(t, 0.0), 1.0)
    k = smooth(t)
    return start.lerp(end, k) + Vector((0, 0, lift * math.sin(math.pi * t)))


def wave(u: float, harmonic: int = 1, phase: float = 0.0) -> float:
    """sin over a cycle position `u` in [0, 1): exactly periodic, so loops close."""
    return math.sin(2 * math.pi * (harmonic * u + phase))


def two_bone_ik(root: Vector, target: Vector, a: float, b: float, pole: Vector):
    """Joint position of a two-segment chain of lengths a, b from `root`
    reaching toward `target`, bending toward `pole`. Unreachable targets
    straighten the chain toward them. Returns (mid, end)."""
    to = target - root
    d = to.length
    if d < 1e-6:
        to, d = Vector((0, 0, -1)), 1e-6
    axis = to / d
    reach = min(d, a + b - 1e-5)
    reach = max(reach, abs(a - b) + 1e-5)
    # Law of cosines: distance along the axis to the bend, and its height.
    x = (a * a - b * b + reach * reach) / (2 * reach)
    h = math.sqrt(max(a * a - x * x, 0.0))
    bend = pole - root
    bend -= axis * bend.dot(axis)
    if bend.length < 1e-6:
        bend = axis.orthogonal()
    bend.normalize()
    mid = root + axis * x + bend * h
    end = root + axis * reach
    return mid, end


class Rig:
    """Rest data of an armature, for forward kinematics in armature space."""

    def __init__(self, armature):
        self.obj = armature
        self.rest = {b.name: b.matrix_local.copy() for b in armature.data.bones}
        self.parent = {b.name: (b.parent.name if b.parent else None) for b in armature.data.bones}
        self.length = {b.name: b.length for b in armature.data.bones}
        self.order = [b.name for b in armature.data.bones]  # parents before children
        for pb in armature.pose.bones:
            pb.rotation_mode = "QUATERNION"

    def head(self, name):
        return self.rest[name].translation.copy()

    def tail(self, name):
        m = self.rest[name]
        return m.translation + m.to_3x3().col[1] * self.length[name]

    def aim(self, name: str, direction: Vector, at: Vector | None = None) -> Matrix:
        """Armature-space matrix of `name` pointing its Y axis along
        `direction` with the least rotation from rest (keeps the roll)."""
        rest = self.rest[name]
        q = rest.to_3x3().col[1].rotation_difference(direction.normalized())
        m = (q.to_matrix() @ rest.to_3x3()).to_4x4()
        m.translation = rest.translation if at is None else at
        return m

    def solve(self, world: dict, local: dict) -> dict:
        """Pose bases from desired armature-space matrices (`world`) and
        rest-relative rotations about armature axes (`local`, Quaternion
        or (Quaternion, Vector offset)). Returns name -> basis Matrix."""
        return self._fk(world, local)[1]

    def posed(self, world: dict, local: dict) -> dict:
        """Armature-space matrices of every bone for the same inputs."""
        return self._fk(world, local)[0]

    def _fk(self, world: dict, local: dict):
        posed, basis = {}, {}
        for name in self.order:
            parent = self.parent[name]
            rel = self.rest[name] if parent is None else self.rest[parent].inverted() @ self.rest[name]
            above = Matrix.Identity(4) if parent is None else posed[parent]
            if name in world:
                b = rel.inverted() @ above.inverted() @ world[name]
            elif name in local:
                spec = local[name]
                q, off = (spec, Vector()) if isinstance(spec, Quaternion) else spec
                r3 = self.rest[name].to_3x3()
                lq = (r3.inverted() @ q.to_matrix() @ r3).to_quaternion()
                b = Matrix.Translation(r3.inverted() @ off) @ lq.to_matrix().to_4x4()
            else:
                b = Matrix.Identity(4)
            basis[name] = b
            posed[name] = above @ rel @ b
        return posed, basis

    def key(self, frame: int, basis: dict):
        for name, b in basis.items():
            pb = self.obj.pose.bones[name]
            loc, rot, _ = b.decompose()
            pb.location = loc
            pb.rotation_quaternion = rot
            pb.keyframe_insert("rotation_quaternion", frame=frame, group=name)
            if name in ("root", "pelvis") or loc.length > 1e-6:
                pb.keyframe_insert("location", frame=frame, group=name)


def new_action(rig: Rig, name: str):
    act = bpy.data.actions.new(name)
    act.use_fake_user = True
    if rig.obj.animation_data is None:
        rig.obj.animation_data_create()
    rig.obj.animation_data.action = act
    return act


def frames(duration: float) -> int:
    return max(1, round(duration * FPS))


def about(axis, angle) -> Quaternion:
    return Quaternion(Vector(axis), angle)
