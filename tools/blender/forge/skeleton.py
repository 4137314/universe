"""The skeleton standard shared by forge and the game.

Bone names and hierarchy are a contract: the game's clip mapping, IK and
first-person view address bones by these names. Characters differ only in
proportions. Blender is Z-up and the character faces +Y, which the glTF
exporter turns into Y-up facing -Z: Bevy's forward.
"""

import bpy
from mathutils import Vector

SIDES = ("l", "r")
_LIMB = ("clavicle", "upperarm", "forearm", "hand", "finger_a", "finger_b",
         "thigh", "shin", "ankle", "foot", "toe")
_LIMB_PARENT = {
    "clavicle": "spine_03", "upperarm": "clavicle", "forearm": "upperarm",
    "hand": "forearm", "finger_a": "hand", "finger_b": "hand",
    "thigh": "pelvis", "shin": "thigh", "ankle": "shin", "foot": "ankle", "toe": "foot",
}


def _bones():
    out = [("root", None), ("pelvis", "root"), ("spine_01", "pelvis"),
           ("spine_02", "spine_01"), ("spine_03", "spine_02"), ("neck", "spine_03"),
           ("head", "neck"), ("crest_l", "head"), ("crest_r", "head")]
    for side in SIDES:
        for b in _LIMB:
            parent = _LIMB_PARENT[b]
            if parent not in ("pelvis", "spine_03"):
                parent = f"{parent}_{side}"
            out.append((f"{b}_{side}", parent))
    out += [("tail_01", "pelvis"), ("tail_02", "tail_01"), ("tail_03", "tail_02"),
            ("tail_04", "tail_03")]
    return tuple(out)


BONES = _bones()

# Digitigrade leg: thigh forward, shin back, long ankle forward, foot and toe flat.
_LEG_DIRS = {
    "thigh": Vector((0, 0.25, -1)), "shin": Vector((0, -0.45, -1)),
    "ankle": Vector((0, 0.12, -1)), "foot": Vector((0, 1, -0.6)), "toe": Vector((0, 1, 0)),
}


# Flesh under the toe and foot bones, metres.
SOLE = 0.02


def layout(spec) -> dict:
    """Bone name -> (head, tail) in metres, Z-up, facing +Y."""
    p = spec.proportions
    leg = ("thigh", "shin", "ankle", "foot", "toe")
    drop = sum(-(_LEG_DIRS[b].normalized() * p[b]).z for b in leg)
    # Bones run through the middle of the flesh: lift them by the sole's
    # thickness so the skin, not the bone, touches the ground.
    hip_z = drop + SOLE
    out = {"root": (Vector((0, 0, 0)), Vector((0, 0.25, 0)))}
    pelvis = Vector((0, 0, hip_z))
    # Torso shares what is left of the height in fixed fractions.
    torso = spec.height_m - hip_z
    seg = {"pelvis": 0.12, "spine_01": 0.16, "spine_02": 0.16, "spine_03": 0.16,
           "neck": 0.12, "head": 0.28}
    z = hip_z
    prev = None
    for name, frac in seg.items():
        head = Vector((0, 0, z)) if prev is None else out[prev][1].copy()
        lean = 0.04 if name in ("neck", "head") else 0.0
        tail = head + Vector((0, lean * torso, frac * torso))
        out[name] = (head, tail)
        prev = name
        z = tail.z
    # The head bone's tail is the top of the skull.
    h_head, h_tail = out["head"]
    out["head"] = (h_head, Vector((h_tail.x, h_tail.y, spec.height_m)))
    for side, sx in (("l", 1.0), ("r", -1.0)):
        hip = pelvis + Vector((sx * p["hip_width"], 0, 0))
        at = hip
        for b in leg:
            tail = at + _LEG_DIRS[b].normalized() * p[b]
            out[f"{b}_{side}"] = (at, tail)
            at = tail
        top = out["spine_03"][1]
        shoulder = top + Vector((sx * p["shoulder_width"], 0, -0.04))
        out[f"clavicle_{side}"] = (top + Vector((sx * 0.03, 0, -0.04)), shoulder)
        elbow = shoulder + Vector((sx * 0.06, 0.02, -p["upperarm"]))
        out[f"upperarm_{side}"] = (shoulder, elbow)
        wrist = elbow + Vector((sx * 0.01, 0.06, -p["forearm"]))
        out[f"forearm_{side}"] = (elbow, wrist)
        palm = wrist + Vector((0, 0.02, -p["hand"]))
        out[f"hand_{side}"] = (wrist, palm)
        out[f"finger_a_{side}"] = (palm, palm + Vector((sx * 0.015, 0.01, -p["finger"])))
        out[f"finger_b_{side}"] = (palm, palm + Vector((-sx * 0.015, 0.01, -p["finger"])))
        skull = out["head"][0].lerp(out["head"][1], 0.7)
        out[f"crest_{side}"] = (skull + Vector((sx * 0.05, -0.03, 0)),
                                skull + Vector((sx * 0.08, -p["crest"], p["crest"] * 0.6)))
    at = pelvis + Vector((0, -0.06, 0.02))
    for i in range(1, 5):
        tail = at + Vector((0, -p["tail"], -0.35 * p["tail"]))
        out[f"tail_0{i}"] = (at, tail)
        at = tail
    return out


def build(spec) -> bpy.types.Object:
    """Creates the armature for `spec` in the current scene, at the origin."""
    data = bpy.data.armatures.new(f"{spec.name}_rig")
    obj = bpy.data.objects.new(f"{spec.name}_rig", data)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.mode_set(mode="EDIT")
    places = layout(spec)
    for name, parent in BONES:
        b = data.edit_bones.new(name)
        b.head, b.tail = places[name]
        b.roll = 0.0
        if parent:
            b.parent = data.edit_bones[parent]
    bpy.ops.object.mode_set(mode="OBJECT")
    return obj
