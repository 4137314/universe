"""The exported glTF: names, skin, extras, size."""

import json
import os
import struct
import tempfile

import _path

from forge import build, skeleton

out = os.path.join(tempfile.mkdtemp(), "survivor.glb")
built = build.run(_path.SPEC, with_motion=True)
from forge import export  # noqa: E402

export.write(out, built)
data = open(out, "rb").read()
assert len(data) <= 2_500_000, f"{len(data)} bytes"
magic, version, length = struct.unpack_from("<4sII", data)
assert magic == b"glTF" and version == 2 and length == len(data)
jlen, jtype = struct.unpack_from("<I4s", data, 12)
assert jtype == b"JSON"
gl = json.loads(data[20:20 + jlen])

want = [c.name for c in built["spec"].clips]
have = sorted(a["name"] for a in gl["animations"])
assert have == sorted(want), (set(want) ^ set(have))
meshes = sorted(m["name"] for m in gl["meshes"])
assert meshes == ["survivor_lod0", "survivor_lod1", "survivor_lod2"], meshes
assert len(gl["skins"]) == 1, f"{len(gl['skins'])} skins"
joints = {gl["nodes"][j]["name"] for j in gl["skins"][0]["joints"]}
assert joints == {n for n, _ in skeleton.BONES}, joints ^ {n for n, _ in skeleton.BONES}
extras = gl["scenes"][gl.get("scene", 0)].get("extras", {})
assert extras.get("forge") and extras.get("blender"), extras
for clip in ("walk", "run", "sprint", "crouch_walk"):
    assert extras["stride_m"][clip] > 0, extras["stride_m"]
print("PASS test_export", len(data), "bytes")
