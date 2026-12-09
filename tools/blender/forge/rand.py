"""The only source of randomness in forge.

Each stage draws from its own stream, so adding draws to one stage never
shifts the numbers another stage sees.
"""

import random
import zlib


def stream(seed: int, stage: str) -> random.Random:
    """A generator for `stage`, fixed by `seed` (crc32 of the name, not
    Python's salted `hash`)."""
    return random.Random((seed << 32) ^ zlib.crc32(stage.encode()))
