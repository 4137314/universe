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
