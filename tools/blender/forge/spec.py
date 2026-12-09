"""Character specs: TOML in, frozen dataclasses out."""

import tomllib
from dataclasses import dataclass, field


@dataclass(frozen=True)
class ClipSpec:
    name: str
    family: str
    loop: bool
    params: dict = field(default_factory=dict)


@dataclass(frozen=True)
class Spec:
    name: str
    seed: int
    height_m: float
    proportions: dict
    palette: dict
    lods: tuple
    clips: tuple


def load(path: str) -> Spec:
    with open(path, "rb") as f:
        raw = tomllib.load(f)
    clips = tuple(
        ClipSpec(c["name"], c["family"], bool(c.get("loop", False)), dict(c.get("params", {})))
        for c in raw["clip"]
    )
    return Spec(
        name=raw["name"],
        seed=int(raw["seed"]),
        height_m=float(raw["height_m"]),
        proportions={k: float(v) for k, v in raw["proportions"].items()},
        palette={k: tuple(float(c) for c in v) for k, v in raw["palette"].items()},
        lods=tuple(int(n) for n in raw["lods"]),
        clips=clips,
    )
