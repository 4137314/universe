"""Checks run on built characters; each returns a list of problems."""

from . import skeleton

MAX_BONES = 48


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


def _fcurves(action):
    """F-curves of an action, layered (Blender 4.4+) or legacy."""
    if hasattr(action, "layers") and action.layers:
        for layer in action.layers:
            for strip in layer.strips:
                for bag in strip.channelbags:
                    yield from bag.fcurves
    else:
        yield from action.fcurves
