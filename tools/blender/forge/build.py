"""Builds a character: blender -b --factory-startup --python-exit-code 1 -P build.py -- --spec S --out O.

Stages run in a fixed order from an empty scene; later stages are added as
the pipeline grows. `--check` only runs the checks on a built scene.
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..")))

import bpy  # noqa: E402

from forge import body, checks, lod, materials, skeleton, spec as specs  # noqa: E402


def clear(factory: bool = True):
    """An empty scene: factory settings headless (deterministic), or just
    a fresh scene inside a running Blender session."""
    if factory:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        return
    for obj in list(bpy.context.scene.objects):
        bpy.data.objects.remove(obj)
    bpy.data.orphans_purge(do_recursive=True)


def run(spec_path: str, with_motion: bool = False, factory: bool = True) -> dict:
    """Builds everything for a spec; returns the built objects by role."""
    clear(factory)
    s = specs.load(spec_path)
    rig = skeleton.build(s)
    problems = checks.bones(rig) + checks.coverage(s)
    mesh = body.build(s, rig)
    materials.apply(s, mesh)
    lods = lod.build(mesh, s.lods)
    problems += checks.mesh(lods, s)
    actions = []
    if with_motion:
        from forge import motion

        actions = motion.build_all(s, rig)
        for act, clip in zip(actions, s.clips):
            problems += [f"{clip.name}: {p}" for p in checks.clip(rig, act, clip)]
    if problems:
        raise SystemExit("\n".join(problems))
    return {"spec": s, "rig": rig, "lods": lods, "actions": actions}


def main(argv):
    ap = argparse.ArgumentParser(prog="forge")
    ap.add_argument("--spec", required=True)
    ap.add_argument("--out")
    args = ap.parse_args(argv)
    built = run(args.spec, with_motion=bool(args.out))
    if args.out:
        from forge import contentid, export

        export.write(args.out, built)
        print("forge: wrote", args.out, contentid.of_file(args.out))
    print("forge: built", built["spec"].name)


if __name__ == "__main__":
    main(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
