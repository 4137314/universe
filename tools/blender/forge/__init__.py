"""forge: builds Universe's characters in headless Blender.

Parametric and deterministic: a TOML spec and its seed fully determine the
exported glTF. Each module is one stage with a small interface; see
`build.py` for the order and `docs/blender.md` for the conventions.
"""

VERSION = "0.1.0"
