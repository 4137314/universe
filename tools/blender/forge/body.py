"""The body: a skin-modifier sculpt over the skeleton, plus a scavenged suit.

The organic body is grown from the bones with Blender's skin modifier,
smoothed by subdivision and bound with automatic (heat) weights. Suit
pieces (plates, pack, belt) are rigid: each is weighted fully to one bone,
so armour never bends like flesh.
"""

import bmesh
import bpy
from mathutils import Matrix, Vector

from . import rand, skeleton

# Skin radius (metres) at each bone's head and tail.
RADII = {
    "pelvis": (0.13, 0.13), "spine_01": (0.125, 0.125), "spine_02": (0.13, 0.15),
    "spine_03": (0.15, 0.1), "neck": (0.055, 0.06), "head": (0.085, 0.05),
    "crest": (0.026, 0.005), "clavicle": (0.06, 0.065), "upperarm": (0.062, 0.05),
    "forearm": (0.052, 0.038), "hand": (0.036, 0.03), "finger_a": (0.016, 0.007),
    "finger_b": (0.016, 0.007), "thigh": (0.1, 0.07), "shin": (0.066, 0.045),
    "ankle": (0.042, 0.034), "foot": (0.038, 0.03), "toe": (0.026, 0.01),
    "tail_01": (0.06, 0.045), "tail_02": (0.045, 0.034), "tail_03": (0.034, 0.02),
    "tail_04": (0.02, 0.004),
}
# Torso cross-sections are wider than deep.
FLAT = {"pelvis": 1.25, "spine_01": 1.2, "spine_02": 1.3, "spine_03": 1.35}
SUBDIVISIONS = 2


def _kind(bone: str) -> str:
    base = bone.rsplit("_", 1)[0] if bone[-2:] in ("_l", "_r") else bone
    return "crest" if base == "crest" else base


def _lattice(spec):
    """Points and edges along the bones, with a skin radius per point."""
    places = skeleton.layout(spec)
    parents = dict(skeleton.BONES)
    points, radii, edges, index = [], [], [], {}

    def point(p, r):
        key = tuple(round(c, 4) for c in p)
        if key not in index:
            index[key] = len(points)
            points.append(Vector(p))
            radii.append([])
        radii[index[key]].append(r)
        return index[key]

    for name, parent in skeleton.BONES:
        if name == "root":
            continue
        kind = _kind(name)
        r0, r1 = RADII[kind]
        flat = FLAT.get(kind, 1.0)
        head, tail = places[name]
        a = point(head, (r0 * flat, r0))
        b = point(tail, (r1 * flat, r1))
        edges.append((a, b))
        if parent and parent != "root":
            ph, pt = places[parent]
            near = ph if (ph - head).length < (pt - head).length else pt
            if (near - head).length > 1e-4:
                edges.append((point(near, radii[index[tuple(round(c, 4) for c in near)]][0]), a))
    # A rounded skull: an extra point between the head bone's ends.
    h0, h1 = places["head"]
    mid = point(h0.lerp(h1, 0.55) + Vector((0, 0.01, 0)), (0.115, 0.105))
    # A short muzzle forward of the skull.
    snout = point(h0.lerp(h1, 0.35) + Vector((0, 0.11, 0)), (0.05, 0.045))
    edges.append((mid, snout))
    edges.append((index[tuple(round(c, 4) for c in h0)], mid))
    edges.append((mid, index[tuple(round(c, 4) for c in h1)]))
    edges = [e for e in edges if e[0] != e[1]]
    # Drop the direct head edge that the skull point replaces.
    direct = (index[tuple(round(c, 4) for c in h0)], index[tuple(round(c, 4) for c in h1)])
    edges = [e for e in dict.fromkeys(edges) if e != direct]
    sizes = [tuple(max(r[i] for r in rs) for i in (0, 1)) for rs in radii]
    return points, edges, sizes, index[tuple(round(c, 4) for c in places["pelvis"][0])]


def _organic(spec, rig):
    points, edges, sizes, root = _lattice(spec)
    me = bpy.data.meshes.new("survivor_body")
    me.from_pydata([tuple(p) for p in points], edges, [])
    obj = bpy.data.objects.new("survivor_body", me)
    bpy.context.scene.collection.objects.link(obj)
    skin = obj.modifiers.new("skin", "SKIN")
    skin.use_smooth_shade = True
    for i, sv in enumerate(me.skin_vertices[0].data):
        sv.radius = sizes[i]
        sv.use_root = i == root
    sub = obj.modifiers.new("subsurf", "SUBSURF")
    sub.levels = SUBDIVISIONS
    sub.render_levels = SUBDIVISIONS
    _apply_all(obj)
    return obj


def _apply_all(obj):
    bpy.context.view_layer.objects.active = obj
    for m in list(obj.modifiers):
        bpy.ops.object.modifier_apply(modifier=m.name)


