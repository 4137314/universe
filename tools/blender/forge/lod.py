"""Levels of detail: the same rig and weights, fewer triangles."""

import bpy


def triangles(obj) -> int:
    return sum(len(p.vertices) - 2 for p in obj.data.polygons)


def build(body, budgets) -> list:
    """`survivor_lod0..n` from `body`, each within its triangle budget.

    Collapse decimation keeps vertex groups and UV-less attributes, and the
    armature modifier and parent are copied, so every LOD deforms the same.
    """
    out = []
    for i, budget in enumerate(budgets):
        obj = body.copy()
        obj.data = body.data.copy()
        obj.name = obj.data.name = f"survivor_lod{i}"
        bpy.context.scene.collection.objects.link(obj)
        have = triangles(obj)
        if have > budget:
            dec = obj.modifiers.new("decimate", "DECIMATE")
            dec.decimate_type = "COLLAPSE"
            dec.ratio = 0.97 * budget / have
            dec.use_symmetry = True
            dec.symmetry_axis = "X"
            bpy.context.view_layer.objects.active = obj
            # Apply before the armature modifier so the rest shape is decimated.
            bpy.ops.object.modifier_move_to_index(modifier="decimate", index=0)
            bpy.ops.object.modifier_apply(modifier="decimate")
        _renormalise(obj)
        out.append(obj)
    bpy.data.objects.remove(body)
    return out


def _renormalise(obj):
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.vertex_group_clean(group_select_mode="ALL", limit=0.01)
    bpy.ops.object.vertex_group_limit_total(group_select_mode="ALL", limit=4)
    bpy.ops.object.vertex_group_normalize_all(lock_active=False)
