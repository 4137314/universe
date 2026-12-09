# SPDX-License-Identifier: MIT OR Apache-2.0
"""Universe for Blender: import the game's deterministic content.

Install: Edit > Preferences > Add-ons > Install from Disk > this file.
Then File > Import > Universe (.glb from seed).

Everything comes from `universe-export` (cargo build --release -p
universe-export), the same Rust code the game runs: creatures with their
idle, walk, hit, die and attack clips, the player's suit, terrain chunks as cubes or
smooth ground. A seed always gives the same bytes, so what you see here is
exactly what every peer sees in game.
"""

import os
import shutil
import subprocess
import tempfile

import bpy
from bpy.props import BoolProperty, EnumProperty, IntProperty, StringProperty

bl_info = {
    "name": "Universe",
    "author": "Universe contributors",
    "version": (0, 1, 0),
    "blender": (4, 2, 0),
    "location": "File > Import > Universe",
    "description": "Import Universe creatures, animations and terrain by seed",
    "category": "Import-Export",
}


def exporter_path(prefs_path):
    """The universe-export binary: preference, PATH, or the repo's release build."""
    if prefs_path and os.path.isfile(prefs_path):
        return prefs_path
    found = shutil.which("universe-export")
    if found:
        return found
    here = os.path.dirname(os.path.abspath(__file__))
    candidate = os.path.join(here, "..", "..", "target", "release", "universe-export")
    return candidate if os.path.isfile(candidate) else None


class UniversePreferences(bpy.types.AddonPreferences):
    bl_idname = __name__

    exporter: StringProperty(
        name="universe-export",
        description="Path to the universe-export binary (empty: search PATH and the repo)",
        subtype="FILE_PATH",
    )

    def draw(self, _context):
        self.layout.prop(self, "exporter")


class IMPORT_OT_universe(bpy.types.Operator):
    """Generate content from a seed with universe-export and import it"""

    bl_idname = "import_scene.universe"
    bl_label = "Universe (.glb from seed)"
    bl_options = {"REGISTER", "UNDO"}

    kind: EnumProperty(
        name="Kind",
        items=[
            ("creature", "Creature", "An alien species with its clips"),
            ("player", "Player suit", "The player's suit for a skin seed"),
            ("chunk", "Terrain chunk", "One 32x32x32 chunk of a planet"),
        ],
    )
    seed: IntProperty(name="Seed", default=42, min=0)
    x: IntProperty(name="Chunk X", default=0)
    y: IntProperty(name="Chunk Y", default=0)
    z: IntProperty(name="Chunk Z", default=0)
    smooth: BoolProperty(name="Smooth ground", default=True)

    def invoke(self, context, _event):
        return context.window_manager.invoke_props_dialog(self)

    def execute(self, context):
        prefs = context.preferences.addons[__name__].preferences
        exe = exporter_path(prefs.exporter)
        if exe is None:
            self.report({"ERROR"}, "universe-export not found: build it or set its path")
            return {"CANCELLED"}
        args = [exe, self.kind, str(self.seed)]
        if self.kind == "chunk":
            args += [str(self.x), str(self.y), str(self.z)]
            if self.smooth:
                args.append("--smooth")
        with tempfile.TemporaryDirectory() as tmp:
            out = os.path.join(tmp, "universe.glb")
            result = subprocess.run(args + ["-o", out], capture_output=True, text=True)
            if result.returncode != 0:
                self.report({"ERROR"}, result.stderr.strip() or "universe-export failed")
                return {"CANCELLED"}
            bpy.ops.import_scene.gltf(filepath=out)
        self.report({"INFO"}, result.stderr.strip())
        return {"FINISHED"}


class OBJECT_OT_universe_forge(bpy.types.Operator):
    """Build a character from its forge spec in this session (rig, body, LODs, every clip)"""

    bl_idname = "object.universe_forge"
    bl_label = "Universe: build character from spec"
    bl_options = {"REGISTER"}

    spec: StringProperty(
        name="Spec",
        description="forge spec (TOML); default: the survivor",
        subtype="FILE_PATH",
        default="",
    )

    def invoke(self, context, _event):
        return context.window_manager.invoke_props_dialog(self)

    def execute(self, _context):
        import sys

        here = os.path.dirname(os.path.abspath(__file__))
        if here not in sys.path:
            sys.path.insert(0, here)
        from forge import build

        spec = self.spec or os.path.join(here, "..", "..", "assets", "specs", "survivor.toml")
        try:
            built = build.run(os.path.abspath(spec), with_motion=True, factory=False)
        except SystemExit as e:
            self.report({"ERROR"}, str(e))
            return {"CANCELLED"}
        self.report({"INFO"}, f"built {built['spec'].name}: {len(built['actions'])} clips")
        return {"FINISHED"}


def menu_import(self, _context):
    self.layout.operator(IMPORT_OT_universe.bl_idname, text="Universe (.glb from seed)")


def menu_add(self, _context):
    self.layout.operator(OBJECT_OT_universe_forge.bl_idname, text="Universe character (forge)")


CLASSES = (UniversePreferences, IMPORT_OT_universe, OBJECT_OT_universe_forge)


def register():
    for c in CLASSES:
        bpy.utils.register_class(c)
    bpy.types.TOPBAR_MT_file_import.append(menu_import)
    bpy.types.VIEW3D_MT_add.append(menu_add)


def unregister():
    bpy.types.VIEW3D_MT_add.remove(menu_add)
    bpy.types.TOPBAR_MT_file_import.remove(menu_import)
    for c in reversed(CLASSES):
        bpy.utils.unregister_class(c)


if __name__ == "__main__":
    register()
