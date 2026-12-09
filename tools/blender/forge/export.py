"""glTF export with fixed options, so the same scene gives the same bytes."""

import bpy

from . import VERSION


def write(path: str, built: dict):
    """Writes the rig, its LOD meshes and every action as one GLB.

    Each action becomes a separate glTF animation (named like the clip);
    the scene extras record the pipeline and Blender versions and the
    distance each locomotion cycle covers (`stride_m`), which the game
    uses to match playback to ground speed.
    """
    scene = bpy.context.scene
    rig = built["rig"]
    strides = {a.name: float(a["stride_m"]) for a in built.get("actions", []) if "stride_m" in a}
    scene["forge"] = VERSION
    scene["blender"] = bpy.app.version_string
    scene["stride_m"] = strides
    if rig.animation_data:
        rig.animation_data.action = None
    for pb in rig.pose.bones:
        pb.location = (0, 0, 0)
        pb.rotation_quaternion = (1, 0, 0, 0)
    bpy.ops.object.select_all(action="DESELECT")
    rig.select_set(True)
    for obj in built["lods"]:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        export_extras=True,
        export_cameras=False,
        export_lights=False,
        export_texcoords=False,
        export_normals=True,
        export_tangents=False,
        export_skins=True,
        export_def_bones=False,
        export_animations=True,
        export_animation_mode="ACTIONS",
        export_force_sampling=True,
        export_optimize_animation_size=True,
        export_reset_pose_bones=True,
        export_frame_step=1,
        export_image_format="NONE",
    )
