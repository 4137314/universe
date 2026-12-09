"""Materials from the palette: skin, suit fabric, metal plates, accent lights."""

import bpy

ORDER = ("skin", "suit", "plate", "accent")
LOOK = {  # roughness, metallic, emission strength
    "skin": (0.55, 0.0, 0.0),
    "suit": (0.85, 0.0, 0.0),
    "plate": (0.35, 0.85, 0.0),
    "accent": (0.3, 0.0, 6.0),
}


def _material(name, color):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    rough, metal, glow = LOOK[name]
    bsdf.inputs["Base Color"].default_value = (*color, 1.0)
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Metallic"].default_value = metal
    if glow:
        bsdf.inputs["Emission Color"].default_value = (*color, 1.0)
        bsdf.inputs["Emission Strength"].default_value = glow
    return m


def apply(spec, obj):
    """Assigns the four materials: rigid pieces by their tag, the organic
    body by its cloth attribute."""
    mats = {n: _material(n, spec.palette[n]) for n in ORDER}
    for n in ORDER:
        obj.data.materials.append(mats[n])
    slot = {n: i for i, n in enumerate(ORDER)}
    cloth = obj.data.attributes.get("forge_cloth")
    piece = obj.data.attributes.get("forge_piece")
    for poly in obj.data.polygons:
        tag = piece.data[poly.index].value if piece else 0
        if tag:
            poly.material_index = tag - 1
        elif cloth and cloth.data[poly.index].value:
            poly.material_index = slot["suit"]
        else:
            poly.material_index = slot["skin"]
    for name in ("forge_cloth", "forge_piece"):
        a = obj.data.attributes.get(name)
        if a:
            obj.data.attributes.remove(a)
