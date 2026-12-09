"""Motion: one module per clip family, each `build(rig, clip_spec) -> Action`."""

from . import acrobatics, air, combat, kit, locomotion, parkour, reactions, weapons, work

FAMILIES = {"locomotion": locomotion, "air": air, "parkour": parkour,
            "combat": combat, "work": work, "acrobatics": acrobatics,
            "weapons": weapons, "reactions": reactions}


def build_all(spec, armature, only=None) -> list:
    """Actions for the spec's clips (or the named subset), in spec order."""
    rig = kit.Rig(armature)
    out = []
    for clip in spec.clips:
        if only is not None and clip.name not in only:
            continue
        family = FAMILIES.get(clip.family)
        if family is None:
            raise KeyError(f"no motion family {clip.family!r} for clip {clip.name}")
        out.append(family.build(rig, clip))
    armature.animation_data.action = None
    return out
