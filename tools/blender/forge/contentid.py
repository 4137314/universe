"""FNV-1a 64: the same content id as `universe_procgen::gltf::content_id`."""

OFFSET = 0xCBF29CE484222325
PRIME = 0x100000001B3


def fnv1a64(data: bytes) -> int:
    h = OFFSET
    for b in data:
        h ^= b
        h = (h * PRIME) & 0xFFFFFFFFFFFFFFFF
    return h


def of_file(path: str) -> str:
    with open(path, "rb") as f:
        return f"{fnv1a64(f.read()):016x}"


if __name__ == "__main__":
    import sys

    for p in sys.argv[1:]:
        print(of_file(p), p)
