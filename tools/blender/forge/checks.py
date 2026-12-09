"""Checks run on built characters; each returns a list of problems."""

import os
import tomllib

from . import skeleton

MAX_BONES = 48
# The game's move table: clip names and the durations they must match.
MOVES = os.path.join(os.path.dirname(__file__), "..", "..", "..", "assets", "moves.toml")
# A foot on the ground may drift this far over one contact, m.
FOOT_SLIDE = 0.02
# In place: the pelvis ends this close (m, horizontally) to where it began;
# the game moves the body.
DRIFT = 0.05
# Lowest a bone may go below the floor, m (flesh is thin at the joints).
FLOOR = -0.04


def moves() -> dict:
    """Move clip name -> duration, s, from the game's table."""
    with open(MOVES, "rb") as f:
        return {m["clip"]: m["duration"] for m in tomllib.load(f)["move"]}


def coverage(spec) -> list:
    """Every clip the game's moves play must be in the spec."""
    have = {c.name for c in spec.clips}
    return [f"missing clip {name}" for name in moves() if name not in have]


def bones(armature) -> list:
    errors = []
    want = dict(skeleton.BONES)
    have = {b.name: (b.parent.name if b.parent else None) for b in armature.data.bones}
    for name in want.keys() - have.keys():
        errors.append(f"missing bone {name}")
    for name in have.keys() - want.keys():
        errors.append(f"unexpected bone {name}")
    for name in want.keys() & have.keys():
        if want[name] != have[name]:
            errors.append(f"{name}: parent {have[name]}, expected {want[name]}")
    if len(have) > MAX_BONES:
        errors.append(f"{len(have)} bones, budget {MAX_BONES}")
    return errors


def mesh(lods, spec) -> list:
    """Triangle budgets, influences and bone-only vertex groups."""
    errors = []
    names = set(dict(skeleton.BONES))
    for obj, budget in zip(lods, spec.lods):
        n = sum(len(p.vertices) - 2 for p in obj.data.polygons)
        if n > budget:
            errors.append(f"{obj.name}: {n} triangles, budget {budget}")
        stray = {g.name for g in obj.vertex_groups} - names
        if stray:
            errors.append(f"{obj.name}: groups {sorted(stray)} are not bones")
        for v in obj.data.vertices:
            w = [g.weight for g in v.groups if g.weight > 0]
            if not 1 <= len(w) <= 4 or abs(sum(w) - 1) > 1e-3:
                errors.append(f"{obj.name}: vertex {v.index} has weights {w}")
                break
    return errors


def _track(armature, action, bone):
    import bpy

    armature.animation_data.action = action
    start, end = (int(f) for f in action.frame_range)
    out = []
    for f in range(start, end + 1):
        bpy.context.scene.frame_set(f)
        out.append(armature.pose.bones[bone].head.copy())
    return out


def clip(armature, action, clip_spec) -> list:
    """Duration, loop closure and (for moving clips) planted feet."""
    from .motion.kit import FPS

    errors = []
    start, end = action.frame_range
    if end <= start:
        errors.append("zero duration")
        return errors
    if clip_spec.loop:
        for fc in _fcurves(action):
            a, b = fc.evaluate(start), fc.evaluate(end)
            limit = 0.001 if fc.data_path.endswith("location") else 0.004
            if abs(a - b) > limit:
                errors.append(f"loop gap {fc.data_path}[{fc.array_index}] {a:.4f} vs {b:.4f}")
                break
    want = moves().get(clip_spec.name)
    if want is not None and abs((end - start) / FPS - want) > 1 / FPS + 1e-6:
        errors.append(f"lasts {(end - start) / FPS:.3f} s, the game expects {want} s")
    errors += _in_place(armature, action, clip_spec)
    speed = action.get("speed")
    if speed is not None:
        for side in ("l", "r"):
            track = _track(armature, action, f"foot_{side}")
            ground = min(p.z for p in track)
            for a, b in zip(track, track[1:]):
                # On the ground at both ends: a foot already lifting
                # into its swing is moving, not slipping.
                if a.z <= ground + 0.0005 and b.z <= ground + 0.0005:
                    v = (b - a) * FPS
                    slip = (v + __import__("mathutils").Vector((0, speed, 0))).length
                    if slip > 0.05:
                        errors.append(f"foot_{side} slips {slip:.3f} m/s while planted")
                        break
    armature.animation_data.action = None
    return errors


def _in_place(armature, action, clip_spec) -> list:
    """No drift, no feet skating while planted, nothing through the floor.

    Airborne clips (`air` in the spec params) leave the floor to physics;
    clips that end lying down (`down`) end wherever the body fell; a
    slide (`skid`) skids its feet on purpose.
    """
    errors = []
    start, end = (int(f) for f in action.frame_range)
    pelvis = _track(armature, action, "pelvis")
    rest = armature.data.bones["pelvis"].head_local
    drift = (pelvis[-1] - rest).to_2d().length
    if not clip_spec.loop and not clip_spec.params.get("down", False) and drift > DRIFT:
        errors.append(f"pelvis ends {drift:.3f} m off its mark; the game moves the body")
    if action.get("speed") is None and not clip_spec.params.get("skid", False):
        for side in ("l", "r"):
            track = _track(armature, action, f"foot_{side}")
            # Standing height of the heel: a clip may start off the ground.
            rest = armature.data.bones[f"foot_{side}"].head_local.z
            slide = 0.0
            for a, b in zip(track, track[1:]):
                if a.z <= rest + 0.005 and b.z <= rest + 0.005:
                    slide += (b - a).to_2d().length
                    if slide > FOOT_SLIDE:
                        errors.append(f"foot_{side} slides {slide:.3f} m while planted")
                        break
                else:
                    slide = 0.0
    if not clip_spec.params.get("air", False):
        import bpy

        armature.animation_data.action = action
        for f in range(start, end + 1):
            bpy.context.scene.frame_set(f)
            low = min(pb.head.z for pb in armature.pose.bones)
            if low < FLOOR:
                errors.append(f"frame {f}: a bone {low:.3f} m under the floor")
                break
    armature.animation_data.action = None
    return errors


def _fcurves(action):
    """F-curves of an action, layered (Blender 4.4+) or legacy."""
    if hasattr(action, "layers") and action.layers:
        for layer in action.layers:
            for strip in layer.strips:
                for bag in strip.channelbags:
                    yield from bag.fcurves
    else:
        yield from action.fcurves
