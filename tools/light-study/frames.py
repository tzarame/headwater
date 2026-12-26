"""Writes the pictures that the game itself drew into its maps (cubemaps) to a PNG, to compare with. Never put them into the repository.

python3 -P tools/light-study/frames.py "<folder that contains hl2>" <map>                    lists them: place and size
python3 -P tools/light-study/frames.py "<folder that contains hl2>" <map> out.png <x_y_z> …  one row for each

A row holds the sides +x -x +y -y +z -z. Each is a square view of 90 degrees; docs/formats/textures.md, section 8, says how it is turned.
"""
import os
import re
import struct
import sys
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study"))
from draw import read_vtf  # noqa: E402
from gamefiles import Game, Map  # noqa: E402

SIDE = 128


def pictures(m):
    """place -> (size of a side, file)"""
    out = {}
    for name, (_, _, _, size, at) in m.packed().items():
        place = re.fullmatch(r"materials/maps/[^/]+/c(-?\d+_-?\d+_-?\d+)\.vtf", name)
        if place:
            out[place[1]] = struct.unpack_from("<H", m.data, at + 16)[0], m.data[at : at + size]
    return out


def sides(size, d):
    """Six pictures as rows of pixels. All its files are DXT and hold a seventh side, which is not needed."""
    block = {13: 8, 15: 16}[struct.unpack_from("<i", d, 52)[0]]
    length, end = max(1, size // 4) ** 2 * block, len(d)
    for k in range(6):
        at = end - (7 - k) * length
        # the reader takes one picture of one level
        head = bytearray(d[:64])
        struct.pack_into("<H", head, 24, 1)
        head[56] = 1
        yield read_vtf(bytes(head) + d[at : at + length])


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    game = Game(sys.argv[1])
    found = pictures(Map(game, "maps/%s.bsp" % sys.argv[2]))
    if len(sys.argv) < 5:
        for place, (size, _) in sorted(found.items(), key=lambda x: -x[1][0]):
            print(place.replace("_", ","), size)
        sys.exit()
    rows = []
    for place in sys.argv[4:]:
        row = list(sides(*found[place.replace(",", "_")]))
        for y in range(SIDE):
            rows.append(b"\0" + b"".join(bytes(p[y * h // SIDE * w + x * w // SIDE][:3]) for w, h, p in row for x in range(SIDE)))
    chunk = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    with open(sys.argv[3], "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B", SIDE * 6, len(rows), 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(b"".join(rows))) + chunk(b"IEND", b""))