def _box(name, size, at, bone, material, bevel=0.01):
    """A bevelled box weighted fully to `bone`."""
    me = bpy.data.meshes.new(name)
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0, matrix=Matrix.Diagonal((*size, 1.0)))
    bmesh.ops.bevel(bm, geom=bm.edges[:], offset=bevel, segments=2, affect="EDGES")
    bm.to_mesh(me)
    bm.free()
    me.transform(Matrix.Translation(at))
    obj = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(obj)
    group = obj.vertex_groups.new(name=bone)
    group.add(range(len(me.vertices)), 1.0, "REPLACE")
    tag = me.attributes.new("forge_piece", "INT", "FACE")
    for i in range(len(me.polygons)):
        tag.data[i].value = PIECE_TAG[material]
    return obj


def _suit(spec, rig):
    """Armour plates, a pack and accent lights, placed from the bones."""
    places = skeleton.layout(spec)
    jitter = rand.stream(spec.seed, "suit")
    pieces = []
    chest_h, chest_t = places["spine_02"]
    chest = chest_h.lerp(chest_t, 0.6)
    hh, ht = places["head"]
    for sx in (1, -1):
        eye = hh.lerp(ht, 0.52) + Vector((sx * 0.062, 0.085, 0))
        pieces.append(_box("eye", (0.03, 0.012, 0.018), eye, "head", "accent", 0.004))
    pieces.append(_box("chest_plate", (0.24, 0.05, 0.18), chest + Vector((0, 0.15, 0)), "spine_02", "plate"))
    pieces.append(_box("chest_light", (0.08, 0.012, 0.012), chest + Vector((0, 0.178, 0.05)), "spine_02", "accent", 0.003))
    back = places["spine_03"][0]
    pieces.append(_box("pack", (0.24, 0.12, 0.3), back + Vector((0, -0.17, -0.02)), "spine_03", "plate", 0.025))
    pieces.append(_box("pack_light", (0.012, 0.012, 0.2), back + Vector((0.09, -0.232, -0.02)), "spine_03", "accent", 0.003))
    belt = places["pelvis"][0].lerp(places["pelvis"][1], 0.4)
    pieces.append(_box("belt", (0.36, 0.3, 0.06), belt, "pelvis", "suit", 0.025))
    for side, sx in (("l", 1), ("r", -1)):
        sh = places[f"upperarm_{side}"][0]
        tilt = 0.01 * jitter.uniform(-1, 1)
        pieces.append(_box(f"pauldron_{side}", (0.11, 0.12, 0.05), sh + Vector((sx * 0.02, 0, 0.04 + tilt)), f"upperarm_{side}", "plate"))
        kh, kt = places[f"shin_{side}"]
        pieces.append(_box(f"greave_{side}", (0.07, 0.03, 0.2), kh.lerp(kt, 0.45) + Vector((0, 0.05, 0)), f"shin_{side}", "plate"))
        fh, ft = places[f"forearm_{side}"]
        pieces.append(_box(f"bracer_{side}", (0.07, 0.07, 0.12), fh.lerp(ft, 0.55), f"forearm_{side}", "suit", 0.015))
        pieces.append(_box(f"bracer_light_{side}", (0.01, 0.075, 0.01), fh.lerp(ft, 0.55) + Vector((sx * 0.036, 0, 0.03)), f"forearm_{side}", "accent", 0.003))
    return pieces


# Face tag of rigid pieces: 1 + the material's slot (see materials.ORDER).
PIECE_TAG = {"skin": 1, "suit": 2, "plate": 3, "accent": 4}

SUIT_BONES = {"pelvis", "spine_01", "spine_02", "spine_03", "clavicle", "upperarm",
              "forearm", "thigh", "shin"}


def build(spec, rig) -> bpy.types.Object:
    """The full body mesh, bound to `rig` (armature modifier, parented)."""
    organic = _organic(spec, rig)
    root = rig.data.bones["root"]
    root.use_deform = False
    # Heat weights for the organic part.
    bpy.ops.object.select_all(action="DESELECT")
    organic.select_set(True)
    rig.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.parent_set(type="ARMATURE_AUTO")
    # Clothes on the trunk and upper limbs; bare skin elsewhere.
    _mark_cloth(organic)
    pieces = _suit(spec, rig)
    bpy.ops.object.select_all(action="DESELECT")
    for p in pieces:
        p.select_set(True)
    organic.select_set(True)
    bpy.context.view_layer.objects.active = organic
    bpy.ops.object.join()
    _clean_weights(organic)
    organic.name = "survivor_body"
    return organic


def _mark_cloth(obj):
    """Per-face material tag from the bone that moves the face most."""
    names = {g.index: g.name for g in obj.vertex_groups}
    cloth = []
    for poly in obj.data.polygons:
        weights = {}
        for vi in poly.vertices:
            for g in obj.data.vertices[vi].groups:
                weights[names[g.group]] = weights.get(names[g.group], 0) + g.weight
        bone = max(sorted(weights), key=weights.get) if weights else "pelvis"
        if _kind(bone) in SUIT_BONES:
            cloth.append(poly.index)
    attr = obj.data.attributes.new("forge_cloth", "BOOLEAN", "FACE")
    for i in cloth:
        attr.data[i].value = True


def _clean_weights(obj):
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.vertex_group_clean(group_select_mode="ALL", limit=0.01)
    bpy.ops.object.vertex_group_limit_total(group_select_mode="ALL", limit=4)
    bpy.ops.object.vertex_group_normalize_all(lock_active=False)
