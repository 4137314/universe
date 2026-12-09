"""Body: budgets, weights, materials, size, determinism."""

import hashlib

import _path
import bpy

from forge import body, checks, lod, materials, skeleton, spec


def build():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = spec.load(_path.SPEC)
    rig = skeleton.build(s)
    mesh = body.build(s, rig)
    materials.apply(s, mesh)
    return s, rig, lod.build(mesh, s.lods)


def tris(obj):
    return sum(len(p.vertices) - 2 for p in obj.data.polygons)


def shape_hash(obj):
    h = hashlib.sha256()
    for v in obj.data.vertices:
        h.update(("%.5f %.5f %.5f;" % tuple(v.co)).encode())
    return h.hexdigest()


s, rig, lods = build()
assert [o.name for o in lods] == ["survivor_lod0", "survivor_lod1", "survivor_lod2"], [o.name for o in lods]
for obj, budget in zip(lods, s.lods):
    assert 0 < tris(obj) <= budget, f"{obj.name}: {tris(obj)} > {budget}"
assert tris(lods[0]) > 0.5 * s.lods[0], f"LOD0 uses its budget: {tris(lods[0])}"
assert checks.mesh(lods, s) == [], checks.mesh(lods, s)

names = {n for n, _ in skeleton.BONES}
for obj in lods:
    groups = {g.index: g.name for g in obj.vertex_groups}
    assert set(groups.values()) <= names, set(groups.values()) - names
    for v in obj.data.vertices:
        w = [g.weight for g in v.groups if g.weight > 0]
        assert 1 <= len(w) <= 4, f"{obj.name} v{v.index}: {len(w)} influences"
        assert abs(sum(w) - 1) < 1e-3, f"{obj.name} v{v.index}: sum {sum(w)}"
    assert any(m.type == "ARMATURE" and m.object == rig for m in obj.modifiers)
    assert sorted(m.name for m in obj.data.materials) == ["accent", "plate", "skin", "suit"]

top = max(v.co.z for v in lods[0].data.vertices)
low = min(v.co.z for v in lods[0].data.vertices)
assert abs(low) <= 0.012, f"soles at {low:.3f}, not on the ground"
assert abs((top - low) - s.height_m) <= 0.03 * s.height_m, f"height {top - low:.3f}"

counts = [tris(o) for o in lods]
first = shape_hash(lods[0])
_, _, again = build()
assert shape_hash(again[0]) == first, "same spec, same shape"
print("PASS test_body", counts)
