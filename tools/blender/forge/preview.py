"""Renders a quick look at a spec: front, side and back, one image.

blender -b --factory-startup -P preview.py -- --spec S --out O.png [--clip NAME --frame F]
"""

import argparse
import math
import os
import sys

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..")))

import bpy  # noqa: E402
from mathutils import Vector  # noqa: E402

from forge import build  # noqa: E402


def shoot(out, views=(("front", 0), ("side", 90), ("back", 180))):
    scene = bpy.context.scene
    # Cycles on the CPU: works headless without a GPU context.
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 24
    scene.cycles.use_denoising = False
    world = bpy.data.worlds.new("w")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.25, 0.27, 0.32, 1)
    scene.world = world
    for name, rot, power in (("key", (0.8, 0.3, 0.6), 4.0), ("rim", (1.2, 0, 3.4), 2.5)):
        sun = bpy.data.objects.new(name, bpy.data.lights.new(name, "SUN"))
        sun.data.energy = power
        sun.rotation_euler = rot
        scene.collection.objects.link(sun)
    scene.render.resolution_x, scene.render.resolution_y = 420, 640
    scene.render.film_transparent = False
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    scene.collection.objects.link(cam)
    scene.camera = cam
    cam.data.lens = 50
    paths = []
    for name, deg in views:
        a = math.radians(deg)
        cam.location = Vector((5.2 * math.sin(a), 5.2 * math.cos(a), 1.0))
        cam.rotation_euler = (math.radians(90), 0, math.radians(180 + deg) if deg else math.radians(180))
        cam.rotation_euler = (Vector((0, 0, 0.95)) - cam.location).to_track_quat("-Z", "Y").to_euler()
        path = f"{out}.{name}.png"
        scene.render.filepath = path
        bpy.ops.render.render(write_still=True)
        paths.append(path)
    return paths


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("--spec", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--clip", action="append", default=[], help="side-view contact sheet of a clip")
    ap.add_argument("--frames", type=int, default=6)
    args = ap.parse_args(argv)
    built = build.run(args.spec)
    for o in list(bpy.data.objects):
        if o.name.startswith("survivor_lod") and o.name != "survivor_lod0":
            o.hide_render = True
    if not args.clip:
        print("forge preview:", shoot(args.out))
        return
    from forge import motion

    rig = built["rig"]
    actions = {a.name: a for a in motion.build_all(built["spec"], rig, only=args.clip)}
    paths = []
    for name in args.clip:
        act = actions[name]
        rig.animation_data.action = act
        start, end = (int(f) for f in act.frame_range)
        for i in range(args.frames):
            f = start + (end - start) * i // args.frames
            bpy.context.scene.frame_set(f)
            paths += shoot(f"{args.out}.{name}.{i}", (("side", 90),))
    print("forge preview:", paths)


if __name__ == "__main__":
    main(sys.argv[sys.argv.index("--") + 1:])
