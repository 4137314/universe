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
