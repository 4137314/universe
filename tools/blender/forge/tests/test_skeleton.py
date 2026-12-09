"""The skeleton standard: names, hierarchy, placement."""

import _path  # noqa: F401  (sets sys.path)

from forge import checks, skeleton, spec

names = [n for n, _ in skeleton.BONES]
assert len(names) == len(set(names)), "unique bone names"
seen = set()
for name, parent in skeleton.BONES:
    assert parent is None or parent in seen, f"{name}: parent {parent} must come first"
    seen.add(name)
assert len(names) <= 48, f"{len(names)} bones"

s = spec.load(_path.SPEC)
arm = skeleton.build(s)
built = {b.name for b in arm.data.bones}
assert built == set(names), f"missing {set(names) - built}, extra {built - set(names)}"
assert checks.bones(arm) == [], checks.bones(arm)

top = (arm.matrix_world @ arm.data.bones["head"].tail_local).z
assert abs(top - s.height_m) <= 0.03 * s.height_m, f"head top {top:.3f} vs {s.height_m}"
for side in "lr":
    z = (arm.matrix_world @ arm.data.bones[f"toe_{side}"].tail_local).z
    assert abs(z - skeleton.SOLE) <= 0.01, f"toe_{side} at {z:.3f}"
print("PASS test_skeleton")
